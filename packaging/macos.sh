#!/usr/bin/env bash
# Builds a universal (Apple Silicon + Intel) UltraStarT.app inside dist/UltraStarT-<version>-macOS.dmg.
# Run on a Mac after:
#   cargo build --release --target aarch64-apple-darwin
#   cargo build --release --target x86_64-apple-darwin
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
VERSION="${VERSION//+/.}"
WORK="$(mktemp -d)"
APP="$WORK/UltraStarT.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" dist

lipo -create -output "$APP/Contents/MacOS/UltraStarT" \
  target/aarch64-apple-darwin/release/UltraStarT \
  target/x86_64-apple-darwin/release/UltraStarT

# icon
ICONSET="$WORK/UltraStarT.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/ultrastart-512.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d assets/ultrastart-512.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/UltraStarT.icns"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>UltraStarT</string>
  <key>CFBundleDisplayName</key><string>UltraStarT</string>
  <key>CFBundleIdentifier</key><string>io.github.asturtorque.ultrastart</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleExecutable</key><string>UltraStarT</string>
  <key>CFBundleIconFile</key><string>UltraStarT</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>UltraStarT usa el micrófono para comprobar si cantas las notas correctas.</string>
</dict>
</plist>
EOF

# ad-hoc signature so Apple Silicon lets it run (not notarised)
codesign --force --deep --sign - "$APP"

OUT="dist/UltraStarT-${VERSION}-macOS.dmg"
rm -f "$OUT"
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
mv "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "UltraStarT" -srcfolder "$STAGE" -ov -format UDZO "$OUT" >/dev/null
rm -rf "$WORK"
echo "$OUT"
