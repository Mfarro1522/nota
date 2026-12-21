# nota

Bloc de notas minimalista, privado y translúcido escrito en Rust (`iced 0.14.0`), diseñado para Wayland (`niri` / CachyOS) con estética oscura inspirada en Strata (`tokyo-night`).

## Características (Fase 1)

- Ventana con fondo translúcido (opacidad configurable, `0.85` por defecto) y texto, menús y barra de estado 100% opacos.
- Apertura y guardado de archivos (`UTF-8`, `UTF-8 BOM` y respaldo automático `Windows-1252` / Latin-1) preservando los saltos de línea originales (`LF` / `CRLF`).
- Ajuste de línea activado, barra de estado con codificación, líneas, palabras y opacidad actual.
- Detecta cambios comparando con el texto guardado: si deshaces hasta lo guardado, desaparece el `*` y no pregunta al salir.
- Confirmación al cerrar, abrir o crear nuevo documento si hay cambios sin guardar en un archivo con nombre.
- `Ctrl+N` sobre una nota sin título con texto pregunta antes de borrar el borrador (**Guardar como...** / **Descartar** / **Cancelar**).
- Si un archivo Windows-1252 recibe caracteres que no existen en esa codificación (p. ej. `🦀` o `→`), pregunta antes de guardarlo en UTF-8.
- Autoguardado con *debounce* de notas sin título en `~/.local/share/nota/borrador.txt` (se restaura al abrir sin argumentos y se borra al guardar esa nota con nombre).
- Apertura directa por CLI: `nota archivo.md`.
- Filtros para abrir y guardar TXT, LOG, Markdown, JSON/JSONC, HTML, CSS/SCSS, JavaScript/JSX, TypeScript/TSX, Python, Rust, Go, C/C++, Java, shell y Fish, YAML, TOML, XML/SVG, INI/CONF/CFG, CSV/TSV, SQL, Lua, `Dockerfile`, `Makefile`, `.env` y `.gitignore`. Los formatos con gramática se resaltan con la paleta del tema hasta 2 MiB y 20 000 líneas. El escritorio usa los tipos MIME registrados por nota.
- Puedes establecer `nota` como lector predeterminado para todos los formatos compatibles o por categoría (Texto y Markdown, Datos y config, Código, Web) desde **Archivo → Configuración...** (`Ctrl+,`). Actualiza `~/.config/mimeapps.list` conservando comentarios y aplicaciones previas (que se restauran al quitar `nota`), detecta lanzadores instalados con `scripts/install.sh` o Gear Lever y crea `~/.local/share/applications/nota.desktop` si aún no existe. También acepta URIs `file://` pasadas por gestores de archivos. Con `NOTA_CONFIG_DIR` definida, la gestión queda desactivada para no tocar las asociaciones reales del sistema.
- Los archivos Markdown (`.md` / `.markdown`) se abren en la vista formateada por defecto. Puedes cambiarlo en Configuración con **Formatear Markdown automáticamente**. El interruptor **Format** y `Ctrl+Shift+M` alternan entre las vistas conservando el cursor y el historial de deshacer.
- Corrector ortográfico opcional con `F7`: marca en rojo las palabras que no reconoce y, al poner el cursor sobre una, muestra hasta tres sugerencias en la barra de estado. Está apagado al abrir y no se guarda. Usa un diccionario Hunspell de español del sistema (`sudo pacman -S hunspell-es_any`, o la variante de tu país como `hunspell-es_pe`); si tu idioma es `es_XX`, prefiere esa variante.

## Compilación

Requiere Rust estable (`rustc` / `cargo`) y `xdg-desktop-portal` para los diálogos de archivos:

```bash
cargo build --release
```

El binario optimizado se genera en `target/release/nota`. Para ejecutar tests y linter:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

### Probar sin pisar la versión instalada (`NOTA_CONFIG_DIR`)

Si `NOTA_CONFIG_DIR` está definida, `config.toml`, `theme.toml` y `borrador.txt` se leen y escriben en ese directorio en lugar de `~/.config/nota` y `~/.local/share/nota`:

```bash
NOTA_CONFIG_DIR=/tmp/nota-prueba target/release/nota
```

`cargo run` y `cargo test` ya la apuntan a `target/nota-dev` (ver `.cargo/config.toml`), así que una versión en desarrollo nunca comparte config ni borrador con el AppImage instalado. Esa instancia tampoco sigue el tema de Noctalia; si lo quieres, pon `external_theme_path = "~/.config/nota/theme.toml"` en `target/nota-dev/config.toml`.

## AppImage e instalación

```bash
scripts/build-appimage.sh   # crea target/appimage/nota-x86_64.AppImage
scripts/install.sh          # compila, empaqueta e instala para tu usuario (sin sudo)
```

