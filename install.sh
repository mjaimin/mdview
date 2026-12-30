#!/bin/sh
# Builds mdview and registers it for the current user (no root needed).
set -e
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/mdview "$HOME/.local/bin/mdview"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$apps"
sed "s|@BIN@|$HOME/.local/bin/mdview|" assets/mdview.desktop > "$apps/mdview.desktop"
update-desktop-database "$apps" 2>/dev/null || true
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true
echo "Installed. Right-click a .md file and choose Open With > mdview."
