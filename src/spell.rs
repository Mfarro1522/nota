//! Corrector ortográfico opcional: diccionario Hunspell del sistema y resaltado de palabras mal escritas.
//!
//! Está apagado por defecto. `F7` lo enciende y lo apaga, y no se guarda en la configuración.

use iced::advanced::text::highlighter::{Format, Highlighter};
use iced::{Color, Font, Theme};
use spellbook::Dictionary;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Máximo de sugerencias que se muestran en la barra de estado.
pub const MAX_SUGGESTIONS: usize = 3;

/// Paquete que se sugiere instalar cuando no hay diccionario de español.
pub const PACKAGE_HINT: &str = "hunspell-es_any";

/// Diccionario compartido entre el estado y el resaltador.
#[derive(Clone)]
pub struct SpellDict(pub Arc<Dictionary>);

impl fmt::Debug for SpellDict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpellDict")
    }
}

impl SpellDict {
    pub fn is_correct(&self, word: &str) -> bool {
        self.0.check(word)
    }

    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.0.suggest(word, &mut out);
        out.truncate(MAX_SUGGESTIONS);
        out
    }
}

/// Carpetas donde las distribuciones instalan diccionarios Hunspell.
fn dictionary_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(Path::new(&home).join(".local/share/hunspell"));
    }
    dirs.push(PathBuf::from("/usr/share/hunspell"));
    dirs.push(PathBuf::from("/usr/share/myspell/dicts"));
    dirs.push(PathBuf::from("/usr/share/myspell"));
    dirs
}

/// Variante regional del idioma del sistema (`es_PE.UTF-8` → `es_PE`), si es español.
fn locale_variant() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|value| !value.is_empty())
        .map(|value| value.split(['.', '@']).next().unwrap_or("").to_string())
        .filter(|variant| variant.starts_with("es"))
}

/// Elige el `.aff` de español: primero la variante del sistema, luego `es_ANY`, luego cualquier `es_*`.
fn pick_spanish_aff(candidates: &[PathBuf], preferred: Option<&str>) -> Option<PathBuf> {
    let stem_of = |path: &PathBuf| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
    };
    let find = |name: &str| {
        let name = name.to_ascii_lowercase();
        candidates
            .iter()
            .find(|p| stem_of(p).as_deref() == Some(name.as_str()))
            .cloned()
    };

    preferred
        .and_then(find)
        .or_else(|| find("es_ANY"))
        .or_else(|| find("es"))
        .or_else(|| {
            let mut spanish: Vec<&PathBuf> = candidates
                .iter()
                .filter(|p| stem_of(p).is_some_and(|s| s.starts_with("es_")))
                .collect();
            spanish.sort();
            spanish.first().map(|p| (*p).clone())
        })
}

/// Busca y carga un diccionario de español instalado. Es lento (cientos de ms): llámalo fuera del hilo de la interfaz.
pub fn load_spanish() -> Result<SpellDict, String> {
    let mut candidates = Vec::new();
    for dir in dictionary_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_aff = path.extension().is_some_and(|e| e == "aff");
            if is_aff && path.with_extension("dic").is_file() {
                candidates.push(path);
            }
        }
    }

    let aff_path = pick_spanish_aff(&candidates, locale_variant().as_deref()).ok_or_else(|| {
        format!("No hay diccionario de español: instala {PACKAGE_HINT}")
    })?;
    let dic_path = aff_path.with_extension("dic");

    let read = |path: &Path| {
        std::fs::read(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|err| format!("No se pudo leer {}: {err}", path.display()))
    };
    let aff = read(&aff_path)?;
    let dic = read(&dic_path)?;

    Dictionary::new(&aff, &dic)
        .map(|dict| SpellDict(Arc::new(dict)))
        .map_err(|err| format!("Diccionario no válido ({}): {err}", aff_path.display()))
}

/// Rangos en bytes de las palabras de una línea.
///
/// Una palabra es una racha de letras (incluye tildes, ñ y ü). Se saltan las que van pegadas a
/// números, rutas, correos o identificadores (`v2`, `foo_bar`, `a@b`, `src/app`), que no son prosa.
pub fn words(line: &str) -> Vec<Range<usize>> {
    let is_glue = |c: char| c.is_ascii_digit() || matches!(c, '_' | '@' | '/' | '\\' | '#');

    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut prev: Option<char> = None;
    let mut glued = false;

    for (idx, c) in line.char_indices() {
        if c.is_alphabetic() {
            if start.is_none() {
                start = Some(idx);
                glued = prev.is_some_and(is_glue);
            }
        } else if let Some(s) = start.take() {
            if !glued && !is_glue(c) {
                out.push(s..idx);
            }
        }
        prev = Some(c);
    }
    if let Some(s) = start {
        if !glued {
            out.push(s..line.len());
        }
    }
    out
}

/// Palabra que contiene la columna `byte_col` o que termina justo en ella.
pub fn word_at(line: &str, byte_col: usize) -> Option<Range<usize>> {
    words(line)
        .into_iter()
        .find(|r| r.start <= byte_col && byte_col <= r.end)
}

/// Ajustes del resaltador. Se comparan en cada layout, así que la igualdad es barata.
#[derive(Clone)]
pub struct SpellSettings {
    /// `None` = corrector apagado: no se resalta nada.
    pub dict: Option<SpellDict>,
    pub color: Color,
    /// Cambia cuando se reemplaza el texto entero; obliga a repintar todas las líneas.
    pub generation: u64,
}

