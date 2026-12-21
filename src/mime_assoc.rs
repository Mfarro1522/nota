//! Gestión de asociaciones MIME XDG (`mimeapps.list` y lanzador `.desktop`) para `nota`.
//!
//! Las funciones reciben `&Environment` para poder probarse en directorios temporales
//! sin modificar las asociaciones reales del usuario. Cuando `NOTA_CONFIG_DIR` está
//! definida, `Environment::from_system()` devuelve `None` y la interfaz no toca
//! `~/.config/mimeapps.list` ni `~/.local/share/applications`.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DESKTOP_FILENAME: &str = "nota.desktop";
const DESKTOP_TEMPLATE: &str = include_str!("../packaging/nota.desktop");
const ICON_SVG: &str = include_str!("../packaging/nota.svg");
const UPDATE_DB_TIMEOUT: Duration = Duration::from_secs(5);

const SECTION_DEFAULT: &str = "Default Applications";
const SECTION_REMOVED: &str = "Removed Associations";

/// Categorías de archivos compatibles configurables como predeterminados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MimeCategory {
    Text,
    Data,
    Code,
    Web,
}

/// Metadatos de una categoría MIME.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MimeCategoryInfo {
    pub category: MimeCategory,
    pub label: &'static str,
    pub mimes: &'static [&'static str],
}

/// Lista de categorías compatibles y sus tipos MIME (alineados con `packaging/nota.desktop`).
pub const MIME_CATEGORIES: &[MimeCategoryInfo] = &[
    MimeCategoryInfo {
        category: MimeCategory::Text,
        label: "Texto y Markdown",
        mimes: &[
            "text/plain",
            "text/x-log",
            "text/markdown",
            "text/x-markdown",
        ],
    },
    MimeCategoryInfo {
        category: MimeCategory::Data,
        label: "Datos y config",
        mimes: &[
            "application/json",
            "application/yaml",
            "application/x-yaml",
            "text/yaml",
            "text/x-yaml",
            "application/toml",
            "application/xml",
            "text/xml",
            "text/csv",
            "text/tab-separated-values",
        ],
    },
    MimeCategoryInfo {
        category: MimeCategory::Code,
        label: "Código",
        mimes: &[
            "text/rust",
            "text/x-python",
            "text/x-python2",
            "text/x-python3",
            "text/x-go",
            "text/x-csrc",
            "text/x-chdr",
            "text/x-c++src",
            "text/x-c++hdr",
            "text/x-java",
            "text/x-shellscript",
            "application/x-shellscript",
            "application/x-fishscript",
            "application/sql",
            "text/x-sql",
            "text/x-lua",
            "text/x-dockerfile",
            "text/x-makefile",
        ],
    },
    MimeCategoryInfo {
        category: MimeCategory::Web,
        label: "Web",
        mimes: &[
            "text/html",
            "text/css",
            "text/x-scss",
            "text/javascript",
            "application/javascript",
            "application/typescript",
            "text/x-typescript",
            "image/svg+xml",
        ],
    },
];

/// Orden fijo de las categorías para la interfaz y los cálculos de estado.
pub fn all_categories() -> &'static [MimeCategory] {
    &[
        MimeCategory::Text,
        MimeCategory::Data,
        MimeCategory::Code,
        MimeCategory::Web,
    ]
}

/// Etiqueta legible de una categoría.
pub fn label_for(category: MimeCategory) -> &'static str {
    MIME_CATEGORIES
        .iter()
        .find(|info| info.category == category)
        .map_or("", |info| info.label)
}

/// Tipos MIME asociados a una categoría.
pub fn mimes_for(category: MimeCategory) -> &'static [&'static str] {
    MIME_CATEGORIES
        .iter()
        .find(|info| info.category == category)
        .map_or(&[], |info| info.mimes)
}

/// Rutas XDG y ejecutable empleados para consultar o actualizar asociaciones MIME.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub config_home: PathBuf,
    pub data_home: PathBuf,
    pub system_data_dirs: Vec<PathBuf>,
    pub app_exec: Option<PathBuf>,
}

