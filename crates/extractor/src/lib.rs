//! YouTube + TikTok extractor, 100% Rust. Knows nothing about Discord.

mod error;
mod types;
mod youtube;

pub use error::{Error, Result};
pub use types::{Format, FormatKind, TikTokPost, VideoInfo};

pub struct Extractor {
    http: reqwest::Client,
}

impl Default for Extractor {
    fn default() -> Self {
        Self::new()
    }
}

impl Extractor {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::new(),
        }
    }
}
