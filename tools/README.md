# Tools

| File | What it's for |
|---|---|
| `mock_spotify.py` | A stand-in Spotify Web API, accounts service and LRCLIB with made-up music. Lets you run and click through every screen without a Spotify account. Start it with `python3 tools/mock_spotify.py 8899`, then run a **debug** build with `RUSTIFY_API_BASE=http://127.0.0.1:8899/v1`, `RUSTIFY_ACCOUNTS_BASE=http://127.0.0.1:8899` and `RUSTIFY_LYRICS_BASE=http://127.0.0.1:8899`. Needs Pillow for cover images. |
| `make_logo.py` | Draws the Rustify logo and app icon: `python3 tools/make_logo.py assets` → `logo.png`, `icon.png`, `icon.ico`. Needs Pillow. |
| `strip_font_pua.py` | Removes the private-use glyphs from Inter so the Phosphor icons display correctly: `python3 tools/strip_font_pua.py assets`. Needs fonttools. Already applied to the fonts in `assets/`. |

How the Windows `.exe` was built (from Linux):

```bash
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/rustify.exe
```

On Windows itself, `cargo build --release` is enough.
