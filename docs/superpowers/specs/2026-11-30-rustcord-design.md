# Rustcord — Desain Bot Discord Komunitas (v1)

Tanggal: 2026-11-30 · Status: disetujui pemilik · diperbarui 2026-11-30: fitur TikTok dibuang, hasil gate extractor masuk

## 1. Maksud dan alasan

Bot Discord **privat** untuk **satu server komunitas**. Fokus utamanya musik di voice channel yang terasa adil dan "punya komunitas", plus dua fitur komunitas: lirik dan statistik per orang.

Alasannya: pemilik ingin bot musik sendiri untuk komunitasnya, bukan bergantung pada bot publik.

## 2. Tujuan, bukan-tujuan, anti-tujuan

**Tujuan v1**
- Memutar lagu dari judul + artis, link YouTube, dan link Spotify.
- Antrean adil: bergiliran per orang, vote skip, dan DJ/admin bisa mengatur.
- `/lyrics` untuk lagu yang sedang diputar.
- Statistik per orang (lagu di-request + waktu dengerin) dan leaderboard server.
- Playlist server dan riwayat lagu.

**Bukan tujuan (tidak dibangun)**
- Bot publik multi-server, sharding, dashboard web, sistem premium.
- Playlist pribadi, like ❤️, listening party terjadwal, tebak lagu (masuk ke **v2**, lihat §12).
- **Embed video TikTok** (dibuang oleh pemilik 2026-11-30): halaman video TikTok sekarang selalu memunculkan tantangan anti-bot, dan mengunduh video berarti membobol tantangan itu.

**Anti-tujuan (gagal walau "jalan")**
- Satu orang bisa menguasai antrean.
- Anggota biasa bisa skip/menghapus lagu orang lain tanpa vote.
- Statistik digembungkan oleh orang AFK yang di-deafen.
- Bot salah memutar lagu (cover/live) tanpa usaha memilih versi yang benar.

## 3. Batasan

- **Rust only.** Semua kode yang ditulis adalah Rust. Bot berjalan sebagai **satu program** tanpa program luar (tanpa yt-dlp, ffmpeg, Lavalink, Python, Java). Crate yang membawa kode C yang dikompilasi ke dalam program (libopus di songbird, kriptografi TLS) **boleh**, karena bot voice Discord tidak mungkin dibuat tanpa itu.
- **Satu server.** Slash command didaftarkan per guild (`GUILD_ID`) supaya langsung muncul.
- **Berjalan di PC Windows** milik pemilik untuk saat ini. Nanti mungkin pindah ke VPS. Kode harus jalan di Windows dan Linux.

## 4. Pendekatan yang dipertimbangkan

| | Pendekatan | Kelebihan | Kekurangan |
|---|---|---|---|
| A | Kode Rust + yt-dlp & ffmpeg sebagai program terpisah | Paling stabil, yt-dlp cepat menyesuaikan perubahan YouTube | Perlu memasang dua program non-Rust |
| **B** ✅ | **100% Rust, satu program** | Satu file program, murni Rust | Pengambil YouTube lebih rapuh dan harus diperbaiki sendiri |
| — | Lavalink (server audio Java) | Umum dipakai bot musik | Dicoret: melanggar Rust-only |

**Dipilih: B**, oleh pemilik, karena syarat Rust-only. Konsekuensi yang sudah disetujui:
- Bagian pengambil audio YouTube dibuat sebagai modul yang mudah diganti (§6).

## 5. Teknologi

| Kebutuhan | Pilihan |
|---|---|
| Runtime async | `tokio` |
| Discord + slash command | `poise` (di atas `serenity`) |
| Voice / audio | `songbird` (decode dengan `symphonia`, encode Opus dengan libopus bawaan) |
| Ambil & cari YouTube | **extractor buatan sendiri** (crate `extractor`, lihat §6.1) |
| Baca link Spotify | `rspotify` (client credentials) |
| Lirik | `reqwest` ke LRCLIB (`lrclib.net`, gratis, tanpa API key) |
| Database | SQLite lewat `sqlx` (satu file, migrasi di repo) |
| Config | variabel environment, boleh dari file `.env` |

## 6. Struktur proyek

Cargo workspace dengan dua crate:

