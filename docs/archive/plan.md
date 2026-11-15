# Proyecto: bloc de notas en Rust, liviano, privado y estético

## Contexto
Quiero reemplazar FeatherPad en mi uso diario. Uso el bloc de notas para escribir
borradores y mensajes, editar archivos de texto simples y, sobre todo, editar .md.
NO es un editor de código. Mi sistema es CachyOS Linux con niri (compositor Wayland).

La estética toma como referencia mi gestor de archivos Strata: ventana oscura con
fondo translúcido y opacidad ajustable, texto opaco y nítido encima, bordes
redondeados suaves y un look minimalista. La mayor parte de la ventana debe ser texto.

## Stack obligatorio
- Rust (edición 2021 o superior), con la última versión estable de `iced` y su widget `text_editor`.
  La API de iced cambia mucho entre versiones: verifica cada función en docs.rs
  para la versión que pongas en Cargo.toml. No inventes APIs.
- `iced_aw` (widget menu) o una barra de menús propia, porque iced no trae una nativa.
- `rfd` con el backend xdg-portal para los diálogos de abrir y guardar.
- `encoding_rs` para leer archivos que no sean UTF-8.
- `serde` + `toml` para la configuración.
- Ninguna dependencia de red: nada de reqwest, hyper ni telemetría.
- Profile release: lto = true, strip = true, panic = "abort", codegen-units = 1, opt-level = 3.

## Diseño de la ventana
┌──────────────────────────────────────────┐
│ Archivo  Editar  Ver  Buscar  Ayuda      │  barra de menús delgada
├──────────────────────────────────────────┤
│                                          │
│            área de texto                 │  casi todo el espacio
│                                          │
├──────────────────────────────────────────┤
│ UTF-8 · Líneas: 12 · Palabras: 240 · 85% │  barra de estado mínima
└──────────────────────────────────────────┘
Sin barra de iconos.

## Transparencia (importante)
La ventana se crea con transparencia (transparent: true en la configuración de ventana)
y el fondo se pinta con un color RGBA cuyo alfa sale de la configuración. El texto,
los menús y la barra de estado siempre son opacos. NO uses la opacidad del compositor,
porque vuelve transparente también el texto.

## ALCANCE DE ESTA TAREA: SOLO LA FASE 1
Implementa únicamente esto y detente:

1. Ventana translúcida con el texto opaco encima. La opacidad del fondo viene de la
   config (por defecto 0.85).
2. Menú Archivo: Nuevo, Abrir, Guardar, Guardar como, Salir.
3. Menú Editar: Deshacer, Rehacer, Cortar, Copiar, Pegar, Seleccionar todo.
4. Atajos: Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+Q, Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z, Ctrl+A.
5. Ajuste de línea activado.
6. Barra de estado: codificación, número de líneas, palabras y opacidad actual.
7. Título de la ventana: "nombre-archivo — nota", con un * si hay cambios sin guardar.
8. Si intentas cerrar con cambios sin guardar en un archivo con nombre, pide confirmación.
9. Guardado automático de notas sin título: cada pocos segundos (con debounce)
   el contenido se guarda en ~/.local/share/nota/borrador.txt. Al abrir la app sin
   argumentos, se restaura ese borrador. Si guardas la nota con nombre, el borrador
   se borra.
10. Abrir un archivo pasado como argumento: `nota archivo.md`.
11. Config en ~/.config/nota/config.toml, que se crea con valores por defecto si no
    existe: opacidad, fuente, tamaño de fuente y colores del tema (fondo, texto,
    acento, barra).
12. Lectura de archivos: detecta UTF-8 (con o sin BOM) y, si falla, usa Latin-1/Windows-1252
    como respaldo. Respeta los saltos de línea originales (LF/CRLF) al guardar.

## Fuera de alcance (NO lo implementes ahora)
Pestañas, buscar y reemplazar, archivos recientes, menú Ver funcional, resaltado de
Markdown, vista previa, empaquetado. Los menús Ver, Buscar y Ayuda pueden aparecer
vacíos o deshabilitados.

## Calidad del código
- Arquitectura de iced clara: State, Message, update, view. Separa en módulos:
  main.rs, app.rs, config.rs, files.rs (lectura/escritura/encoding), theme.rs, autosave.rs.
- Nada de unwrap() en I/O: los errores se muestran en la barra de estado.
- Tests unitarios para la detección de encoding, la preservación de LF/CRLF y el
  parseo de la config.
- Debe compilar sin warnings con `cargo clippy -- -D warnings`.

## Entregables
1. El proyecto completo.
2. Un README breve: cómo compilar, ubicación de la config y atajos.
3. Al final, un reporte con:
   - qué quedó hecho y qué no, con honestidad
   - versión de iced usada y cualquier API dudosa que no pudiste verificar
   - tamaño del binario release (`ls -lh target/release/nota`)
   - problemas conocidos
