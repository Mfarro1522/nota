//! Selección de gramáticas y resaltado incremental con la paleta de nota.

use crate::spell::{SpellHighlighter, SpellSettings};
use crate::theme::Palette;
use iced::advanced::text::Highlighter;
use iced::Color;
use std::{ops::Range, path::Path, sync::LazyLock};
use two_face::re_exports::syntect::{
    easy::ScopeRangeIterator,
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_LINES: usize = 20_000;
const LINES_PER_CHECKPOINT: usize = 32;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_no_newlines);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Plain,
    Grammar(&'static str),
}

use Language::{Grammar, Plain};

type ExtensionGroup = (&'static str, &'static [(&'static [&'static str], Language)]);

pub const EXTENSION_GROUPS: &[ExtensionGroup] = &[
    (
        "Texto y documentos",
        &[
            (&["txt"], Plain),
            (&["log"], Grammar("log")),
            (&["md", "markdown"], Grammar("Markdown")),
        ],
    ),
    (
        "Código",
        &[
            (&["py"], Grammar("Python")),
            (&["rs"], Grammar("Rust")),
            (&["go"], Grammar("Go")),
            (&["c", "h"], Grammar("C")),
            (&["cpp", "cc", "hpp"], Grammar("C++")),
            (&["java"], Grammar("Java")),
            (&["sh", "bash", "zsh"], Grammar("Bourne Again Shell (bash)")),
            (&["fish"], Grammar("Fish")),
            (&["sql"], Grammar("SQL")),
            (&["lua"], Grammar("Lua")),
        ],
    ),
    (
        "Datos y configuración",
        &[
            (&["json", "jsonc"], Grammar("JSON")),
            (&["yaml", "yml"], Grammar("YAML")),
            (&["toml"], Grammar("TOML")),
            (&["xml"], Grammar("XML")),
            (&["ini", "conf", "cfg"], Grammar("INI")),
            (&["csv"], Grammar("Separated Values")),
            (&["tsv"], Grammar("Tab Separated Values")),
        ],
    ),
    (
        "Web",
        &[
            (&["html", "htm"], Grammar("HTML")),
            (&["svg"], Grammar("XML")),
            (&["css"], Grammar("CSS")),
            (&["scss"], Grammar("SCSS")),
            (&["js", "mjs", "cjs"], Grammar("JavaScript")),
            (&["ts"], Grammar("TypeScript")),
            (&["jsx", "tsx"], Grammar("TypeScriptReact")),
        ],
    ),
];

const SPECIAL_NAMES: &[(&str, Language)] = &[
    ("Dockerfile", Grammar("Dockerfile")),
    ("Makefile", Grammar("Makefile")),
    (".env", Grammar("DotENV")),
    (".gitignore", Grammar("Git Ignore")),
];

pub fn language_for_path(path: &Path) -> Option<Language> {
    if let Some(language) = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| {
            SPECIAL_NAMES.iter().find_map(|(candidate, language)| {
                name.eq_ignore_ascii_case(candidate).then_some(*language)
            })
        })
    {
        return Some(language);
    }

    let extension = path.extension()?.to_str()?;
    EXTENSION_GROUPS
        .iter()
        .flat_map(|(_, formats)| *formats)
        .find_map(|(extensions, language)| {
            extensions
                .iter()
                .any(|candidate| extension.eq_ignore_ascii_case(candidate))
                .then_some(*language)
        })
}

pub fn within_limits(bytes: usize, lines: usize) -> bool {
    bytes <= MAX_BYTES && lines <= MAX_LINES
}

