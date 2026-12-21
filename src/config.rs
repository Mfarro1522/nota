//! Carga, validación y creación por defecto de la configuración de `nota`.

use serde::{Deserialize, Serialize};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Colores configurables del tema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ThemeColors {
    pub background: String,
    pub text: String,
    pub accent: String,
    pub bar: String,
}

/// Tema predefinido seleccionable desde el panel de configuración.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePreset {
    pub name: &'static str,
    pub background: &'static str,
    pub text: &'static str,
    pub accent: &'static str,
    pub bar: &'static str,
}

impl ThemePreset {
    /// Convierte el preset en `ThemeColors`.
    pub fn to_colors(self) -> ThemeColors {
        ThemeColors {
            background: self.background.to_string(),
            text: self.text.to_string(),
            accent: self.accent.to_string(),
            bar: self.bar.to_string(),
        }
    }
}

/// Colección de temas oscuros inspirados en Strata y paletas populares.
pub const THEME_PRESETS: &[ThemePreset] = &[
    ThemePreset {
        name: "Tokyo Night",
        background: "#1a1b26",
        text: "#c0caf5",
        accent: "#7aa2f7",
        bar: "#16161e",
    },
    ThemePreset {
        name: "Catppuccin Mocha",
        background: "#1e1e2e",
        text: "#cdd6f4",
        accent: "#89b4fa",
        bar: "#181825",
    },
    ThemePreset {
        name: "Nord",
        background: "#2e3440",
        text: "#eceff4",
        accent: "#88c0d0",
        bar: "#242933",
    },
    ThemePreset {
        name: "Gruvbox Dark",
        background: "#282828",
        text: "#ebdbb2",
        accent: "#fabd2f",
        bar: "#1d2021",
    },
    ThemePreset {
        name: "Dracula",
        background: "#282a36",
        text: "#f8f8f2",
        accent: "#bd93f9",
        bar: "#21222c",
    },
    ThemePreset {
        name: "OLED Negro",
        background: "#09090b",
        text: "#e4e4e7",
        accent: "#60a5fa",
        bar: "#111115",
    },
];

impl Default for ThemeColors {
    fn default() -> Self {
        Self {
            background: "#1a1b26".to_string(),
            text: "#c0caf5".to_string(),
            accent: "#7aa2f7".to_string(),
            bar: "#16161e".to_string(),
        }
    }
}

/// Polaridad de color elegida por el usuario (`auto` sigue el tema activo/sistema).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

/// Configuración principal leída desde `~/.config/nota/config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub opacity: f32,
    pub font: String,
    pub font_size: f32,
    pub follow_external_theme: bool,
    pub external_theme_path: String,
    pub auto_format_markdown: bool,
    pub theme_mode: ThemeMode,
    pub colors: ThemeColors,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            opacity: 0.85,
            font: "monospace".to_string(),
            font_size: 16.0,
            follow_external_theme: true,
            external_theme_path: String::new(),
            auto_format_markdown: true,
            theme_mode: ThemeMode::Auto,
            colors: ThemeColors::default(),
        }
    }
}

impl Config {
    /// Normaliza valores fuera de rango para mantener una interfaz usable.
    pub fn sanitized(mut self) -> Self {
        if !self.opacity.is_finite() {
            self.opacity = 0.85;
        }
        self.opacity = self.opacity.clamp(0.05, 1.0);

        if !self.font_size.is_finite() {
            self.font_size = 16.0;
        }
        self.font_size = self.font_size.clamp(8.0, 48.0);

        if self.font.trim().is_empty() {
            self.font = "monospace".to_string();
        }
        self
    }

    /// Devuelve la opacidad como porcentaje entero para la barra de estado.
    pub fn opacity_percent(&self) -> u8 {
        (self.opacity * 100.0).round().clamp(0.0, 100.0) as u8
    }
}

/// Variable de entorno que aísla una instancia: config, `theme.toml` y borrador viven en ese directorio.
pub const CONFIG_DIR_ENV: &str = "NOTA_CONFIG_DIR";

/// Directorio indicado en `NOTA_CONFIG_DIR`, si está definido y no vacío.
pub fn override_dir() -> Option<PathBuf> {
    non_empty_path(env::var_os(CONFIG_DIR_ENV))
}

