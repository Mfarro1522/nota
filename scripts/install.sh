#!/usr/bin/env bash
# Instala el AppImage para el usuario actual (sin sudo):
#   ~/AppImages/nota.AppImage                          (carpeta que usa Gear Lever)
#   ~/.local/bin/nota                                  (enlace para usar `nota archivo.md`)
#   ~/.local/share/applications/nota.desktop           (lanzador)
#   ~/.local/share/icons/hicolor/scalable/apps/nota.svg
#   ~/.local/bin/nota-sync-theme                       (sincroniza el tema con Noctalia)
# Si Noctalia está configurado, además registra la plantilla de tema (idempotente).
# Uso: scripts/install.sh [--no-build]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILT="$ROOT/target/appimage/nota-x86_64.AppImage"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$HOME/AppImages"
TARGET="$APP_DIR/nota.AppImage"
BIN_LINK="$HOME/.local/bin/nota"
SYNC_BIN="$HOME/.local/bin/nota-sync-theme"
DESKTOP="$DATA_HOME/applications/nota.desktop"
ICON="$DATA_HOME/icons/hicolor/scalable/apps/nota.svg"

if [[ "${1:-}" != "--no-build" ]]; then
    "$ROOT/scripts/build-appimage.sh"
fi
[[ -f "$BUILT" ]] || { echo "No existe $BUILT; ejecuta scripts/build-appimage.sh" >&2; exit 1; }

mkdir -p "$APP_DIR" "$(dirname "$BIN_LINK")" "$(dirname "$DESKTOP")" "$(dirname "$ICON")"
install -m 755 "$BUILT" "$TARGET"
install -m 644 "$ROOT/packaging/nota.svg" "$ICON"

if [[ -e "$BIN_LINK" && ! -L "$BIN_LINK" ]]; then
    echo "Aviso: $BIN_LINK ya existe y no es un enlace; no lo toco." >&2
else
    ln -sfn "$TARGET" "$BIN_LINK"
fi

sed -e "s|^Exec=.*|Exec=$TARGET %f|" \
    -e "/^Exec=/a TryExec=$TARGET" \
    "$ROOT/packaging/nota.desktop" > "$DESKTOP"
chmod 644 "$DESKTOP"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$(dirname "$DESKTOP")" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$DATA_HOME/icons/hicolor" 2>/dev/null || true

install -m 755 "$ROOT/scripts/sync-theme-noctalia.sh" "$SYNC_BIN"

echo "Instalado: $TARGET"
echo "Lanzador:  $DESKTOP"
echo "Comando:   $BIN_LINK"
echo "Tema:      $SYNC_BIN"

if [[ -f "${XDG_CONFIG_HOME:-$HOME/.config}/noctalia/templates.toml" ]]; then
    "$SYNC_BIN"
fi
