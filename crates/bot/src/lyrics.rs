//! Lyrics from LRCLIB (spec §7.5).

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
    let lower = s.to_lowercase();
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
    fn strips_timestamps() {
        assert_eq!(
            strip_timestamps("[00:12.34] Hidup harus\n[00:15.00]tetap berjalan\n[00:20.00]"),
            "Hidup harus\ntetap berjalan"
        );
    }
}