impl Environment {
    /// Resuelve el entorno del sistema. Devuelve `None` si `NOTA_CONFIG_DIR` está definida
    /// o si no se pueden determinar `XDG_CONFIG_HOME` / `XDG_DATA_HOME`.
    pub fn from_system() -> Option<Self> {
        if crate::config::override_dir().is_some() {
            return None;
        }
        let home = env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let config_home = env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".config")))?;
        let data_home = env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local").join("share")))?;

        let system_data_dirs = match env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty()) {
            Some(dirs) => env::split_paths(&dirs)
                .filter(|p| !p.as_os_str().is_empty())
                .collect(),
            None => vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share"),
            ],
        };

        let app_exec = env::var_os("APPIMAGE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::current_exe().ok());

        Some(Self {
            config_home,
            data_home,
            system_data_dirs,
            app_exec,
        })
    }

    fn mimeapps_path(&self) -> PathBuf {
        self.config_home.join("mimeapps.list")
    }

    fn user_applications_dir(&self) -> PathBuf {
        self.data_home.join("applications")
    }

    fn application_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::with_capacity(1 + self.system_data_dirs.len());
        dirs.push(self.user_applications_dir());
        for data_dir in &self.system_data_dirs {
            dirs.push(data_dir.join("applications"));
        }
        dirs
    }
}

/// Estado de una categoría respecto a si `nota` es la aplicación predeterminada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CategoryState {
    #[default]
    None,
    Partial,
    All,
}

/// Resumen actual de las asociaciones predeterminadas de `nota`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub desktop_id: Option<String>,
    pub categories: [(MimeCategory, CategoryState); 4],
}

impl Default for Status {
    fn default() -> Self {
        Self {
            desktop_id: None,
            categories: [
                (MimeCategory::Text, CategoryState::None),
                (MimeCategory::Data, CategoryState::None),
                (MimeCategory::Code, CategoryState::None),
                (MimeCategory::Web, CategoryState::None),
            ],
        }
    }
}

impl Status {
    /// `true` si todas las categorías tienen a `nota` como predeterminada en todos sus MIME types.
    pub fn all_default(&self) -> bool {
        self.categories
            .iter()
            .all(|(_, state)| *state == CategoryState::All)
    }

    /// `true` si al menos un MIME type de alguna categoría usa `nota` como predeterminada.
    pub fn any_default(&self) -> bool {
        self.categories
            .iter()
            .any(|(_, state)| *state != CategoryState::None)
    }

    /// Número de categorías completamente configuradas con `nota`.
    pub fn active_count(&self) -> usize {
        self.categories
            .iter()
            .filter(|(_, state)| *state == CategoryState::All)
            .count()
    }

    /// Estado actual de una categoría concreta.
    pub fn state_for(&self, category: MimeCategory) -> CategoryState {
        self.categories
            .iter()
            .find_map(|(cat, state)| (*cat == category).then_some(*state))
            .unwrap_or(CategoryState::None)
    }
}

/// Busca el identificador `.desktop` de `nota` (incluyendo los generados por Gear Lever).
pub fn find_desktop_id(env: &Environment) -> Option<String> {
    for dir in env.application_dirs() {
        if dir.join(DESKTOP_FILENAME).is_file() {
            return Some(DESKTOP_FILENAME.to_string());
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut candidates: Vec<(String, PathBuf)> = entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("desktop")
                    || !path.is_file()
                {
                    return None;
                }
                let name = entry.file_name().to_str()?.to_string();
                Some((name, path))
            })
            .collect();
        candidates.sort_by(|a, b| a.0.cmp(&b.0));

        for (name, path) in candidates {
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            if desktop_matches_nota(&raw, env.app_exec.as_deref()) {
                return Some(name);
            }
        }
    }
    None
}

fn desktop_matches_nota(raw: &str, app_exec: Option<&Path>) -> bool {
    let mut in_desktop_entry = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(section) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            in_desktop_entry = section.trim() == "Desktop Entry";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == "StartupWMClass" && value.eq_ignore_ascii_case("nota") {
            return true;
        }
        if key == "Exec" {
            if let (Some(expected), Some(actual)) = (app_exec, extract_exec_binary(value)) {
                if Path::new(&actual) == expected {
                    return true;
                }
            }
        }
    }
    false
}

