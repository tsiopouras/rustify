<p align="center">
  <img src="assets/logo.png" width="112" alt="Rustify logo">
</p>

<h1 align="center">RUSTIFY</h1>

<p align="center">
  <b>Your Spotify library in a native Rust app: fast, private, with lyrics you'll actually watch.</b><br>
  Music, refined.
</p>

<p align="center">
  <a href="../../releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/tsiopouras/rustify?label=download&color=1e6be5"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-1e6be5">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust%20%2B%20egui-4fc3f7">
  <img alt="Status" src="https://img.shields.io/badge/status-active-4fc3f7">
</p>

<p align="center">Created by <b>Trampis</b> • <b>Gvnx</b> • <b>Claude</b></p>

---

Rustify is a music player for your **real Spotify account**, for **Windows, macOS, Linux and Android**, written entirely in Rust. Your playlists, Liked Songs, albums, artists and podcasts appear exactly as they are on Spotify, and every change you make in Rustify is saved to your account. No Premium? **Free mode** streams full-length songs from Audius with no account at all.

**10× less memory and 64% less CPU than the official Spotify desktop app** in our side-by-side test. One small `.exe`, with no installer and no telemetry.

![Home](docs/screenshots/home.png)

| Full-screen player with synced lyrics | Mini player |
|---|---|
| ![Full screen](docs/screenshots/fullscreen.png) | ![Mini player](docs/screenshots/mini.png) |

<sub>Screenshots use the built-in test data (made-up artists and generated covers).</sub>

## Why Rustify?

| | **Rustify** | **Official Spotify desktop app** |
|---|---|---|
| **UI technology** | Native Rust + egui, drawn with OpenGL. Spotify's own small player, Soloist, runs beside it without a browser engine | Chromium Embedded Framework (a full browser engine) |
| **Download** | One ~20 MB `.exe`, no installer | Installer plus a bundled browser runtime |
| **Memory** | **10× less** than the Spotify app in our side-by-side test | Several Chromium processes |
| **CPU** | **64% less** than the Spotify app in our side-by-side test. Redraws about once a second when paused, and every few seconds while minimised | — |
| **Lyrics** | Synced, word-by-word sweep, full screen over the cover's colours, select and copy | Synced lyrics (Spotify's own catalogue) |
| **Privacy** | **Rustify Shield**: a firewall for every connection the app makes, with a live log and your own block rules | Spotify's own analytics |
| **Audio playback** | Spotify mode: plays **inside Rustify** through Spotify's official Soloist player (Premium), so the Spotify app can stay closed. Free mode: Rustify streams and plays full songs itself | Plays in-app |

**About those numbers.** The 10× and 64% come from the Rustify team's side-by-side test: Rustify and the official Spotify desktop app on the same Windows PC, with Spotify as the control. Rustify's own idle behaviour (about 40 MB, redrawing about once a second when paused) comes from its built-in diagnostics (`RUSTIFY_FPS=1`). Your PC will differ, so measure it yourself in Task Manager. The test was made before Soloist was added. In **Spotify mode** a player runs beside Rustify, so count it too: `soloist.exe`, or `msedgewebview2.exe` if you use the web player instead. **Free mode** needs nothing else running.

## Features

