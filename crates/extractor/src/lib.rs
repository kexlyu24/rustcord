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
        Self::with_timeout(std::time::Duration::from_secs(20))
    }

    /// `timeout` bounds every request, so a stalled connection can't hang the caller.
    pub(crate) fn with_timeout(timeout: std::time::Duration) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(timeout.min(std::time::Duration::from_secs(10)))
            .timeout(timeout)
            .build()
            // build only fails if TLS can't initialise; the default client then reports it per request
            .unwrap_or_default();
        Self { http }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[tokio::test]
    async fn stalled_server_times_out() {
        // accepts the connection, never answers
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let _hold = std::thread::spawn(move || {
            let _conn = listener.accept();
            std::thread::sleep(Duration::from_secs(30));
        });
        let ex = Extractor::with_timeout(Duration::from_millis(300));
        let start = Instant::now();
        let r = tokio::time::timeout(
            Duration::from_secs(5),
            ex.innertube(&url, &youtube::clients::WEB, serde_json::json!({})),
        )
        .await;
        assert!(matches!(r, Ok(Err(Error::Network(_)))), "did not time out");
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
