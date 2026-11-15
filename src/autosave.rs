//! Autoguardado de borradores sin título en `~/.local/share/nota/borrador.txt`.

use crate::config;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const DRAFT_FILE: &str = "borrador.txt";

/// Elige la ruta del borrador: `NOTA_CONFIG_DIR`, luego `XDG_DATA_HOME/nota`, luego `HOME/.local/share/nota`.
fn resolve_draft_path(
    override_dir: Option<PathBuf>,
    xdg_data_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let non_empty = |p: Option<PathBuf>| p.filter(|p| !p.as_os_str().is_empty());
    if let Some(dir) = non_empty(override_dir) {
        return Ok(dir.join(DRAFT_FILE));
    }
    if let Some(xdg) = non_empty(xdg_data_home) {
        return Ok(xdg.join("nota").join(DRAFT_FILE));
    }
    non_empty(home)
        .map(|home| home.join(".local").join("share").join("nota").join(DRAFT_FILE))
        .ok_or_else(|| "No se pudo determinar HOME para el borrador".to_string())
}

/// Resuelve la ruta del borrador respetando `NOTA_CONFIG_DIR` y `XDG_DATA_HOME`.
pub fn draft_path() -> Result<PathBuf, String> {
    resolve_draft_path(
        config::override_dir(),
        env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        env::var_os("HOME").map(PathBuf::from),
    )
}

/// Carga un borrador desde `path` si existe.
pub fn load_draft_from(path: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .map_err(|err| format!("No se pudo leer el borrador: {err}"))?;
    Ok(Some(text))
}

/// Guarda el borrador en `path`, creando el directorio padre si hace falta.
pub fn save_draft_to(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("No se pudo crear directorio de borrador: {err}"))?;
    }
    fs::write(path, content).map_err(|err| format!("No se pudo guardar el borrador: {err}"))
}

/// Elimina el archivo de borrador si existe.
pub fn delete_draft_at(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|err| format!("No se pudo borrar el borrador: {err}"))?;
    }
    Ok(())
}

/// Carga el borrador predeterminado si existe.
pub fn load_draft() -> Result<Option<String>, String> {
    let path = draft_path()?;
    load_draft_from(&path)
}

/// Guarda el texto actual en el borrador predeterminado.
pub fn save_draft(content: &str) -> Result<(), String> {
    let path = draft_path()?;
    save_draft_to(&path, content)
}

/// Elimina el borrador predeterminado.
pub fn delete_draft() -> Result<(), String> {
    let path = draft_path()?;
    delete_draft_at(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_follows_nota_config_dir() {
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(
            resolve_draft_path(p("/tmp/nota-dev"), p("/xdg"), p("/home/u")).unwrap(),
            PathBuf::from("/tmp/nota-dev/borrador.txt")
        );
        assert_eq!(
            resolve_draft_path(p(""), p("/xdg"), p("/home/u")).unwrap(),
            PathBuf::from("/xdg/nota/borrador.txt")
        );
        assert_eq!(
            resolve_draft_path(None, None, p("/home/u")).unwrap(),
            PathBuf::from("/home/u/.local/share/nota/borrador.txt")
        );
    }

    #[test]
    fn save_load_and_delete_draft_cycle() {
        let dir = std::env::temp_dir().join(format!("nota_draft_test_{}", std::process::id()));
        let draft = dir.join("borrador.txt");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(load_draft_from(&draft).expect("load missing"), None);

        save_draft_to(&draft, "nota temporal").expect("save draft");
        assert_eq!(
            load_draft_from(&draft).expect("load existing"),
            Some("nota temporal".to_string())
        );

        delete_draft_at(&draft).expect("delete draft");
        assert_eq!(load_draft_from(&draft).expect("load after delete"), None);

        let _ = fs::remove_dir_all(&dir);
    }
}
