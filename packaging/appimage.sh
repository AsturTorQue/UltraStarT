#!/usr/bin/env bash
# Builds UltraStarT-<version>-Linux-<arch>.AppImage in dist/.
# Usage: packaging/appimage.sh [path/to/UltraStarT]   (default: target/release/UltraStarT)
set -euo pipefail
cd "$(dirname "$0")/.."
BIN="${1:-target/release/UltraStarT}"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
VERSION="${VERSION//+/.}"
ARCH="${ARCH:-x86_64}"
WORK="$(mktemp -d)"
APPDIR="$WORK/UltraStarT.AppDir"

mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps" dist
install -m755 "$BIN" "$APPDIR/usr/bin/UltraStarT"
for s in 32 64 128 256 512; do
  mkdir -p "$APPDIR/usr/share/icons/hicolor/${s}x${s}/apps"
  cp "assets/ultrastart-$s.png" "$APPDIR/usr/share/icons/hicolor/${s}x${s}/apps/ultrastart.png"
done
cp assets/ultrastart-256.png "$APPDIR/ultrastart.png"
cp assets/ultrastart-256.png "$APPDIR/.DirIcon"

cat > "$APPDIR/ultrastart.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=UltraStarT
GenericName=Karaoke song maker
GenericName[es]=Creador de canciones de karaoke
Comment=Create UltraStar karaoke songs from any audio
Comment[es]=Crea canciones de karaoke UltraStar a partir de cualquier audio
Exec=UltraStarT %f
Icon=ultrastart
StartupWMClass=ultrastart
Terminal=false
Categories=AudioVideo;Audio;Music;
Keywords=karaoke;ultrastar;lyrics;pitch;
EOF
cp "$APPDIR/ultrastart.desktop" "$APPDIR/usr/share/applications/"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/UltraStarT" "$@"
EOF
chmod +x "$APPDIR/AppRun"

TOOL="${APPIMAGETOOL:-}"
if [ -z "$TOOL" ]; then
  TOOL="$WORK/appimagetool"
  curl -sSL --fail -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
  chmod +x "$TOOL"
fi
OUT="$PWD/dist/UltraStarT-${VERSION}-Linux-${ARCH}.AppImage"
ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream "$APPDIR" "$OUT"
rm -rf "$WORK"
echo "$OUT"
