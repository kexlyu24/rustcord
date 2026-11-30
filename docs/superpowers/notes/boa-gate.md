# Task 2 — gate result (2026-11-30)

**Result: PASS, without running JavaScript at all.** `boa` was not needed for this gate.

## What yt-dlp does today (master, 2026-11-30)
- Source: `yt_dlp/extractor/youtube/_base.py` (`INNERTUBE_CLIENTS`) and `_video.py`.
- `_DEFAULT_CLIENTS = ('tv_samsung', 'visionos')`, `_DEFAULT_JSLESS_CLIENTS = ('visionos',)`.
- `tv_samsung` (TVHTML5) needs the JS player (signature + `n`). yt-dlp runs it through an external runtime (deno) via its `ejs` solver.
- `visionos` and `ios_producer` have `REQUIRE_JS_PLAYER: False` and no GVS PO-token requirement: their format URLs are plain `url` fields, no `signatureCipher`, no `n` param.
- yt-dlp warns that "YouTube extraction without a JS runtime has been deprecated, some formats may be missing".

## What I measured (from the owner's PC network)
| client | result |
|---|---|
| visionos | OK on some videos, opus 249/250/251 + mp4a 139/140, direct `url`. **"Sign in to confirm you're not a bot"** on 2 of 5 popular videos. "Made for kids" videos: UNPLAYABLE. |
| ios_producer | OK on every video visionos refused (incl. made-for-kids). **mp4a only** (139/140). Occasional 302 redirect on the media URL. |

- `/player` request: 0.3–1.4 s.
- Media download: a single full GET is throttled (3.4 MB took 108 s). **Range requests of 1 MB are fast** (0.7–1.6 s each). The streamer must fetch in ~1 MB Range chunks.
- Live streams: `UNPLAYABLE` ("This live stream recording is not available."). Age-gated: `LOGIN_REQUIRED` "Sign in to confirm your age". Removed: `ERROR` "This video is unavailable".
- Search through innertube `/search` with the WEB client works without JS or PO token.

## Decision
- Client chain: **visionos first (opus), then ios_producer (mp4a)**. Any non-OK playability status → try the next client; return the last error if all fail.
- The boa signature/`n` cipher (old Task 4) is **deferred**: no client in the chain needs it. It becomes the fix to build when both JS-free clients stop working. Its client (tv_samsung) and approach are recorded above.
- Reproduce the probe: `docs/superpowers/notes/probe_clients.sh <visionos|ios_producer> <videoId>`.
