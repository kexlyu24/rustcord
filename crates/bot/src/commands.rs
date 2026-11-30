//! Slash commands (spec §7.3–§7.8). Rules live in `player`; this file checks
//! who may do what and formats replies.

use crate::period::{self, Period};
use crate::player::{self, Bot};
use crate::queue::Track;
use crate::{db, lyrics, ui};
use poise::CreateReply;
use poise::serenity_prelude as serenity;
use serenity::{CreateAllowedMentions, Member, RoleId};
use std::sync::Arc;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Ctx<'a> = poise::Context<'a, Arc<Bot>, Error>;

pub fn all() -> Vec<poise::Command<Arc<Bot>, Error>> {
    vec![
        play(),
        skip(),
        forceskip(),
        pause(),
        resume(),
        queue(),
        nowplaying(),
        remove(),
        clear(),
        leave(),
        lyrics(),
        stats(),
        top(),
        history(),
        playlist(),
    ]
}

/// Errors from commands are shown only to the person who ran them.
pub async fn on_error(error: poise::FrameworkError<'_, Arc<Bot>, Error>) {
    match error {
        poise::FrameworkError::Command { error, ctx, .. } => {
            let reply = CreateReply::default()
                .content(format!("❌ {error}"))
                .ephemeral(true);
            if let Err(e) = ctx.send(reply).await {
                tracing::warn!("could not report error: {e}");
            }
        }
        other => {
            if let Err(e) = poise::builtins::on_error(other).await {
                tracing::warn!("error while handling error: {e}");
            }
        }
    }
}

/// DJ = the configured DJ role, or Manage Server / Administrator (spec §7.3).
pub fn member_is_dj(bot: &Bot, m: &Member) -> bool {
    m.permissions
        .is_some_and(|p| p.manage_guild() || p.administrator())
        || bot
            .cfg
            .dj_role_id
            .is_some_and(|r| m.roles.contains(&RoleId::new(r)))
}

async fn is_dj(ctx: Ctx<'_>) -> bool {
    match ctx.author_member().await {
        Some(m) => member_is_dj(ctx.data(), &m),
        None => false,
    }
}

async fn require_dj(ctx: Ctx<'_>) -> Result<(), Error> {
    if is_dj(ctx).await {
        Ok(())
    } else {
        Err("perintah ini khusus DJ".into())
    }
}

/// Reply without pinging anyone mentioned in it.
async fn say(ctx: Ctx<'_>, text: impl Into<String>) -> Result<(), Error> {
    ctx.send(
        CreateReply::default()
            .content(text)
            .allowed_mentions(CreateAllowedMentions::new()),
    )
    .await?;
    Ok(())
}

/// Join the caller's voice channel if needed and queue `tracks` under their name.
async fn enqueue(ctx: Ctx<'_>, tracks: Vec<Track>) -> Result<String, Error> {
    let bot = ctx.data();
    let user = ctx.author().id;
    if tracks.is_empty() {
        return Err("tidak ada lagu untuk ditambahkan".into());
    }
    let channel = bot
        .voice_channel_of(user)
        .ok_or("masuk ke voice channel dulu")?;
    // between tracks `current` is empty while the next one downloads: still busy
    let busy = bot.advance_lock.try_lock().is_err();
    let in_channel = {
        let p = bot.player.lock().await;
        if let Some(bot_ch) = p.voice_channel
            && bot_ch != channel
            && (p.current.is_some() || busy)
        {
            return Err(format!("bot sedang memutar di <#{bot_ch}>, gabung ke sana dulu").into());
        }
        p.voice_channel == Some(channel)
    };
    // trust songbird's connection, not our record: a failed join can leave a dead call behind
    let connected = match bot.songbird.get(bot.guild) {
        Some(call) => call.lock().await.current_connection().is_some(),
        None => false,
    };
    if !(in_channel && connected) {
        let fresh = bot.songbird.get(bot.guild).is_none();
        if let Err(e) = bot.songbird.join(bot.guild, channel).await {
            let _ = bot.songbird.remove(bot.guild).await;
            bot.player.lock().await.voice_channel = None;
            return Err(format!("gagal masuk voice channel: {e}").into());
        }
        if fresh {
            player::watch_connection(bot).await;
        }
        bot.player.lock().await.voice_channel = Some(channel);
    }
    let (count, first, ahead) = (tracks.len(), tracks[0].title.clone(), {
        let mut p = bot.player.lock().await;
        p.text_channel = Some(ctx.channel_id());
        p.idle_since = None;
        let ahead = p.queue.len() + usize::from(p.current.is_some());
        p.queue.push(user.get(), tracks);
        ahead
    });
    player::kick(bot);
    Ok(match (count, ahead) {
        (1, 0) => format!("▶️ Memutar **{}**", ui::escape(&first)),
        (1, n) => format!(
            "➕ **{}** masuk antrean ({n} lagu di depan, giliran bergantian)",
            ui::escape(&first)
        ),
        (n, _) => format!("➕ {n} lagu masuk antrean"),
    })
}