```
crates/
  extractor/         "yt-dlp versi Rust" milik sendiri, tanpa kode Discord sama sekali
    youtube/         cari video, baca info video/playlist, ambil URL audio
    bin/extract.rs   CLI kecil untuk tes manual: `extract <url>` → cetak info + URL
  bot/
    main.rs          start bot, database
    config.rs        baca & validasi config
    commands/        semua slash command (music, lyrics, stats, playlist, history)
    player/          antrean, giliran, vote skip, auto-leave, now playing card
    sources.rs       ubah input /play jadi daftar lagu (pakai extractor + Spotify)
    spotify.rs       baca judul/artis dari link Spotify
    lyrics.rs        LRCLIB
    stats/           pencatat waktu dengerin + query statistik
    db.rs            koneksi + migrasi
  migrations/        SQL
```

### 6.1 Extractor sendiri (keputusan pemilik)

Pemilik memilih membuat pengambil YouTube sendiri, seperti yt-dlp, bukan bergantung ke crate pihak ketiga (`rusty_ytdl` tidak dipakai).

- Crate `extractor` berdiri sendiri: API Rust biasa (bukan web API), tidak tahu apa-apa soal Discord, jadi bisa dites dan diperbaiki terpisah dari bot.
- Fungsi utamanya: `search(query) -> Vec<VideoInfo>`, `video(url) -> VideoInfo` (judul, channel, durasi, thumbnail, daftar format audio/video beserta URL dan ukuran), `playlist(url) -> Vec<VideoInfo>`.
- YouTube: mengikuti cara kerja yt-dlp, yaitu memanggil API internal YouTube (innertube) dengan beberapa jenis "client" yang dicoba berurutan. **Hasil gate (lihat `docs/superpowers/notes/boa-gate.md`):** client `visionos` lalu `ios_producer` memberi URL audio langsung, tanpa JavaScript dan tanpa PO token, jadi `boa` belum dipakai. Cipher dengan `boa` baru dibangun kalau kedua client itu berhenti bekerja.
- Bot memakai format audio Opus/WebM kalau ada (diteruskan ke Discord tanpa decode ulang), dan AAC/M4A sebagai cadangan. Kenyataannya, `visionos` sering kena cek "bukan bot", jadi **AAC adalah kasus yang paling sering**. Bot harus decode AAC dan encode ulang ke Opus.
- Audio harus diunduh per potongan ~1 MB (header `Range`). Satu unduhan penuh diperlambat YouTube. URL audio kedaluwarsa setelah beberapa jam, jadi format diambil sedekat mungkin dengan waktu putar.
- Saat YouTube berubah, yang diperbaiki hanya crate ini. CLI `extract` dipakai untuk mengecek cepat apakah extractor masih jalan.
- Bagian ini adalah **pekerjaan terbesar dan paling berisiko** di proyek, dan dibangun **paling awal**, sebelum fitur bot lainnya.

## 7. Cara kerja setiap bagian

### 7.1 Memutar lagu

`/play <query>`. Input dikenali sebagai:
- **Link YouTube video** → diputar.
- **Link YouTube playlist** → semua video masuk antrean.
- **Link Spotify track/album/playlist** → bot membaca judul + artis dari Spotify, lalu mencari di YouTube **saat giliran lagu itu hampir tiba** (bukan semuanya di awal).
- **Teks lain** → pencarian YouTube dengan kata kunci `"<query>"`.

**Memilih hasil pencarian** (untuk teks dan Spotify): ambil sekitar 5 hasil teratas, lalu beri skor. Hasil yang mengandung "official", "audio", "lyric", atau channel "- Topic" naik. Hasil yang mengandung "cover", "live", "remix", "karaoke", "sped up", atau "slowed" turun, kecuali kata itu ada di query. Untuk Spotify, durasi yang paling dekat dengan durasi aslinya juga naik. Detail bobotnya diserahkan ke builder.

Pemain musik terhubung ke voice channel tempat peminta berada. Kalau bot sudah di channel lain dan sedang memutar, `/play` dari channel lain ditolak dengan pesan yang jelas.

Spotify: playlist buatan Spotify sendiri (editorial/algoritmik, misalnya "Today's Top Hits") tidak bisa dibaca sejak akhir 2024. Bot memberi pesan yang jelas, bukan gagal diam-diam.

### 7.2 Antrean bergiliran

- Antrean disimpan **di memori** dan hilang setelah bot restart.
- Setiap orang punya sub-antrean sendiri. Urutan putar bergiliran antar orang sesuai urutan pertama kali mereka request (round-robin). Contoh: A request 10 lagu, lalu B request 1 lagu, maka urutannya A1, B1, A2, A3, ...
- Kalau sub-antrean seseorang habis lalu dia request lagi, dia masuk ke **belakang giliran**, bukan kembali ke posisi lamanya. *(keputusan builder/Claude)*
- **Tanpa batas jumlah lagu** per orang, termasuk playlist YouTube, Spotify, dan `/playlist play` (keputusan pemilik). Keadilan dijaga oleh sistem giliran: sebanyak apa pun lagu seseorang, orang lain tetap dapat giliran setiap putaran.
- `/queue` menampilkan urutan putar yang sebenarnya, dengan halaman ◀️ ▶️.

