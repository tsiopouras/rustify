<p align="center">
  <img src="assets/logo.png" width="120" alt="Rustify logo">
</p>

<h1 align="center">RUSTIFY</h1>
<p align="center"><b>Music, refined.</b><br>Your music. Your experience.</p>
<p align="center">Created by <b>Trampis</b> • <b>Gvnx</b> • <b>Claude</b></p>

---

Rustify is a fast, native desktop music player for your **real Spotify account**, written entirely in Rust (egui). Your playlists, Liked Songs, albums, artists and podcasts appear exactly as they are on Spotify, and every change you make — liking a song, creating or editing a playlist, following an artist — is saved to your Spotify account.

![Home](docs/screenshots/home.png)

| Full-screen player with synced lyrics | Playlist |
|---|---|
| ![Full screen](docs/screenshots/fullscreen.png) | ![Playlist](docs/screenshots/playlist.png) |

<sub>Screenshots use the built-in test data (made-up artists and generated covers).</sub>

## Features

- **Your Spotify library** — playlists (in your order, with covers), Liked Songs, saved albums, followed artists, followed podcasts, recently played, your top artists and tracks, profile.
- **Real changes, synced to Spotify** — like/unlike, save albums, follow artists and podcasts, create, rename and delete playlists, add and remove songs.
- **Full player** — play/pause, previous/next, seeking, volume (drag, scroll or type an exact number), shuffle, repeat track/context, queue, device picker (Spotify Connect), sleep timer, mini player, global media keys.
- **Lyrics, first class** — synced lyrics with a word-by-word sweep across the active line, lines that fade with distance, smooth auto-scroll, click a line to jump to it, select & copy, animated instrumental breaks and a timing offset. A live lyrics card sits in Now Playing, and the full-screen view puts cover, controls and lyrics side by side over a softly moving background painted from the cover's own colours.
- **Free mode (no Premium needed)** — full-length songs from [Audius](https://audius.co), played by Rustify itself, with playlists and Liked Songs stored on your computer. Only full songs — never previews. If Spotify reports that Premium is missing, Rustify offers to switch.
- **Import playlists** from Spotify, Deezer, Audius, Apple Music, YouTube Music, SoundCloud, Amazon Music or any song list / CSV export: pick the app, then paste a link or drop a CSV file onto the window. In Spotify mode an import becomes a real Spotify playlist; in Free mode, a local one.
- **Plays on this PC by default** — if no Spotify device is active, Rustify starts the Spotify app here (minimised) and plays on it.
- **Discord status** ("Listening to Rustify" with song, cover and time), **Start with Windows**, a custom title bar, a cover-tinted player dock and a redesigned mini player.
- **Search** — songs, artists, albums, playlists and podcasts; recent searches; genre tiles from your own taste; paste any Spotify link to open it (tracking parameters stripped).
- **Your Library** — grid or list, sort (custom order, recently added, alphabetical, creator), filter, pin items to the top. Inside playlists and Liked Songs, sort songs by date added (newest or oldest), title, artist, album or duration — remembered per playlist.
- **Rustify Shield** — a firewall for every connection the app makes, with a live log, a built-in ad/tracker blocklist, strict mode and your own block rules.
- **Personalisation** — 6 dark themes (Ember is the signature), 8 accent colours, interface density, artwork corners, interface size, motion, colours-from-artwork, ambient backdrop.
- **Quick jump (Ctrl K)**, keyboard shortcuts (press `?`), persistent preferences and window position.

## Getting started

1. **Download** `Rustify.exe` from the [latest release](../../releases/latest) and run it. No installer needed.
2. Rustify walks you through connecting Spotify the first time:
   1. Open the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) and **Create app** (any name).
   2. Add the Redirect URI **`http://127.0.0.1:8898/callback`** exactly, and tick **Web API**.
   3. Paste the app's **Client ID** into Rustify and click **Connect with Spotify**.
3. Approve in your browser — you're in. The session is kept in Windows Credential Manager; no password or client secret is ever stored.

**Spotify's requirements:** controlling playback through Spotify's API needs **Spotify Premium**. Since February 2026, a development-mode Spotify app needs its owner to have Premium and can be used by up to 5 accounts you list under *User Management*.

**Where does the sound come from?** Rustify is a Spotify Connect controller: audio plays through the Spotify app on the device you pick (this PC, your phone, a speaker). Keep the Spotify app installed and signed in on the device you want to play on.

## Honest limitations

Rustify uses only Spotify's official Web API, so some things are outside its control:

- **Audio quality / Lossless:** the device's Spotify app streams and decodes the audio at whatever quality it is set to — including Spotify Lossless where your plan and market offer it. The API does not report the stream format, so Rustify shows no Hi-Fi/Lossless badge rather than a guess.
- **Ads:** Spotify only plays ads on Free accounts, and playback control requires Premium, so Rustify listeners don't hear Spotify ads. Rustify does not modify Spotify's apps or skip ads on Free accounts. Rustify itself contains no web content, ads or trackers, and Shield enforces that.
- **Lyrics** come from [LRCLIB](https://lrclib.net), an open community database, and are fetched only while a lyrics view is open. Spotify's own lyrics aren't available to independent apps: they come from an internal Spotify service that only Spotify's apps may use. If LRCLIB has no lyrics for a song, Rustify says so.
- **Free mode** plays only what Audius hosts: millions of full songs, mostly by independent artists. No free, legal service streams full mainstream songs, so imported songs that Audius doesn't have are listed as "not found" instead of being replaced by previews.
- **Importing:** YouTube, SoundCloud, Apple Music (playlists) and Amazon Music don't let apps read playlists, and Spotify only lets Rustify read playlist links when Premium is present. For those, export the playlist to a CSV file (Exportify for Spotify, TuneMyMusic or Soundiiz for the rest) and drop it onto Rustify — it matches every song. Song links from YouTube / SoundCloud and Apple Music albums work directly.
- **Word timing:** LRCLIB times whole lines, so the word-by-word sweep inside a line is an estimate.
- **Discord** needs a free Discord Application ID (Settings → Discord explains how).
- Spotify no longer gives independent apps recommendations, editorial playlists, artist top tracks or related artists, and the API can add to the queue but not reorder or remove from it. Rustify builds Home from your own listening instead.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Space | Play / pause |
| Ctrl → / Ctrl ← | Next / previous |
| Shift → / Shift ← | Seek |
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

```bash
# Windows (native)
cargo build --release

# Cross-compiling for Windows from Linux
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```

Run the tests with `cargo test`. `tools/mock_spotify.py` is a stand-in Spotify API used to exercise the UI without an account; *debug* builds read `RUSTIFY_API_BASE`, `RUSTIFY_ACCOUNTS_BASE` and `RUSTIFY_LYRICS_BASE` to point at it. Release builds always talk to Spotify.

## Credits

Created by **Trampis**, **Gvnx** and **Claude**.
Built with [egui](https://github.com/emilk/egui). Typeface [Inter](https://rsms.me/inter/) (SIL OFL, see `assets/`), icons [Phosphor](https://phosphoricons.com), lyrics by [LRCLIB](https://lrclib.net).

Rustify is an independent project that uses the Spotify Web API. It is not affiliated with, sponsored or endorsed by Spotify. Spotify is a trademark of Spotify AB.
