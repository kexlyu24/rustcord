# Rencana 1 — Crate `extractor` (YouTube + TikTok, 100% Rust)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Membangun library Rust `extractor` beserta CLI `extract` yang bisa mencari video YouTube, membaca info video dan playlist, menghasilkan URL audio yang bisa diputar, dan membaca post TikTok (video dengan beberapa versi kualitas, atau slideshow foto), tanpa program luar.

**Architecture:** Cargo workspace dengan crate `crates/extractor`. YouTube diambil lewat API internal YouTube (innertube), mengikuti cara kerja yt-dlp. URL yang diacak dibuka dengan menjalankan JavaScript player YouTube di `boa`. TikTok dibaca dari JSON yang tertanam di halaman video. Semua parser dites offline dengan fixture yang disimpan di repo, sedangkan tes jaringan sungguhan ditandai `#[ignore]`.

**Tech Stack:** Rust 1.100 (stable), `tokio`, `reqwest` (rustls), `serde`/`serde_json`, `boa_engine`, `regex`, `thiserror`, `url`.

**Spec:** `docs/superpowers/specs/2026-11-30-rustcord-design.md` (terutama §3, §6.1, §7.6, §11)

**Di luar rencana ini:** semua yang berhubungan dengan Discord (crate `bot`). Itu masuk Rencana 2, yang ditulis setelah Task 2 (gate) lolos.

## Global Constraints

- Rust only: tidak ada pemanggilan program luar (`std::process::Command` dilarang di crate ini). Crate dengan kode C yang dikompilasi ke dalam program hanya boleh untuk TLS. Mesin JS **wajib `boa`** (100% Rust). Mesin JS lain perlu izin pemilik.
- `reqwest` dengan fitur `rustls-tls`, `default-features = false`.
- Crate `extractor` tidak boleh bergantung pada crate Discord apa pun.
- Harus build dan lolos tes di Windows dan Linux.
- Tidak boleh ada `unwrap()`/`expect()` pada data dari jaringan. Semua kegagalan dikembalikan sebagai `extractor::Error`.
- Nilai yang cepat basi (versi client innertube, user agent, pola regex player) dikumpulkan di **satu file** `crates/extractor/src/youtube/clients.rs`, supaya saat YouTube berubah cukup satu tempat yang diubah.

## Review Focus

1. **Video yang tidak bisa diputar** (private, dihapus, age-restricted, region-blocked, butuh login): harus mengembalikan `Error::Unavailable(alasan dari YouTube)`, bukan panic atau `Error::Parse`. Tes ada di Task 3.
2. **Live stream / premiere:** formatnya cuma HLS dan tidak ada durasi. Harus mengembalikan `Error::Unavailable("live")`, karena player bot belum mendukung live. Tes ada di Task 3.
3. **Variasi link YouTube** yang dibagikan orang: `youtu.be/ID?si=...`, `/shorts/ID`, `music.youtube.com/watch?v=ID`, `&t=42s`, `m.youtube.com`, dan link `watch?v=ID&list=PL...` (harus dibaca sebagai video, bukan playlist). Tes ada di Task 1.
4. **Link TikTok** `vt.tiktok.com/XXXX` (redirect), `www.tiktok.com/@user/video/ID?is_from_webapp=1`, `/photo/ID`, dan post yang sudah dihapus. Harus menghasilkan post yang benar atau `Error::Unavailable`. Tes ada di Task 7.
5. **Teks non-ASCII** di judul dan caption (bahasa Indonesia, Jepang, emoji) tetap utuh tanpa karakter rusak. Tes ada di Task 3 dan Task 7.

---

## File Structure

