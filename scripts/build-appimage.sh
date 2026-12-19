#!/usr/bin/env bash
# Compila nota en release y lo empaqueta en target/appimage/nota-x86_64.AppImage.
# El binario solo enlaza libc: Vulkan, Wayland y xkbcommon se cargan del sistema en tiempo de ejecución.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/target/appimage"
APPDIR="$OUT/nota.AppDir"
TOOL="$ROOT/target/tools/appimagetool-x86_64.AppImage"
TOOL_URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"

cd "$ROOT"
cargo build --release --locked

if [[ ! -x "$TOOL" ]]; then
    echo "Descargando appimagetool..."
    mkdir -p "$(dirname "$TOOL")"
    curl -fL --retry 3 -o "$TOOL.part" "$TOOL_URL"
    chmod +x "$TOOL.part"
    mv "$TOOL.part" "$TOOL"
fi

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/scalable/apps"
install -m 755 target/release/nota "$APPDIR/usr/bin/nota"
install -m 644 packaging/nota.desktop "$APPDIR/nota.desktop"
install -m 644 packaging/nota.desktop "$APPDIR/usr/share/applications/nota.desktop"
install -m 644 packaging/nota.svg "$APPDIR/nota.svg"
install -m 644 packaging/nota.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/nota.svg"
# appimagetool exige un PNG en .DirIcon (miniatura del archivo en gestores de archivos).
if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w 256 -h 256 packaging/nota.svg -o "$APPDIR/.DirIcon"
elif command -v magick >/dev/null 2>&1; then
    magick -background none packaging/nota.svg -resize 256x256 "png:$APPDIR/.DirIcon"
else
    echo "Aviso: sin rsvg-convert ni magick, el AppImage no tendrá miniatura." >&2
fi

cat > "$APPDIR/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/nota" "$@"
APPRUN
chmod 755 "$APPDIR/AppRun"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
APPIMAGE="$OUT/nota-x86_64.AppImage"
ZSYNC_IN_CWD="$ROOT/$(basename "$APPIMAGE").zsync"
# --appimage-extract-and-run evita depender de FUSE para ejecutar la propia herramienta.
APPIMAGETOOL_ARGS=(--appimage-extract-and-run --no-appstream)
# Borra un .zsync antiguo para no confundirlo con el de esta compilación.
rm -f "$APPIMAGE.zsync" "$ZSYNC_IN_CWD"
if [[ -n "${UPDATE_INFORMATION:-}" ]]; then
    APPIMAGETOOL_ARGS+=(-u "$UPDATE_INFORMATION")
fi

ARCH=x86_64 VERSION="$VERSION" "$TOOL" "${APPIMAGETOOL_ARGS[@]}" \
    "$APPDIR" "$APPIMAGE"

if [[ -n "${UPDATE_INFORMATION:-}" ]]; then
    # appimagetool genera el .zsync en el directorio actual, no junto al AppImage.
    if [[ ! -f "$APPIMAGE.zsync" && -f "$ZSYNC_IN_CWD" ]]; then
        mv "$ZSYNC_IN_CWD" "$APPIMAGE.zsync"
    fi
    if [[ ! -f "$APPIMAGE.zsync" ]]; then
        echo "Error: appimagetool no generó $APPIMAGE.zsync con UPDATE_INFORMATION='$UPDATE_INFORMATION'." >&2
        exit 1
    fi
    ls -lh "$APPIMAGE" "$APPIMAGE.zsync"
else
    ls -lh "$APPIMAGE"
fi
