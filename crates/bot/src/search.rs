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
pub fn classify(_input: &str) -> PlayInput {
    todo!()
}

/// Higher is better.
pub fn score(_query: &str, _v: &VideoInfo, _want_secs: Option<u64>) -> i64 {
    todo!()
}

/// Best first.
pub fn rank(query: &str, mut results: Vec<VideoInfo>, want_secs: Option<u64>) -> Vec<VideoInfo> {
    results.sort_by_key(|v| std::cmp::Reverse(score(query, v, want_secs)));
    results
}

/// Artist from "Artist - Title", else the channel without " - Topic" / "VEVO".
pub fn track_from_video(_v: &VideoInfo) -> Track {
    todo!()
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
