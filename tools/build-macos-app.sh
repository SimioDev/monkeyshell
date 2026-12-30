#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 3 ]; then
  echo "usage: $0 BINARY VERSION OUTPUT_DIR" >&2
  exit 2
fi

BINARY=$1
VERSION=${2#v}
OUT=$3
ROOT=$(cd "$(dirname "$0")/.." && pwd)
APP="$OUT/MonkeyShell.app"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/monkeyshell"
chmod 755 "$APP/Contents/MacOS/monkeyshell"
cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$ROOT/THIRD_PARTY.md" "$ROOT/assets/fonts/UbuntuFontLicence-1.0.txt" "$APP/Contents/Resources/"

ICONSET=$(mktemp -d)/monkeyshell.iconset
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$ROOT/assets/icons/hicolor/512x512/apps/monkeyshell.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$ROOT/assets/icons/hicolor/512x512/apps/monkeyshell.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/monkeyshell.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>MonkeyShell</string>
  <key>CFBundleDisplayName</key><string>MonkeyShell</string>
  <key>CFBundleIdentifier</key><string>io.github.simiodev.monkeyshell</string>
  <key>CFBundleExecutable</key><string>monkeyshell</string>
  <key>CFBundleIconFile</key><string>monkeyshell</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
echo "$APP"
