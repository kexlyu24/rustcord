//! Lyrics from LRCLIB (spec §7.5).

use serde_json::Value;

const LRCLIB: &str = "https://lrclib.net/api";
const UA: &str = "rustcord (private Discord bot)";

/// Lyrics text from one LRCLIB record: plain first, else synced without timestamps.
pub fn pick_lyrics(record: &Value) -> Option<String> {
    if record["instrumental"].as_bool() == Some(true) {
        return Some("(instrumental)".into());
    }
    let plain = record["plainLyrics"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    plain.map(str::to_string).or_else(|| {
        let synced = strip_timestamps(record["syncedLyrics"].as_str()?);
        (!synced.is_empty()).then_some(synced)
    })
}

/// Exact match by title/artist/duration, then a free-text search. `Ok(None)` = not found.
pub async fn fetch(
    http: &reqwest::Client,
    artist: &str,
    title: &str,
    duration_secs: Option<u64>,
) -> Result<Option<String>, String> {
    let err = |e: reqwest::Error| format!("LRCLIB tidak bisa dihubungi: {e}");
    let mut q = vec![
        ("track_name", title.to_string()),
        ("artist_name", artist.to_string()),
    ];
    if let Some(d) = duration_secs {
        q.push(("duration", d.to_string()));
    }
    if !artist.is_empty() {
        let resp = http
            .get(format!("{LRCLIB}/get"))
            .header("User-Agent", UA)
            .query(&q)
            .send()
            .await
            .map_err(err)?;
        if resp.status().is_success() {
            let rec: Value = resp.json().await.map_err(err)?;
            if let Some(l) = pick_lyrics(&rec) {
                return Ok(Some(l));
            }
        }
    }
    let found: Value = http
        .get(format!("{LRCLIB}/search"))
        .header("User-Agent", UA)
        .query(&[("q", format!("{artist} {title}").trim().to_string())])
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(err)?
        .json()
        .await
        .map_err(err)?;
    Ok(found
        .as_array()
        .and_then(|recs| recs.iter().find_map(pick_lyrics)))
}

/// (artist, title) guess from a YouTube title; artist is empty when there is no " - ".
pub fn clean_title(title: &str) -> (String, String) {
    // drop (...) and [...] parts: "(Official Video)", "[Lyrics]", "(4K Remaster)"
    let mut depth = 0u32;
    let mut s: String = title
        .chars()
        .filter(|c| match c {
            '(' | '[' => {
                depth += 1;
                false
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect();
    if let Some(i) = s.find(" | ") {
        s.truncate(i);
    }
    // ASCII lowering keeps byte offsets valid for `s` (full Unicode lowering can change lengths)
    let lower = s.to_ascii_lowercase();
    if let Some(i) = [" ft. ", " feat. ", " ft ", " feat "]
        .iter()
        .filter_map(|m| lower.find(m))
        .min()
    {
        s.truncate(i);
    }
    let tidy = |x: &str| x.split_whitespace().collect::<Vec<_>>().join(" ");
    match s.split_once(" - ").or_else(|| s.split_once(" – ")) {
        Some((a, t)) => (tidy(a), tidy(t)),
        None => (String::new(), tidy(&s)),
    }
}

/// Split into pages of at most `max` chars, breaking at line ends.
pub fn pages(text: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let chars: Vec<char> = line.chars().collect();
        let pieces: Vec<String> = if chars.is_empty() {
            vec![String::new()]
        } else {
            chars
                .chunks(max.max(1))
                .map(|c| c.iter().collect())
                .collect()
        };
        for piece in pieces {
            cur = Some(match cur.take() {
                Some(c) if c.chars().count() + 1 + piece.chars().count() > max => {
                    out.push(c);
                    piece
                }
                Some(c) => c + "\n" + &piece,
                None => piece,
            });
        }
    }
    out.extend(cur);
    out
}

/// Drop `[mm:ss.xx]` timestamps from synced lyrics.
pub fn strip_timestamps(synced: &str) -> String {
    synced
        .lines()
        .map(|l| {
            let mut l = l.trim_start();
            while let Some(rest) = l.strip_prefix('[').and_then(|r| r.split_once(']')) {
                l = rest.1.trim_start();
            }
            l.trim_end()
        })
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_youtube_titles() {
        let c = |s: &str| clean_title(s);
        assert_eq!(
            c("Bernadya - Untungnya, Hidup Harus Tetap Berjalan (Official Video)"),
            (
                "Bernadya".into(),
                "Untungnya, Hidup Harus Tetap Berjalan".into()
            )
        );
        assert_eq!(
            c("Bernadya - Untungnya, Hidup Harus Tetap Berjalan | Lirik Lagu"),
            (
                "Bernadya".into(),
                "Untungnya, Hidup Harus Tetap Berjalan".into()
            )
        );
        assert_eq!(
            c("Luis Fonsi - Despacito ft. Daddy Yankee [Lyrics]"),
            ("Luis Fonsi".into(), "Despacito".into())
        );
        assert_eq!(
            c("Rick Astley - Never Gonna Give You Up (Official Music Video) (4K Remaster)"),
            ("Rick Astley".into(), "Never Gonna Give You Up".into())
        );
        assert_eq!(c("Untungnya"), (String::new(), "Untungnya".into()));
        // non-ASCII before the "ft." marker must not panic or cut in the wrong place
        assert_eq!(
            c("İzmir Ekibi - Şarkı FT. Biri"),
            ("İzmir Ekibi".into(), "Şarkı".into())
        );
    }

    #[test]
    fn pages_break_at_lines() {
        let text = (1..=100)
            .map(|i| format!("baris ke {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let p = pages(&text, 200);
        assert!(p.len() > 1);
        assert!(p.iter().all(|pg| pg.chars().count() <= 200));
        assert_eq!(p.join("\n"), text);
        assert!(pages("", 200).is_empty());
    }

    #[test]
    fn very_long_line_is_split() {
        let p = pages(&"a".repeat(450), 200);
        assert_eq!(
            p.iter().map(|s| s.len()).collect::<Vec<_>>(),
            [200, 200, 50]
        );
    }

    #[test]
    fn picks_plain_then_synced() {
        use serde_json::json;
        let both = json!({"plainLyrics": "a\nb", "syncedLyrics": "[00:01.00]x"});
        assert_eq!(pick_lyrics(&both).as_deref(), Some("a\nb"));
        assert_eq!(
            pick_lyrics(&json!({"plainLyrics": "", "syncedLyrics": "[00:01.00] x"})).as_deref(),
            Some("x")
        );
        assert_eq!(
            pick_lyrics(&json!({"instrumental": true})).as_deref(),
            Some("(instrumental)")
        );
        assert_eq!(
            pick_lyrics(&json!({"plainLyrics": null, "syncedLyrics": null})),
            None
        );
    }

    #[test]
    fn strips_timestamps() {
        assert_eq!(
            strip_timestamps("[00:12.34] Hidup harus\n[00:15.00]tetap berjalan\n[00:20.00]"),
            "Hidup harus\ntetap berjalan"
        );
    }
}