/// Putar lagu dari judul + artis, link YouTube, atau link Spotify
#[poise::command(slash_command, guild_only)]
async fn play(
    ctx: Ctx<'_>,
    #[description = "Judul + artis, link YouTube (video/playlist), atau link Spotify"] lagu: String,
) -> Result<(), Error> {
    if ctx.data().voice_channel_of(ctx.author().id).is_none() {
        return Err("masuk ke voice channel dulu".into());
    }
    ctx.defer().await?;
    let tracks = player::resolve_input(ctx.data(), &lagu).await?;
    let msg = enqueue(ctx, tracks).await?;
    say(ctx, msg).await
}

/// Vote skip lagu yang sedang diputar
#[poise::command(slash_command, guild_only)]
async fn skip(ctx: Ctx<'_>) -> Result<(), Error> {
    let msg = player::vote_skip(ctx.data(), ctx.author().id.get()).await?;
    say(ctx, msg).await
}

/// (DJ) Skip langsung tanpa vote
#[poise::command(slash_command, guild_only)]
async fn forceskip(ctx: Ctx<'_>) -> Result<(), Error> {
    require_dj(ctx).await?;
    let msg = player::force_skip(ctx.data()).await?;
    say(ctx, msg).await
}

/// Jeda lagu (DJ atau yang request lagu ini)
#[poise::command(slash_command, guild_only)]
async fn pause(ctx: Ctx<'_>) -> Result<(), Error> {
    let dj = is_dj(ctx).await;
    let msg = player::set_paused(ctx.data(), ctx.author().id.get(), dj, Some(true)).await?;
    say(ctx, msg).await
}

/// Lanjutkan lagu yang dijeda (DJ atau yang request lagu ini)
#[poise::command(slash_command, guild_only)]
async fn resume(ctx: Ctx<'_>) -> Result<(), Error> {
    let dj = is_dj(ctx).await;
    let msg = player::set_paused(ctx.data(), ctx.author().id.get(), dj, Some(false)).await?;
    say(ctx, msg).await
}

/// Lihat antrean
#[poise::command(slash_command, guild_only)]
async fn queue(ctx: Ctx<'_>) -> Result<(), Error> {
    let pages = player::queue_pages(ctx.data()).await;
    if pages.is_empty() {
        return say(ctx, "Antrean kosong. Tambah lagu dengan `/play`.").await;
    }
    let refs: Vec<&str> = pages.iter().map(String::as_str).collect();
    poise::builtins::paginate(ctx, &refs).await?;
    Ok(())
}

