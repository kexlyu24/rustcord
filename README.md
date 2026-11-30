# Rustcord

Bot musik Discord **privat** untuk satu server komunitas, ditulis 100% Rust.

- `/play` dari judul + artis, link YouTube (video atau playlist), atau link Spotify (lagu, album, playlist)
- Antrean **bergiliran per orang**, vote skip, DJ, dan kartu *now playing* dengan tombol
- `/lyrics`, `/stats`, `/top`, `/history`, dan playlist server (`/playlist ...`)

Desain lengkapnya ada di [docs/superpowers/specs/2026-11-30-rustcord-design.md](docs/superpowers/specs/2026-11-30-rustcord-design.md).

## 1. Buat bot di Discord

1. Buka <https://discord.com/developers/applications>, lalu klik **New Application**.
2. Buka tab **Bot**, klik **Reset Token**, lalu salin token-nya. Token ini **rahasia**, jadi jangan dibagikan ke siapa pun.
3. **Privileged Gateway Intents** tidak perlu dinyalakan. Bot ini cukup memakai `GUILDS` dan `GUILD_VOICE_STATES`.
4. Buka **OAuth2 → URL Generator**:
   - Di **Scopes**, centang `bot` dan `applications.commands`.
   - Di **Bot Permissions**, centang View Channels, Send Messages, Embed Links, Read Message History, Connect, dan Speak.
   - Buka URL yang muncul, lalu undang bot ke server komunitasmu.
5. Di Discord, nyalakan **Developer Mode** (Settings → Advanced). Setelah itu klik kanan nama server → **Copy Server ID** untuk mendapatkan `GUILD_ID`. Kalau mau memakai role DJ, klik kanan role-nya → **Copy Role ID**.

## 2. (Opsional) Spotify

Link Spotify hanya dipakai untuk membaca judul dan artis. Audionya tetap diambil dari YouTube.

1. Buka <https://developer.spotify.com/dashboard>, lalu klik **Create app**. Redirect URI boleh diisi apa saja, misalnya `http://localhost`.
2. Salin **Client ID** dan **Client Secret**.

Playlist buatan Spotify sendiri, seperti "Today's Top Hits", tidak bisa dibaca bot. Playlist buatan pengguna dan album tetap bisa.

## 3. Isi `.env`

Buat file `.env` di folder yang sama dengan `rustcord.exe`:

```env
DISCORD_TOKEN=token-bot-kamu
GUILD_ID=123456789012345678
# opsional
DJ_ROLE_ID=123456789012345678
SPOTIFY_CLIENT_ID=
SPOTIFY_CLIENT_SECRET=
DATABASE_PATH=rustcord.db
```

`.env` sudah masuk `.gitignore`. Jangan pernah meng-commit file ini.

## 4. Jalankan

Build dilakukan oleh GitHub Actions. Setiap push ke `main` menghasilkan artifact **rustcord-windows**, yang bisa kamu unduh dari tab **Actions** → run terbaru → **Artifacts**. Isinya `rustcord.exe`.

```powershell
.\rustcord.exe
```

Bot berjalan selama PC menyala. Statistik, riwayat, dan playlist disimpan di `rustcord.db`.

## Perintah

| Perintah | Siapa |
|---|---|
| `/play`, `/queue`, `/nowplaying`, `/lyrics`, `/stats`, `/top`, `/history` | semua anggota |
| `/skip`: vote, lebih dari separuh pendengar. Yang request lagunya bisa langsung skip | yang ada di voice |
| `/pause`, `/resume` | DJ, atau yang request lagu yang sedang diputar |
| `/forceskip`, `/remove`, `/clear`, `/leave` | DJ (role DJ, atau izin Manage Server) |
| `/playlist save/play/list/show` | semua anggota |
| `/playlist delete` | pembuat playlist, atau DJ |

## Catatan teknis

- Tanpa program luar (tanpa yt-dlp, ffmpeg, atau Lavalink). Kode C yang ikut dikompilasi ke dalam program hanya libopus (audio Discord), library TLS, dan SQLite.
- Audio diambil dari YouTube lewat crate `extractor` milik proyek ini. Kalau YouTube berubah dan `/play` berhenti bekerja, cek dengan `extract search <judul>`. Nilai-nilai yang biasanya perlu diperbarui ada di `crates/extractor/src/youtube/clients.rs`. Lihat juga [docs/superpowers/notes/boa-gate.md](docs/superpowers/notes/boa-gate.md).
- Lagu yang lebih dari 30 menit ditolak.