```
Cargo.toml                                  workspace
.gitignore                                  target/, .env, *.db
crates/extractor/
  Cargo.toml
  src/lib.rs                                re-export + struct Extractor
  src/types.rs                              VideoInfo, Format, FormatKind, TikTokPost
  src/error.rs                              Error
  src/youtube/mod.rs                        Extractor::{video, search, playlist}
  src/youtube/url.rs                        parse link YouTube
  src/youtube/clients.rs                    konstanta innertube (cepat basi)
  src/youtube/player.rs                     request /player + parse streamingData
  src/youtube/cipher.rs                     ambil base.js, jalankan di boa, cache
  src/youtube/search.rs                     request /search + parse
  src/youtube/playlist.rs                   request /browse + continuation
  src/tiktok.rs                             Extractor::tiktok
  src/bin/extract.rs                        CLI
  tests/fixtures/                           respons asli yang disimpan
  tests/live.rs                             tes jaringan, semuanya #[ignore]
docs/superpowers/notes/boa-gate.md          hasil Task 2
```

## Interfaces (dipakai bersama semua task)

```rust
// types.rs
pub enum FormatKind { Audio, Video, Muxed }
pub struct Format {
    pub url: String,            // URL final yang sudah dibuka, siap di-GET
    pub mime: String,           // mis. "audio/webm"
    pub codec: String,          // mis. "opus", "mp4a.40.2", "h264"
    pub kind: FormatKind,
    pub bitrate: Option<u64>,   // bit per detik
    pub size_bytes: Option<u64>,
}
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_secs: Option<u64>,
    pub thumbnail: Option<String>,
    pub formats: Vec<Format>,   // KOSONG untuk hasil search() dan playlist()
}
pub enum TikTokPost {
    Video { id: String, caption: String, author: String,
            duration_secs: Option<u64>, variants: Vec<Format> },  // urut size_bytes naik
    Slideshow { id: String, caption: String, author: String, images: Vec<String> },
}
// error.rs
pub enum Error {
    Network(reqwest::Error),
    Unavailable(String),   // konten memang tidak bisa diambil; String = alasan untuk pengguna
    Parse(String),         // format respons berubah -> extractor perlu diperbaiki
    Js(String),            // gagal menjalankan JS player
    InvalidUrl(String),
}
pub type Result<T> = std::result::Result<T, Error>;
// lib.rs
pub struct Extractor { /* reqwest::Client, cache cipher */ }
impl Extractor {
    pub fn new() -> Self;
    pub async fn video(&self, url_or_id: &str) -> Result<VideoInfo>;
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<VideoInfo>>;
    pub async fn playlist(&self, url: &str) -> Result<Vec<VideoInfo>>;
    pub async fn tiktok(&self, url: &str) -> Result<TikTokPost>;
}
impl VideoInfo { pub fn best_audio(&self) -> Option<&Format>; } // opus/webm terbaik, lalu mp4a
```

Semua tipe `#[derive(Debug, Clone)]`, dan `Error` memakai `thiserror`.

---

### Task 1: Workspace, tipe dasar, parser link YouTube

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `crates/extractor/Cargo.toml`, `src/lib.rs`, `src/types.rs`, `src/error.rs`, `src/youtube/mod.rs`, `src/youtube/url.rs`

**Interfaces:**
- Produces: semua tipe di atas (method `Extractor` boleh `todo!()` dulu), plus:
  ```rust
  pub(crate) enum YtLink { Video(String), Playlist(String) }
  pub(crate) fn parse_link(input: &str) -> Option<YtLink>;
  ```

- [ ] **Step 1:** `git init`, lalu buat workspace (`members = ["crates/*"]`, `resolver = "2"`) dan `.gitignore` (`target/`, `.env`, `*.db`). Commit `docs/` yang sudah ada sebagai commit pertama.
- [ ] **Step 2: Tulis tes `parse_link` di `url.rs`**
  ```rust
  #[test] fn parses_youtube_links() {
      use YtLink::*;
      let v = |s: &str| Some(Video(s.to_string()));
      assert_eq!(parse_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("https://youtu.be/dQw4w9WgXcQ?si=abc123"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("https://youtube.com/shorts/dQw4w9WgXcQ"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("https://music.youtube.com/watch?v=dQw4w9WgXcQ&feature=share"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("https://m.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLx"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("dQw4w9WgXcQ"), v("dQw4w9WgXcQ"));
      assert_eq!(parse_link("https://www.youtube.com/playlist?list=PLabc_DEF-123"),
                 Some(Playlist("PLabc_DEF-123".into())));
      assert_eq!(parse_link("bernadya untungnya"), None);
      assert_eq!(parse_link("https://example.com/watch?v=dQw4w9WgXcQ"), None);
  }
  ```