fn non_empty_path(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Elige el directorio de configuración: `NOTA_CONFIG_DIR`, luego `XDG_CONFIG_HOME/nota`, luego `HOME/.config/nota`.
fn resolve_config_dir(
    override_dir: Option<OsString>,
    xdg_config_home: Option<OsString>,
    home: Option<OsString>,
) -> Result<PathBuf, String> {
    if let Some(dir) = non_empty_path(override_dir) {
        return Ok(dir);
    }
    if let Some(xdg) = non_empty_path(xdg_config_home) {
        return Ok(xdg.join("nota"));
    }
    non_empty_path(home)
        .map(|home| home.join(".config").join("nota"))
        .ok_or_else(|| "No se pudo determinar HOME para config.toml".to_string())
}

/// Resuelve la ruta de configuración respetando `NOTA_CONFIG_DIR` y `XDG_CONFIG_HOME`.
pub fn config_path() -> Result<PathBuf, String> {
    let dir = resolve_config_dir(
        env::var_os(CONFIG_DIR_ENV),
        env::var_os("XDG_CONFIG_HOME"),
        env::var_os("HOME"),
    )?;
    Ok(dir.join("config.toml"))
}

/// Parsea una cadena TOML y aplica saneamiento de rangos.
pub fn parse_config_str(raw: &str) -> Result<Config, String> {
    let parsed: Config =
        toml::from_str(raw).map_err(|err| format!("Error en config.toml: {err}"))?;
    Ok(parsed.sanitized())
}

/// Guarda `config` saneada en `path` creando el directorio padre si hace falta.
pub fn save_config_at(path: &Path, config: &Config) -> Result<(), String> {
    let clean = config.clone().sanitized();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("No se pudo crear directorio de config: {err}"))?;
    }
    let serialized = toml::to_string_pretty(&clean)
        .map_err(|err| format!("No se pudo serializar config.toml: {err}"))?;
    fs::write(path, serialized).map_err(|err| format!("No se pudo escribir config.toml: {err}"))
}

/// Guarda `config` en `~/.config/nota/config.toml`.
pub fn save_config(config: &Config) -> Result<(), String> {
    let path = config_path()?;
    save_config_at(&path, config)
}

/// Carga la configuración desde `path` o crea el archivo con valores por defecto si no existe.
pub fn load_or_create_at(path: &Path) -> (Config, Option<String>) {
    if !path.exists() {
        let default_cfg = Config::default();
        return match save_config_at(path, &default_cfg) {
            Ok(()) => (default_cfg, None),
            Err(err) => (default_cfg, Some(err)),
        };
    }

    match fs::read_to_string(path) {
        Ok(raw) => match parse_config_str(&raw) {
            Ok(cfg) => (cfg, None),
            Err(warn) => (Config::default(), Some(warn)),
        },
        Err(err) => (
            Config::default(),
            Some(format!("No se pudo leer config.toml: {err}")),
        ),
    }
}

/// Tema externo cargado desde `~/.config/nota/theme.toml` (u otra ruta configurada) para sobrescribir en vivo.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExternalTheme {
    pub background: Option<String>,
    pub text: Option<String>,
    pub accent: Option<String>,
    pub bar: Option<String>,
    pub opacity: Option<f32>,
    pub font: Option<String>,
    pub font_size: Option<f32>,
}

/// Huella ligera de un archivo para detectar cambios sin releerlo innecesariamente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSignature {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