/// Lagu yang sedang diputar
#[poise::command(slash_command, guild_only)]
async fn nowplaying(ctx: Ctx<'_>) -> Result<(), Error> {
    let embed = {
        let p = ctx.data().player.lock().await;
        let c = p
            .current
            .as_ref()
            .ok_or("tidak ada lagu yang sedang diputar")?;
        ui::now_playing(&c.item, &c.video_id, c.paused)
    };
    ctx.send(CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// (DJ) Hapus satu lagu dari antrean
#[poise::command(slash_command, guild_only)]
async fn remove(
    ctx: Ctx<'_>,
    #[description = "Nomor di /queue"]
    #[min = 1]
    nomor: usize,
) -> Result<(), Error> {
    require_dj(ctx).await?;
    let item = ctx.data().player.lock().await.queue.remove(nomor - 1);
    let item = item.ok_or("nomor itu tidak ada di antrean")?;
    say(ctx, format!("🗑️ Dihapus: {}", ui::queue_line(&item))).await
}

/// (DJ) Kosongkan antrean
#[poise::command(slash_command, guild_only)]
async fn clear(ctx: Ctx<'_>) -> Result<(), Error> {
    require_dj(ctx).await?;
    ctx.data().player.lock().await.queue.clear();
    say(ctx, "🧹 Antrean dikosongkan.").await
}

/// (DJ) Keluarkan bot dari voice
#[poise::command(slash_command, guild_only)]
async fn leave(ctx: Ctx<'_>) -> Result<(), Error> {
    require_dj(ctx).await?;
    ctx.defer().await?;
    player::leave(ctx.data()).await;
    say(ctx, "👋 Bot keluar dari voice.").await
}

/// Lirik lagu yang sedang diputar, atau cari manual
#[poise::command(slash_command, guild_only)]
async fn lyrics(
    ctx: Ctx<'_>,
    #[description = "Judul (kosongkan untuk lagu yang sedang diputar)"] judul: Option<String>,
    #[description = "Artis"] artis: Option<String>,
) -> Result<(), Error> {
    let (artist, title, duration) = match judul {
        Some(j) => (artis.unwrap_or_default(), j, None),
        None => {
            let p = ctx.data().player.lock().await;
            let t = &p
                .current
                .as_ref()
                .ok_or("tidak ada lagu yang sedang diputar; isi judulnya")?
                .item
                .track;
            let full = if t.artist.is_empty() {
                t.title.clone()
            } else {
                format!("{} - {}", t.artist, t.title)
            };
            let (a, ti) = lyrics::clean_title(&full);
            (a, ti, t.duration_secs)
        }
    };
    ctx.defer().await?;
    let text = lyrics::fetch(&ctx.data().http, &artist, &title, duration)
        .await?
        .ok_or_else(|| format!("lirik untuk \"{title}\" tidak ketemu"))?;
    let head = if artist.is_empty() {
        title.clone()
    } else {
        format!("{artist} - {title}")
    };
    let pages: Vec<String> = lyrics::pages(&text, 1800)
        .into_iter()
        .map(|p| format!("🎤 **{}**\n\n{p}", ui::escape(&head)))
        .collect();
    let refs: Vec<&str> = pages.iter().map(String::as_str).collect();
    poise::builtins::paginate(ctx, &refs).await?;
    Ok(())
}

fn since(p: Period) -> Option<i64> {
    period::start_utc(p, chrono::Utc::now()).map(|t| t.timestamp())
}

fn period_name(p: Period) -> &'static str {
    match p {
        Period::Week => "minggu ini",
        Period::Month => "bulan ini",
        Period::All => "sepanjang waktu",
    }
}

/// Statistik dengerin seseorang
#[poise::command(slash_command, guild_only)]
async fn stats(
    ctx: Ctx<'_>,
    #[description = "Orangnya (kosong = kamu)"] orang: Option<serenity::User>,
    #[description = "Periode (default: bulan ini)"] periode: Option<Period>,
) -> Result<(), Error> {
    let user = orang.as_ref().unwrap_or(ctx.author());
    let periode = periode.unwrap_or(Period::Month);
    let s = db::user_stats(&ctx.data().db, user.id.get(), since(periode)).await?;
    let fav = |x: &Option<(String, i64)>| match x {
        Some((name, n)) => format!("{} ({n}×)", ui::escape(name)),
        None => "-".into(),
    };
    let rank = match s.rank {
        Some(r) => format!("#{r} dari {}", s.ranked_users),
        None => "-".into(),
    };
    say(
        ctx,
        format!(
            "📊 **Statistik <@{}> — {}**\nLagu di-request: **{}**\nWaktu dengerin: **{}**\n\
             Artis favorit: {}\nLagu favorit: {}\nPeringkat server: {rank}",
            user.id,
            period_name(periode),
            s.requests,
            ui::fmt_listen(s.listen_secs),
            fav(&s.top_artist),
            fav(&s.top_track),
        ),
    )
    .await
}

/// Leaderboard server
#[poise::command(slash_command, guild_only)]
async fn top(
    ctx: Ctx<'_>,
    #[description = "Periode (default: bulan ini)"] periode: Option<Period>,
    #[description = "Urut berdasarkan (default: waktu dengerin)"] jenis: Option<db::TopKind>,
) -> Result<(), Error> {
    let periode = periode.unwrap_or(Period::Month);
    let jenis = jenis.unwrap_or(db::TopKind::Listening);
    let rows = db::top(&ctx.data().db, since(periode), jenis, 10).await?;
    if rows.is_empty() {
        return say(
            ctx,
            format!("Belum ada data untuk {}.", period_name(periode)),
        )
        .await;
    }
    let medal = |i: usize| {
        ["🥇", "🥈", "🥉"]
            .get(i)
            .map_or(format!("`{}.`", i + 1), |m| m.to_string())
    };
    let lines: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, (user, v))| {
            let value = match jenis {
                db::TopKind::Listening => ui::fmt_listen(*v),
                db::TopKind::Requests => format!("{v} lagu"),
            };
            format!("{} <@{user}> — {value}", medal(i))
        })
        .collect();
    let kind = match jenis {
        db::TopKind::Listening => "waktu dengerin",
        db::TopKind::Requests => "jumlah request",
    };
    say(
        ctx,
        format!(
            "🏆 **Top {kind} — {}**\n{}",
            period_name(periode),
            lines.join("\n")
        ),
    )
    .await
}

