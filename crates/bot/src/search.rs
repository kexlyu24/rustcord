//! What `/play` was given, and which search result to play (spec §7.1, §7.7).

use crate::queue::{Source, Track};
use extractor::VideoInfo;

#[derive(Debug, PartialEq)]
pub enum PlayInput {
    YoutubeVideo(String),
    YoutubePlaylist(String),
    Spotify(String),
    Search(String),
}

/// Only `http(s)://` input counts as a link, so a one-word title like "Masterpiece" is a search.
pub fn classify(input: &str) -> PlayInput {
    let input = input.trim();
    let Some(rest) = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://"))
    else {
        return PlayInput::Search(input.to_string());
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.").trim_start_matches("m.");
    match host {
        "open.spotify.com" | "spotify.com" => PlayInput::Spotify(input.to_string()),
        "youtube.com" | "music.youtube.com" | "youtu.be" | "youtube-nocookie.com" => {
            if path.starts_with("playlist") {
                PlayInput::YoutubePlaylist(input.to_string())
            } else {
                PlayInput::YoutubeVideo(input.to_string())
            }
        }
        _ => PlayInput::Search(input.to_string()),
    }
}

/// Versions people rarely mean unless they ask for them.
const UNWANTED: &[&str] = &[
    "cover",
    "live",
    "remix",
    "karaoke",
    "sped up",
    "slowed",
    "nightcore",
    "8d",
    "instrumental",
];

/// Higher is better.
pub fn score(query: &str, v: &VideoInfo, want_secs: Option<u64>) -> i64 {
    let q = query.to_lowercase();
    let title = v.title.to_lowercase();
    let channel = v.channel.to_lowercase();
    let mut s = 0;
    if title.contains("official") {
        s += 30;
    }
    if title.contains("audio") {
        s += 20;
    }
    if title.contains("lyric") || title.contains("lirik") {
        s += 10;
    }
    if channel.ends_with(" - topic") || channel.contains("vevo") {
        s += 25;
    }
    for w in UNWANTED {
        if title.contains(w) && !q.contains(w) {
            s -= 40;
        }
    }
    s += 5 * q.split_whitespace().filter(|w| title.contains(w)).count() as i64;
    if let (Some(want), Some(got)) = (want_secs, v.duration_secs) {
        s -= (want.abs_diff(got) / 5).min(60) as i64;
    }
    s
}

/// Best first.
pub fn rank(query: &str, mut results: Vec<VideoInfo>, want_secs: Option<u64>) -> Vec<VideoInfo> {
    results.sort_by_key(|v| std::cmp::Reverse(score(query, v, want_secs)));
    results
}

/// Artist from "Artist - Title", else the channel without " - Topic" / "VEVO".
pub fn track_from_video(v: &VideoInfo) -> Track {
    let split = v
        .title
        .split_once(" - ")
        .or_else(|| v.title.split_once(" – "));
    let (artist, title) = match split {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => {
            let ch = v
                .channel
                .trim_end_matches(" - Topic")
                .trim_end_matches("VEVO");
            (ch.trim().to_string(), v.title.clone())
        }
    };
    Track {
        title,
        artist,
        duration_secs: v.duration_secs,
        thumbnail: v.thumbnail.clone(),
        source: Source::Youtube(v.id.clone()),
    }
}

#[cfg(test)]
pub(crate) fn video(title: &str, channel: &str, secs: u64) -> VideoInfo {
    VideoInfo {
        id: "dQw4w9WgXcQ".into(),
        title: title.into(),
        channel: channel.into(),
        duration_secs: Some(secs),
        thumbnail: None,
        formats: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_links_and_text() {
        use PlayInput::*;
        let yt = |s: &str| YoutubeVideo(s.to_string());
        assert_eq!(
            classify("https://youtu.be/HB8vftGxsIc?si=x"),
            yt("https://youtu.be/HB8vftGxsIc?si=x")
        );
        assert!(matches!(
            classify("https://www.youtube.com/watch?v=HB8vftGxsIc"),
            YoutubeVideo(_)
        ));
        assert!(matches!(
            classify("https://www.youtube.com/watch?v=HB8vftGxsIc&list=PLx"),
            YoutubeVideo(_)
        ));
        assert!(matches!(
            classify("https://music.youtube.com/watch?v=HB8vftGxsIc"),
            YoutubeVideo(_)
        ));
        assert!(matches!(
            classify("https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI"),
            YoutubePlaylist(_)
        ));
        assert!(matches!(
            classify("https://open.spotify.com/intl-id/track/4uLU6hMCjMI75M1A2tKUQC?si=x"),
            Spotify(_)
        ));
        assert_eq!(classify("Masterpiece"), Search("Masterpiece".into()));
        assert_eq!(
            classify("  bernadya untungnya "),
            Search("bernadya untungnya".into())
        );
    }

    #[test]
    fn official_beats_karaoke_and_live() {
        let q = "bernadya untungnya";
        let r = rank(
            q,
            vec![
                video("Bernadya – Untungnya (Karaoke Version)", "Karaoke ID", 199),
                video(
                    "Bernadya - Untungnya (Official Live Performance)",
                    "Bernadya",
                    186,
                ),
                video("Bernadya - Untungnya (Official Video)", "BernadyaVEVO", 184),
            ],
            None,
        );
        assert_eq!(r[0].title, "Bernadya - Untungnya (Official Video)");
    }

    #[test]
    fn live_in_query_is_not_penalised() {
        let q = "bernadya untungnya live";
        let live = video("Bernadya - Untungnya (Live at Juni Day X)", "Bernadya", 276);
        let plain = video("Bernadya - Untungnya", "Bernadya", 184);
        assert!(score(q, &live, None) >= score(q, &plain, None));
    }

    #[test]
    fn closer_duration_wins_ties() {
        let a = video("Song", "Artist", 300);
        let b = video("Song", "Artist", 185);
        let r = rank("song", vec![a, b], Some(184));
        assert_eq!(r[0].duration_secs, Some(185));
    }

    #[test]
    fn artist_from_title_or_channel() {
        let t = track_from_video(&video(
            "Bernadya - Untungnya (Official Video)",
            "BernadyaVEVO",
            184,
        ));
        assert_eq!(t.artist, "Bernadya");
        assert_eq!(t.title, "Untungnya (Official Video)");
        assert_eq!(t.source, Source::Youtube("dQw4w9WgXcQ".into()));
        assert_eq!(t.duration_secs, Some(184));

        assert_eq!(
            track_from_video(&video("Never Gonna", "Rick Astley - Topic", 1)).artist,
            "Rick Astley"
        );
        assert_eq!(
            track_from_video(&video("Untungnya", "BernadyaVEVO", 1)).artist,
            "Bernadya"
        );
    }
}
