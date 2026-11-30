//! Spotify links → tracks to search on YouTube (spec §7.1). Talks to the Web API
//! directly with client credentials; audio never comes from Spotify.

use crate::queue::{Source, Track};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Track,
    Album,
    Playlist,
}

/// `https://open.spotify.com/intl-id/track/ID?si=x` → (Track, ID)
pub fn parse_link(url: &str) -> Option<(Kind, String)> {
    let rest = url.trim().split_once("open.spotify.com/")?.1;
    let path = rest.split(['?', '#']).next()?;
    let mut parts = path
        .split('/')
        .filter(|p| !p.is_empty() && !p.starts_with("intl-"));
    let kind = match parts.next()? {
        "track" => Kind::Track,
        "album" => Kind::Album,
        "playlist" => Kind::Playlist,
        _ => return None,
    };
    let id = parts.next()?;
    id.bytes()
        .all(|b| b.is_ascii_alphanumeric())
        .then(|| (kind, id.to_string()))
}

fn image(v: &Value) -> Option<String> {
    v["images"][0]["url"].as_str().map(str::to_string)
}

/// A track object; `album_image` is used when the track has no album of its own (album tracks).
pub fn parse_track(t: &Value, album_image: Option<&str>) -> Option<Track> {
    if t.is_null() || t["type"].as_str().is_some_and(|ty| ty != "track") {
        return None;
    }
    let title = t["name"].as_str()?.to_string();
    let artist = t["artists"][0]["name"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let query = if artist.is_empty() {
        title.clone()
    } else {
        format!("{artist} - {title}")
    };
    Some(Track {
        duration_secs: t["duration_ms"].as_u64().map(|ms| ms / 1000),
        thumbnail: image(&t["album"]).or(album_image.map(str::to_string)),
        source: Source::Spotify { query },
        title,
        artist,
    })
}

/// Album object (first page of tracks) → (tracks, next page url).
pub fn parse_album(a: &Value) -> (Vec<Track>, Option<String>) {
    let img = image(a);
    parse_page(&a["tracks"], |item| parse_track(item, img.as_deref()))
}

/// Album-tracks page or playlist-items page → (tracks, next page url).
pub fn parse_page(
    page: &Value,
    f: impl Fn(&Value) -> Option<Track>,
) -> (Vec<Track>, Option<String>) {
    let tracks = page["items"]
        .as_array()
        .map(|items| items.iter().filter_map(&f).collect())
        .unwrap_or_default();
    (tracks, page["next"].as_str().map(str::to_string))
}

/// Playlist items wrap the track: `items[].track` (null for removed songs).
pub fn playlist_item(item: &Value) -> Option<Track> {
    parse_track(&item["track"], None)
}

pub struct Client {
    http: reqwest::Client,
    id: String,
    secret: String,
    token: Mutex<Option<(String, Instant)>>,
}

const API: &str = "https://api.spotify.com/v1";
/// Safety stop for runaway paging (Spotify playlists cap at 10k songs).
const MAX_PAGES: usize = 200;

impl Client {
    pub fn new(http: reqwest::Client, id: String, secret: String) -> Self {
        Self {
            http,
            id,
            secret,
            token: Mutex::new(None),
        }
    }

    async fn token(&self) -> Result<String, String> {
        let mut cached = self.token.lock().await;
        if let Some((t, until)) = cached.as_ref()
            && Instant::now() < *until
        {
            return Ok(t.clone());
        }
        let resp: Value = self
            .http
            .post("https://accounts.spotify.com/api/token")
            .basic_auth(&self.id, Some(&self.secret))
            .form(&[("grant_type", "client_credentials")])
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("login Spotify gagal (cek SPOTIFY_CLIENT_ID/SECRET): {e}"))?
            .json()
            .await
            .map_err(|e| format!("respons token Spotify aneh: {e}"))?;
        let token = resp["access_token"]
            .as_str()
            .ok_or("respons token Spotify tanpa access_token")?
            .to_string();
        let ttl = resp["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .saturating_sub(60);
        *cached = Some((token.clone(), Instant::now() + Duration::from_secs(ttl)));
        Ok(token)
    }

    async fn get(&self, url: &str) -> Result<Value, String> {
        let token = self.token().await?;
        let resp = self
            .http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| format!("Spotify tidak bisa dihubungi: {e}"))?;
        match resp.status().as_u16() {
            200 => resp.json().await.map_err(|e| format!("respons Spotify aneh: {e}")),
            403 | 404 => Err(
                "Spotify menolak link ini. Playlist buatan Spotify sendiri (mis. \"Today's Top Hits\") \
                 tidak bisa dibaca bot; playlist buatan pengguna dan album bisa."
                    .into(),
            ),
            s => Err(format!("Spotify error HTTP {s}")),
        }
    }

    pub async fn tracks(&self, url: &str) -> Result<Vec<Track>, String> {
        let (kind, id) = parse_link(url).ok_or("link Spotify tidak dikenali")?;
        let (mut tracks, mut next) = match kind {
            Kind::Track => {
                let t = self.get(&format!("{API}/tracks/{id}")).await?;
                return parse_track(&t, None)
                    .map(|t| vec![t])
                    .ok_or_else(|| "lagu Spotify tidak terbaca".into());
            }
            Kind::Album => parse_album(&self.get(&format!("{API}/albums/{id}")).await?),
            Kind::Playlist => parse_page(
                &self
                    .get(&format!("{API}/playlists/{id}/tracks?limit=100"))
                    .await?,
                playlist_item,
            ),
        };
        let album_img = tracks.first().and_then(|t| t.thumbnail.clone());
        for _ in 0..MAX_PAGES {
            let Some(url) = next.take() else { break };
            let page = self.get(&url).await?;
            let (more, n) = match kind {
                Kind::Playlist => parse_page(&page, playlist_item),
                _ => parse_page(&page, |t| parse_track(t, album_img.as_deref())),
            };
            tracks.extend(more);
            next = n;
        }
        if tracks.is_empty() {
            return Err("tidak ada lagu yang bisa dibaca dari link Spotify ini".into());
        }
        Ok(tracks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_links() {
        assert_eq!(
            parse_link("https://open.spotify.com/intl-id/track/4uLU6hMCjMI75M1A2tKUQC?si=abc"),
            Some((Kind::Track, "4uLU6hMCjMI75M1A2tKUQC".into()))
        );
        assert_eq!(
            parse_link("https://open.spotify.com/album/1A2GTWGtFfWp7KSQTwWOyo"),
            Some((Kind::Album, "1A2GTWGtFfWp7KSQTwWOyo".into()))
        );
        assert_eq!(
            parse_link("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=x#y"),
            Some((Kind::Playlist, "37i9dQZF1DXcBWIGoYBM5M".into()))
        );
        assert_eq!(
            parse_link("https://open.spotify.com/artist/0OdUWJ0sBjDrqHygGUXeCF"),
            None
        );
        assert_eq!(parse_link("https://example.com/track/x"), None);
    }

    fn sp_track(name: &str, artist: &str, ms: u64) -> Value {
        json!({ "type": "track", "name": name, "duration_ms": ms,
                "artists": [{ "name": artist }, { "name": "Other" }],
                "album": { "images": [{ "url": "https://i.scdn.co/image/big" }] } })
    }

    #[test]
    fn track_becomes_search_query() {
        let t = parse_track(
            &sp_track("Untungnya, Hidup Harus Tetap Berjalan", "Bernadya", 184_123),
            None,
        )
        .unwrap();
        assert_eq!(t.artist, "Bernadya");
        assert_eq!(t.duration_secs, Some(184));
        assert_eq!(t.thumbnail.as_deref(), Some("https://i.scdn.co/image/big"));
        assert_eq!(
            t.source,
            Source::Spotify {
                query: "Bernadya - Untungnya, Hidup Harus Tetap Berjalan".into()
            }
        );
    }

    #[test]
    fn album_tracks_use_album_image_and_next() {
        let album = json!({
            "images": [{ "url": "https://i.scdn.co/image/album" }],
            "tracks": { "items": [
                { "type": "track", "name": "Satu", "duration_ms": 1000, "artists": [{ "name": "A" }] },
                { "type": "track", "name": "Dua", "duration_ms": 2000, "artists": [{ "name": "A" }] }
            ], "next": "https://api.spotify.com/v1/albums/x/tracks?offset=50" }
        });
        let (tracks, next) = parse_album(&album);
        assert_eq!(tracks.len(), 2);
        assert_eq!(
            tracks[1].thumbnail.as_deref(),
            Some("https://i.scdn.co/image/album")
        );
        assert!(next.unwrap().contains("offset=50"));
    }

    #[test]
    fn playlist_skips_removed_and_episodes() {
        let page = json!({ "items": [
            { "track": sp_track("Lagu", "B", 1000) },
            { "track": null },
            { "track": { "type": "episode", "name": "Podcast" } }
        ], "next": null });
        let (tracks, next) = parse_page(&page, playlist_item);
        assert_eq!(tracks.len(), 1);
        assert!(next.is_none());
    }
}