- [ ] **Step 3:** `cargo test -p extractor parses_youtube_links`. Expected: FAIL (belum diimplementasi).
- [ ] **Step 4:** Implementasikan `parse_link` dengan crate `url`. ID video valid = tepat 11 karakter `[A-Za-z0-9_-]`. Host yang diterima: `youtube.com`, `www.`, `m.`, `music.`, dan `youtu.be`.
- [ ] **Step 5:** `cargo test -p extractor`. Expected: PASS. `cargo clippy -p extractor -- -D warnings` harus bersih.
- [ ] **Step 6:** Commit `feat(extractor): workspace, core types, YouTube link parser`.

### Task 2: GATE — apakah `boa` sanggup menjalankan JS player YouTube?

Task ini adalah **spike buangan**. Hasilnya menentukan apakah proyek lanjut dengan rencana ini. Kodenya tidak harus rapi dan tidak perlu tes.

**Files:**
- Create: `crates/extractor/examples/boa_gate.rs`, `docs/superpowers/notes/boa-gate.md`

- [ ] **Step 1:** Pelajari cara yt-dlp versi terbaru menangani YouTube: daftar client default, client mana yang butuh PO token, dan cara membuka parameter `n` serta `signature`. Baca source di github.com/yt-dlp/yt-dlp (`yt_dlp/extractor/youtube/`) beserta proyek solver JS-nya (`yt-dlp/ejs`). Catat temuannya di `boa-gate.md`.
- [ ] **Step 2:** Di `boa_gate.rs`, ambil halaman watch untuk satu video, cari URL `base.js` player, unduh, lalu muat ke `boa_engine::Context` dengan shim global minimal yang dibutuhkan (`window`, `document`, `navigator`, dan sejenisnya, sesuai temuan Step 1). Jalankan fungsi transformasi `n` dan `signature` pada contoh nilai dari respons `/player`.
- [ ] **Step 3:** Ukur dan catat di `boa-gate.md`: berhasil atau tidak, waktu memuat player, waktu satu transformasi, dan memori. **Kriteria lolos:** transformasi menghasilkan URL yang mengembalikan HTTP 200 dengan data audio, dan total waktu sampai URL pertama < 5 detik di PC pemilik (cache per versi player boleh dipakai untuk permintaan berikutnya).
- [ ] **Step 4: Keputusan.**
  - **Lolos:** catat pendekatan yang berhasil (fungsi mana yang dipanggil dan shim apa saja), lalu lanjut ke Task 3.
  - **Tidak lolos:** **BERHENTI.** Laporkan ke pemilik apa yang gagal dan pilihan yang ada (mis. mesin JS yang berisi C, atau client tanpa cipher). Jangan lanjut sebelum ada keputusan pemilik.
- [ ] **Step 5:** Commit `docs: boa gate result` (contoh `boa_gate.rs` ikut di-commit sebagai referensi).

### Task 3: Request `/player` dan parse format

**Files:**
- Create: `src/youtube/clients.rs`, `src/youtube/player.rs`, `tests/fixtures/player_ok.json`, `player_unplayable.json`, `player_live.json`, `player_unicode.json`
- Modify: `src/youtube/mod.rs`

**Interfaces:**
- Consumes: `parse_link` (Task 1), temuan client dari `boa-gate.md` (Task 2)
- Produces:
  ```rust
  pub(crate) struct RawFormat { pub itag: u32, pub mime: String, pub bitrate: Option<u64>,
      pub size_bytes: Option<u64>, pub url: Option<String>, pub signature_cipher: Option<String> }
  pub(crate) struct PlayerResponse { pub info: VideoInfo /* formats kosong */, pub raw: Vec<RawFormat> }
  pub(crate) fn parse_player(json: &serde_json::Value) -> Result<PlayerResponse>;
  ```