/// Resultado de comprobar el archivo de tema externo.
#[derive(Debug, Clone, PartialEq)]
pub enum ExternalThemePoll {
    Unchanged,
    Missing,
    Updated(ExternalTheme, FileSignature),
    Error(String, FileSignature),
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawExternalTheme {
    background: Option<String>,
    text: Option<String>,
    foreground: Option<String>,
    accent: Option<String>,
    bar: Option<String>,
    color8: Option<String>,
    color4: Option<String>,
    selection: Option<String>,
    opacity: Option<f32>,
    font: Option<String>,
    font_size: Option<f32>,
    colors: Option<RawExternalColors>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawExternalColors {
    background: Option<String>,
    text: Option<String>,
    foreground: Option<String>,
    accent: Option<String>,
    bar: Option<String>,
    primary: Option<RawPrimaryColors>,
    cursor: Option<RawCursorColors>,
    normal: Option<RawNormalColors>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawPrimaryColors {
    background: Option<String>,
    foreground: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawCursorColors {
    cursor: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawNormalColors {
    blue: Option<String>,
}

/// Parsea un archivo de tema externo: TOML (`nota`, Strata/Noctalia, Alacritty) o líneas
/// `clave = #hex` sin comillas (pywal, kitty, plantillas de Matugen y similares).
pub fn parse_external_theme_str(raw: &str) -> Result<ExternalTheme, String> {
    let parsed = match toml::from_str::<RawExternalTheme>(raw) {
        Ok(parsed) => parsed,
        Err(err) => parse_key_value_theme(raw)
            .ok_or_else(|| format!("Error en theme.toml: {err}"))?,
    };
    Ok(resolve_external_theme(parsed))
}

/// Lee líneas `clave = valor`, `clave: valor` o `clave valor`, con o sin comillas.
///
/// Un `#` solo es comentario al principio de la línea o tras un espacio dentro del valor,
/// para que `background = #1a1b26 # fondo` funcione. Devuelve `None` si no reconoce ninguna clave.
fn parse_key_value_theme(raw: &str) -> Option<RawExternalTheme> {
    let mut theme = RawExternalTheme::default();
    let mut recognized = 0usize;

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") || line.starts_with('[') {
            continue;
        }
        let (key, value) = if let Some(pair) = line.split_once('=') {
            pair
        } else if let Some(pair) = line.split_once(':') {
            pair
        } else if let Some(pair) = line.split_once(char::is_whitespace) {
            pair
        } else {
            continue;
        };

        let key = key
            .trim()
            .trim_start_matches("--")
            .trim_start_matches(['$', '@'])
            .to_ascii_lowercase()
            .replace('-', "_");
        let Some(value) = clean_theme_value(value) else {
            continue;
        };

        let slot = match key.as_str() {
            "background" => &mut theme.background,
            "text" => &mut theme.text,
            "foreground" => &mut theme.foreground,
            "accent" => &mut theme.accent,
            "bar" => &mut theme.bar,
            "color8" => &mut theme.color8,
            "color4" => &mut theme.color4,
            "selection" => &mut theme.selection,
            "font" => &mut theme.font,
            "opacity" => {
                if let Ok(v) = value.parse() {
                    theme.opacity = Some(v);
                    recognized += 1;
                }
                continue;
            }
            "font_size" => {
                if let Ok(v) = value.parse() {
                    theme.font_size = Some(v);
                    recognized += 1;
                }
                continue;
            }
            _ => continue,
        };
        *slot = Some(value);
        recognized += 1;
    }

    (recognized > 0).then_some(theme)
}

/// Quita comillas, comentarios finales y `;`/`,` de un valor de tema.
fn clean_theme_value(raw: &str) -> Option<String> {
    let value = raw.trim();
    let value = if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let rest = &value[1..];
        rest.split_once(quote).map_or(rest, |(inside, _)| inside)
    } else {
        let without_comment = value
            .find(" #")
            .or_else(|| value.find("\t#"))
            .map_or(value, |idx| &value[..idx]);
        without_comment.trim().trim_end_matches([';', ','])
    };
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn resolve_external_theme(parsed: RawExternalTheme) -> ExternalTheme {
    let nested = parsed.colors.as_ref();
    let background = parsed
        .background
        .or_else(|| nested.and_then(|c| c.background.clone()))
        .or_else(|| nested.and_then(|c| c.primary.as_ref()?.background.clone()));

    let text = parsed
        .text
        .or(parsed.foreground)
        .or_else(|| nested.and_then(|c| c.text.clone()))
        .or_else(|| nested.and_then(|c| c.foreground.clone()))
        .or_else(|| nested.and_then(|c| c.primary.as_ref()?.foreground.clone()));

    let accent = parsed
        .accent
        .or_else(|| nested.and_then(|c| c.accent.clone()))
        .or_else(|| nested.and_then(|c| c.normal.as_ref()?.blue.clone()))
        .or_else(|| nested.and_then(|c| c.cursor.as_ref()?.cursor.clone()))
        .or(parsed.color4);

    let bar = parsed
        .bar
        .or_else(|| nested.and_then(|c| c.bar.clone()))
        .or(parsed.color8)
        .or(parsed.selection);

    ExternalTheme {
        background,
        text,
        accent,
        bar,
        opacity: parsed
            .opacity
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.05, 1.0)),
        font: parsed.font.filter(|f| !f.trim().is_empty()),
        font_size: parsed
            .font_size
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(8.0, 48.0)),
    }
}

/// Resuelve la ruta del archivo de tema externo (`theme.toml` por defecto junto a `config.toml`).
pub fn resolve_external_theme_path(config: &Config) -> Result<PathBuf, String> {
    let custom = config.external_theme_path.trim();
    if !custom.is_empty() {
        if let Some(rest) = custom.strip_prefix("~/") {
            let home = env::var_os("HOME")
                .filter(|h| !h.is_empty())
                .ok_or_else(|| "No se pudo determinar HOME".to_string())?;
            return Ok(PathBuf::from(home).join(rest));
        }
        return Ok(PathBuf::from(custom));
    }

    let cfg = config_path()?;
    let dir = cfg
        .parent()
        .ok_or_else(|| "Ruta inválida para config.toml".to_string())?;
    Ok(dir.join("theme.toml"))
}