/// 20 lagu terakhir yang diputar
#[poise::command(slash_command, guild_only)]
async fn history(ctx: Ctx<'_>) -> Result<(), Error> {
    let rows = db::history(&ctx.data().db, 20).await?;
    if rows.is_empty() {
        return say(ctx, "Belum ada lagu yang diputar.").await;
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let artist = if r.artist.is_empty() {
                String::new()
            } else {
                format!(" — {}", ui::escape(&ui::clip(&r.artist, 40)))
            };
            format!(
                "<t:{}:R> **{}**{artist} · <@{}>",
                r.started_at,
                ui::escape(&ui::clip(&r.title, 70)),
                r.requester
            )
        })
        .collect();
    // embed description allows 4096 chars; 20 lines of plain content would pass Discord's 2000
    let embed = serenity::CreateEmbed::new()
        .title("🕘 Riwayat")
        .description(lines.join("\n"))
        .color(0x5865F2);
    ctx.send(CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// Playlist bersama server
#[poise::command(
    slash_command,
    guild_only,
    subcommands(
        "playlist_save",
        "playlist_play",
        "playlist_list",
        "playlist_show",
        "playlist_delete"
    )
)]
async fn playlist(_ctx: Ctx<'_>) -> Result<(), Error> {
    Ok(())
}

/// Simpan lagu yang sedang diputar + seluruh antrean sebagai playlist
#[poise::command(slash_command, guild_only, rename = "save")]
async fn playlist_save(
    ctx: Ctx<'_>,
    #[description = "Nama playlist"] nama: String,
) -> Result<(), Error> {
    let tracks: Vec<Track> = {
        let p = ctx.data().player.lock().await;
        let current = p.current.iter().map(|c| c.item.track.clone());
        current
            .chain(p.queue.order().into_iter().map(|i| i.track))
            .collect()
    };
    if tracks.is_empty() {
        return Err("tidak ada lagu yang diputar atau di antrean untuk disimpan".into());
    }
    match db::playlist_save(
        &ctx.data().db,
        &nama,
        ctx.author().id.get(),
        &tracks,
        player::now_unix(),
    )
    .await
    {
        Ok(()) => {
            say(
                ctx,
                format!(
                    "💾 Playlist **{}** disimpan ({} lagu)",
                    ui::escape(nama.trim()),
                    tracks.len()
                ),
            )
            .await
        }
        Err(db::PlaylistError::Exists) => {
            Err(format!("nama \"{}\" sudah dipakai", nama.trim()).into())
        }
        Err(db::PlaylistError::Db(e)) => Err(e.into()),
    }
}

/// Putar playlist server
#[poise::command(slash_command, guild_only, rename = "play")]
async fn playlist_play(
    ctx: Ctx<'_>,
    #[description = "Nama playlist"] nama: String,
) -> Result<(), Error> {
    if ctx.data().voice_channel_of(ctx.author().id).is_none() {
        return Err("masuk ke voice channel dulu".into());
    }
    // joining voice can take longer than Discord's 3 s reply window
    ctx.defer().await?;
    let p = db::playlist_get(&ctx.data().db, &nama)
        .await?
        .ok_or("playlist itu tidak ada")?;
    if p.tracks.is_empty() {
        return Err("playlist itu kosong".into());
    }
    let msg = enqueue(ctx, p.tracks).await?;
    say(ctx, format!("📂 {}: {msg}", ui::escape(&p.name))).await
}

