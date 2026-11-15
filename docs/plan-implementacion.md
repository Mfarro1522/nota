# Plan de Implementación — `nota` (Fase 1, Revisado)

Basado en el plan general archivado en [docs/archive/plan.md](file:///home/mauricio/Documentos/vive/experimentos/test/agy/rustnotes/docs/archive/plan.md).

---

## 1. Objetivo y Alcance (Solo Fase 1)

Construir la Fase 1 de **`nota`**, un bloc de notas minimalista en Rust para CachyOS Linux (Wayland / `niri`), con ventana translúcida, texto/controles opacos y estética oscura inspirada en Strata (`tokyo-night`, bordes suaves, protagonismo total del texto).

### Incluido en Fase 1
1. Ventana con transparencia habilitada (`transparent: true`), fondo RGBA con alfa configurable (`0.85` por defecto) y texto, menús, desplegables y barra de estado 100% opacos.
2. Barra de menús delgada propia (sin barra de iconos): **Archivo**, **Editar**, **Ver** (deshabilitado), **Buscar** (deshabilitado), **Ayuda** (deshabilitado).
3. Menú **Archivo**: Nuevo, Abrir, Guardar, Guardar como, Salir.
4. Menú **Editar**: Deshacer, Rehacer, Cortar, Copiar, Pegar, Seleccionar todo.
5. Atajos completos (con el editor enfocado y sin foco), detallados en la Sección 5.
6. Ajuste de línea (`word wrapping`) activado en el editor.
7. Barra de estado mínima: codificación detectada, conteo de líneas, conteo de palabras, opacidad actual y mensajes de error/estado de I/O.
8. Título de ventana dinámico: `nombre-archivo — nota` (con `*` cuando haya cambios sin guardar).
9. Confirmación al **Cerrar / Salir**, **Nuevo** o **Abrir** si hay cambios sin guardar en un archivo con nombre (`Guardar` / `Descartar` / `Cancelar`).
10. Autoguardado con *debounce* (2 s) de notas sin título en `~/.local/share/nota/borrador.txt`, restauración al abrir sin argumentos y borrado del borrador al guardar con nombre.
11. Apertura por argumento CLI (`nota archivo.md`): si el archivo existe se carga; si aún no existe en disco, se abre un buffer vacío asociado a esa ruta listo para crearse al guardar.
12. Configuración en `~/.config/nota/config.toml` generada automáticamente con valores por defecto (`opacity`, `font`, `font_size`, colores del tema).
13. Lectura con detección UTF-8 (con/sin BOM) y respaldo Latin-1 / Windows-1252 (`encoding_rs`), preservando los saltos de línea originales (`LF` / `CRLF`) al guardar.

### Fuera de alcance
Pestañas, buscar y reemplazar, archivos recientes, menú Ver funcional, resaltado de Markdown, vista previa y empaquetado.

---

## 2. Prerrequisitos del Entorno (CachyOS)

Ya están instalados en el sistema: `gcc`, `base-devel`, `wayland`, `vulkan-icd-loader`, `libxkbcommon`, `xdg-desktop-portal`, `xdg-desktop-portal-gtk` y `xdg-desktop-portal-gnome`.

Falta únicamente la toolchain de Rust. Comandos para instalarla:
```bash
sudo pacman -S --needed rustup
rustup default stable
rustc --version && cargo --version && cargo clippy --version
```

---

## 3. Stack Técnico y `Cargo.toml`

Para evitar riesgos de API y estilos en `iced 0.14.0`:
- **Barra de menús propia en `iced` puro** (en lugar de `iced_aw`): garantiza superficies desplegables 100% opacas, estilo exacto `tokyo-night`/Strata, atajos alineados a la derecha, cierre al hacer clic fuera y menor peso binario.
- **Pila propia de Deshacer/Rehacer** en el estado de la aplicación: garantiza que `Ctrl+Z`, `Ctrl+Y`, `Ctrl+Shift+Z` y el menú **Editar** funcionen siempre de forma determinista sin depender de las limitaciones conocidas de `text_editor` en `iced 0.14.0`.

```toml
[package]
name = "nota"
version = "0.1.0"
edition = "2021"

[dependencies]
iced = { version = "0.14.0", features = ["tokio"] }
rfd = "0.17"
encoding_rs = "0.8"
serde = { version = "1", features = ["derive"] }
toml = "0.8"

[profile.release]
lto = true
strip = true
panic = "abort"
codegen-units = 1
opt-level = 3
```

*Cero dependencias de red ni telemetría.*

---

## 4. Arquitectura de Módulos

```text
src/
├── main.rs      # Parsing de CLI (`nota archivo.md`), carga de Config y arranque de iced::application
├── app.rs       # NotaState, Message, update(), view(), subscription(), pila Undo/Redo, menús y modal de confirmación
├── config.rs    # Lectura/creación de ~/.config/nota/config.toml, Config/ThemeColors, defaults y clamping
├── files.rs     # Lectura/escritura sin unwrap(), detección UTF-8/BOM/Windows-1252 y preservación LF/CRLF
├── theme.rs     # Paleta Strata (tokyo-night), fondo RGBA translúcido y widgets/menús opacos
└── autosave.rs  # Gestión de ~/.local/share/nota/borrador.txt (cargar, guardar, borrar)
```

### Detalle clave por módulo

#### `src/config.rs`
- Usa `$XDG_CONFIG_HOME/nota/config.toml` con fallback a `$HOME/.config/nota/config.toml`.
- Crea el archivo con valores por defecto si no existe:
  ```toml
  opacity = 0.85
  font = "monospace"
  font_size = 16.0

  [colors]
  background = "#1a1b26"
  text = "#c0caf5"
  accent = "#7aa2f7"
  bar = "#16161e"
  ```
- Si el TOML existente está corrupto, usa los defaults en memoria y muestra un aviso en la barra de estado sin sobrescribir el archivo del usuario.
- Aplica `opacity.clamp(0.15, 1.0)` y `font_size.clamp(8.0, 48.0)`.

#### `src/theme.rs`
- Fondo principal: `colors.background` con `a = config.opacity`.
- Barra de menús, desplegables, barra de estado, modal y texto: `a = 1.0` (siempre opacos).
- `text_editor`: contenedor interno transparente para no duplicar la opacidad del fondo, texto opaco, selección y cursor en `colors.accent`.

#### `src/files.rs`
- `load_file(path)`:
  1. Lee bytes sin `unwrap()`.
  2. Detecta BOM UTF-8 (`0xEF, 0xBB, 0xBF`) -> `Utf8Bom`.
  3. Intenta UTF-8 estricto -> `Utf8`.
  4. Respaldo `encoding_rs::WINDOWS_1252.decode_without_bom_handling(&bytes)` -> `Windows1252`.
  5. Detecta salto de línea original (`\r\n` -> `LineEnding::Crlf`, si no `LineEnding::Lf`) antes de normalizar a `\n` para `text_editor`.
- `save_file(path, text, line_ending, encoding)`:
  - Restaura `\r\n` si `line_ending == Crlf` (evitando duplicar `\r\r\n`).
  - Preserva BOM si `encoding == Utf8Bom` y codifica en UTF-8 o Windows-1252 según corresponda.
  - Devuelve `Result<(), String>` para reportar fallos en la barra de estado.

#### `src/autosave.rs`
- Ruta: `$XDG_DATA_HOME/nota/borrador.txt` con fallback a `$HOME/.local/share/nota/borrador.txt`.
- Solo actúa sobre notas sin título (`current_path.is_none()`).
- Debounce de 2 s mediante `Task::perform(tokio::time::sleep(...))` y contador `draft_revision: u64`.
- Al iniciar sin CLI y existir `borrador.txt`, restaura el texto. Al guardar con nombre, borra `borrador.txt`.

#### `src/app.rs`
- **Menú propio con `stack!`**:
  - Barra superior delgada con `Archivo`, `Editar`, `Ver` (deshabilitado), `Buscar` (deshabilitado), `Ayuda` (deshabilitado).
  - Al abrir `Archivo` o `Editar`, un overlay opaco (envuelto en `mouse_area` transparente para cerrar al hacer clic fuera) muestra las opciones con su atajo a la derecha.
- **Pila Undo / Redo propia**:
  - Guarda instantáneas de texto (`undo_stack: Vec<String>`, `redo_stack: Vec<String>`, tope acotado p. ej. 200 estados) al aplicar cambios reales sobre el buffer, agrupando pulsaciones de texto continuas dentro de una ventana corta (p. ej. 500 ms) para que `Ctrl+Z` deshaga palabras/frases cómodamente en lugar de carácter por carácter, y limpiando `redo_stack` ante nuevas ediciones.
  - Al deshacer/rehacer, actualiza `text_editor::Content::with_text(...)` y conserva/posiciona el cursor de forma segura, actualizando `is_dirty`, `line_count` y `word_count`.
- **Confirmación de cambios sin guardar (`PendingAction`)**:
  - `PendingAction`: `CloseWindow(window::Id)`, `ExitApp`, `NewFile`, `OpenFile`.
  - Si `current_path.is_some() && is_dirty`, muestra modal opaco centrado: **Guardar**, **Descartar**, **Cancelar**.
- **Cierre seguro**: `exit_on_close_request: false` + `window::close_requests()`.
- **Diálogos nativos**: `rfd::AsyncFileDialog` ejecutado en `Task::perform` (no bloqueante).

---

## 5. Mapa Completo de Atajos de Teclado

Se interceptan en **dos niveles** para que funcionen siempre:
1. `.key_binding(...)` dentro de `text_editor` cuando el editor tiene el foco.
2. `keyboard::listen()` en `subscription()` cuando el foco está fuera del editor (p. ej., tras pulsar en un menú).

| Atajo | Acción | Manejo |
|---|---|---|
| `Ctrl+N` | Archivo -> Nuevo | Interceptado globalmente + `.key_binding` |
| `Ctrl+O` | Archivo -> Abrir | Interceptado globalmente + `.key_binding` |
| `Ctrl+S` | Archivo -> Guardar | Interceptado globalmente + `.key_binding` |
| `Ctrl+Shift+S` | Archivo -> Guardar como | Interceptado globalmente + `.key_binding` |
| `Ctrl+Q` | Archivo -> Salir | Interceptado globalmente + `.key_binding` |
| `Ctrl+Z` | Editar -> Deshacer | Interceptado a pila `UndoStack` propia |
| `Ctrl+Y` / `Ctrl+Shift+Z` | Editar -> Rehacer | Interceptado a pila `UndoStack` propia |
| `Ctrl+A` | Editar -> Seleccionar todo | `Action::SelectAll` (nativo + menú/global) |
| `Ctrl+C` | Editar -> Copiar | `content.copy()` -> `clipboard::write` (nativo + menú) |
| `Ctrl+X` | Editar -> Cortar | `content.copy()` -> `clipboard::write` + borrado de selección + `UndoStack` |
| `Ctrl+V` | Editar -> Pegar | `clipboard::read` -> `Edit::Paste` + `UndoStack` |
| `Ctrl+Flechas`, `Home`/`End`, `Ctrl+Home`/`Ctrl+End`, `Shift+Flechas`, `Ctrl+Backspace`, `Ctrl+Delete` | Navegación y selección estándar | Delegado a `text_editor::Binding::from_key_press` |
| `Esc` | Cerrar menú desplegable o cancelar modal | Interceptado globalmente |

---

## 6. Pruebas, Calidad y Entregables

1. **Tests unitarios (`cargo test`)**:
   - `files.rs`: UTF-8 sin BOM, UTF-8 con BOM, fallback Windows-1252/Latin-1, detección y preservación de `LF` y `CRLF`.
   - `config.rs`: parseo TOML completo, parcial (defaults) y corrupto sin pánico, más clamping de `opacity` y `font_size`.
   - `autosave.rs` / `undo`: ciclo guardar/cargar/borrar borrador en ruta temporal y flujo push/undo/redo.
2. **Calidad estática**:
   - `cargo clippy -- -D warnings` sin warnings.
   - Sin `unwrap()` en I/O (errores mostrados en la barra de estado).
3. **Build release**:
   - `cargo build --release` y medición con `ls -lh target/release/nota`.
4. **Documentación y reporte final**:
   - `README.md` breve (compilación, ubicación de config/borrador y atajos).
   - Reporte final con versión exacta de `iced`, decisiones/APIs verificadas, tamaño del binario y problemas conocidos.
