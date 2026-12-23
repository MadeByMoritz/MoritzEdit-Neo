#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# Installiert MoritzEdit Neo für den aktuellen Benutzer
# (oder systemweit mit PREFIX=/usr/local und sudo).
set -eu
cd "$(dirname -- "$0")"
PREFIX=${PREFIX:-$HOME/.local}
install -Dm755 mzneo "$PREFIX/bin/mzneo"
install -Dm644 de.madebymoritz.MoritzEditNeo.desktop "$PREFIX/share/applications/de.madebymoritz.MoritzEditNeo.desktop"
install -Dm644 moritzedit-neo.svg "$PREFIX/share/icons/hicolor/scalable/apps/moritzedit-neo.svg"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
echo "MoritzEdit Neo installiert: $PREFIX/bin/mzneo"