`install.sh` deja el AppImage en `~/AppImages/nota.AppImage` (la carpeta de Gear Lever), el lanzador en `~/.local/share/applications/nota.desktop`, el icono en `~/.local/share/icons/hicolor/scalable/apps/nota.svg` el enlace `~/.local/bin/nota` para abrir archivos desde la terminal y el comando `nota-sync-theme`; si Noctalia está configurado, también registra la plantilla de tema. Con `--no-build` instala el último AppImage construido. La primera vez descarga `appimagetool` en `target/tools/`.

### Releases y actualizaciones con Gear Lever

Descarga el AppImage desde la página de [Releases](https://github.com/Mfarro1522/nota/releases/latest) y ábrelo con Gear Lever para instalarlo y mantenerlo actualizado. El AppImage lleva embebida la información de actualización del repositorio, así que Gear Lever lo detecta como actualizable automáticamente; si no lo hace, añade como URL de actualización la del repositorio de GitHub (`Mfarro1522/nota`) con el patrón `nota-x86_64.AppImage`, o vuelve a abrirlo desde Gear Lever.

Para publicar una versión nueva:

```bash
scripts/release.sh X.Y.Z   # actualiza Cargo.toml y Cargo.lock, hace commit y crea el tag vX.Y.Z
git push origin HEAD vX.Y.Z # sube el commit y el tag; el CI compila y publica la release
```

El script no hace push: exige el árbol limpio y que el tag no exista, y al terminar indica el comando exacto para subir. El workflow de GitHub Actions compila el AppImage con la información de actualización y publica `nota-x86_64.AppImage` y `nota-x86_64.AppImage.zsync` junto al tag.

## Configuración

Se crea automáticamente al iniciar si no existe en `~/.config/nota/config.toml` (o `$XDG_CONFIG_HOME/nota/config.toml`):

```toml
opacity = 0.85
font = "monospace"
font_size = 16.0
follow_external_theme = true
external_theme_path = ""
auto_format_markdown = true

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

También lee archivos que no son TOML válido, con una clave por línea y el color sin comillas (`clave = #hex`, `clave: #hex` o `clave #hex`), como los de pywal o kitty:

```text
background = #18120f
foreground: #ede0da
color4 #ffb68d        # acento si no hay `accent`
```

### Sincronizar con Noctalia (como Strata y Alacritty)

Si instalaste `nota` con **Gear Lever** (sin ejecutar `scripts/install.sh`), no hace falta lanzar ningún script: abre **Archivo → Configuración...** (`Ctrl+,`), en la sección **Tema externo en vivo** pulsa **Conectar con Noctalia** y `nota` registra la plantilla por ti. El botón solo aparece cuando Noctalia está configurado pero la plantilla aún no está registrada; al pulsarlo se crea `~/.config/noctalia/templates/nota-colors.toml`, se añade `[theme.templates.user.nota]` al final de `~/.config/noctalia/config.toml` (formato actual de Noctalia; si solo existe el antiguo `templates.toml`, se usa ese) con una copia de seguridad previa `config.toml.bak-nota-<timestamp>` y se ejecuta `noctalia msg templates-apply` en segundo plano. No se modifica la configuración de Noctalia al arrancar: solo al pulsar el botón.

El estado se muestra en esa misma sección: «Conectado a Noctalia; aplicando paleta…», «Conectado a Noctalia · esperando paleta» o el error correspondiente. Con `NOTA_CONFIG_DIR` definida (instancia aislada de desarrollo) el botón no se ofrece, para no tocar la configuración real de Noctalia.

También puedes hacerlo desde la terminal (equivale al botón y es idempotente):

```bash
nota-sync-theme                  # instalado por scripts/install.sh
scripts/sync-theme-noctalia.sh   # lo mismo, desde el proyecto
```

El script registra la plantilla de la misma forma en `config.toml` (o `templates.toml` si es la única que existe), con copia de seguridad previa y sin duplicar la sección si ya estaba, y genera `~/.config/nota/theme.toml` al momento con `noctalia msg templates-apply`.

La sección añadida queda así (Noctalia reescribe `theme.toml` en cada cambio de wallpaper o de modo claro/oscuro):

```toml
[theme.templates.user.nota]
input_path = "$XDG_CONFIG_HOME/noctalia/templates/nota-colors.toml"
output_path = "$XDG_CONFIG_HOME/nota/theme.toml"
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
| `Ctrl+rueda` | Agrandar / achicar la fuente (solo en esta sesión) |
| `Ctrl+0` | Volver al tamaño de fuente normal |
| `F7` | Encender / apagar el corrector ortográfico (solo en esta sesión) |
| `Esc` | Cerrar menú o cancelar modal |