- [ ] **Step 1:** Simpan empat respons `/player` asli sebagai fixture (ambil pakai `examples/boa_gate.rs` atau curl): video biasa, video private/dihapus, live stream, dan video berjudul non-ASCII (Jepang + emoji). Hapus field yang tidak perlu supaya fixture kecil.
- [ ] **Step 2: Tulis tes**
  ```rust
  #[test] fn parses_playable() {
      let r = parse_player(&fixture("player_ok.json")).unwrap();
      assert_eq!(r.info.id.len(), 11);
      assert!(r.info.duration_secs.unwrap() > 0);
      assert!(r.raw.iter().any(|f| f.mime.starts_with("audio/webm")));
  }
  #[test] fn unplayable_is_unavailable() {
      assert!(matches!(parse_player(&fixture("player_unplayable.json")), Err(Error::Unavailable(_))));
  }
  #[test] fn live_is_unavailable() {
      assert!(matches!(parse_player(&fixture("player_live.json")), Err(Error::Unavailable(m)) if m == "live"));
  }
  #[test] fn keeps_unicode_title() {
      let r = parse_player(&fixture("player_unicode.json")).unwrap();
      assert_eq!(r.info.title, "<judul persis dari fixture>");
  }
  ```
- [ ] **Step 3:** Jalankan. Expected: FAIL.
- [ ] **Step 4:** Implementasikan `parse_player`. `playabilityStatus.status != "OK"` menghasilkan `Unavailable(reason)`, dan `videoDetails.isLive == true` menghasilkan `Unavailable("live")`. Isi `clients.rs` dengan client dari temuan Task 2. Konstanta di sana harus dikomentari dengan tanggal pengambilan dan sumbernya (file yt-dlp).
- [ ] **Step 5:** Jalankan. Expected: PASS.
- [ ] **Step 6:** Commit `feat(extractor): innertube player parsing`.

### Task 4: Cipher — buka URL dengan `boa`, plus cache

**Files:**
- Create: `src/youtube/cipher.rs`, `tests/fixtures/player_<versi>.js`, `tests/fixtures/cipher_cases.json`
- Modify: `src/youtube/mod.rs` (`Extractor::video` jadi lengkap), `src/lib.rs` (`best_audio`)

**Interfaces:**
- Consumes: `RawFormat`, `PlayerResponse` (Task 3), pendekatan yang lolos di `boa-gate.md`
- Produces:
  ```rust
  pub(crate) struct Cipher { /* boa Context yang sudah memuat player */ }
  impl Cipher {
      pub(crate) fn load(player_js: &str) -> Result<Self>;
      pub(crate) fn decode_url(&mut self, raw: &RawFormat) -> Result<String>; // signature + n
  }
  ```
  `Extractor` menyimpan cache `player_version -> Cipher` (di balik `tokio::sync::Mutex`). `boa::Context` itu `!Send`, jadi Cipher dijalankan di `spawn_blocking` atau di satu thread khusus. Pilihan caranya diserahkan ke implementer.

- [ ] **Step 1:** Simpan satu `base.js` sebagai fixture, ditambah `cipher_cases.json` berisi pasangan input→output `n` dan `signature` yang sudah dibuktikan benar saat Task 2.
- [ ] **Step 2: Tulis tes**
  ```rust
  #[test] fn decodes_known_cases() {
      let mut c = Cipher::load(&fixture_str("player_<versi>.js")).unwrap();
      for case in cipher_cases() { assert_eq!(c.decode_url(&case.raw).unwrap(), case.expected_url); }
  }
  #[test] fn best_audio_prefers_opus() { /* VideoInfo dengan format opus & mp4a → opus terpilih */ }
  #[test] fn best_audio_falls_back_to_mp4a() { /* hanya mp4a → mp4a terpilih */ }
  ```
- [ ] **Step 3:** Jalankan. Expected: FAIL.
- [ ] **Step 4:** Implementasikan `Cipher` dan `best_audio`. Urutan pilihan: codec `opus` dengan bitrate tertinggi, lalu `mp4a` dengan bitrate tertinggi. Lengkapi juga `Extractor::video` (parse link → `/player` → ambil versi player → cache Cipher → decode semua format).
- [ ] **Step 5:** Jalankan. Expected: PASS.
- [ ] **Step 6:** Commit `feat(extractor): signature and n decoding via boa`.

