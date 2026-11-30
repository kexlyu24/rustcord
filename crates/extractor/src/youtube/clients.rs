//! Values YouTube changes often. When extraction breaks, look here first.
//! Source: yt-dlp `yt_dlp/extractor/youtube/_base.py` INNERTUBE_CLIENTS, taken 2026-11-30.
//! See docs/superpowers/notes/boa-gate.md for why these two clients.

use serde_json::{Value, json};

pub(crate) const PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
pub(crate) const SEARCH_URL: &str = "https://www.youtube.com/youtubei/v1/search?prettyPrint=false";
pub(crate) const BROWSE_URL: &str = "https://www.youtube.com/youtubei/v1/browse?prettyPrint=false";

pub(crate) struct Client {
    pub name: &'static str,
    pub version: &'static str,
    /// Sent as `X-YouTube-Client-Name`.
    pub id: u32,
    pub user_agent: &'static str,
    /// Extra fields for `context.client`.
    pub extra: &'static [(&'static str, &'static str)],
}

impl Client {
    pub fn context(&self) -> Value {
        let mut client = json!({
            "clientName": self.name,
            "clientVersion": self.version,
            "userAgent": self.user_agent,
            "hl": "en",
        });
        for (k, v) in self.extra {
            client[*k] = json!(v);
        }
        json!({ "client": client })
    }
}

/// Tried in order by `Extractor::video`: visionos gives opus, ios_producer covers what visionos refuses.
pub(crate) const PLAYER_CLIENTS: &[Client] = &[
    Client {
        name: "VISIONOS",
        version: "1.02",
        id: 101,
        user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
        extra: &[
            ("deviceMake", "Apple"),
            ("deviceModel", "RealityDevice17,1"),
            ("osName", "visionOS"),
            ("osVersion", "26.5.23O471"),
        ],
    },
    Client {
        name: "IOS_PRODUCER",
        version: "0.147.945",
        id: 92,
        user_agent: "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        extra: &[
            ("deviceMake", "Apple"),
            ("deviceModel", "iPhone16,2"),
            ("osName", "iPhone"),
            ("osVersion", "18.3.2.22D82"),
        ],
    },
];

/// Used for search and playlist browsing (no media URLs needed, so no PO token).
pub(crate) const WEB: Client = Client {
    name: "WEB",
    version: "2.20260708.00.00",
    id: 1,
    user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
    extra: &[],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_includes_extra_fields() {
        let c = PLAYER_CLIENTS[0].context();
        assert_eq!(c["client"]["clientName"], "VISIONOS");
        assert_eq!(c["client"]["deviceModel"], "RealityDevice17,1");
        assert_eq!(c["client"]["hl"], "en");
    }
}
