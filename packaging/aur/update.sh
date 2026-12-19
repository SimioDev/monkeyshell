#!/usr/bin/env bash
# Usage: packaging/aur/update.sh vX.Y.Z
# Downloads the published .sha256 of the release tarball and rewrites the
# version and checksum in PKGBUILD and .SRCINFO. pkgrel goes back to 1.
# Review the diff, then copy both files into the AUR git checkout and push.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TAG="${1:-}"
[[ "$TAG" =~ ^v?[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Usage: $0 vX.Y.Z" >&2; exit 2; }
VER="${TAG#v}"
FILE="monkeyshell-v$VER-x86_64-linux.tar.gz"
URL="https://github.com/SimioDev/monkeyshell/releases/download/v$VER/$FILE.sha256"

LINE="$(curl -fsSL --max-time 30 "$URL")"
SUM="${LINE%% *}"
NAMED="${LINE##* }"
[[ "$SUM" =~ ^[0-9a-f]{64}$ ]] || { echo "Unexpected checksum file from $URL" >&2; exit 1; }
[[ "${NAMED#\*}" == "$FILE" ]] || { echo "Checksum file names '$NAMED', expected '$FILE'" >&2; exit 1; }

sed -i -E \
    -e "s/^pkgver=.*/pkgver=$VER/" \
    -e "s/^pkgrel=.*/pkgrel=1/" \
    -e "s/^sha256sums=.*/sha256sums=('$SUM')/" \
    "$HERE/PKGBUILD"

sed -i -E \
    -e "s/^(\tpkgver = ).*/\1$VER/" \
    -e "s/^(\tpkgrel = ).*/\11/" \
    -e "s#^(\tsource = monkeyshell-)[0-9.]+(-x86_64-linux\.tar\.gz::.*/download/v)[0-9.]+(/monkeyshell-v)[0-9.]+(-x86_64-linux\.tar\.gz)\$#\1$VER\2$VER\3$VER\4#" \
    -e "s/^(\tsha256sums = ).*/\1$SUM/" \
    "$HERE/.SRCINFO"

echo "Updated to $VER ($SUM). Check: git diff packaging/aur"