#[derive(Clone, PartialEq)]
pub struct Settings {
    syntax: Option<(&'static str, SyntaxColors)>,
    spell: SpellSettings,
}

impl Settings {
    pub fn new(language: Option<Language>, palette: Palette, spell: SpellSettings) -> Self {
        let syntax = match language {
            Some(Grammar(name)) => Some((name, SyntaxColors::new(palette))),
            _ => None,
        };
        Self { syntax, spell }
    }
}

#[derive(Clone, Copy)]
enum Category {
    Comment,
    String,
    Literal,
    Keyword,
    Type,
    Function,
    Tag,
    Punctuation,
    Error,
}

static SCOPE_COLORS: LazyLock<Vec<(Scope, Category)>> = LazyLock::new(|| {
    use Category::*;
    [
        ("comment", Comment),
        ("punctuation.definition.comment", Comment),
        ("string", String),
        ("punctuation.definition.string", String),
        ("constant.numeric", Literal),
        ("constant.language", Literal),
        ("markup.warning", Literal),
        ("keyword.operator", Punctuation),
        ("keyword", Keyword),
        ("storage.type", Type),
        ("storage", Keyword),
        ("markup.heading", Keyword),
        ("markup.info", Keyword),
        ("entity.name.type", Type),
        ("support.type", Type),
        ("support.class", Type),
        ("entity.name.function", Function),
        ("support.function", Function),
        ("variable.function", Function),
        ("entity.name.tag", Tag),
        ("entity.other.attribute-name", Tag),
        ("meta.mapping.key", Tag),
        ("entity.section", Tag),
        ("variable.other.env", Tag),
        ("variable.parameter", Tag),
        ("punctuation", Punctuation),
        ("markup.error", Error),
    ]
    .into_iter()
    .map(|(prefix, category)| (prefix.parse().expect("ámbito de sintaxis válido"), category))
    .collect()
});

#[derive(Clone, Copy, PartialEq)]
struct SyntaxColors {
    comment: Color,
    string: Color,
    literal: Color,
    keyword: Color,
    kind: Color,
    function: Color,
    tag: Color,
    punctuation: Color,
    error: Color,
}

impl SyntaxColors {
    fn new(palette: Palette) -> Self {
        // Mantiene parte del color de texto del tema para conservar contraste en ambos fondos.
        let tint = |color: Color, amount: f32| {
            let text = palette.text_opaque;
            Color::from_rgb(
                text.r + (color.r - text.r) * amount,
                text.g + (color.g - text.g) * amount,
                text.b + (color.b - text.b) * amount,
            )
        };
        Self {
            comment: tint(palette.text_muted, 0.75),
            string: tint(Color::from_rgb8(0x64, 0xa9, 0x68), 0.60),
            literal: tint(Color::from_rgb8(0xcf, 0x7f, 0x47), 0.62),
            keyword: tint(palette.accent_opaque, 0.90),
            kind: tint(Color::from_rgb8(0x48, 0xae, 0xac), 0.60),
            function: tint(palette.accent_opaque, 0.42),
            tag: tint(Color::from_rgb8(0xad, 0x74, 0xc9), 0.61),
            punctuation: tint(palette.text_muted, 0.47),
            error: tint(palette.danger, 0.84),
        }
    }

    fn for_scope(&self, stack: &[Scope]) -> Option<Color> {
        let category = stack.iter().rev().find_map(|scope| {
            SCOPE_COLORS
                .iter()
                .find_map(|(prefix, category)| prefix.is_prefix_of(*scope).then_some(category))
        })?;
        Some(match category {
            Category::Comment => self.comment,
            Category::String => self.string,
            Category::Literal => self.literal,
            Category::Keyword => self.keyword,
            Category::Type => self.kind,
            Category::Function => self.function,
            Category::Tag => self.tag,
            Category::Punctuation => self.punctuation,
            Category::Error => self.error,
        })
    }
}

#[derive(Clone)]
struct ParserState {
    parser: ParseState,
    scopes: ScopeStack,
}

struct Syntax {
    colors: SyntaxColors,
    state: ParserState,
    checkpoints: Vec<ParserState>,
}

pub struct EditorHighlighter {
    syntax: Option<Syntax>,
    spell: SpellHighlighter,
}

impl Highlighter for EditorHighlighter {
    type Settings = Settings;
    type Highlight = Color;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Color)>;

    fn new(settings: &Settings) -> Self {
        let syntax = settings.syntax.and_then(|(name, colors)| {
            SYNTAXES.find_syntax_by_name(name).map(|grammar| Syntax {
                colors,
                state: ParserState {
                    parser: ParseState::new(grammar),
                    scopes: ScopeStack::new(),
                },
                checkpoints: Vec::new(),
            })
        });
        Self {
            syntax,
            spell: SpellHighlighter::new(&settings.spell),
        }
    }

    fn update(&mut self, settings: &Settings) {
        *self = Self::new(settings);
    }

    fn change_line(&mut self, line: usize) {
        if line >= self.current_line() {
            return;
        }

        let restart = if let Some(syntax) = &mut self.syntax {
            let checkpoint = line / LINES_PER_CHECKPOINT;
            syntax.state = syntax.checkpoints[checkpoint].clone();
            syntax.checkpoints.truncate(checkpoint);
            checkpoint * LINES_PER_CHECKPOINT
        } else {
            line
        };
        self.spell.change_line(restart);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let mut highlights = Vec::new();
        if let Some(syntax) = &mut self.syntax {
            // Guarda el estado anterior a cada bloque, incluidas cadenas y comentarios multilínea.
            if self
                .spell
                .current_line()
                .is_multiple_of(LINES_PER_CHECKPOINT)
            {
                syntax.checkpoints.push(syntax.state.clone());
            }
            let ops = syntax
                .state
                .parser
                .parse_line(line, &SYNTAXES)
                .unwrap_or_default();
            for (range, op) in ScopeRangeIterator::new(&ops, line) {
                let _ = syntax.state.scopes.apply(op);
                if !range.is_empty() {
                    if let Some(color) = syntax.colors.for_scope(&syntax.state.scopes.scopes) {
                        highlights.push((range, color));
                    }
                }
            }
        }

        // iced aplica los rangos en orden y el último color prevalece en cada cruce.
        highlights.extend(self.spell.highlight_line(line));
        highlights.into_iter()
    }

