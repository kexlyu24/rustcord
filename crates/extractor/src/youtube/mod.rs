pub(crate) mod clients;
pub(crate) mod player;
pub(crate) mod playlist;
pub(crate) mod search;
pub(crate) mod url;

use crate::{Error, Extractor, Result, VideoInfo};
use clients::{Client, PLAYER_CLIENTS};
use serde_json::{Value, json};
use url::{YtLink, parse_link};

impl Extractor {
    /// Top `limit` video results for a text query. Results have no formats; call `video()` to play one.
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<VideoInfo>> {
        let json = self
            .innertube(
                clients::SEARCH_URL,
                &clients::WEB,
                json!({ "query": query }),
            )
            .await?;
        search::parse_search(&json, limit)
    }

    /// Every playable video of a playlist link, all pages. Results have no formats.
    pub async fn playlist(&self, url: &str) -> Result<Vec<VideoInfo>> {
        let id = match parse_link(url) {
            Some(YtLink::Playlist(id)) => id,
            _ => return Err(Error::InvalidUrl(url.to_string())),
        };
        let mut body = json!({ "browseId": format!("VL{id}") });
        let mut all = Vec::new();
        let mut prev: Option<String> = None;
        loop {
            let json = self
                .innertube(clients::BROWSE_URL, &clients::WEB, body)
                .await?;
            let (items, next) = playlist::parse_playlist_page(&json)?;
            let page_len = items.len();
            all.extend(items);
            match playlist::next_token(prev.as_deref(), next, page_len) {
                Some(token) => {
                    body = json!({ "continuation": token });
                    prev = Some(token);
                }
                None => break,
            }
        }
        if all.is_empty() {
            return Err(Error::Unavailable(
                "playlist is empty, private or does not exist".into(),
            ));
        }
        Ok(all)
    }

    /// Info + playable formats for one video (link or bare id).
    /// Tries each client in `PLAYER_CLIENTS` until one returns audio.
    pub async fn video(&self, url_or_id: &str) -> Result<VideoInfo> {
        let id = match parse_link(url_or_id) {
            Some(YtLink::Video(id)) => id,
            _ => return Err(Error::InvalidUrl(url_or_id.to_string())),
        };
        let mut last_err = Error::Unavailable("no client available".into());
        for client in PLAYER_CLIENTS {
            let body = json!({
                "videoId": id,
                "contentCheckOk": true,
                "racyCheckOk": true,
            });
            let result = self
                .innertube(clients::PLAYER_URL, client, body)
                .await
                .and_then(|j| player::parse_player(&j));
            match result {
                Ok(v) if v.best_audio().is_some() => return Ok(v),
                Ok(_) => last_err = Error::Unavailable("no audio formats".into()),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// POST to an innertube endpoint as `client`, with `context` merged into `body`.
    pub(crate) async fn innertube(
        &self,
        url: &str,
        client: &Client,
        mut body: Value,
    ) -> Result<Value> {
        body["context"] = client.context();
        let resp = self
            .http
            .post(url)
            .header("User-Agent", client.user_agent)
            .header("X-YouTube-Client-Name", client.id.to_string())
            .header("X-YouTube-Client-Version", client.version)
            .header("Origin", "https://www.youtube.com")
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        Ok(resp.json().await?)
    }
}
