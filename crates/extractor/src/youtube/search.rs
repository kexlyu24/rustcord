use crate::{Result, VideoInfo};
use serde_json::Value;

/// Videos (not channels, playlists, ads or live) from an innertube `/search` response.
pub(crate) fn parse_search(json: &Value, limit: usize) -> Result<Vec<VideoInfo>> {
    let mut renderers = Vec::new();
    find_all(json, "videoRenderer", &mut renderers);
    Ok(renderers
        .into_iter()
        .filter_map(video_from_renderer)
        .take(limit)
        .collect())
}

/// Collect every value stored under `key`, anywhere in `json`.
pub(crate) fn find_all<'a>(json: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match json {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key {
                    out.push(v);
                } else {
                    find_all(v, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| find_all(v, key, out)),
        _ => {}
    }
}

/// Text of `{"runs":[{"text":..}]}` or `{"simpleText":..}`.
pub(crate) fn text(v: &Value) -> Option<String> {
    v["simpleText"].as_str().map(str::to_string).or_else(|| {
        let runs = v["runs"].as_array()?;
        Some(runs.iter().filter_map(|r| r["text"].as_str()).collect())
    })
}

/// A `videoRenderer` / `playlistVideoRenderer`. Items without a duration (live, upcoming) are skipped.
pub(crate) fn video_from_renderer(r: &Value) -> Option<VideoInfo> {
    let duration_secs = parse_duration(&text(&r["lengthText"])?)?;
    let channel = text(&r["ownerText"])
        .or_else(|| text(&r["shortBylineText"]))
        .unwrap_or_default();
    Some(VideoInfo {
        id: r["videoId"].as_str()?.to_string(),
        title: text(&r["title"])?,
        channel,
        duration_secs: Some(duration_secs),
        thumbnail: r["thumbnail"]["thumbnails"]
            .as_array()
            .and_then(|t| t.last())
            .and_then(|t| t["url"].as_str())
            .map(str::to_string),
        formats: vec![],
    })
}

/// "3:45" or "1:02:03" to seconds.
pub(crate) fn parse_duration(text: &str) -> Option<u64> {
    if text.is_empty() {
        return None;
    }
    text.split(':').try_fold(0u64, |acc, part| {
        acc.checked_mul(60)?
            .checked_add(part.trim().parse::<u64>().ok()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn search_returns_videos_only() {
        let r = parse_search(&fixture("search_bernadya.json"), 5).unwrap();
        assert_eq!(r.len(), 5);
        assert!(
            r.iter()
                .all(|v| v.id.len() == 11 && v.formats.is_empty() && v.duration_secs.is_some())
        );
        assert_eq!(r[0].id, "HB8vftGxsIc");
        assert_eq!(
            r[0].title,
            "Bernadya - Untungnya, Hidup Harus Tetap Berjalan (Official Video)"
        );
        assert_eq!(r[0].duration_secs, Some(184));
        assert!(!r[0].channel.is_empty());
        assert!(r[0].thumbnail.is_some());
    }

    #[test]
    fn search_respects_limit() {
        assert_eq!(
            parse_search(&fixture("search_bernadya.json"), 2)
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("3:45"), Some(225));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("0:07"), Some(7));
        assert_eq!(parse_duration("LIVE"), None);
        assert_eq!(parse_duration(&format!("{}:00", u64::MAX)), None);
        assert_eq!(parse_duration(""), None);
    }
}
