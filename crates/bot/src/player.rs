//! Playback for the one community server: queue → resolve → download → songbird,
//! skip/pause rules, listening stats, auto-leave (spec §7.1–§7.4, §7.7, §10).

use crate::config::Config;
use crate::listen::ListenTracker;
use crate::queue::{FairQueue, QueueItem, Source, Track};
use crate::{audio, db, search, spotify, ui, votes};
use extractor::{Extractor, VideoInfo};
use poise::serenity_prelude as serenity;
use serenity::{ChannelId, CreateMessage, EditMessage, GuildId, MessageId, UserId};
use songbird::input::Input;
use songbird::tracks::TrackHandle;
use songbird::{Event, EventContext, TrackEvent};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub struct Bot {
    pub cfg: Config,
    pub guild: GuildId,
    pub db: db::Db,
    pub ex: Extractor,
    pub http: reqwest::Client,
    pub spotify: Option<spotify::Client>,
    pub songbird: Arc<songbird::Songbird>,
    pub discord: Arc<serenity::Http>,
    pub cache: Arc<serenity::Cache>,
    pub me: UserId,
    pub player: Mutex<Player>,
    /// Serialises "start the next track" so two ends/skips never start two tracks.
    pub advance_lock: Mutex<()>,
}

#[derive(Default)]
pub struct Player {
    pub queue: FairQueue,
    pub current: Option<Current>,
    pub text_channel: Option<ChannelId>,
    pub voice_channel: Option<ChannelId>,
    pub votes: HashSet<u64>,
    pub idle_since: Option<Instant>,
    /// Bumped on every leave; work started before a leave checks it and gives up.
    pub epoch: u64,
}

pub struct Current {
    pub item: QueueItem,
    pub video_id: String,
    pub handle: TrackHandle,
    pub paused: bool,
    /// Set before stopping the track on purpose, so stats record a skip.
    pub skipping: bool,
    pub listen: ListenTracker,
    pub play_id: Option<i64>,
    pub card: Option<(ChannelId, MessageId)>,
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// User-facing reason for an extractor failure.
pub fn describe(e: extractor::Error) -> String {
    match e {
        extractor::Error::Unavailable(reason) => reason,
        extractor::Error::Network(_) => "YouTube tidak bisa dihubungi".into(),
        extractor::Error::InvalidUrl(u) => format!("link tidak dikenali: {u}"),
        other => format!("YouTube berubah, extractor perlu diperbaiki ({other})"),
    }
}

impl Bot {
    /// (user, deafened) for everyone except bots in `channel`.
    fn people(&self, channel: Option<ChannelId>) -> Vec<(u64, bool)> {
        let (Some(ch), Some(guild)) = (channel, self.cache.guild(self.guild)) else {
            return vec![];
        };
        guild
            .voice_states
            .values()
            .filter(|vs| vs.channel_id == Some(ch) && vs.user_id != self.me)
            .filter(|vs| !vs.member.as_ref().is_some_and(|m| m.user.bot))
            .map(|vs| (vs.user_id.get(), vs.self_deaf || vs.deaf))
            .collect()
    }

    /// People who can hear the music: in the channel and not deafened.
    pub fn listeners(&self, channel: Option<ChannelId>) -> HashSet<u64> {
        self.people(channel)
            .into_iter()
            .filter(|(_, deaf)| !deaf)
            .map(|(u, _)| u)
            .collect()
    }

    pub fn voice_channel_of(&self, user: UserId) -> Option<ChannelId> {
        self.cache
            .guild(self.guild)?
            .voice_states
            .get(&user)?
            .channel_id
    }