### Task 5: Search

**Files:**
- Create: `src/youtube/search.rs`, `tests/fixtures/search_bernadya.json`

**Interfaces:**
- Produces: `pub(crate) fn parse_search(json: &serde_json::Value, limit: usize) -> Result<Vec<VideoInfo>>`, dan `Extractor::search`.

- [ ] **Step 1:** Simpan respons `/search` asli untuk query `"bernadya untungnya"` sebagai fixture.
- [ ] **Step 2: Tulis tes**
  ```rust
  #[test] fn search_returns_videos_only() {
      let r = parse_search(&fixture("search_bernadya.json"), 5).unwrap();
      assert!(r.len() <= 5 && !r.is_empty());
      assert!(r.iter().all(|v| v.id.len() == 11 && v.formats.is_empty() && v.duration_secs.is_some()));
  }
  ```
  Hasil berupa channel, playlist, iklan, shorts shelf, dan live tidak boleh ikut.
- [ ] **Step 3:** Jalankan. Expected: FAIL.
- [ ] **Step 4:** Implementasikan. Ambil hanya `videoRenderer` yang punya `lengthText`, lalu parse durasi `"3:45"` atau `"1:02:03"` ke detik.
- [ ] **Step 5:** Jalankan. Expected: PASS.
- [ ] **Step 6:** Commit `feat(extractor): youtube search`.

### Task 6: Playlist dengan continuation

**Files:**
- Create: `src/youtube/playlist.rs`, `tests/fixtures/playlist_page1.json`, `playlist_page2.json`

**Interfaces:**
- Produces: `pub(crate) fn parse_playlist_page(json: &serde_json::Value) -> Result<(Vec<VideoInfo>, Option<String /* continuation token */>)>`, dan `Extractor::playlist` (loop sampai token habis, tanpa batas jumlah video sesuai keputusan pemilik di spec §7.2).

- [ ] **Step 1:** Simpan dua halaman asli dari satu playlist yang berisi lebih dari 100 video.
- [ ] **Step 2: Tulis tes**
  ```rust
  #[test] fn page1_has_continuation() {
      let (items, next) = parse_playlist_page(&fixture("playlist_page1.json")).unwrap();
      assert_eq!(items.len(), 100);
      assert!(next.is_some());
  }
  #[test] fn last_page_has_none() {
      let (_, next) = parse_playlist_page(&fixture("playlist_page2.json")).unwrap();
      assert!(next.is_none());
  }
  ```
  Video yang private atau dihapus di dalam playlist dilewati, bukan dianggap error.
- [ ] **Step 3:** Jalankan. Expected: FAIL.
- [ ] **Step 4:** Implementasikan.
- [ ] **Step 5:** Jalankan. Expected: PASS.
- [ ] **Step 6:** Commit `feat(extractor): youtube playlists`.

### Task 7: TikTok — DIBUANG oleh pemilik (2026-11-30)

Halaman video TikTok selalu memunculkan tantangan anti-bot (WAF proof-of-work), dan halaman embed tidak memuat data video. Fitur dibuang dari spec. Isi task di bawah disimpan hanya sebagai catatan.

#### (asli) Task 7: TikTok

**Files:**
- Create: `src/tiktok.rs`, `tests/fixtures/tiktok_video.html`, `tiktok_photo.html`, `tiktok_removed.html`

**Interfaces:**
- Produces:
  ```rust
  pub(crate) fn parse_tiktok_page(html: &str) -> Result<TikTokPost>;
  pub fn find_tiktok_link(text: &str) -> Option<&str>;  // publik: link pertama di sebuah pesan
  ```
  `Extractor::tiktok`: ikuti redirect (`vt.tiktok.com`, `vm.tiktok.com`), ambil halaman dengan user agent browser, lalu parse.