- **Your Spotify library**: playlists in your order with covers, Liked Songs, saved albums, followed artists and podcasts, recently played, your top artists and tracks, profile.
- **Real changes, synced to Spotify**: like/unlike, save albums, follow artists and podcasts, create, rename and delete playlists, add and remove songs.
- **Full player**
  - Play/pause, previous/next, seeking, shuffle, repeat.
  - Volume: drag, scroll, or type an exact number.
  - Queue, device picker (Spotify Connect), sleep timer, global media keys.
  - **Plays inside Rustify** with [Spotify Soloist](https://developer.spotify.com/documentation/soloist), Spotify's own small player without a browser (Premium). Rustify downloads it from Spotify, walks you through the set-up once and keeps it up to date. The Spotify app can stay closed. On Windows, Spotify's web player takes over if Soloist can't run.
  - **Choose the quality**: Automatic, Normal, High, Very high or Lossless. Now Playing shows what Spotify really streams.
- **Lyrics, first class**
  - Synced lyrics with a word-by-word sweep, and lines that glide into place and fade with distance.
  - Click a line to jump to it; select and copy.
  - Animated instrumental breaks and a timing offset.
  - A live lyrics card in Now Playing, and a full-screen view with cover, controls and lyrics over a moving background painted from the cover's colours.
  - **Translation** under each line in your language, and **Japanese and Korean in Latin letters** so you can sing along.
  - **Lyric cards**: turn your favourite lines into a picture to share.
- **Mini player**: a compact bar or a large-artwork card, pin on top, live lyric line, scroll to change the volume.
- **Rustify Rewind**: your year in music as a story, with minutes, top songs, artists, albums and genres, new artists, your biggest day, streaks, a listening personality, and a summary card you can save as an image. It drops each year on the same day as Spotify Wrapped.
- **Stats, any time**: minutes, top songs, artists and albums, and when you listen, for the last 7 days, 30 days, this year or all time. Kept only on your PC.
- **Smart playlists**: playlists that fill themselves from rules, such as "On repeat", "Forgotten favourites" or "Recently added", or your own.
- **Never-ending music**: when your list runs out, similar songs keep playing (you can turn it off).
- **Smart shuffle**: spreads each artist's songs out instead of bunching them together.
- **Gapless**: in Free mode the next song is ready before this one ends, so albums flow without a pause.
- **Song radio**: start a radio from any song, using its artist and the artists you play alongside them.
- **Crash recovery** (Windows and Linux): a tiny watcher restarts Rustify after a crash. You stay signed in, and a Spotify song carries on where it was. If it keeps crashing right at the start, the watcher stops trying. If the whole computer crashes, your sign-in, settings, history and playlists survive too: they're written so a sudden restart can't leave them empty.
- **Your own music files**: point Rustify at your music folders and it plays them itself, including **lossless FLAC, WAV and ALAC**, with tags and covers.
- **Sound**: a 10-band equalizer with presets, volume levelling, crossfade, karaoke (singer reduced) and a live visualizer. These apply to everything Rustify plays itself.
- **Offline**: save Free-mode and YouTube-bridge songs, or whole playlists, to play without internet.
- **Scrobbling** to ListenBrainz and Last.fm.
- **Feels native on Windows**: song, cover and controls in the volume popup and on the lock screen, plus previous/play/next buttons on the taskbar thumbnail.
- **Free mode (no Premium needed)**: full-length songs from [Audius](https://audius.co), streamed and played by Rustify itself. Playlists and Liked Songs are stored on your computer. Full songs only, never previews.
- **YouTube bridge (optional, personal use):** with [yt-dlp](https://github.com/yt-dlp/yt-dlp), Free mode also searches and plays YouTube. Playlists from YouTube import as they are; playlists from anywhere else are matched song by song to the right upload (artist, title and length). If an upload stops working, Rustify finds another one and updates your playlist. It's off by default and nothing is bundled: **Settings → Music source → Set up** downloads yt-dlp and Deno (which YouTube now needs) from their official GitHub releases, checks them against the published checksums and keeps yt-dlp up to date. YouTube's terms don't allow downloading.
- **YouTube on your phone, through your PC:** Rustify on Windows, macOS or Linux finds YouTube songs with yt-dlp and streams them to Rustify on Android. Turn on “Stream to my phone” on the PC (Settings → Music source) and type its pairing code on the phone; they find each other on your Wi-Fi. Every request and answer is signed with the code, and played songs are kept on the phone.
- **Import playlists** from Spotify, Apple Music, YouTube Music, SoundCloud, Deezer, Audius, Amazon Music or any CSV / song list: pick the app, then paste a link or drop a CSV file.
- **Search**: songs, artists, albums, playlists and podcasts; recent searches; paste any Spotify link to open it.
- **Your Library**: grid or list, sorting, filtering, pinning, and per-playlist song order (newest first, title, artist and more).
- **Rustify Shield**: built-in ad/tracker blocklist, strict mode, live connection log, your own rules.
- **Personal**
  - 6 dark themes and 8 accent colours. *Graphite + Ocean blue* is the signature look.
  - **Your own themes**: pick every colour and watch the app change as you do, then share the theme as a short code.
  - **Theme from the cover**: the whole app takes on the colours of the song that's playing.
  - Density, artwork corners, interface size, motion.
  - **Discord status**, **Start with Windows** (resumes your last song), and a custom title bar.
- **Looks after itself**
  - **Updates itself** on Windows and Linux: one click downloads the new version, checks it and restarts. (On macOS and Android it opens the website for you.)
  - **Fix it**: checks your internet, sound, Spotify, Audius, YouTube and lyrics, and repairs what it can.
  - **Library backups** every day, with one-click restore.
  - **Problem reports** you can read before sending. Nothing is sent by itself.
- **Marketplace**: the most popular [Spicetify](https://spicetify.app) extensions, themes and looks, rebuilt in Rust. (The originals are scripts that only run inside Spotify's own app.)
  - **13 extensions**: Cut skipper (jumps over sponsor messages in YouTube uploads, with [SponsorBlock](https://sponsor.ajay.app)), Trash bin, Skip explicit, Skip versions, Loop a part, Bookmarks, About the artist, Song notes, Number keys, Queue time, Clock, Phrase to playlist and Taster.
  - **126 colour schemes from 17 themes**, such as Dribbblish, Sleek, Catppuccin, Nord and Comfy, plus any Spicetify theme on GitHub by link or search.
  - **10 looks**: dancing cat, chasing cat, rainbow cat progress bar, spinning record, floating player, thick bars, dark lyrics and more.
- **Quick jump (Ctrl K)**, keyboard shortcuts (press `?`), and remembered preferences and window position.

## Getting started

### 1. Download

Download from **[getrustify.pages.dev](https://getrustify.pages.dev)**:

- **Windows:** `Rustify.exe`. Run it; there's no installer. Windows SmartScreen may warn about a new, unsigned app: choose **More info → Run anyway**.
- **macOS:** `Rustify-macOS.zip` (macOS 11 or newer, one app for Apple Silicon and Intel). Unzip, drag **Rustify** to Applications, then right-click it → **Open** the first time, because the app isn't notarized by Apple.
- **Linux:** `Rustify-linux-x86_64.tar.gz` (64-bit, glibc 2.31 or newer: Ubuntu 20.04+, Debian 11+, Fedora, Arch; X11 and Wayland). Unpack it and run `./install.sh` to add Rustify to your app menu, or run `./rustify` directly. It needs ALSA (`libasound2`), which every desktop already has.
- **Android:** `Rustify.apk` (Android 8.0 or newer, 64-bit). Open it and allow your browser to install unknown apps when asked.

**macOS and Linux differences:** the same app, built from the same Rust code. Spotify plays inside Rustify through Soloist (on Macs: Apple silicon only); without it Rustify drives the Spotify app or another Spotify Connect device. Free mode, your own files and the YouTube bridge play inside Rustify. Lock-screen media controls are Windows-only for now; Rustify's global shortcuts work everywhere.

**Android differences:** the phone layout has tabs at the bottom and a mini player above them; everything else is the same app. In Spotify mode Rustify drives the **Spotify app** on your phone, because Spotify's own players for other apps only run on computers. Free mode plays inside Rustify. YouTube comes through your PC (see above), because yt-dlp can't run on a phone. Desktop-only extras are left out: media keys, start with Windows and Discord status.

### 2. Pick how you listen

- **Spotify mode** (Spotify Premium): your real library, controlled through Spotify's official API. Continue to step 3.
- **Free mode** (no account): on the welcome screen, click **No Spotify Premium? Use Rustify Free mode** and you're done.

### 3. Connect Spotify (two minutes, once)

Spotify requires each independent app to use its own developer key, so Rustify asks you to make one:

1. Open the **[Spotify Developer Dashboard](https://developer.spotify.com/dashboard)**, sign in, and click **Create app**.
2. Fill in:
   - **App name / description**: anything, for example *Rustify*.
   - **Redirect URI**: `http://127.0.0.1:8898/callback`. Copy it exactly and click **Add**.
   - **Which API/SDKs are you planning to use?** Tick **Web API**.
3. Save, open the app's **Settings**, and copy the **Client ID**. You don't need the Client secret.
4. Paste the Client ID into Rustify, click **Connect with Spotify**, and approve in your browser.

Your session is kept on your computer in a file encrypted for your Windows account (on other systems, a file only you can read). Rustify never sees or stores your password or a client secret.

Signed in with an older version? Rustify asks you to **Reconnect Spotify** once, so Spotify can grant the extra permission that in-app playback needs (Settings → Playback).

> **Spotify's rules since February 2026 (Development Mode)**
> - The **owner of the developer app must have Spotify Premium**, or every request is refused.
> - Up to **5 Spotify accounts** can use one developer app. Add friends under **User Management** in the dashboard (name + Spotify e-mail).
> - Controlling playback needs **Premium** on the listening account too.
>
> If Rustify says *"Spotify refused this request"*, one of these is usually why. Rustify then offers to switch to Free mode.

## Honest limitations

Rustify uses only official, documented services, so some things are outside its control:

- **How Spotify audio plays:** Spotify's audio is protected, and only Spotify's own players can unlock it. Rustify uses the official ones: Soloist, or on Windows the Web Playback SDK, which runs in the Edge engine built into Windows. Both talk to Spotify directly rather than through Shield. Soloist needs a free personal key that only you can create in Spotify's developer dashboard, and picking it once as the device in a Spotify app on the same network. Rustify never keeps a copy of that key. Rustify doesn't use unofficial streaming libraries such as librespot, because they break Spotify's terms and can get accounts banned. You can turn in-app playback off in Settings → Playback; Rustify then uses the Spotify app.
- **Audio quality / Lossless:** Rustify asks Soloist for the quality you choose. Spotify has the last word: Lossless needs a plan that includes it, and a quality set for the device in a Spotify app can win. Soloist reports what it streams, and Rustify shows exactly that. The web player tops out at 256 kbps AAC, and other devices don't report their quality, so Rustify shows no badge for them.
- **Ads:** playback control requires Premium, and Premium has no ads. Rustify doesn't modify Spotify's apps.
- **Lyrics** come from [LRCLIB](https://lrclib.net), an open community database. Spotify's own lyrics are only available to Spotify's apps. Many songs there have exact word timings: those light up word by word as they're sung, and long notes glow while they're held. For songs that only have line timings the sweep inside a line is an estimate, and no note is shown as held. If the only lyrics are for a different version of the song (a longer music video, say), they're shown without timing rather than out of sync.
- **Translation** sends the lyrics' text (not the song or who you are) to [MyMemory](https://mymemory.translated.net), which has a daily limit, or to DeepL with your own key. It's off until you choose a language, and machine translations of songs can be clumsy. Japanese readings come from a dictionary, so names and unusual words can be wrong.
- **Marketplace** features ask other services only while they're on: Cut skipper sends SponsorBlock the first characters of a scrambled video id, never the video itself; About the artist sends the artist's name to Wikipedia; theme search asks GitHub.
- **Gapless** and equalizer-style effects apply to what Rustify plays itself, not to Spotify's own player.
- **Free mode** plays what Audius hosts: millions of full songs, mostly by independent artists. Songs Audius doesn't have are listed as "not found", never swapped for previews.
- **Importing:**
  - YouTube, SoundCloud, Apple Music playlists and Amazon Music don't let apps read playlists. Without Premium, Spotify doesn't either.
  - For those, export a CSV (Exportify for Spotify, TuneMyMusic or Soundiiz for the rest) and drop it onto Rustify.
- **Spotify API gaps:** no recommendations, editorial playlists, artist top tracks or related artists for independent apps. The queue can be added to but not reordered. Home is built from your own listening instead.
- **Discord status** needs a free Discord Application ID (Settings → Discord explains how).

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Space | Play / pause |
| Ctrl → / Ctrl ← | Next / previous |
| → / ← (or with Shift) | Forward / back in the song |
| Ctrl ↑ / Ctrl ↓, M | Volume, mute |
| Ctrl S / Ctrl R | Shuffle / repeat |
| Ctrl Shift L | Like the current song |
| L / Q / F | Lyrics / queue / full-screen player |
| Ctrl K | Quick jump |
| Ctrl L or / | Search |
| Alt ← / Alt → | Back / forward |
| Ctrl M | Mini player |
| F11 | Full screen |

## Building from source

Run this on Windows, natively:

```bash
cargo build --release
```

To build the Windows `.exe` from Linux, run these one after another:

```bash
rustup target add x86_64-pc-windows-gnu
```

```bash
sudo apt install mingw-w64
```

```bash
cargo build --release --target x86_64-pc-windows-gnu
```

Linux, on Linux (install `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev` and `libx11-dev`, or your distro's equivalents, first):

```bash
cargo build --release
```

macOS, on a Mac with the Xcode command-line tools (`packaging` steps for the `.app` are in `.github/workflows/build.yml`):

```bash
cargo build --release --target aarch64-apple-darwin
```

Android (`android/`, a NativeActivity wrapper around the same library), with the Android SDK, NDK and [`cargo-apk`](https://crates.io/crates/cargo-apk):

```bash
rustup target add aarch64-linux-android
```

```bash
cd android && cargo apk build --release
```

Set `CARGO_APK_RELEASE_KEYSTORE` and `CARGO_APK_RELEASE_KEYSTORE_PASSWORD` to sign with your own key; updates install over an earlier version only when signed with the same key.

- `cargo test` runs the unit tests.
- `RUSTIFY_PHONE=1` (debug builds) lets the window shrink to phone size to try the phone layout.
- `tools/mock_spotify.py` is a stand-in Spotify API for exercising the UI without an account. *Debug* builds read `RUSTIFY_API_BASE` and the other `RUSTIFY_*_BASE` variables to point at it. Release builds always talk to the real services.
- `RUSTIFY_FPS=1` prints frame rate and UI time per frame, for checking CPU use.

Releases follow [`.github/RELEASE_TEMPLATE.md`](.github/RELEASE_TEMPLATE.md).

## Credits

Created by **Trampis**, **Gvnx** and **Claude**.

Built with [egui](https://github.com/emilk/egui). Typeface [Inter](https://rsms.me/inter/) (SIL OFL, see `assets/`), icons [Phosphor](https://phosphoricons.com), lyrics by [LRCLIB](https://lrclib.net), Free-mode music from [Audius](https://audius.co). Japanese readings use the IPADIC dictionary (`assets/ja.dict.LICENSE.txt`).

Rustify is an independent project that uses the Spotify Web API. It is not affiliated with, sponsored or endorsed by Spotify. Spotify is a trademark of Spotify AB.