/// Extrae el primer token (binario) de una línea `Exec=` respetando comillas y escapes básicos.
fn extract_exec_binary(exec_value: &str) -> Option<String> {
    let s = exec_value.trim_start();
    if s.is_empty() {
        return None;
    }
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    let quote = match chars.peek().copied() {
        Some('"') | Some('\'') => chars.next(),
        _ => None,
    };

    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            if ch == '\\' && q == '"' {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            } else if ch == q {
                break;
            } else {
                out.push(ch);
            }
        } else if ch == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else if ch.is_whitespace() {
            break;
        } else {
            out.push(ch);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Garantiza que exista un archivo `.desktop` para `nota` y devuelve su identificador.
pub fn ensure_desktop_entry(env: &Environment) -> Result<String, String> {
    if let Some(existing) = find_desktop_id(env) {
        return Ok(existing);
    }

    let exec_path = env
        .app_exec
        .as_deref()
        .ok_or_else(|| "No se pudo determinar la ruta del ejecutable de nota".to_string())?;
    let exec_str = exec_path.to_str().ok_or_else(|| {
        format!(
            "La ruta del ejecutable no es UTF-8 válido: {}",
            exec_path.display()
        )
    })?;

    let apps_dir = env.user_applications_dir();
    fs::create_dir_all(&apps_dir)
        .map_err(|err| format!("No se pudo crear {}: {err}", apps_dir.display()))?;

    let escaped_exec = escape_desktop_exec_arg(exec_str);
    let mut desktop_body = String::new();
    for line in DESKTOP_TEMPLATE.lines() {
        if line.starts_with("Exec=") {
            desktop_body.push_str(&format!("Exec={escaped_exec} %f\n"));
            desktop_body.push_str(&format!("TryExec={exec_str}\n"));
        } else {
            desktop_body.push_str(line);
            desktop_body.push('\n');
        }
    }

    let desktop_path = apps_dir.join(DESKTOP_FILENAME);
    fs::write(&desktop_path, desktop_body)
        .map_err(|err| format!("No se pudo escribir {}: {err}", desktop_path.display()))?;

    let icon_path = env
        .data_home
        .join("icons")
        .join("hicolor")
        .join("scalable")
        .join("apps")
        .join("nota.svg");
    if !icon_path.exists() {
        if let Some(parent) = icon_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&icon_path, ICON_SVG);
    }

    update_desktop_database(&apps_dir);
    Ok(DESKTOP_FILENAME.to_string())
}

fn escape_desktop_exec_arg(raw: &str) -> String {
    let needs_quotes = raw.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '`' | '$' | '\\' | '>' | '<' | '~' | '|' | '&' | ';' | '*' | '?' | '#' | '(' | ')' | '\''
            )
    });
    let percent_escaped = raw.replace('%', "%%");
    if !needs_quotes {
        return percent_escaped;
    }
    let mut escaped = String::with_capacity(percent_escaped.len() + 2);
    escaped.push('"');
    for ch in percent_escaped.chars() {
        if matches!(ch, '"' | '`' | '$' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped.push('"');
    escaped
}

fn update_desktop_database(apps_dir: &Path) {
    let Ok(mut child) = Command::new("update-desktop-database")
        .arg("-q")
        .arg(apps_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };

    let deadline = Instant::now() + UPDATE_DB_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
}

/// Detecta qué categorías compatibles tienen a `nota` como aplicación predeterminada.
pub fn detect(env: &Environment) -> Status {
    let desktop_id = find_desktop_id(env);
    let Some(ref id) = desktop_id else {
        return Status::default();
    };

    let defaults = fs::read_to_string(env.mimeapps_path())
        .map(|raw| parse_default_applications(&raw))
        .unwrap_or_default();

    let mut status = Status {
        desktop_id: desktop_id.clone(),
        ..Status::default()
    };

    for (cat, state_slot) in &mut status.categories {
        let mimes = mimes_for(*cat);
        let matched = mimes
            .iter()
            .filter(|mime| defaults.get(**mime).is_some_and(|first| first == id))
            .count();
        *state_slot = if matched == 0 {
            CategoryState::None
        } else if matched == mimes.len() {
            CategoryState::All
        } else {
            CategoryState::Partial
        };
    }

    status
}

/// Establece `nota` como aplicación predeterminada para los MIME types de `categories`.
///
/// Conserva comentarios, otras secciones y aplicaciones previas (moviéndolas detrás de `nota`
/// tras `;` para poder restaurarlas si el usuario quita `nota`).
pub fn set_default(env: &Environment, categories: &[MimeCategory]) -> Result<Status, String> {
    if categories.is_empty() {
        return Ok(detect(env));
    }
    let desktop_id = ensure_desktop_entry(env)?;
    let target_mimes = collect_mimes(categories);
    let mimeapps = env.mimeapps_path();
    let raw = match fs::read_to_string(&mimeapps) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            return Err(format!("No se pudo leer {}: {err}", mimeapps.display()));
        }
    };

    let updated = apply_set_default(&raw, &desktop_id, &target_mimes);

    if let Some(parent) = mimeapps.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("No se pudo crear {}: {err}", parent.display()))?;
    }
    fs::write(&mimeapps, updated)
        .map_err(|err| format!("No se pudo escribir {}: {err}", mimeapps.display()))?;

    Ok(detect(env))
}

