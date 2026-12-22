#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
#
# Builds the files of a release:
#   moritzedit-neo_<version>_<arch>.deb          for apt and PinkPkg
#   moritzedit-neo-<version>-linux-<cpu>.tar.gz  for ~/.local
#   SHA256SUMS
#
#   packaging/build.sh [OUTDIR]     (default: dist)
#
# Run `cargo fetch --locked` once beforehand; the build itself is offline.
set -eu
cd "$(dirname -- "$0")/.."
out=${1:-dist}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
cpu=$(uname -m)
id=de.madebymoritz.MoritzEditNeo

cargo build --offline --locked --release --bin mzneo >&2
bin=${CARGO_TARGET_DIR:-target}/release/mzneo
[ "$("$bin" --version)" = "MoritzEdit Neo $version" ] || {
    echo "build: $bin is not version $version" >&2
    exit 1
}

# The newest glibc symbol version the program uses is the libc6 it needs.
glibc=$(objdump -T "$bin" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -1)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# Debian package
deb=$work/deb
doc=$deb/usr/share/doc/moritzedit-neo
install -d -m755 "$deb"
install -Dm755 "$bin" "$deb/usr/bin/mzneo"
install -Dm644 packaging/$id.desktop "$deb/usr/share/applications/$id.desktop"
install -Dm644 assets/icons/moritzedit-neo.svg "$deb/usr/share/icons/hicolor/scalable/apps/moritzedit-neo.svg"
install -Dm644 packaging/mzneo.1 "$deb/usr/share/man/man1/mzneo.1"
gzip -9n "$deb/usr/share/man/man1/mzneo.1"
install -Dm644 CHANGELOG.md "$doc/CHANGELOG.md"
gzip -9n "$doc/CHANGELOG.md"
# What Debian calls the changelog has its own form; the real one is CHANGELOG.md.
printf 'moritzedit-neo (%s) stable; urgency=medium\n\n  * Release %s, see CHANGELOG.md.gz\n\n -- Moritz Eckhard Nickel <166907943+moritz-eckhard-nickel@users.noreply.github.com>  %s\n' \
    "$version" "$version" "$(date -R -u -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}")" |
    gzip -9n > "$doc/changelog.gz"
install -Dm644 MOL1.0.txt "$doc/copyright"
install -Dm644 README.md "$doc/README.md"
install -Dm644 THIRD-PARTY.md "$doc/THIRD-PARTY.md"
install -Dm644 THIRD-PARTY-LICENSES "$doc/THIRD-PARTY-LICENSES"
gzip -9n "$doc/THIRD-PARTY-LICENSES"
install -d -m755 "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: moritzedit-neo
Version: $version
Architecture: $arch
Section: editors
Priority: optional
Maintainer: Moritz Eckhard Nickel <166907943+moritz-eckhard-nickel@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1, libxkbcommon0, hicolor-icon-theme
Recommends: git, xdg-utils
Suggests: orbit-komet, speech-dispatcher
Homepage: https://github.com/MadeByMoritz/MoritzEdit-Neo
Description: graphical code editor of PinkStarOS
 MoritzEdit Neo is a code editor for Wayland, built like VS Code and drawn
 with the Orbit Kit of PinkStarOS: editor groups, multiple cursors, more
 than 100 languages, language servers, debugging, tasks, Git, the terminal
 Komet and the two-folder view of MoritzEdit. The user interface speaks
 German and English.
CONTROL
(cd "$deb" && find usr -type f | LC_ALL=C sort | xargs md5sum > DEBIAN/md5sums)
debfile=moritzedit-neo_${version}_${arch}.deb
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/$debfile" >&2

# Archive for an installation without root
name=moritzedit-neo-$version-linux-$cpu
tree=$work/$name
install -d -m755 "$tree"
install -m755 "$bin" packaging/archive/install.sh "$tree/"
install -m644 README.md THIRD-PARTY.md THIRD-PARTY-LICENSES MOL1.0.txt LICENSE.md \
    assets/icons/moritzedit-neo.svg packaging/$id.desktop "$tree/"
tar -C "$work" --owner=0 --group=0 --numeric-owner -czf "$out/$name.tar.gz" "$name"

(cd "$out" && sha256sum "$debfile" "$name.tar.gz" > SHA256SUMS)
echo "build: wrote $out/$debfile, $out/$name.tar.gz, $out/SHA256SUMS"