impl PartialEq for SpellSettings {
    fn eq(&self, other: &Self) -> bool {
        let same_dict = match (&self.dict, &other.dict) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0),
            _ => false,
        };
        same_dict && self.color == other.color && self.generation == other.generation
    }
}

/// Resaltador de `text_editor` que pinta las palabras que el diccionario no reconoce.
pub struct SpellHighlighter {
    settings: SpellSettings,
    current_line: usize,
}

impl Highlighter for SpellHighlighter {
    type Settings = SpellSettings;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Color)>;

    fn new(settings: &Self::Settings) -> Self {
        Self {
            settings: settings.clone(),
            current_line: 0,
        }
    }

    fn update(&mut self, new_settings: &Self::Settings) {
        self.settings = new_settings.clone();
        self.current_line = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.current_line = self.current_line.min(line);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.current_line += 1;
        let Some(dict) = &self.settings.dict else {
            return Vec::new().into_iter();
        };
        let color = self.settings.color;
        words(line)
            .into_iter()
            .filter(|r| !dict.is_correct(&line[r.clone()]))
            .map(|r| (r, color))
            .collect::<Vec<_>>()
            .into_iter()
    }

    fn current_line(&self) -> usize {
        self.current_line
    }
}

/// Convierte el color de una palabra mal escrita en formato de texto del editor.
pub fn to_format(color: &Color, _theme: &Theme) -> Format<Font> {
    Format {
        color: Some(*color),
        font: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AFF: &str = "SET UTF-8\n";
    const DIC: &str = "4\nhola\nmundo\nañadir\ncorazón\n";

    fn tiny_dict() -> SpellDict {
        SpellDict(Arc::new(Dictionary::new(AFF, DIC).expect("diccionario de prueba")))
    }

    fn texts<'a>(line: &'a str, ranges: &[Range<usize>]) -> Vec<&'a str> {
        ranges.iter().map(|r| &line[r.clone()]).collect()
    }

    #[test]
    fn words_keep_accents_and_skip_code_like_tokens() {
        let line = "¡Hola, corazón! añadir v2 foo_bar src/app a@b ok";
        assert_eq!(
            texts(line, &words(line)),
            vec!["Hola", "corazón", "añadir", "ok"]
        );
    }

    #[test]
    fn word_at_uses_byte_columns() {
        let line = "año corazón";
        let col_inside = line.find("raz").unwrap();
        assert_eq!(&line[word_at(line, col_inside).unwrap()], "corazón");
        // Cursor justo después de la palabra.
        assert_eq!(&line[word_at(line, line.len()).unwrap()], "corazón");
        assert_eq!(&line[word_at(line, 0).unwrap()], "año");
    }

    #[test]
    fn highlighter_marks_only_unknown_words_when_enabled() {
        let red = Color::from_rgb(1.0, 0.0, 0.0);
        let line = "hola mundo corazon";

        let mut off = SpellHighlighter::new(&SpellSettings { dict: None, color: red, generation: 0 });
        assert_eq!(off.highlight_line(line).count(), 0);

        let mut on = SpellHighlighter::new(&SpellSettings {
            dict: Some(tiny_dict()),
            color: red,
            generation: 0,
        });
        let marked: Vec<_> = on.highlight_line(line).map(|(r, _)| &line[r]).collect();
        assert_eq!(marked, vec!["corazon"]);
        assert_eq!(on.current_line(), 1);

        on.update(&SpellSettings { dict: None, color: red, generation: 0 });
        assert_eq!(on.current_line(), 0, "cambiar ajustes vuelve a pintar desde arriba");
    }

    #[test]
    fn capitalized_words_are_accepted() {
        let dict = tiny_dict();
        assert!(dict.is_correct("Hola"));
        assert!(dict.is_correct("HOLA"));
        assert!(!dict.is_correct("Holaa"));
    }

    #[test]
    fn prefers_locale_variant_then_generic() {
        let c = |names: &[&str]| -> Vec<PathBuf> {
            names.iter().map(|n| PathBuf::from(format!("/d/{n}.aff"))).collect()
        };
        let files = c(&["en_US", "es_ES", "es_ANY", "es_PE"]);
        assert_eq!(
            pick_spanish_aff(&files, Some("es_PE")),
            Some(PathBuf::from("/d/es_PE.aff"))
        );
        assert_eq!(pick_spanish_aff(&files, None), Some(PathBuf::from("/d/es_ANY.aff")));
        assert_eq!(
            pick_spanish_aff(&c(&["en_US", "es_MX"]), Some("es_PE")),
            Some(PathBuf::from("/d/es_MX.aff"))
        );
        assert_eq!(pick_spanish_aff(&c(&["en_US"]), None), None);
    }

    /// Prueba con el diccionario real del sistema: `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore = "necesita hunspell-es instalado"]
    fn real_spanish_dictionary_loads_and_suggests_fast() {
        let t0 = std::time::Instant::now();
        let dict = load_spanish().expect("diccionario de español instalado");
        eprintln!("carga: {:?}", t0.elapsed());

        for ok in ["añadir", "corazón", "está", "Perú", "Hola", "haciendo", "rápidamente"] {
            assert!(dict.is_correct(ok), "{ok} debería ser correcta");
        }
        assert!(!dict.is_correct("corazon"));

        for bad in ["corazon", "aciendo", "qeu", "anticonstitucionalmnte", "aver"] {
            let t = std::time::Instant::now();
            let s = dict.suggestions(bad);
            eprintln!("{bad}: {s:?} en {:?}", t.elapsed());
        }
    }
}
