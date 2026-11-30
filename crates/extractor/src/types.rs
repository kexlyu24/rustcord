#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKind {
    Audio,
    Video,
    Muxed,
}

#[derive(Debug, Clone)]
pub struct Format {
    /// Final, decoded URL, ready to GET.
    pub url: String,
    /// e.g. "audio/webm"
    pub mime: String,
    /// e.g. "opus", "mp4a.40.2", "h264"
    pub codec: String,
    pub kind: FormatKind,
    /// bits per second
    pub bitrate: Option<u64>,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
    pub thumbnail: Option<String>,
    /// Empty for results of `search()` and `playlist()`.
    pub formats: Vec<Format>,
}

#[derive(Debug, Clone)]
pub enum TikTokPost {
    Video {
        id: String,
        caption: String,
        author: String,
        duration_secs: Option<u64>,
        /// Sorted by `size_bytes` ascending.
        variants: Vec<Format>,
    },
    Slideshow {
        id: String,
        caption: String,
        author: String,
        images: Vec<String>,
    },
}

impl VideoInfo {
    /// Best audio-only format: highest-bitrate opus, else highest-bitrate mp4a.
    pub fn best_audio(&self) -> Option<&Format> {
        let best = |prefix: &str| {
            self.formats
                .iter()
                .filter(|f| f.kind == FormatKind::Audio && f.codec.starts_with(prefix))
                .max_by_key(|f| f.bitrate.unwrap_or(0))
        };
        best("opus").or_else(|| best("mp4a"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(codec: &str, kind: FormatKind, bitrate: u64) -> Format {
        Format {
            url: format!("https://x/{codec}/{bitrate}"),
            mime: String::new(),
            codec: codec.into(),
            kind,
            bitrate: Some(bitrate),
            size_bytes: None,
        }
    }

    fn video(formats: Vec<Format>) -> VideoInfo {
        VideoInfo {
            id: "dQw4w9WgXcQ".into(),
            title: String::new(),
            channel: String::new(),
            duration_secs: None,
            thumbnail: None,
            formats,
        }
    }

    #[test]
    fn best_audio_prefers_opus() {
        let v = video(vec![
            fmt("mp4a.40.2", FormatKind::Audio, 130_000),
            fmt("opus", FormatKind::Audio, 50_000),
            fmt("opus", FormatKind::Audio, 136_000),
            fmt("vp9", FormatKind::Video, 900_000),
        ]);
        assert_eq!(v.best_audio().unwrap().url, "https://x/opus/136000");
    }

    #[test]
    fn best_audio_falls_back_to_mp4a() {
        let v = video(vec![
            fmt("mp4a.40.5", FormatKind::Audio, 50_000),
            fmt("mp4a.40.2", FormatKind::Audio, 130_000),
        ]);
        assert_eq!(v.best_audio().unwrap().url, "https://x/mp4a.40.2/130000");
    }

    #[test]
    fn best_audio_none_without_audio() {
        assert!(
            video(vec![fmt("h264", FormatKind::Video, 1)])
                .best_audio()
                .is_none()
        );
    }
}
