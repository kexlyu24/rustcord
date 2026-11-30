#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum YtLink {
    Video(String),
    Playlist(String),
}

fn is_video_id(s: &str) -> bool {
    s.len() == 11
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn parse_link(input: &str) -> Option<YtLink> {
    let input = input.trim();
    if is_video_id(input) {
        return Some(YtLink::Video(input.to_string()));
    }
    let url = url::Url::parse(input).ok()?;
    let host = url.host_str()?;
    let query = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    let first_segment = || url.path_segments()?.next().map(str::to_string);

    let id = match host {
        "youtu.be" => first_segment(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            match url.path() {
                "/watch" => query("v"),
                "/playlist" => return query("list").map(YtLink::Playlist),
                path => ["/shorts/", "/live/", "/embed/"]
                    .iter()
                    .find_map(|p| path.strip_prefix(p))
                    .map(|s| s.trim_end_matches('/').to_string()),
            }
        }
        "youtube-nocookie.com" | "www.youtube-nocookie.com" => url
            .path()
            .strip_prefix("/embed/")
            .map(|s| s.trim_end_matches('/').to_string()),
        _ => None,
    }?;
    is_video_id(&id).then_some(YtLink::Video(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_youtube_links() {
        use YtLink::*;
        let v = |s: &str| Some(Video(s.to_string()));
        assert_eq!(
            parse_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://youtu.be/dQw4w9WgXcQ?si=abc123"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://youtube.com/shorts/dQw4w9WgXcQ"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://music.youtube.com/watch?v=dQw4w9WgXcQ&feature=share"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://m.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLx"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(parse_link("dQw4w9WgXcQ"), v("dQw4w9WgXcQ"));
        assert_eq!(
            parse_link("https://www.youtube.com/playlist?list=PLabc_DEF-123"),
            Some(Playlist("PLabc_DEF-123".into()))
        );
        assert_eq!(
            parse_link("https://www.youtube.com/live/dQw4w9WgXcQ?si=x"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://www.youtube.com/embed/dQw4w9WgXcQ"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_link("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ"),
            v("dQw4w9WgXcQ")
        );
        assert_eq!(parse_link("bernadya untungnya"), None);
        assert_eq!(parse_link("https://example.com/watch?v=dQw4w9WgXcQ"), None);
    }
}