/// Quita `nota` de las asociaciones predeterminadas de `categories`, restaurando la app previa si existía.
pub fn unset_default(env: &Environment, categories: &[MimeCategory]) -> Result<Status, String> {
    if categories.is_empty() {
        return Ok(detect(env));
    }
    let Some(desktop_id) = find_desktop_id(env) else {
        return Ok(detect(env));
    };

    let mimeapps = env.mimeapps_path();
    let raw = match fs::read_to_string(&mimeapps) {
        Ok(content) => content,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(detect(env)),
        Err(err) => {
            return Err(format!("No se pudo leer {}: {err}", mimeapps.display()));
        }
    };

    let target_mimes = collect_mimes(categories);
    let updated = apply_unset_default(&raw, &desktop_id, &target_mimes);
    fs::write(&mimeapps, updated)
        .map_err(|err| format!("No se pudo escribir {}: {err}", mimeapps.display()))?;

    Ok(detect(env))
}

fn collect_mimes(categories: &[MimeCategory]) -> Vec<&'static str> {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    for category in categories {
        for mime in mimes_for(*category) {
            if seen.insert(*mime) {
                ordered.push(*mime);
            }
        }
    }
    ordered
}

fn parse_default_applications(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut in_default = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(section) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            in_default = section.trim() == SECTION_DEFAULT;
            continue;
        }
        if !in_default {
            continue;
        }
        let Some((mime, value)) = trimmed.split_once('=') else {
            continue;
        };
        let first = value
            .split(';')
            .map(str::trim)
            .find(|entry| !entry.is_empty());
        if let Some(desktop) = first {
            map.insert(mime.trim().to_string(), desktop.to_string());
        }
    }
    map
}

fn parse_desktop_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn apply_set_default(raw: &str, desktop_id: &str, target_mimes: &[&'static str]) -> String {
    let target_set: BTreeSet<&str> = target_mimes.iter().copied().collect();
    let mut handled: BTreeSet<String> = BTreeSet::new();
    let mut out_lines: Vec<String> = Vec::new();
    let mut current_section: Option<String> = None;
    let mut default_insert_idx: Option<usize> = None;
    let mut saw_default_section = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(section) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if current_section.as_deref() == Some(SECTION_DEFAULT) {
                default_insert_idx = Some(out_lines.len());
            }
            let name = section.trim().to_string();
            if name == SECTION_DEFAULT {
                saw_default_section = true;
            }
            current_section = Some(name);
            out_lines.push(line.to_string());
            continue;
        }

        if let Some((mime_raw, value_raw)) = line.split_once('=') {
            let mime = mime_raw.trim();
            if target_set.contains(mime) {
                if current_section.as_deref() == Some(SECTION_DEFAULT) {
                    let mut entries = parse_desktop_list(value_raw);
                    entries.retain(|entry| entry != desktop_id);
                    entries.insert(0, desktop_id.to_string());
                    out_lines.push(format!("{mime}={}", entries.join(";")));
                    handled.insert(mime.to_string());
                    continue;
                }
                if current_section.as_deref() == Some(SECTION_REMOVED) {
                    let mut entries = parse_desktop_list(value_raw);
                    entries.retain(|entry| entry != desktop_id);
                    if !entries.is_empty() {
                        out_lines.push(format!("{mime}={}", entries.join(";")));
                    }
                    continue;
                }
            }
        }

        out_lines.push(line.to_string());
    }

    if current_section.as_deref() == Some(SECTION_DEFAULT) {
        default_insert_idx = Some(out_lines.len());
    }

    let missing: Vec<String> = target_mimes
        .iter()
        .filter(|mime| !handled.contains(**mime))
        .map(|mime| format!("{mime}={desktop_id}"))
        .collect();

    if !missing.is_empty() {
        if saw_default_section {
            let mut idx = default_insert_idx.unwrap_or(out_lines.len());
            // Insertar antes de las líneas en blanco finales de la sección para mantener el formato limpio.
            while idx > 0 && out_lines[idx - 1].trim().is_empty() {
                idx -= 1;
            }
            for (offset, entry) in missing.into_iter().enumerate() {
                out_lines.insert(idx + offset, entry);
            }
        } else {
            if out_lines.last().is_some_and(|l| !l.trim().is_empty()) {
                out_lines.push(String::new());
            }
            out_lines.push(format!("[{SECTION_DEFAULT}]"));
            out_lines.extend(missing);
        }
    }

    let mut result = out_lines.join("\n");
    if !result.is_empty() {
        result.push('\n');
    }
    result
}

