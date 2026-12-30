#!/bin/sh
# Builds LingoBridge and adds it to the current user's application menu. No root needed.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"
install -Dm755 target/release/lingobridge "$bin/lingobridge"
install -Dm644 assets/lingobridge.png "$data/icons/hicolor/256x256/apps/lingobridge.png"
install -Dm644 assets/lingobridge.svg "$data/icons/hicolor/scalable/apps/lingobridge.svg"
mkdir -p "$data/applications"
# The full path, because menus do not always search ~/.local/bin.
sed "s|^Exec=.*|Exec=$bin/lingobridge|" packaging/lingobridge.desktop > "$data/applications/lingobridge.desktop"
echo "Installed. Look for LingoBridge in the application menu."
