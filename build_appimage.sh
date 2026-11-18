#!/usr/bin/env bash
set -euo pipefail

# Build UPHOLD Linux AppImage (run inside Ubuntu 22.04+ / Linux VM)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

echo "==> Installing system dependencies if missing..."
if command -v apt-get >/dev/null 2>&1; then
  sudo apt-get update
  sudo apt-get install -y \
    libasound2-dev libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev \
    libxcb-xfixes0-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig1-dev libssl-dev \
    pkg-config libayatana-appindicator3-dev libxdo-dev libwayland-dev \
    fuse libfuse2 curl file patchelf
fi

echo "==> Building uphold release binary..."
cargo build --release -p uphold-app --bin uphold

echo "==> Assembling AppDir..."
rm -rf AppDir
mkdir -p AppDir/usr/bin AppDir/usr/lib AppDir/usr/share/applications AppDir/usr/share/icons/hicolor/256x256/apps
cp target/release/uphold AppDir/usr/bin/uphold
chmod +x AppDir/usr/bin/uphold

if command -v convert >/dev/null 2>&1; then
  convert assets/brand/uphold-logo.png -resize 256x256 -background none -gravity center -extent 256x256 AppDir/usr/share/icons/hicolor/256x256/apps/uphold.png
  cp AppDir/usr/share/icons/hicolor/256x256/apps/uphold.png AppDir/uphold.png
else
  cp assets/brand/uphold-logo.png AppDir/uphold.png
  cp assets/brand/uphold-logo.png AppDir/usr/share/icons/hicolor/256x256/apps/uphold.png
fi

cat > AppDir/uphold.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=UPHOLD
Comment=Lossless Music Player
Exec=uphold
Icon=uphold
Categories=AudioVideo;Audio;Music;Player;
Terminal=false
EOF
cp AppDir/uphold.desktop AppDir/usr/share/applications/uphold.desktop

cat > AppDir/AppRun <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
export LD_LIBRARY_PATH="$HERE/usr/lib:${LD_LIBRARY_PATH:-}"
exec "$HERE/usr/bin/uphold" "$@"
EOF
chmod +x AppDir/AppRun

for lib in \
  libfribidi.so.0 \
  libayatana-appindicator3.so.1 \
  libxdo.so.3 \
  libxkbcommon.so.0 \
  libxkbcommon-x11.so.0 \
  libgtk-3.so.0; do
  FOUND="$(ldconfig -p | awk -v l="$lib" '$1 == l {print $NF; exit}')"
  if [ -n "$FOUND" ] && [ -f "$FOUND" ]; then
    cp -L "$FOUND" AppDir/usr/lib/
  fi
done

if [ ! -x ./appimagetool-x86_64.AppImage ]; then
  curl -fsSL https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage -o appimagetool-x86_64.AppImage
  chmod +x appimagetool-x86_64.AppImage
fi

ARCH=x86_64 ./appimagetool-x86_64.AppImage --appimage-extract-and-run AppDir UPHOLD-x86_64.AppImage
echo "==> Done! Created $SCRIPT_DIR/UPHOLD-x86_64.AppImage"
