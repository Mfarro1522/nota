//! Autoguardado de borradores sin título en `~/.local/share/nota/borrador.txt`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Resuelve la ruta del borrador respetando `XDG_DATA_HOME`.
pub fn draft_path() -> Result<PathBuf, String> {
    if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        let path = PathBuf::from(xdg);
        if !path.as_os_str().is_empty() {
            return Ok(path.join("nota").join("borrador.txt"));
        }
    }

    let home = env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "No se pudo determinar HOME para el borrador".to_string())?;

    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("nota")
        .join("borrador.txt"))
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
