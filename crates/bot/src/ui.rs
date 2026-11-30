//! Text and embeds shown in Discord.

use crate::queue::QueueItem;
use poise::serenity_prelude as serenity;
use serenity::{ButtonStyle, CreateActionRow, CreateButton, CreateEmbed};

/// "3:04", "1:02:03", or "?" when unknown.
pub fn fmt_secs(secs: Option<u64>) -> String {
    match secs {
        None => "?".into(),
        Some(s) if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        Some(s) => format!("{}:{:02}", s / 60, s % 60),
    }
}

/// "18 jam 40 menit", "5 menit", "30 detik"
pub fn fmt_listen(secs: i64) -> String {
    let (h, m) = (secs / 3600, secs / 60 % 60);
    match (h, m) {
        (0, 0) => format!("{secs} detik"),
        (0, m) => format!("{m} menit"),
        (h, 0) => format!("{h} jam"),
        (h, m) => format!("{h} jam {m} menit"),
    }
}

/// At most `max` chars, with "…" when cut (keeps long titles inside Discord's limits).
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Keep titles from breaking markdown (links, bold).
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '*' | '_' | '~' | '`' | '[' | ']' | '|' | '>') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// One queue line: "**Title** — Artist `3:04` · <@id>"
pub fn queue_line(item: &QueueItem) -> String {
    let t = &item.track;
    let artist = if t.artist.is_empty() {
        String::new()
    } else {
        format!(" — {}", escape(&clip(&t.artist, 40)))
    };
    format!(
        "**{}**{artist} `{}` · <@{}>",
        escape(&clip(&t.title, 80)),
        fmt_secs(t.duration_secs),
        item.requester
    )
}

pub fn now_playing(item: &QueueItem, video_id: &str, paused: bool) -> CreateEmbed {
    let t = &item.track;
    let mut e = CreateEmbed::new()
        .title(if paused {
            "⏸️ Dijeda"
        } else {
            "🎶 Sedang diputar"
        })
        .description(format!(
            "**[{}](https://youtu.be/{video_id})**\n{}",
            escape(&t.title),
            escape(&t.artist)
        ))
        .field("Durasi", fmt_secs(t.duration_secs), true)
        .field("Diminta oleh", format!("<@{}>", item.requester), true)
        .color(0x5865F2);
    if let Some(thumb) = &t.thumbnail {
        e = e.thumbnail(thumb);
    }
    e
}

pub fn now_playing_buttons() -> Vec<CreateActionRow> {
    vec![CreateActionRow::Buttons(vec![
        CreateButton::new("np:skip")
            .emoji('⏭')
            .label("Skip")
            .style(ButtonStyle::Secondary),
        CreateButton::new("np:pause")
            .emoji('⏯')
            .label("Jeda/Lanjut")
            .style(ButtonStyle::Secondary),
        CreateButton::new("np:queue")
            .emoji('📜')
            .label("Antrean")
            .style(ButtonStyle::Secondary),
    ])]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations() {
        assert_eq!(fmt_secs(Some(184)), "3:04");
        assert_eq!(fmt_secs(Some(3723)), "1:02:03");
        assert_eq!(fmt_secs(Some(7)), "0:07");
        assert_eq!(fmt_secs(None), "?");
        assert_eq!(fmt_listen(30), "30 detik");
        assert_eq!(fmt_listen(300), "5 menit");
        assert_eq!(fmt_listen(7200), "2 jam");
        assert_eq!(fmt_listen(67_200), "18 jam 40 menit");
    }

    #[test]
    fn clips_long_text_by_chars() {
        assert_eq!(clip("pendek", 10), "pendek");
        assert_eq!(clip("夜に駆ける夜に駆ける", 5), "夜に駆け…");
        assert_eq!(clip(&"a".repeat(200), 80).chars().count(), 80);
    }

    #[test]
    fn escapes_markdown() {
        assert_eq!(escape("a*b [c]"), "a\\*b \\[c\\]");
        assert_eq!(escape("Untungnya, Hidup"), "Untungnya, Hidup");
    }
}
