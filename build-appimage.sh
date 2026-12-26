#!/usr/bin/env bash
# Builds dist/Dotflow-Maker-x86_64.AppImage
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

APP_ID=io.github.redbeard1083.DotflowMaker
OUT=dist/Dotflow-Maker-x86_64.AppImage

cargo build --release --locked
# a fresh, empty folder for each build so nothing old gets packed in
APPDIR="$(mktemp -d -p target appdir.XXXXXX)"
chmod 755 "$APPDIR"

if [ ! -x tools/appimagetool ]; then
  mkdir -p tools
  curl -fsSL -o tools/appimagetool \
    https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
  chmod +x tools/appimagetool
fi

mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
  "$APPDIR/usr/share/applications" "$APPDIR/usr/share/metainfo" dist
cp -f target/release/dotflow-maker "$APPDIR/usr/bin/dotflow-maker"
cp -f packaging/dotflow-maker.png "$APPDIR/$APP_ID.png"
cp -f packaging/dotflow-maker.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_ID.png"
cp -f "packaging/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"
cp -f "packaging/$APP_ID.desktop" "$APPDIR/usr/share/applications/$APP_ID.desktop"
cp -f "packaging/$APP_ID.metainfo.xml" "$APPDIR/usr/share/metainfo/$APP_ID.appdata.xml"
cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/dotflow-maker" "$@"
RUN
chmod +x "$APPDIR/AppRun"

ARCH=x86_64 ./tools/appimagetool --no-appstream "$APPDIR" "$OUT"
echo "Built $OUT"
