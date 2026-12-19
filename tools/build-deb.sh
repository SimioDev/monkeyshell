#!/usr/bin/env bash
# Builds monkeyshell_<version>_amd64.deb from an already compiled release binary.
# Usage: tools/build-deb.sh [BINARY] [OUTDIR]
#   BINARY  defaults to target/release/monkeyshell
#   OUTDIR  defaults to the current directory
# Environment: VERSION overrides the version read from monkeyshell/Cargo.toml
#              (a leading "v" is stripped, "-rc1" becomes "~rc1").
# Needs only dpkg-deb, gzip, objdump (binutils) and coreutils. No cargo.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BINARY="${1:-$REPO_ROOT/target/release/monkeyshell}"
OUTDIR="${2:-$PWD}"

PRIORITY=15

die() { echo "build-deb: $*" >&2; exit 1; }

for tool in dpkg-deb gzip objdump install du sort; do
    command -v "$tool" >/dev/null 2>&1 || die "missing tool: $tool"
done
[[ -f "$BINARY" && -x "$BINARY" ]] || die "binary not found or not executable: $BINARY"

VERSION="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO_ROOT/monkeyshell/Cargo.toml" | head -n1)}"
VERSION="${VERSION#v}"
[[ -n "$VERSION" ]] || die "could not determine the version"
DEB_VERSION="${VERSION/-/\~}"
[[ "$DEB_VERSION" =~ ^[0-9][A-Za-z0-9.+~]*$ ]] || die "version not valid for dpkg: $DEB_VERSION"

IDENTITY="$(git -C "$REPO_ROOT" log -1 --format='%an <%ae>' 2>/dev/null || true)"
MAINTAINER="${MAINTAINER:-$IDENTITY}"
[[ -n "$MAINTAINER" ]] || die "no maintainer: set MAINTAINER or run inside the git checkout"

EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$REPO_ROOT" log -1 --format=%ct 2>/dev/null || date +%s)}"
RFC_DATE="$(date -u -d "@$EPOCH" '+%a, %d %b %Y %H:%M:%S +0000')"
YEAR="$(date -u -d "@$EPOCH" +%Y)"

GLIBC_MIN="$(objdump -T "$BINARY" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n1)"
[[ -n "$GLIBC_MIN" ]] || die "could not read the glibc symbol versions of $BINARY"

NAME="monkeyshell_${DEB_VERSION}_amd64"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
ROOT="$WORK/$NAME"
DOC="$ROOT/usr/share/doc/monkeyshell"
mkdir -p "$ROOT/DEBIAN" "$ROOT/usr/bin" "$ROOT/usr/share/applications" "$DOC"

install -m 0755 "$BINARY" "$ROOT/usr/bin/monkeyshell"

DESKTOP="$REPO_ROOT/assets/monkeyshell.desktop"
grep -q '^Exec=monkeyshell$' "$DESKTOP" || die "unexpected Exec line in $DESKTOP"
install -m 0644 "$DESKTOP" "$ROOT/usr/share/applications/monkeyshell.desktop"

