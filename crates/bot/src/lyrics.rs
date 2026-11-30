//! Lyrics from LRCLIB (spec §7.5).

/// (artist, title) guess from a YouTube title; artist is empty when there is no " - ".
pub fn clean_title(_title: &str) -> (String, String) {
    todo!()
}

/// Split into pages of at most `max` chars, breaking at line ends.
pub fn pages(_text: &str, _max: usize) -> Vec<String> {
    todo!()
}

/// Drop `[mm:ss.xx]` timestamps from synced lyrics.
pub fn strip_timestamps(_synced: &str) -> String {
    todo!()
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
