#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# Baut MoritzEdit Neo und installiert es für den aktuellen Benutzer
# (oder systemweit mit PREFIX=/usr/local und sudo).
set -eu
cd "$(dirname -- "$0")"
PREFIX=${PREFIX:-$HOME/.local}
command -v cargo >/dev/null 2>&1 || { echo "cargo fehlt: https://rustup.rs" >&2; exit 1; }
cargo build --release --bin mzneo
install -Dm755 target/release/mzneo "$PREFIX/bin/mzneo"
install -Dm644 packaging/de.madebymoritz.MoritzEditNeo.desktop "$PREFIX/share/applications/de.madebymoritz.MoritzEditNeo.desktop"
install -Dm644 assets/icons/moritzedit-neo.svg "$PREFIX/share/icons/hicolor/scalable/apps/moritzedit-neo.svg"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
echo "MoritzEdit Neo installiert: $PREFIX/bin/mzneo"
