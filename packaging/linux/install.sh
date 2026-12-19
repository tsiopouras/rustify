#!/bin/sh
# Installs Rustify for your user (no root): the app, its icon and a menu entry.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
install -m 755 "$here/rustify" "$HOME/.local/bin/rustify"
install -m 644 "$here/rustify.png" "$HOME/.local/share/icons/hicolor/256x256/apps/rustify.png"
sed "s|^Exec=rustify|Exec=$HOME/.local/bin/rustify|" "$here/rustify.desktop" > "$HOME/.local/share/applications/rustify.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$HOME/.local/share/applications" || true
echo "Rustify is installed. Open it from your app menu, or run: $HOME/.local/bin/rustify"
