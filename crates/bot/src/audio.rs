//! Fetch a track's audio into memory and hand it to songbird.
//! YouTube throttles one long GET (~2x realtime) but serves 1 MB Range chunks fast,
//! so the whole file is fetched in chunks before playback starts.

use extractor::Format;

pub const CHUNK: u64 = 1 << 20;
/// Longer videos (hour-long mixes) are refused before download, to bound memory.
pub const MAX_TRACK_SECS: u64 = 30 * 60;
/// Safety net when the duration is unknown.
const MAX_BYTES: u64 = 100 << 20;

/// Inclusive byte ranges covering `len` bytes.
pub fn ranges(len: u64, chunk: u64) -> Vec<(u64, u64)> {
    (0..len)
        .step_by(chunk.max(1) as usize)
        .map(|start| (start, (start + chunk).min(len) - 1))
        .collect()
}

pub async fn download(http: &reqwest::Client, f: &Format) -> Result<Vec<u8>, String> {
    let get = |range: String| async move {
        let resp = http
            .get(&f.url)
            .header("Range", range)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("unduh audio gagal: {e}"))?;
        resp.bytes()
            .await
            .map_err(|e| format!("unduh audio terputus: {e}"))
    };
    match f.size_bytes {
        Some(len) if len > MAX_BYTES => Err("file audio terlalu besar".into()),
        Some(len) => {
            let mut out = Vec::with_capacity(len as usize);
            for (a, b) in ranges(len, CHUNK) {
                let chunk = get(format!("bytes={a}-{b}")).await?;
                // a server ignoring Range would send the whole file per chunk
                if chunk.len() as u64 != b - a + 1 {
                    return Err("server audio mengirim potongan yang salah".into());
                }
                out.extend_from_slice(&chunk);
            }
            Ok(out)
        }
        None => {
            let body = get("bytes=0-".into()).await?;
            if body.len() as u64 > MAX_BYTES {
                return Err("file audio terlalu besar".into());
            }
            Ok(body.to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_cover_file_exactly() {
        assert!(ranges(0, CHUNK).is_empty());
        assert_eq!(ranges(1, CHUNK), [(0, 0)]);
        assert_eq!(ranges(CHUNK, CHUNK), [(0, CHUNK - 1)]);
        let r = ranges(CHUNK * 5 / 2, CHUNK);
        assert_eq!(
            r,
            [
                (0, CHUNK - 1),
                (CHUNK, 2 * CHUNK - 1),
                (2 * CHUNK, CHUNK * 5 / 2 - 1)
            ]
        );
    }

    /// YouTube → chunked download → songbird probe + decode one packet, for opus and AAC.
    /// Network: run with `cargo test -p bot --bin rustcord smoke -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn smoke_youtube_audio_decodes() {
        use songbird::input::codecs::{get_codec_registry, get_probe};
        use songbird::input::{Input, LiveInput};

        let ex = extractor::Extractor::new();
        let http = reqwest::Client::new();
        let v = ex.video("dQw4w9WgXcQ").await.expect("extract");
        let mut picked: Vec<&Format> = v.best_audio().into_iter().collect();
        picked.extend(
            v.formats
                .iter()
                .filter(|f| f.kind == extractor::FormatKind::Audio && f.codec.starts_with("mp4a"))
                .max_by_key(|f| f.bitrate),
        );
        for f in picked {
            let bytes = download(&http, f).await.expect("download");
            assert_eq!(Some(bytes.len() as u64), f.size_bytes);
            let input = Input::from(bytes)
                .make_playable_async(get_codec_registry(), get_probe())
                .await
                .unwrap_or_else(|e| panic!("{} not playable: {e}", f.codec));
            let Input::Live(LiveInput::Parsed(mut p), _) = input else {
                panic!("{} did not parse", f.codec)
            };
            let packet = p.format.next_packet().expect("first packet");
            p.decoder.decode(&packet).expect("decode");
            println!("ok: {} {}", f.mime, f.codec);
        }
    }
}
