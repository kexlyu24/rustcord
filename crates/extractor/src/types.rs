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
