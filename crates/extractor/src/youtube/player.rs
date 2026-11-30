use crate::{Error, Format, FormatKind, Result, VideoInfo};
use serde_json::Value;

/// Turn an innertube `/player` response into a `VideoInfo` with playable formats.
pub(crate) fn parse_player(json: &Value) -> Result<VideoInfo> {
    let status = &json["playabilityStatus"];
    if status["status"].as_str() != Some("OK") {
        let reason = status["reason"].as_str().unwrap_or("video is not playable");
        return Err(Error::Unavailable(reason.to_string()));
    }
    let details = &json["videoDetails"];
    if details["isLive"].as_bool() == Some(true) {
        return Err(Error::Unavailable("live".into()));
    }
    let str_field = |key: &str| details[key].as_str().map(str::to_string);
    let formats = json["streamingData"]["adaptiveFormats"]
        .as_array()
        .ok_or_else(|| Error::Parse("missing streamingData.adaptiveFormats".into()))?
        .iter()
        .filter_map(parse_format)
        .collect();

    Ok(VideoInfo {
        id: str_field("videoId").ok_or_else(|| Error::Parse("missing videoId".into()))?,
        title: str_field("title").unwrap_or_default(),
        channel: str_field("author").unwrap_or_default(),
        duration_secs: details["lengthSeconds"]
            .as_str()
            .and_then(|s| s.parse().ok()),
        thumbnail: details["thumbnail"]["thumbnails"]
            .as_array()
            .and_then(|t| t.last())
            .and_then(|t| t["url"].as_str())
            .map(str::to_string),
        formats,
    })
}

/// Formats without a direct `url` (cipher-protected) are skipped: no client we use needs the cipher.
fn parse_format(f: &Value) -> Option<Format> {
    let url = f["url"].as_str()?.to_string();
    // e.g. `audio/webm; codecs="opus"` or `video/mp4; codecs="avc1.4d401e, mp4a.40.2"`
    let mime_type = f["mimeType"].as_str()?;
    let (mime, codecs) = mime_type.split_once(';').unwrap_or((mime_type, ""));
    let codecs = codecs
        .trim()
        .trim_start_matches("codecs=")
        .trim_matches('"');
    let kind = if mime.starts_with("audio/") {
        FormatKind::Audio
    } else if codecs.contains(',') {
        FormatKind::Muxed
    } else {
        FormatKind::Video
    };
    Some(Format {
        url,
        mime: mime.trim().to_string(),
        codec: codecs
            .split(',')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string(),
        kind,
        bitrate: f["bitrate"].as_u64(),
        size_bytes: f["contentLength"].as_str().and_then(|s| s.parse().ok()),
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
    fn parses_playable() {
        let v = parse_player(&fixture("player_ok.json")).unwrap();
        assert_eq!(v.id, "dQw4w9WgXcQ");
        assert_eq!(v.channel, "Rick Astley");
        assert_eq!(v.duration_secs, Some(213));
        assert_eq!(
            v.thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hq720.jpg")
        );
        let opus = v.formats.iter().find(|f| f.codec == "opus").unwrap();
        assert_eq!(opus.mime, "audio/webm");
        assert_eq!(opus.kind, FormatKind::Audio);
        assert!(opus.url.starts_with("https://"));
        assert!(opus.size_bytes.unwrap() > 0 && opus.bitrate.unwrap() > 0);
        assert!(v.formats.iter().any(|f| f.kind == FormatKind::Video));
    }

    #[test]
    fn parses_ios_producer_mp4a_only() {
        let v = parse_player(&fixture("player_ios_producer.json")).unwrap();
        let audio: Vec<_> = v
            .formats
            .iter()
            .filter(|f| f.kind == FormatKind::Audio)
            .collect();
        assert!(!audio.is_empty());
        assert!(audio.iter().all(|f| f.codec.starts_with("mp4a")));
    }

    #[test]
    fn unplayable_is_unavailable() {
        assert!(matches!(
            parse_player(&fixture("player_unplayable.json")),
            Err(Error::Unavailable(m)) if m == "This video is unavailable"
        ));
    }

    #[test]
    fn bot_check_is_unavailable() {
        assert!(matches!(
            parse_player(&fixture("player_botcheck.json")),
            Err(Error::Unavailable(_))
        ));
    }

    #[test]
    fn live_is_unavailable() {
        assert!(matches!(
            parse_player(&fixture("player_live.json")),
            Err(Error::Unavailable(_))
        ));
    }

    #[test]
    fn live_flag_is_unavailable_even_if_ok() {
        let mut j = fixture("player_ok.json");
        j["videoDetails"]["isLive"] = Value::Bool(true);
        assert!(matches!(parse_player(&j), Err(Error::Unavailable(m)) if m == "live"));
    }

    #[test]
    fn keeps_unicode_title() {
        let v = parse_player(&fixture("player_unicode.json")).unwrap();
        assert_eq!(
            v.title,
            "🍋 Paint from Lemon?! Dad’s Genius Trick 😲✨ #kids #art"
        );
    }
}