- [ ] **Step 1:** Simpan tiga halaman asli: video, post foto/slideshow, dan video yang sudah dihapus. Pilih video dengan caption berisi emoji.
- [ ] **Step 2: Tulis tes**
  ```rust
  #[test] fn parses_video_variants_sorted() {
      let TikTokPost::Video { variants, caption, author, .. } =
          parse_tiktok_page(&fixture_str("tiktok_video.html")).unwrap() else { panic!() };
      assert!(!variants.is_empty());
      assert!(variants.windows(2).all(|w| w[0].size_bytes <= w[1].size_bytes));
      assert_eq!(caption, "<caption persis dari fixture, termasuk emoji>");
      assert!(!author.is_empty());
  }
  #[test] fn parses_slideshow() {
      assert!(matches!(parse_tiktok_page(&fixture_str("tiktok_photo.html")),
                       Ok(TikTokPost::Slideshow { ref images, .. }) if !images.is_empty()));
  }
  #[test] fn removed_is_unavailable() {
      assert!(matches!(parse_tiktok_page(&fixture_str("tiktok_removed.html")), Err(Error::Unavailable(_))));
  }
  #[test] fn finds_links_in_chat() {
      assert_eq!(find_tiktok_link("liat ini https://vt.tiktok.com/ZSabc123/ wkwk"), Some("https://vt.tiktok.com/ZSabc123/"));
      assert_eq!(find_tiktok_link("https://www.tiktok.com/@user/video/7300000000000000000?is_from_webapp=1"),
                 Some("https://www.tiktok.com/@user/video/7300000000000000000?is_from_webapp=1"));
      assert_eq!(find_tiktok_link("https://www.tiktok.com/@user/photo/7300000000000000001"),
                 Some("https://www.tiktok.com/@user/photo/7300000000000000001"));
      assert_eq!(find_tiktok_link("tiktok.com itu apa"), None);
  }
  ```
- [ ] **Step 3:** Jalankan. Expected: FAIL.
- [ ] **Step 4:** Implementasikan. Data video ada di JSON pada tag `<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__">` (verifikasi terhadap fixture, karena nama tag bisa berubah). Versi kualitas diambil dari `bitrateInfo`, dan `size_bytes` dari `DataSize`. Kalau `size_bytes` tidak tersedia, perkirakan dari `bitrate × durasi / 8`.
- [ ] **Step 5:** Jalankan. Expected: PASS.
- [ ] **Step 6:** Commit `feat(extractor): tiktok posts`.

### Task 8: CLI `extract` dan tes live

**Files:**
- Create: `src/bin/extract.rs`, `tests/live.rs`

**Interfaces:**
- Consumes: semua method `Extractor`.

- [ ] **Step 1:** Implementasikan CLI berikut (parsing argumen manual dengan `std::env::args`, tanpa crate tambahan):
  ```
  extract <url-youtube>        info video + URL best_audio
  extract search <kata kunci>  5 hasil teratas (id, durasi, judul)
  extract playlist <url>       jumlah video + 5 pertama
  extract <url-tiktok>         jenis post + daftar versi (ukuran MB) atau jumlah gambar
  ```
  Error dicetak ke stderr dengan exit code 1.
- [ ] **Step 2:** Tulis `tests/live.rs`. Semuanya `#[ignore]`:
  - video YouTube biasa: `best_audio()` ada, dan GET dengan header `Range: bytes=0-1023` mengembalikan 200 atau 206
  - search `"bernadya untungnya"` tidak kosong
  - playlist publik: hasil lebih dari 0
  - TikTok: satu link video publik menghasilkan `variants` tidak kosong
- [ ] **Step 3:** `cargo test -p extractor`. Expected: semua tes offline PASS, dan tes live ter-skip.
- [ ] **Step 4:** `cargo test -p extractor -- --ignored`. Expected: PASS (perlu internet). Coba `cargo run -p extractor --bin extract -- search bernadya untungnya`.
- [ ] **Step 5:** Commit `feat(extractor): extract CLI and live tests`.

---

## Selesai jika

- `cargo test -p extractor` (offline) dan `cargo test -p extractor -- --ignored` (live) lolos di PC pemilik.
- `extract <link youtube>` mencetak URL audio yang bisa diunduh.
- `extract <link tiktok>` mencetak daftar versi beserta ukurannya.
- Hasil Task 2 tercatat. Setelah itu Rencana 2 (bot: musik, antrean, vote skip, statistik, lirik, playlist, TikTok di Discord, web server) ditulis.
