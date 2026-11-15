# nota

Bloc de notas minimalista, privado y translúcido escrito en Rust (`iced 0.14.0`), diseñado para Wayland (`niri` / CachyOS) con estética oscura inspirada en Strata (`tokyo-night`).

## Características (Fase 1)

- Ventana con fondo translúcido (opacidad configurable, `0.85` por defecto) y texto, menús y barra de estado 100% opacos.
- Apertura y guardado de archivos (`UTF-8`, `UTF-8 BOM` y respaldo automático `Windows-1252` / Latin-1) preservando los saltos de línea originales (`LF` / `CRLF`).
- Ajuste de línea activado, barra de estado con codificación, líneas, palabras y opacidad actual.
- Confirmación al cerrar, abrir o crear nuevo documento si hay cambios sin guardar en un archivo con nombre.
- Autoguardado con *debounce* de notas sin título en `~/.local/share/nota/borrador.txt` (se restaura al abrir sin argumentos y se borra al guardar con nombre).
- Apertura directa por CLI: `nota archivo.md`.

## Compilación

Requiere Rust estable (`rustc` / `cargo`) y `xdg-desktop-portal` para los diálogos de archivos:

```bash
cargo build --release
```

El binario optimizado se genera en `target/release/nota`. Para ejecutar tests y linter:

```bash
cargo test
cargo clippy -- -D warnings
```

## Configuración

Se crea automáticamente al iniciar si no existe en `~/.config/nota/config.toml` (o `$XDG_CONFIG_HOME/nota/config.toml`):

```toml
opacity = 0.85
font = "monospace"
font_size = 16.0
follow_external_theme = true
external_theme_path = ""

[colors]
background = "#1a1b26"
text = "#c0caf5"
accent = "#7aa2f7"
bar = "#16161e"
```

### Tema externo dinámico en vivo (`theme.toml`)

Cuando `follow_external_theme = true` (activado por defecto), `nota` vigila en tiempo real `~/.config/nota/theme.toml` (o la ruta configurada en `external_theme_path`) y aplica sus colores por encima sin reiniciar la app.

Si un script de wallpaper o plantilla (p. ej. Noctalia / Matugen) genera `~/.config/nota/theme.toml`, acepta tanto las claves nativas de `nota` como alias estilo Strata / Alacritty:

```toml
background = "#18120f"
foreground = "#ede0da" # o text = "#ede0da"
accent     = "#ffb68d"
bar        = "#140e0c" # opcional: si se omite, se deriva del fondo
```

También puedes activar/desactivar esta sincronización o cambiar la ruta desde **Archivo → Configuración...** (`Ctrl+,`).

## Atajos de teclado

| Atajo | Acción |
|---|---|
| `Ctrl+N` | Nuevo |
| `Ctrl+O` | Abrir |
| `Ctrl+S` | Guardar |
| `Ctrl+Shift+S` | Guardar como |
| `Ctrl+,` | Configuración visual (tema, opacidad, fuente y tamaño) |
| `Ctrl+Q` | Salir |
| `Ctrl+Z` | Deshacer |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Rehacer |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cortar / Copiar / Pegar |
| `Ctrl+A` | Seleccionar todo |
| `Esc` | Cerrar menú o cancelar modal |