/// Daftar playlist server
#[poise::command(slash_command, guild_only, rename = "list")]
async fn playlist_list(ctx: Ctx<'_>) -> Result<(), Error> {
    let all = db::playlist_list(&ctx.data().db).await?;
    if all.is_empty() {
        return say(ctx, "Belum ada playlist. Simpan dengan `/playlist save`.").await;
    }
    let lines: Vec<String> = all
        .iter()
        .take(40)
        .map(|(n, c)| format!("• **{}** ({c} lagu)", ui::escape(&ui::clip(n, 40))))
        .collect();
    let more = match all.len().saturating_sub(40) {
        0 => String::new(),
        n => format!("\n…dan {n} playlist lagi"),
    };
    say(
        ctx,
        format!("📂 **Playlist server**\n{}{more}", lines.join("\n")),
    )
    .await
}

/// Isi sebuah playlist
#[poise::command(slash_command, guild_only, rename = "show")]
async fn playlist_show(
    ctx: Ctx<'_>,
    #[description = "Nama playlist"] nama: String,
) -> Result<(), Error> {
    let p = db::playlist_get(&ctx.data().db, &nama)
        .await?
        .ok_or("playlist itu tidak ada")?;
    let lines: Vec<String> = p
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "`{}.` **{}** — {} `{}`",
                i + 1,
                ui::escape(&t.title),
                ui::escape(&t.artist),
                ui::fmt_secs(t.duration_secs)
            )
        })
        .collect();
    let pages: Vec<String> = lines
        .chunks(15)
        .map(|c| {
            format!(
                "📂 **{}** · dibuat oleh <@{}>\n{}",
                ui::escape(&p.name),
                p.creator,
                c.join("\n")
            )
        })
        .collect();
    if pages.is_empty() {
        return say(ctx, "Playlist itu kosong.").await;
    }
    let refs: Vec<&str> = pages.iter().map(String::as_str).collect();
    poise::builtins::paginate(ctx, &refs).await?;
    Ok(())
}

/// Hapus playlist (pembuatnya atau DJ)
#[poise::command(slash_command, guild_only, rename = "delete")]
async fn playlist_delete(
    ctx: Ctx<'_>,
    #[description = "Nama playlist"] nama: String,
) -> Result<(), Error> {
    let db = &ctx.data().db;
    let p = db::playlist_get(db, &nama)
        .await?
        .ok_or("playlist itu tidak ada")?;
    if p.creator != ctx.author().id.get() && !is_dj(ctx).await {
        return Err("hanya pembuat playlist atau DJ yang bisa menghapusnya".into());
    }
    db::playlist_delete(db, &p.name).await?;
    say(
        ctx,
        format!("🗑️ Playlist **{}** dihapus", ui::escape(&p.name)),
    )
    .await
}

/// Buttons on the now playing card.
pub async fn on_button(
    ctx: &serenity::Context,
    bot: &Bot,
    mci: &serenity::ComponentInteraction,
) -> Result<(), Error> {
    let user = mci.user.id.get();
    let reply = match mci.data.custom_id.as_str() {
        "np:skip" => player::vote_skip(bot, user).await,
        "np:pause" => {
            let dj = mci.member.as_ref().is_some_and(|m| member_is_dj(bot, m));
            player::set_paused(bot, user, dj, None).await
        }
        "np:queue" => Ok(player::queue_pages(bot)
            .await
            .into_iter()
            .next()
            .unwrap_or_else(|| "Antrean kosong.".into())),
        _ => return Ok(()),
    };
    let text = reply.unwrap_or_else(|e| format!("❌ {e}"));
    let msg = serenity::CreateInteractionResponseMessage::new()
        .content(text)
        .ephemeral(true)
        .allowed_mentions(CreateAllowedMentions::new());
    mci.create_response(&ctx.http, serenity::CreateInteractionResponse::Message(msg))
        .await?;
    Ok(())
}