/// Ruta de `theme.toml` cuando `external_theme_path` está vacío, para mostrarla en la interfaz.
pub fn default_external_theme_label() -> String {
    resolve_external_theme_path(&Config::default()).map_or_else(
        |_| "~/.config/nota/theme.toml".to_string(),
        |path| {
            let shown = path.display().to_string();
            match env::var("HOME") {
                Ok(home) if !home.is_empty() && shown.starts_with(&home) => {
                    format!("~{}", &shown[home.len()..])
                }
                _ => shown,
            }
        },
    )
}

/// Comprueba si el archivo de tema externo cambió respecto a `last_sig`.
pub fn poll_external_theme(
    path: &Path,
    last_sig: Option<FileSignature>,
) -> ExternalThemePoll {
    let Ok(meta) = fs::metadata(path) else {
        return ExternalThemePoll::Missing;
    };

    let sig = FileSignature {
        modified: meta.modified().ok(),
        len: meta.len(),
    };

    if last_sig == Some(sig) {
        return ExternalThemePoll::Unchanged;
    }

    match fs::read_to_string(path) {
        Ok(raw) => match parse_external_theme_str(&raw) {
            Ok(theme) => ExternalThemePoll::Updated(theme, sig),
            Err(err) => ExternalThemePoll::Error(err, sig),
        },
        Err(err) => ExternalThemePoll::Error(format!("No se pudo leer theme.toml: {err}"), sig),
    }
}

