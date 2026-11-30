use crate::{Result, VideoInfo};
use serde_json::Value;

/// One page of a playlist `/browse` response: its videos and the token for the next page.
/// Only the continuation that sits next to the videos counts; other sections carry their own tokens.
pub(crate) fn parse_playlist_page(json: &Value) -> Result<(Vec<VideoInfo>, Option<String>)> {
    let mut items = Vec::new();
    let mut next = None;
    collect(json, &mut items, &mut next);
    Ok((items, next))
}

fn collect(json: &Value, items: &mut Vec<VideoInfo>, next: &mut Option<String>) {
    match json {
        Value::Array(arr) if arr.iter().any(|v| v.get("lockupViewModel").is_some()) => {
            for v in arr {
                if let Some(video) = v.get("lockupViewModel").and_then(video_from_lockup) {
                    items.push(video);
                }
                let token = &v["continuationItemViewModel"]["continuationCommand"]["innertubeCommand"]
                    ["continuationCommand"]["token"];
                if let Some(t) = token.as_str() {
                    *next = Some(t.to_string());
                }
            }
        }
        Value::Array(arr) => arr.iter().for_each(|v| collect(v, items, next)),
        Value::Object(map) => map.values().for_each(|v| collect(v, items, next)),
        _ => {}
    }
}

/// Entries without a duration badge (deleted, private) are skipped.
fn video_from_lockup(l: &Value) -> Option<VideoInfo> {
    if l["contentType"].as_str() != Some("LOCKUP_CONTENT_TYPE_VIDEO") {
        return None;
    }
    let image = &l["contentImage"]["thumbnailViewModel"];
    let duration_secs = image["overlays"]
        .as_array()?
        .iter()
        .filter_map(|o| o["thumbnailBottomOverlayViewModel"]["badges"].as_array())
        .flatten()
        .find_map(|b| {
            super::search::parse_duration(b["thumbnailBadgeViewModel"]["text"].as_str()?)
        })?;
    let meta = &l["metadata"]["lockupMetadataViewModel"];
    Some(VideoInfo {
        id: l["contentId"].as_str()?.to_string(),
        title: meta["title"]["content"].as_str()?.to_string(),
        channel: meta["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"]
            [0]["text"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        duration_secs: Some(duration_secs),
        thumbnail: image["image"]["sources"]
            .as_array()
            .and_then(|s| s.last())
            .and_then(|s| s["url"].as_str())
            .map(str::to_string),
        formats: vec![],
    })
}

/// Token for the next page, or `None` to stop: no token, an empty page, or a repeated token.
pub(crate) fn next_token(
    prev: Option<&str>,
    next: Option<String>,
    page_len: usize,
) -> Option<String> {
    next.filter(|t| page_len > 0 && Some(t.as_str()) != prev)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_on_repeated_token_or_empty_page() {
        assert_eq!(next_token(None, Some("a".into()), 100), Some("a".into()));
        assert_eq!(
            next_token(Some("a"), Some("b".into()), 100),
            Some("b".into())
        );
        assert_eq!(next_token(Some("a"), Some("a".into()), 100), None);
        assert_eq!(next_token(Some("a"), Some("b".into()), 0), None);
        assert_eq!(next_token(Some("a"), None, 100), None);
    }

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn page1_has_continuation() {
        let (items, next) = parse_playlist_page(&fixture("playlist_page1.json")).unwrap();
        assert_eq!(items.len(), 100);
        assert!(next.unwrap().starts_with("4qmF"));
        let first = &items[0];
        assert_eq!(first.id, "fOT0BUpITw8");
        assert_eq!(first.title, "BELLAKEO (Video Oficial) - Peso Pluma, Anitta");
        assert_eq!(first.channel, "Peso Pluma");
        assert_eq!(first.duration_secs, Some(235));
        assert!(first.thumbnail.as_deref().unwrap().contains("fOT0BUpITw8"));
        assert!(first.formats.is_empty());
    }

    #[test]
    fn last_page_has_none() {
        let (items, next) = parse_playlist_page(&fixture("playlist_page2.json")).unwrap();
        assert_eq!(items.len(), 82);
        assert!(next.is_none());
    }

    #[test]
    fn skips_items_without_duration() {
        // deleted/private entries show up without a duration badge
        let mut j = fixture("playlist_page1.json");
        let s = j
            .to_string()
            .replacen("\"text\":\"3:55\"", "\"text\":\"\"", 1);
        j = serde_json::from_str(&s).unwrap();
        let (items, _) = parse_playlist_page(&j).unwrap();
        assert_eq!(items.len(), 99);
        assert_ne!(items[0].id, "fOT0BUpITw8");
    }
}
