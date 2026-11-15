#!/usr/bin/env bash
# Mantiene el tema de nota sincronizado con la paleta de Noctalia, igual que Strata y Alacritty.
#
# Registra una plantilla de usuario en ~/.config/noctalia/templates.toml que escribe
# ~/.config/nota/theme.toml cada vez que cambia el wallpaper o el modo claro/oscuro.
# nota vigila ese archivo y aplica los colores sin reiniciar, así que no hace falta post_hook.
#
# Es idempotente: si la plantilla ya está registrada, solo actualiza el archivo de plantilla.
# No depende de la carpeta del proyecto: install.sh lo copia como ~/.local/bin/nota-sync-theme.
# Uso: nota-sync-theme   (o scripts/sync-theme-noctalia.sh)
set -euo pipefail

CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
NOCTALIA_DIR="$CONFIG_HOME/noctalia"
TEMPLATES_TOML="$NOCTALIA_DIR/templates.toml"
TEMPLATE_DST="$NOCTALIA_DIR/templates/nota-colors.toml"
THEME_OUT="$CONFIG_HOME/nota/theme.toml"
STRATA_COLORS="${XDG_STATE_HOME:-$HOME/.local/state}/omarchy/current/theme/colors.toml"
SECTION="[theme.templates.user.nota]"

if [[ ! -f "$TEMPLATES_TOML" ]]; then
    echo "No encuentro $TEMPLATES_TOML (¿está Noctalia configurado?)." >&2
    exit 1
fi

mkdir -p "$(dirname "$TEMPLATE_DST")" "$(dirname "$THEME_OUT")"
# Plantilla de Noctalia: surface -> fondo, on_surface -> texto, primary -> acento.
cat > "$TEMPLATE_DST" <<'TEMPLATE'
# Generado por Noctalia -> leído en vivo por nota (~/.config/nota/theme.toml)
background = "{{colors.surface.default.hex}}"
foreground = "{{colors.on_surface.default.hex}}"
accent     = "{{colors.primary.default.hex}}"
bar        = "{{colors.surface_container_lowest.default.hex}}"
TEMPLATE
echo "Plantilla: $TEMPLATE_DST"

if grep -qF "$SECTION" "$TEMPLATES_TOML"; then
    echo "La plantilla nota ya estaba registrada en $TEMPLATES_TOML"
else
    backup="$TEMPLATES_TOML.bak-nota-$(date +%Y%m%d-%H%M%S)"
    cp -p "$TEMPLATES_TOML" "$backup"
    cat >> "$TEMPLATES_TOML" <<TOML

# nota: escribe la paleta en theme.toml; nota lo vigila y se recolorea en vivo
$SECTION
input_path  = "$TEMPLATE_DST"
output_path = "$THEME_OUT"
TOML
    echo "Registrada en $TEMPLATES_TOML (copia previa: $backup)"
fi

# Generar ya el tema con la paleta actual, sin esperar al próximo cambio de wallpaper.
if command -v noctalia >/dev/null 2>&1; then
    timeout 15 noctalia msg templates-apply >/dev/null 2>&1 || true
    sleep 1
fi

if [[ -f "$THEME_OUT" ]] && grep -q '^background' "$THEME_OUT"; then
    echo "Tema listo: $THEME_OUT"
elif [[ -f "$STRATA_COLORS" ]]; then
    # Noctalia no lo generó todavía: arrancar con la paleta que ya usa Strata.
    {
        echo "# Copia inicial de la paleta de Strata; Noctalia lo sobrescribirá en el próximo cambio"
        grep -E '^(background|foreground|accent)[[:space:]]*=' "$STRATA_COLORS"
    } > "$THEME_OUT"
    echo "Tema inicial copiado de Strata: $THEME_OUT"
else
    echo "Aviso: aún no hay $THEME_OUT; se creará en el próximo cambio de paleta." >&2
fi