fn apply_unset_default(raw: &str, desktop_id: &str, target_mimes: &[&'static str]) -> String {
    let target_set: BTreeSet<&str> = target_mimes.iter().copied().collect();
    let mut out_lines: Vec<String> = Vec::new();
    let mut current_section: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(section) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            current_section = Some(section.trim().to_string());
            out_lines.push(line.to_string());
            continue;
        }

        if current_section.as_deref() == Some(SECTION_DEFAULT) {
            if let Some((mime_raw, value_raw)) = line.split_once('=') {
                let mime = mime_raw.trim();
                if target_set.contains(mime) {
                    let mut entries = parse_desktop_list(value_raw);
                    let had_nota = entries.iter().any(|entry| entry == desktop_id);
                    if had_nota {
                        entries.retain(|entry| entry != desktop_id);
                        if !entries.is_empty() {
                            out_lines.push(format!("{mime}={}", entries.join(";")));
                        }
                        continue;
                    }
                }
            }
        }

        out_lines.push(line.to_string());
    }

    let mut result = out_lines.join("\n");
    if !result.is_empty() {
        result.push('\n');
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_env(name: &str) -> (PathBuf, Environment) {
        let root = env::temp_dir().join(format!("nota_mime_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let config_home = root.join("config");
        let data_home = root.join("data");
        let sys_data = root.join("sys-data");
        fs::create_dir_all(&config_home).expect("crear config_home");
        fs::create_dir_all(&data_home).expect("crear data_home");
        fs::create_dir_all(&sys_data).expect("crear sys_data");
        let env = Environment {
            config_home,
            data_home,
            system_data_dirs: vec![sys_data],
            app_exec: Some(root.join("nota.AppImage")),
        };
        (root, env)
    }

    #[test]
    fn all_category_mimes_are_declared_in_desktop_template() {
        let mime_line = DESKTOP_TEMPLATE
            .lines()
            .find_map(|line| line.strip_prefix("MimeType="))
            .expect("packaging/nota.desktop debe tener MimeType=");
        let declared: BTreeSet<&str> = mime_line
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        for info in MIME_CATEGORIES {
            for mime in info.mimes {
                assert!(
                    declared.contains(mime),
                    "falta {mime} (categoría {}) en packaging/nota.desktop",
                    info.label
                );
            }
        }
    }

    #[test]
    fn finds_gear_lever_style_desktop_by_wm_class_and_exec() {
        let (root, env) = temp_env("gear_lever");
        let apps = env.data_home.join("applications");
        fs::create_dir_all(&apps).expect("crear applications");

        let by_wm = apps.join("nota_a1b2c3.desktop");
        fs::write(
            &by_wm,
            "[Desktop Entry]\nType=Application\nName=nota\nExec=/otro/bin %f\nStartupWMClass=nota\n",
        )
        .expect("escribir desktop por StartupWMClass");
        assert_eq!(find_desktop_id(&env).as_deref(), Some("nota_a1b2c3.desktop"));

        fs::remove_file(&by_wm).expect("borrar desktop");

        let exec = env.app_exec.as_ref().unwrap().display();
        let by_exec = apps.join("appimagekit-nota.desktop");
        fs::write(
            &by_exec,
            format!("[Desktop Entry]\nType=Application\nName=nota\nExec=\"{exec}\" %f\n"),
        )
        .expect("escribir desktop por Exec");
        assert_eq!(
            find_desktop_id(&env).as_deref(),
            Some("appimagekit-nota.desktop")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ensures_desktop_entry_and_icon_including_paths_with_spaces() {
        let (root, mut env) = temp_env("create_desktop");
        let spaced = root.join("Mis Apps/nota test.AppImage");
        env.app_exec = Some(spaced.clone());

        assert_eq!(find_desktop_id(&env), None);
        let id = ensure_desktop_entry(&env).expect("crear desktop");
        assert_eq!(id, "nota.desktop");

        let desktop_file = env.data_home.join("applications/nota.desktop");
        let content = fs::read_to_string(&desktop_file).expect("leer desktop creado");
        assert!(
            content.contains(&format!("Exec=\"{}\" %f", spaced.display())),
            "Exec mal escapado:\n{content}"
        );
        assert!(
            content.contains(&format!("TryExec={}", spaced.display())),
            "TryExec incorrecto:\n{content}"
        );
        assert!(env
            .data_home
            .join("icons/hicolor/scalable/apps/nota.svg")
            .is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn set_and_unset_preserve_comments_other_sections_and_previous_handlers() {
        let (root, env) = temp_env("cycle");
        let apps = env.data_home.join("applications");
        fs::create_dir_all(&apps).expect("crear applications");
        fs::write(apps.join("nota.desktop"), DESKTOP_TEMPLATE).expect("escribir nota.desktop");

        let mimeapps = env.config_home.join("mimeapps.list");
        fs::write(
            &mimeapps,
            "\
# Asociaciones del usuario
[Added Associations]
image/png=imv.desktop;

[Default Applications]
text/plain=org.gnome.TextEditor.desktop;
image/png=imv.desktop;

[Removed Associations]
text/plain=nota.desktop;otro.desktop;
",
        )
        .expect("escribir mimeapps inicial");

        let initial = detect(&env);
        assert!(!initial.any_default());

        let after_text = set_default(&env, &[MimeCategory::Text]).expect("establecer texto");
        assert_eq!(after_text.state_for(MimeCategory::Text), CategoryState::All);
        assert_eq!(after_text.state_for(MimeCategory::Code), CategoryState::None);
        assert_eq!(after_text.active_count(), 1);

        let mid_raw = fs::read_to_string(&mimeapps).expect("leer mimeapps intermedio");
        assert!(mid_raw.contains("# Asociaciones del usuario"));
        assert!(mid_raw.contains("[Added Associations]"));
        assert!(mid_raw.contains("image/png=imv.desktop;"));
        assert!(mid_raw.contains("text/plain=nota.desktop;org.gnome.TextEditor.desktop"));
        assert!(
            !mid_raw.contains("text/plain=nota.desktop;otro.desktop"),
            "debe quitar nota.desktop de Removed Associations:\n{mid_raw}"
        );
        assert!(mid_raw.contains("text/plain=otro.desktop"));

        let after_all = set_default(&env, all_categories()).expect("establecer todas");
        assert!(after_all.all_default());
        assert_eq!(after_all.active_count(), 4);

        let after_unset_text =
            unset_default(&env, &[MimeCategory::Text]).expect("quitar solo texto");
        assert_eq!(
            after_unset_text.state_for(MimeCategory::Text),
            CategoryState::None
        );
        assert_eq!(
            after_unset_text.state_for(MimeCategory::Code),
            CategoryState::All
        );
        assert_eq!(after_unset_text.active_count(), 3);

        let final_raw = fs::read_to_string(&mimeapps).expect("leer mimeapps final");
        assert!(
            final_raw.contains("text/plain=org.gnome.TextEditor.desktop"),
            "debe restaurar el editor previo:\n{final_raw}"
        );
        assert!(
            !final_raw.contains("text/markdown="),
            "debe borrar la línea si no había app previa:\n{final_raw}"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn partial_state_is_detected_and_completable() {
        let (root, env) = temp_env("partial");
        let apps = env.data_home.join("applications");
        fs::create_dir_all(&apps).expect("crear applications");
        fs::write(apps.join("nota.desktop"), DESKTOP_TEMPLATE).expect("escribir nota.desktop");
        fs::write(
            env.config_home.join("mimeapps.list"),
            "[Default Applications]\ntext/plain=nota.desktop\n",
        )
        .expect("escribir mimeapps");

        let partial = detect(&env);
        assert_eq!(partial.state_for(MimeCategory::Text), CategoryState::Partial);
        assert!(partial.any_default());
        assert!(!partial.all_default());

        let full = set_default(&env, &[MimeCategory::Text]).expect("completar texto");
        assert_eq!(full.state_for(MimeCategory::Text), CategoryState::All);

        let _ = fs::remove_dir_all(&root);
    }
}