for dir in "$REPO_ROOT"/assets/icons/hicolor/*/apps; do
    size="$(basename "$(dirname "$dir")")"
    install -D -m 0644 "$dir/monkeyshell.png" "$ROOT/usr/share/icons/hicolor/$size/apps/monkeyshell.png"
done

install -m 0644 "$REPO_ROOT/assets/fonts/UbuntuFontLicence-1.0.txt" "$DOC/UbuntuFontLicence-1.0.txt"
install -m 0644 "$REPO_ROOT/THIRD_PARTY.md" "$DOC/THIRD_PARTY.md"
install -m 0644 "$REPO_ROOT/monkeyshell_vt/vendor/NOTICE" "$DOC/NOTICE.alacritty_terminal"

MIT_BODY="$(sed -e 's/^$/./' -e 's/^/ /' "$REPO_ROOT/LICENSE-MIT")"
cat > "$DOC/copyright" <<COPYRIGHT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: monkeyshell
Upstream-Contact: $MAINTAINER
Source: https://github.com/SimioDev/monkeyshell

Files: *
Copyright: $YEAR Nestor F. Cabrera (SimioDev)
License: MIT or Apache-2.0

Files: monkeyshell_vt/src/vendored/*
Copyright: The Alacritty Project Contributors
License: Apache-2.0
Comment: alacritty_terminal 0.25.1, vendored unmodified. See NOTICE.alacritty_terminal.

Files: assets/fonts/UbuntuSans-*.ttf
Copyright: 2011, 2022, 2023 Canonical Ltd.
License: UFL-1.0
Comment: Embedded in the binary. Full text in UbuntuFontLicence-1.0.txt.

License: MIT
$MIT_BODY

License: Apache-2.0
 On Debian systems the full text of the Apache License, Version 2.0 can be
 found in /usr/share/common-licenses/Apache-2.0.

License: UFL-1.0
 Licensed under the Ubuntu Font Licence, Version 1.0. The full text is in
 /usr/share/doc/monkeyshell/UbuntuFontLicence-1.0.txt.

Comment: The Rust crates compiled into the binary are statically linked and
 are distributed under their own permissive licences (MIT, Apache-2.0, BSD,
 ISC, Zlib, Unicode); their licence texts are in the crates.io sources
 recorded in Cargo.lock of the upstream repository.
COPYRIGHT
chmod 0644 "$DOC/copyright"

gzip -9n -c > "$DOC/changelog.Debian.gz" <<CHANGELOG
monkeyshell ($DEB_VERSION) unstable; urgency=medium

  * Debian package of upstream release $VERSION, built from the release
    binary. Upstream changes: https://github.com/SimioDev/monkeyshell/blob/main/CHANGELOG.md

 -- $MAINTAINER  $RFC_DATE
CHANGELOG
chmod 0644 "$DOC/changelog.Debian.gz"

cat > "$ROOT/DEBIAN/postinst" <<POSTINST
#!/bin/sh
set -e
if [ "\$1" = configure ]; then
    update-alternatives --install /usr/bin/x-terminal-emulator x-terminal-emulator /usr/bin/monkeyshell $PRIORITY
fi
exit 0
POSTINST

cat > "$ROOT/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -e
case "$1" in
    remove|deconfigure)
        update-alternatives --remove x-terminal-emulator /usr/bin/monkeyshell
        ;;
esac
exit 0
PRERM
chmod 0755 "$ROOT/DEBIAN/postinst" "$ROOT/DEBIAN/prerm"

find "$ROOT" -type d -exec chmod 0755 {} +
find "$ROOT" -exec touch -h -d "@$EPOCH" {} +

SIZE_KB="$(du -sk --exclude=DEBIAN "$ROOT" | cut -f1)"

cat > "$ROOT/DEBIAN/control" <<CONTROL
Package: monkeyshell
Version: $DEB_VERSION
Architecture: amd64
Maintainer: $MAINTAINER
Installed-Size: $SIZE_KB
Depends: libc6 (>= $GLIBC_MIN), libgcc-s1, libwayland-client0, libxkbcommon0, libvulkan1
Recommends: mesa-vulkan-drivers, libegl1, libwayland-egl1, libxkbcommon-x11-0, libx11-6, libxcursor1, libxi6, fonts-jetbrains-mono | fonts-firacode
Section: utils
Priority: optional
Homepage: https://github.com/SimioDev/monkeyshell
Description: GPU-accelerated terminal emulator for Linux
 MonkeyShell is a terminal emulator drawn on wgpu: split panes with title
 bars, tabs, a command palette, a git diff view, plugins and an optional
 Claude panel that sends nothing until you ask. One process, no GTK.
 .
 It targets GNOME on Wayland and needs a Vulkan-capable GPU driver. It is
 registered as a low-priority x-terminal-emulator alternative and never
 becomes the default on its own.
CONTROL
chmod 0644 "$ROOT/DEBIAN/control"

mkdir -p "$OUTDIR"
dpkg-deb --root-owner-group -Zxz --build "$ROOT" "$OUTDIR/$NAME.deb" >/dev/null
( cd "$OUTDIR" && sha256sum "$NAME.deb" > "$NAME.deb.sha256" )
echo "$OUTDIR/$NAME.deb"