    pub async fn say(&self, channel: Option<ChannelId>, text: impl Into<String>) {
        if let Some(ch) = channel {
            let msg = CreateMessage::new()
                .content(text.into())
                .allowed_mentions(serenity::CreateAllowedMentions::new());
            if let Err(e) = ch.send_message(&self.discord, msg).await {
                tracing::warn!("send message failed: {e}");
            }
        }
    }
}

/// Turn what `/play` was given into queue tracks.
pub async fn resolve_input(bot: &Bot, input: &str) -> Result<Vec<Track>, String> {
    use search::PlayInput::*;
    match search::classify(input) {
        YoutubeVideo(url) => Ok(vec![search::track_from_video(
            &bot.ex.video(&url).await.map_err(describe)?,
        )]),
        YoutubePlaylist(url) => Ok(bot
            .ex
            .playlist(&url)
            .await
            .map_err(describe)?
            .iter()
            .map(search::track_from_video)
            .collect()),
        Spotify(url) => match &bot.spotify {
            Some(sp) => sp.tracks(&url).await,
            None => Err("link Spotify belum diaktifkan (SPOTIFY_CLIENT_ID/SECRET kosong)".into()),
        },
        Search(q) => {
            let ranked = search::rank(&q, bot.ex.search(&q, 5).await.map_err(describe)?, None);
            // the best-scored result may be age-gated or region-blocked; take the first playable one
            for v in ranked.iter().take(3) {
                if bot.ex.video(&v.id).await.is_ok() {
                    return Ok(vec![search::track_from_video(v)]);
                }
            }
            Err(format!(
                "tidak menemukan lagu yang bisa diputar untuk \"{q}\""
            ))
        }
    }
}

/// The YouTube video to play for a queued track (Spotify tracks are searched now, spec §7.1).
async fn resolve_video(bot: &Bot, t: &Track) -> Result<VideoInfo, String> {
    match &t.source {
        Source::Youtube(id) => bot.ex.video(id).await.map_err(describe),
        Source::Spotify { query } => {
            let results = bot.ex.search(query, 5).await.map_err(describe)?;
            let mut last = "tidak ada di YouTube".to_string();
            for v in search::rank(query, results, t.duration_secs).iter().take(3) {
                match bot.ex.video(&v.id).await {
                    Ok(v) => return Ok(v),
                    Err(e) => last = describe(e),
                }
            }
            Err(last)
        }
    }
}

/// End or error event of one track; `failed` = songbird could not play it.
struct TrackEnded {
    bot: Arc<Bot>,
    handle: TrackHandle,
    failed: bool,
}

#[async_trait::async_trait]
impl songbird::EventHandler for TrackEnded {
    async fn act(&self, _: &EventContext<'_>) -> Option<Event> {
        let failed = self.failed.then(|| "audio tidak bisa diputar".to_string());
        request_advance(self.bot.clone(), Some(self.handle.clone()), failed);
        None
    }
}

/// The voice connection dropped and songbird's own retries gave up (spec §10).
struct Disconnected(Arc<Bot>);

#[async_trait::async_trait]
impl songbird::EventHandler for Disconnected {
    async fn act(&self, _: &EventContext<'_>) -> Option<Event> {
        let bot = self.0.clone();
        tokio::spawn(async move {
            let text = {
                let p = bot.player.lock().await;
                p.voice_channel.map(|_| p.text_channel)
            };
            // None = we already left on purpose
            if let Some(text) = text {
                bot.say(
                    text,
                    "⚠️ Koneksi voice terputus. Antrean dikosongkan; `/play` lagi untuk mulai.",
                )
                .await;
                leave(&bot).await;
            }
        });
        None
    }
}

/// Watch for dropped voice connections on a freshly created call.
pub async fn watch_connection(bot: &Arc<Bot>) {
    if let Some(call) = bot.songbird.get(bot.guild) {
        let ev = Event::Core(songbird::CoreEvent::DriverDisconnect);
        call.lock()
            .await
            .add_global_event(ev, Disconnected(bot.clone()));
    }
}

/// Move on to the next track in the background. With `expected`, only if that track is
/// still the current one (a late end event from an older track is ignored).
/// `failed` = why the track stopped early, announced in the channel.
pub fn request_advance(bot: Arc<Bot>, expected: Option<TrackHandle>, failed: Option<String>) {
    tokio::spawn(async move {
        let _turn = bot.advance_lock.lock().await;
        let finished = {
            let mut p = bot.player.lock().await;
            let matches = match (&p.current, &expected) {
                (Some(c), Some(h)) => c.handle.uuid() == h.uuid(),
                (None, None) => true,
                _ => false,
            };
            if !matches {
                return;
            }
            p.votes.clear();
            p.current.take()
        };
        if let Some(cur) = finished {
            if let Some(why) = failed {
                let text = bot.player.lock().await.text_channel;
                let msg = format!(
                    "⚠️ **{}** berhenti: {why}",
                    ui::escape(&cur.item.track.title)
                );
                bot.say(text, msg).await;
            }
            finish(&bot, cur).await;
        }
        play_next(&bot).await;
    });
}

async fn finish(bot: &Bot, cur: Current) {
    let _ = cur.handle.stop();
    if let Some((ch, msg)) = cur.card {
        let edit = EditMessage::new()
            .embed(ui::now_playing(&cur.item, &cur.video_id, false).title("✅ Selesai diputar"))
            .components(vec![]);
        let _ = ch.edit_message(&bot.discord, msg, edit).await;
    }
    let listens = cur.listen.finish(Instant::now());
    if let Some(id) = cur.play_id
        && let Err(e) = db::end_play(&bot.db, id, now_unix(), cur.skipping, &listens).await
    {
        tracing::warn!("saving play stats failed: {e}");
    }
}

/// After this many failures in a row the extractor is probably broken: stop instead of
/// posting one warning per queued song.
const MAX_FAILS_IN_A_ROW: usize = 3;

/// Start the next playable track; failures are announced and skipped (spec §10).
async fn play_next(bot: &Arc<Bot>) {
    let mut fails = 0;
    loop {
        let (item, text, epoch) = {
            let mut p = bot.player.lock().await;
            if p.voice_channel.is_none() {
                return;
            }
            match p.queue.pop() {
                Some(item) => (item, p.text_channel, p.epoch),
                None => return,
            }
        };
        match start(bot, &item, epoch).await {
            Ok(()) => return,
            // left voice meanwhile: nothing to announce
            Err(_) if bot.player.lock().await.epoch != epoch => return,
            Err(e) => {
                let msg = format!("⚠️ Lewati **{}**: {e}", ui::escape(&item.track.title));
                bot.say(text, msg).await;
                fails += 1;
                if fails >= MAX_FAILS_IN_A_ROW {
                    let dropped = {
                        let mut p = bot.player.lock().await;
                        let n = p.queue.len();
                        p.queue.clear();
                        n
                    };
                    if dropped > 0 {
                        let msg = format!(
                            "⚠️ {MAX_FAILS_IN_A_ROW} lagu berturut-turut gagal, kemungkinan YouTube sedang \
                             bermasalah. {dropped} lagu sisa di antrean dikosongkan."
                        );
                        bot.say(text, msg).await;
                    }
                    return;
                }
            }
        }
    }
}

/// `epoch` is the player's leave counter when `item` was taken from the queue; if the bot
/// left voice since, the track is dropped instead of playing on a removed call.
async fn start(bot: &Arc<Bot>, item: &QueueItem, epoch: u64) -> Result<(), String> {
    let video = resolve_video(bot, &item.track).await?;
    if video.duration_secs.unwrap_or(0) > audio::MAX_TRACK_SECS {
        return Err(format!("lebih dari {} menit", audio::MAX_TRACK_SECS / 60));
    }
    let format = video.best_audio().ok_or("tidak ada format audio")?;
    let bytes = audio::download(&bot.http, format).await?;
    let call = bot
        .songbird
        .get(bot.guild)
        .ok_or("bot tidak ada di voice channel")?;
    let handle = call.lock().await.play_only_input(Input::from(bytes));
    for (ev, failed) in [(TrackEvent::End, false), (TrackEvent::Error, true)] {
        let on_end = TrackEnded {
            bot: bot.clone(),
            handle: handle.clone(),
            failed,
        };
        if let Err(e) = handle.add_event(Event::Track(ev), on_end) {
            // without the end event the queue would never move on
            let _ = handle.stop();
            return Err(format!("gagal memulai lagu: {e}"));
        }
    }

    let mut item = item.clone();
    if item.track.thumbnail.is_none() {
        item.track.thumbnail = video.thumbnail.clone();
    }
    let play_id = match db::upsert_track(&bot.db, &item.track).await {
        Ok(track_id) => db::record_play(&bot.db, track_id, item.requester, now_unix())
            .await
            .ok(),
        Err(e) => {
            tracing::warn!("saving track failed: {e}");
            None
        }
    };
    let (text, embed) = {
        let mut p = bot.player.lock().await;
        if p.epoch != epoch || p.voice_channel.is_none() {
            let _ = handle.stop();
            return Err("bot sudah keluar dari voice".into());
        }
        p.idle_since = None;
        let embed = ui::now_playing(&item, &video.id, false);
        let listen = ListenTracker::new(Instant::now(), bot.listeners(p.voice_channel));
        p.current = Some(Current {
            item,
            video_id: video.id,
            handle: handle.clone(),
            paused: false,
            skipping: false,
            listen,
            play_id,
            card: None,
        });
        (p.text_channel, embed)
    };
    // `current` is set first so ⏭️ works as soon as the card shows up
    if let Some(ch) = text {
        let msg = CreateMessage::new()
            .embed(embed)
            .components(ui::now_playing_buttons());
        if let Ok(m) = ch.send_message(&bot.discord, msg).await {
            let mut p = bot.player.lock().await;
            match p.current.as_mut() {
                Some(c) if c.handle.uuid() == handle.uuid() => c.card = Some((ch, m.id)),
                // the track already ended: don't leave live buttons on its card
                _ => {
                    let http = bot.discord.clone();
                    tokio::spawn(async move {
                        let edit = EditMessage::new().components(vec![]);
                        let _ = ch.edit_message(&http, m.id, edit).await;
                    });
                }
            }
        }
    }
    Ok(())
}

/// Start playing if nothing is playing (after something was queued).
pub fn kick(bot: &Arc<Bot>) {
    request_advance(bot.clone(), None, None);
}

/// Stop the current track on purpose; its end event then starts the next one.
fn skip_current(c: &mut Current) {
    c.skipping = true;
    let _ = c.handle.stop();
}

/// `/skip` and the ⏭️ button (spec §7.3).
pub async fn vote_skip(bot: &Bot, user: u64) -> Result<String, String> {
    let mut p = bot.player.lock().await;
    let listeners = bot.listeners(p.voice_channel);
    let Some(c) = p.current.as_ref() else {
        return Err("tidak ada lagu yang sedang diputar".into());
    };
    let (requester, title) = (c.item.requester, ui::escape(&c.item.track.title));
    if user != requester && !listeners.contains(&user) {
        return Err(
            "kamu harus ada di voice channel bot (dan tidak deafen) untuk vote skip".into(),
        );
    }
    p.votes.insert(user);
    if user == requester || votes::passes(&p.votes, &listeners) {
        if let Some(c) = p.current.as_mut() {
            skip_current(c);
        }
        return Ok(format!("⏭️ **{title}** di-skip"));
    }
    let have = p.votes.intersection(&listeners).count();
    Ok(format!(
        "🗳️ Vote skip **{title}**: {have}/{}",
        votes::needed(listeners.len())
    ))
}

pub async fn force_skip(bot: &Bot) -> Result<String, String> {
    let mut p = bot.player.lock().await;
    let c = p
        .current
        .as_mut()
        .ok_or("tidak ada lagu yang sedang diputar")?;
    skip_current(c);
    Ok(format!(
        "⏭️ **{}** di-skip oleh DJ",
        ui::escape(&c.item.track.title)
    ))
}

/// `pause`: Some(true)/Some(false) to set, None to toggle. DJ or the song's requester only.
pub async fn set_paused(
    bot: &Bot,
    user: u64,
    is_dj: bool,
    pause: Option<bool>,
) -> Result<String, String> {
    let mut p = bot.player.lock().await;
    let c = p
        .current
        .as_mut()
        .ok_or("tidak ada lagu yang sedang diputar")?;
    if !is_dj && c.item.requester != user {
        return Err("hanya DJ atau yang request lagu ini yang bisa jeda/lanjut".into());
    }
    let pause = pause.unwrap_or(!c.paused);
    if pause == c.paused {
        return Ok(if pause {
            "lagu sudah dijeda"
        } else {
            "lagu sedang diputar"
        }
        .into());
    }
    let now = Instant::now();
    let result = if pause {
        c.listen.pause(now);
        c.handle.pause()
    } else {
        c.listen.resume(now);
        c.handle.play()
    };
    result.map_err(|e| format!("gagal: {e}"))?;
    c.paused = pause;
    // edit the card in the background: a rate-limited REST call must not hold the player lock
    if let Some((ch, msg)) = c.card {
        let edit = EditMessage::new().embed(ui::now_playing(&c.item, &c.video_id, pause));
        let http = bot.discord.clone();
        tokio::spawn(async move {
            let _ = ch.edit_message(&http, msg, edit).await;
        });
    }
    Ok(if pause {
        "⏸️ Dijeda"
    } else {
        "▶️ Lanjut"
    }
    .into())
}

/// Pages of 10 for `/queue`; empty when nothing is playing or queued.
pub async fn queue_pages(bot: &Bot) -> Vec<String> {
    let p = bot.player.lock().await;
    let now = p.current.as_ref().map(|c| {
        let state = if c.paused { "⏸️" } else { "🎶" };
        format!("{state} Sekarang: {}\n\n", ui::queue_line(&c.item))
    });
    let order = p.queue.order();
    if now.is_none() && order.is_empty() {
        return vec![];
    }
    let lines: Vec<String> = order
        .iter()
        .enumerate()
        .map(|(i, item)| format!("`{}.` {}", i + 1, ui::queue_line(item)))
        .collect();
    let total = lines.len();
    let mut pages: Vec<String> = lines
        .chunks(10)
        .map(|c| format!("**Antrean ({total} lagu)**\n{}", c.join("\n")))
        .collect();
    if pages.is_empty() {
        pages.push("**Antrean kosong**".into());
    }
    if let Some(now) = now {
        pages[0].insert_str(0, &now);
    }
    pages
}

/// Leave voice and forget the queue (`/leave`, auto-leave, kicked from voice).
pub async fn leave(bot: &Bot) {
    // Taken out here: once the call is gone songbird may never send the end event.
    let current = {
        let mut p = bot.player.lock().await;
        p.queue.clear();
        p.voice_channel = None;
        p.idle_since = None;
        p.votes.clear();
        p.epoch += 1;
        p.current.take()
    };
    if let Err(e) = bot.songbird.remove(bot.guild).await {
        tracing::debug!("leave voice: {e}");
    }
    if let Some(c) = current {
        finish(bot, c).await;
    }
}

/// Keep listening stats and the bot's own channel in sync with voice changes.
pub async fn on_voice_state(bot: &Bot, new: &serenity::VoiceState) {
    if new.user_id == bot.me {
        match new.channel_id {
            None => {
                // still Some = not our own /leave: kicked or disconnected
                let text = {
                    let p = bot.player.lock().await;
                    p.voice_channel.map(|_| p.text_channel)
                };
                if let Some(text) = text {
                    bot.say(text, "👋 Bot dikeluarkan dari voice. Antrean dikosongkan.")
                        .await;
                    leave(bot).await;
                }
                return;
            }
            Some(ch) => bot.player.lock().await.voice_channel = Some(ch),
        }
    }
    let mut p = bot.player.lock().await;
    let listeners = bot.listeners(p.voice_channel);
    // someone leaving can make the existing votes a majority
    let vote_passes = !p.votes.is_empty() && votes::passes(&p.votes, &listeners);
    if let Some(c) = p.current.as_mut() {
        c.listen.set_listeners(Instant::now(), listeners);
        if vote_passes && !c.skipping {
            skip_current(c);
        }
    }
}

const IDLE_LIMIT: Duration = Duration::from_secs(5 * 60);

/// Leave after 5 minutes alone, or 5 minutes with nothing to play (spec §7.3).
pub fn spawn_idle_watch(bot: Arc<Bot>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            tick.tick().await;
            let (leave_now, text) = {
                let mut p = bot.player.lock().await;
                // between tracks (resolve/download) `current` is empty but the bot is busy
                let busy = bot.advance_lock.try_lock().is_err();
                let idle = p.voice_channel.is_some()
                    && (bot.people(p.voice_channel).is_empty()
                        || (p.current.is_none() && p.queue.is_empty() && !busy));
                if !idle {
                    p.idle_since = None;
                    continue;
                }
                let since = *p.idle_since.get_or_insert_with(Instant::now);
                (since.elapsed() >= IDLE_LIMIT, p.text_channel)
            };
            if leave_now {
                bot.say(text, "👋 Keluar dari voice karena sepi 5 menit.")
                    .await;
                leave(&bot).await;
            }
        }
    });
}