### 7.3 Aturan dan izin

"DJ" = punya role yang ditentukan di config (`DJ_ROLE_ID`) **atau** punya izin *Manage Server*.

| Aksi | Siapa |
|---|---|
| `/play`, `/queue`, `/nowplaying`, `/lyrics`, `/stats`, `/top`, `/history` | semua anggota |
| `/skip` (vote) | anggota yang sedang di voice channel bot |
| Skip lagu sendiri tanpa vote | peminta lagu itu |
| `/pause`, `/resume` | DJ, atau peminta lagu yang sedang diputar |
| `/forceskip`, `/remove`, `/clear`, `/leave` | DJ |
| `/playlist save`, `/playlist play` | semua anggota |
| `/playlist delete` | pembuat playlist atau DJ |

**Vote skip:** butuh **lebih dari separuh** pendengar manusia di voice (bot tidak dihitung), dibulatkan ke atas. Contoh: 6 orang butuh 4 vote. Kalau cuma 1 orang di voice, skip langsung jalan. Vote yang terkumpul tetap berlaku walau ada orang keluar (jumlah dihitung ulang dari pendengar saat ini). Vote reset saat lagu berganti.

**Auto-leave:** bot keluar setelah 5 menit sendirian di voice, atau 5 menit antrean kosong.

### 7.4 Now playing card

Setiap lagu mulai, bot mengirim embed ke channel tempat `/play` terakhir dipakai. Isinya judul, artis, cover/thumbnail, durasi, dan peminta. Tombolnya:
- ⏭️ vote skip (aturan sama dengan `/skip`)
- ⏯️ pause/resume (aturan sama dengan `/pause`)
- 📜 antrean (dibalas pesan *ephemeral*, cuma terlihat oleh penekan tombol)

Card lama diedit menjadi "selesai" atau dihapus saat lagu berganti, supaya channel tidak penuh. Pilihan ini diserahkan ke builder.

### 7.5 Lirik

- `/lyrics` tanpa argumen = lagu yang sedang diputar. `/lyrics <judul> <artis>` = cari manual.
- Panggil LRCLIB `/api/get` dengan judul, artis, dan durasi. Kalau tidak ketemu, coba `/api/search`. Kalau tetap tidak ketemu, bot bilang tidak ketemu.
- Judul YouTube dibersihkan dulu (buang "(Official Video)", "[Lyrics]", dan sejenisnya) sebelum dicari.
- Lirik panjang dipecah jadi halaman embed dengan tombol ◀️ ▶️.

### 7.6 (dihapus: embed TikTok, lihat §2)


### 7.7 Statistik

**Yang dicatat:**
- **Request:** dihitung saat lagu **mulai diputar** (lagu yang dihapus dari antrean sebelum diputar tidak dihitung).
- **Waktu dengerin:** untuk setiap anggota di voice channel bot, selama lagu benar-benar diputar (tidak dihitung saat pause), dan anggota itu **tidak deafen** (self-deaf maupun server-deaf). Mute mic tetap dihitung.
- Peminta lagu tidak otomatis dapat waktu dengerin. Waktu dengerin hanya dihitung kalau dia ikut di voice.

**Cara mencatat:** saat lagu mulai, pause/resume, lagu selesai, dan setiap ada perubahan voice state (join, leave, deafen, undeafen), tutup "segmen dengar" yang berjalan dan buka yang baru. Data ditulis ke database per lagu, bukan per detik.

**Tampilan:**
- `/stats [@orang] [periode]`: jumlah lagu di-request, total waktu dengerin, artis favorit, lagu favorit, peringkat di server.
- `/top [periode] [jenis]`: leaderboard berdasarkan request atau waktu dengerin.
- Periode: minggu ini, bulan ini, sepanjang waktu. Batas minggu dan bulan memakai zona waktu **WIB (Asia/Jakarta)**, dengan minggu dimulai hari Senin.

**Artis:** untuk lagu dari Spotify, pakai artis dari Spotify. Untuk YouTube, pakai pola "Artis - Judul" kalau ada, kalau tidak pakai nama channel (tanpa akhiran " - Topic" atau "VEVO"). Ini perkiraan, dan diterima tidak 100% akurat.