/// Carga o crea `~/.config/nota/config.toml` devolviendo la configuración y un aviso opcional.
pub fn load_or_create() -> (Config, Option<String>) {
    match config_path() {
        Ok(path) => load_or_create_at(&path),
        Err(err) => (Config::default(), Some(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_valid_config() {
        let raw = r##"
opacity = 0.72
font = "JetBrains Mono"
font_size = 15.0

[colors]
background = "#101218"
text = "#ffffff"
accent = "#89b4fa"
bar = "#0d0f14"
"##;
        let cfg = parse_config_str(raw).expect("valid config should parse");
        assert!((cfg.opacity - 0.72).abs() < f32::EPSILON);
        assert_eq!(cfg.font, "JetBrains Mono");
        assert!((cfg.font_size - 15.0).abs() < f32::EPSILON);
        assert_eq!(cfg.colors.background, "#101218");
        assert_eq!(cfg.colors.accent, "#89b4fa");
    }

    #[test]
    fn partial_config_uses_defaults_for_missing_fields() {
        let raw = r#"
opacity = 0.9
"#;
        let cfg = parse_config_str(raw).expect("partial config should parse");
        assert!((cfg.opacity - 0.9).abs() < f32::EPSILON);
        assert_eq!(cfg.font, "monospace");
        assert!((cfg.font_size - 16.0).abs() < f32::EPSILON);
        assert!(cfg.auto_format_markdown);
        assert_eq!(cfg.theme_mode, ThemeMode::Auto);
        assert_eq!(cfg.colors, ThemeColors::default());
    }

    #[test]
    fn theme_mode_roundtrips_and_defaults_to_auto() {
        for (raw_mode, expected) in [
            ("auto", ThemeMode::Auto),
            ("light", ThemeMode::Light),
            ("dark", ThemeMode::Dark),
        ] {
            let parsed = parse_config_str(&format!("theme_mode = \"{raw_mode}\"\n"))
                .expect("valid theme_mode");
            assert_eq!(parsed.theme_mode, expected);

            let serialized = toml::to_string_pretty(&parsed).expect("serialize config");
            let reparsed = parse_config_str(&serialized).expect("reparse config");
            assert_eq!(reparsed.theme_mode, expected);
        }
    }

    #[test]
    fn invalid_toml_returns_error_without_panic() {
        let raw = "opacity = [broken";
        let res = parse_config_str(raw);
        assert!(res.is_err());
    }

    #[test]
    fn clamps_extreme_values() {
        let raw = r#"
opacity = 3.5
font_size = 2.0
font = "   "
"#;
        let cfg = parse_config_str(raw).expect("config should sanitize");
        assert!((cfg.opacity - 1.0).abs() < f32::EPSILON);
        assert!((cfg.font_size - 8.0).abs() < f32::EPSILON);
        assert_eq!(cfg.font, "monospace");
    }

    #[test]
    fn creates_default_file_when_missing() {
        let dir = std::env::temp_dir().join(format!("nota_cfg_test_{}", std::process::id()));
        let cfg_file = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);

        let (cfg, warn) = load_or_create_at(&cfg_file);
        assert!(warn.is_none());
        assert_eq!(cfg, Config::default());
        assert!(cfg_file.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_and_reloads_updated_config() {
        let dir = std::env::temp_dir().join(format!("nota_cfg_save_{}", std::process::id()));
        let cfg_file = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);

        let custom = Config {
            opacity: 0.75,
            font: "Fira Code".to_string(),
            font_size: 18.0,
            auto_format_markdown: false,
            colors: THEME_PRESETS[1].to_colors(),
            ..Config::default()
        };
        save_config_at(&cfg_file, &custom).expect("save custom config");

        let (loaded, warn) = load_or_create_at(&cfg_file);
        assert!(warn.is_none());
        assert_eq!(loaded, custom);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_strata_and_alacritty_external_theme_formats() {
        let strata_like = r##"
background = "#18120f"
foreground = "#ede0da"
accent     = "#ffb68d"
color8     = "#53443c"
"##;
        let parsed = parse_external_theme_str(strata_like).expect("strata format");
        assert_eq!(parsed.background.as_deref(), Some("#18120f"));
        assert_eq!(parsed.text.as_deref(), Some("#ede0da"));
        assert_eq!(parsed.accent.as_deref(), Some("#ffb68d"));
        assert_eq!(parsed.bar.as_deref(), Some("#53443c"));

        let alacritty_like = r##"
[colors.primary]
background = "#11111b"
foreground = "#cdd6f4"

[colors.normal]
blue = "#89b4fa"
"##;
        let parsed_ala = parse_external_theme_str(alacritty_like).expect("alacritty format");
        assert_eq!(parsed_ala.background.as_deref(), Some("#11111b"));
        assert_eq!(parsed_ala.text.as_deref(), Some("#cdd6f4"));
        assert_eq!(parsed_ala.accent.as_deref(), Some("#89b4fa"));
    }

    #[test]
    fn config_dir_prefers_nota_config_dir() {
        let os = |s: &str| Some(OsString::from(s));
        assert_eq!(
            resolve_config_dir(os("/tmp/nota-dev"), os("/xdg"), os("/home/u")).unwrap(),
            PathBuf::from("/tmp/nota-dev")
        );
        assert_eq!(
            resolve_config_dir(os(""), os("/xdg"), os("/home/u")).unwrap(),
            PathBuf::from("/xdg/nota")
        );
        assert_eq!(
            resolve_config_dir(None, None, os("/home/u")).unwrap(),
            PathBuf::from("/home/u/.config/nota")
        );
        assert!(resolve_config_dir(None, None, None).is_err());
    }

    #[test]
    fn parses_unquoted_key_value_theme() {
        let raw = "\
# generado por un script de wallpaper
background = #18120f
foreground=#ede0da   # texto
accent: #ffb68d;
bar = \"#140e0c\"
opacity = 0.7
font = JetBrains Mono
font-size = 14
desconocida = #000000
";
        let parsed = parse_external_theme_str(raw).expect("formato clave = #hex");
        assert_eq!(parsed.background.as_deref(), Some("#18120f"));
        assert_eq!(parsed.text.as_deref(), Some("#ede0da"));
        assert_eq!(parsed.accent.as_deref(), Some("#ffb68d"));
        assert_eq!(parsed.bar.as_deref(), Some("#140e0c"));
        assert_eq!(parsed.opacity, Some(0.7));
        assert_eq!(parsed.font.as_deref(), Some("JetBrains Mono"));
        assert_eq!(parsed.font_size, Some(14.0));
    }

    #[test]
    fn parses_kitty_and_pywal_style_themes() {
        let kitty = "background #1e1e2e\nforeground #cdd6f4\ncolor4 #89b4fa\n";
        let parsed = parse_external_theme_str(kitty).expect("formato kitty");
        assert_eq!(parsed.background.as_deref(), Some("#1e1e2e"));
        assert_eq!(parsed.text.as_deref(), Some("#cdd6f4"));
        assert_eq!(parsed.accent.as_deref(), Some("#89b4fa"));

        let pywal = "background='#101010'\nforeground='#eeeeee'\n";
        let parsed = parse_external_theme_str(pywal).expect("formato pywal");
        assert_eq!(parsed.background.as_deref(), Some("#101010"));
        assert_eq!(parsed.text.as_deref(), Some("#eeeeee"));
    }

    #[test]
    fn unreadable_theme_keeps_toml_error() {
        let err = parse_external_theme_str("esto no es un tema\n[[roto").expect_err("debe fallar");
        assert!(err.starts_with("Error en theme.toml"), "{err}");
    }
}