    fn current_line(&self) -> usize {
        self.spell.current_line()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, spell::SpellDict};
    use spellbook::Dictionary;
    use std::sync::Arc;

    #[test]
    fn maps_supported_extensions_and_exact_names_ignoring_case() {
        for (_, formats) in EXTENSION_GROUPS {
            for (extensions, language) in *formats {
                if let Grammar(name) = language {
                    assert!(SYNTAXES.find_syntax_by_name(name).is_some(), "{name}");
                }
                for extension in *extensions {
                    let file = format!("dir/documento.{}", extension.to_ascii_uppercase());
                    assert_eq!(
                        language_for_path(Path::new(&file)),
                        Some(*language),
                        "{file}"
                    );
                }
            }
        }
        for (file, name) in [
            ("DoCKERFile", "Dockerfile"),
            ("mAkEfIlE", "Makefile"),
            (".ENV", "DotENV"),
            (".GitIgnore", "Git Ignore"),
            ("ejemplo.JsoNC", "JSON"),
            ("archivo.JsX", "TypeScriptReact"),
            ("archivo.Ts", "TypeScript"),
            ("sitio.SVG", "XML"),
        ] {
            assert_eq!(
                language_for_path(&Path::new("dir").join(file)),
                Some(Grammar(name))
            );
            assert!(SYNTAXES.find_syntax_by_name(name).is_some(), "{name}");
        }
        for file in [
            "",
            "README",
            "archivo.xyz",
            "ejemplo.env",
            ".gitignore.bak",
            "x.Dockerfile",
        ] {
            assert_eq!(language_for_path(Path::new(file)), None, "{file}");
        }
    }

    #[test]
    fn caps_syntax_highlighting_by_bytes_and_lines() {
        assert!(within_limits(2 * 1024 * 1024, 20_000));
        assert!(!within_limits(2 * 1024 * 1024 + 1, 1));
        assert!(!within_limits(20_001, 20_001));
    }

    fn rust_settings(dict: Option<SpellDict>) -> Settings {
        let palette = Palette::from_effective(&Config::default(), None, None);
        Settings::new(
            Some(Grammar("Rust")),
            palette,
            SpellSettings {
                dict,
                color: palette.danger,
                generation: 0,
            },
        )
    }

    #[test]
    fn restores_multiline_scope_after_an_incremental_edit() {
        let settings = rust_settings(None);
        let mut highlighter = EditorHighlighter::new(&settings);
        let comment = SyntaxColors::new(Palette::from_effective(&Config::default(), None, None)).comment;
        highlighter.highlight_line("/* comentario");
        for _ in 1..2 * LINES_PER_CHECKPOINT {
            highlighter.highlight_line("sigue el comentario");
        }
        highlighter.highlight_line("*/");

        highlighter.change_line(LINES_PER_CHECKPOINT + 5);
        assert_eq!(highlighter.current_line(), LINES_PER_CHECKPOINT);
        assert_eq!(
            highlighter.highlight_line("edición").collect::<Vec<_>>(),
            vec![(0..8, comment)]
        );
        highlighter.highlight_line("*/");
        assert_eq!(highlighter.highlight_line("nombre").count(), 0);
    }

    #[test]
    fn spell_color_overlays_rust_syntax_only_when_enabled() {
        let dictionary = Dictionary::new("SET UTF-8\n", "1\nhola\n").unwrap();
        let settings = rust_settings(Some(SpellDict(Arc::new(dictionary))));
        let mut highlighter = EditorHighlighter::new(&settings);
        let line = "// hola corazon";
        let color_at = |highlighter: &mut EditorHighlighter, needle: &str| {
            let index = line.find(needle).unwrap();
            highlighter
                .highlight_line(line)
                .rev()
                .find_map(|(range, color)| range.contains(&index).then_some(color))
                .unwrap()
        };

        assert_eq!(color_at(&mut highlighter, "corazon"), settings.spell.color);
        assert_ne!(color_at(&mut highlighter, "hola"), settings.spell.color);
        highlighter.update(&rust_settings(None));
        assert_eq!(highlighter.current_line(), 0);
        assert_ne!(color_at(&mut highlighter, "corazon"), settings.spell.color);
    }
}