### 7.8 Playlist server dan riwayat

- `/playlist save <nama>`: simpan lagu yang sedang diputar + seluruh antrean saat ini.
- `/playlist play <nama>`: masukkan semua lagunya ke antrean (atas nama orang yang memanggil).
- `/playlist list`, `/playlist show <nama>`, `/playlist delete <nama>`.
- Nama playlist unik per server dan tidak peka huruf besar/kecil.
- `/history`: 20 lagu terakhir yang diputar, beserta peminta dan waktunya.

## 8. Data (SQLite)

Bentuk tabel (detail kolom dan index diserahkan ke builder):

- `tracks`: id, source (youtube/spotify), source_id, judul, artis, durasi, url, thumbnail
- `plays`: id, track_id, requester_id, started_at, ended_at, skipped (bool)
- `listens`: play_id, user_id, seconds
- `playlists`: id, nama, creator_id, created_at
- `playlist_items`: playlist_id, posisi, track_id

Semua waktu disimpan dalam UTC. Konversi ke WIB hanya saat ditampilkan atau saat menghitung periode.

## 9. Config

| Variabel | Wajib | Isi |
|---|---|---|
| `DISCORD_TOKEN` | ya | token bot |
| `GUILD_ID` | ya | ID server komunitas |
| `DJ_ROLE_ID` | tidak | ID role DJ |
| `SPOTIFY_CLIENT_ID`, `SPOTIFY_CLIENT_SECRET` | tidak | kalau kosong, link Spotify ditolak dengan pesan jelas |
| `DATABASE_PATH` | tidak | default `rustcord.db` |

Bot menolak start dengan pesan jelas jika config wajib kosong. Token tidak pernah dicetak ke log. `.env` masuk `.gitignore`.

**Setup Discord:** intents `GUILDS`, `GUILD_VOICE_STATES` (tanpa Message Content, karena semua lewat slash command). Izin bot: View Channel, Send Messages, Embed Links, Read Message History, Connect, Speak.

## 10. Error dan ketahanan

- Lagu gagal diambil atau diputar → bot memberi tahu di channel, lalu lanjut ke lagu berikutnya. Antrean tidak macet.
- Bot terputus dari voice → coba sambung ulang sekali. Kalau gagal, antrean dibersihkan dan bot memberi tahu.
- Panic di satu command tidak mematikan bot.
- Semua error dicatat ke log (crate `tracing`) dengan cukup konteks untuk debugging.

## 11. Risiko dan hal yang wajib dicek sebelum build

1. **Extractor YouTube sendiri** adalah risiko terbesar proyek. YouTube rutin mengubah sistemnya (pengacakan URL, pembatasan client, token anti-bot), dan setiap perubahan harus kita kejar sendiri. Saat ini bot bergantung pada dua client tanpa JavaScript, dan praktis hampir semuanya lewat `ios_producer`. Kalau client itu diblokir, `/play` mati sampai cipher `boa` dibangun. Kalau `boa` tidak sanggup menjalankan JavaScript player, kembali ke pemilik. Mesin JS lain berisi kode C dan perlu izin.
2. **Spotify API:** pastikan client credentials masih bisa membaca track, album, dan playlist buatan pengguna.
3. **Protokol voice Discord** (enkripsi end-to-end DAVE) dan perubahan terbaru Spotify API: pastikan `songbird` dan `rspotify` versi terbaru masih kompatibel.
4. Memutar audio YouTube lewat bot melanggar aturan YouTube. Untuk bot privat kecil risikonya rendah, tapi tetap ada.
5. Bot di PC hanya online selama PC menyala.
6. Video yang dibatasi umur tidak bisa diputar tanpa login, padahal tetap muncul di hasil search. Pemilihan hasil search (§7.1) sebaiknya mencoba hasil berikutnya kalau yang pertama `Unavailable`.

## 12. Ditunda ke v2

Like ❤️ dan playlist "favorit komunitas", playlist pribadi, listening party terjadwal, tebak lagu, 24/7 mode.

## 13. Pertanyaan terbuka

Tidak ada.

## 14. Diserahkan ke builder

Bobot skor pencarian, edit vs hapus now playing card, detail skema dan index, format embed, struktur error internal, pilihan library pembantu kecil.

**Tes minimal:** extractor diuji dengan respons YouTube yang disimpan sebagai fixture (jalan offline), plus tes jaringan sungguhan yang ditandai `#[ignore]` dan dijalankan manual; urutan round-robin, ambang vote skip, perhitungan segmen dengar (termasuk deafen dan pause), batas periode WIB.
