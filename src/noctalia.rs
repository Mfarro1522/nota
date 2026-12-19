//! Registro de la plantilla de tema de `nota` en Noctalia.
//!
//! Las funciones reciben `config_home` para poder probarse con directorios temporales
//! sin tocar la configuración real del usuario. El formato actual de Noctalia guarda las
//! plantillas de usuario en `noctalia/config.toml`; las versiones antiguas usaban
//! `noctalia/templates.toml`, que se sigue aceptando como compatibilidad.
//!
//! Si `NOTA_CONFIG_DIR` está definida, la interfaz no ofrece el registro: esa instancia
//! aislada no debe modificar la configuración real de Noctalia ni su `theme.toml`.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Sección que registra la plantilla de `nota` en la configuración de Noctalia.
const SECTION: &str = "[theme.templates.user.nota]";

/// Ruta (relativa a `XDG_CONFIG_HOME`) que Noctalia expande al aplicar plantillas.
const INPUT_PATH: &str = "$XDG_CONFIG_HOME/noctalia/templates/nota-colors.toml";
const OUTPUT_PATH: &str = "$XDG_CONFIG_HOME/nota/theme.toml";

/// Plantilla de Noctalia que traduce su paleta a las claves que lee `nota`.
const TEMPLATE_BODY: &str = "\
# Generado por nota: paleta de Noctalia -> theme.toml leído en vivo por nota
background = \"{{ colors.surface.default.hex }}\"
foreground = \"{{ colors.on_surface.default.hex }}\"
accent     = \"{{ colors.primary.default.hex }}\"
bar        = \"{{ colors.surface_container_lowest.default.hex }}\"
";

/// Tiempo máximo de espera de `noctalia msg templates-apply`.
const APPLY_TIMEOUT: Duration = Duration::from_secs(10);

/// Estado de la integración con Noctalia en el `XDG_CONFIG_HOME` actual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// No existe ni `noctalia/config.toml` ni `noctalia/templates.toml`.
    NoNoctalia,
    /// Noctalia está configurado, pero la plantilla de `nota` no está registrada.
    NotRegistered,
    /// La sección `[theme.templates.user.nota]` ya está presente.
    Registered,
}

/// `XDG_CONFIG_HOME` si está definido y no vacío; si no, `HOME/.config`.
pub fn config_home() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg));
    }
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config"))
}

/// Detecta si Noctalia existe y si la plantilla de `nota` ya está registrada.
pub fn detect(config_home: &Path) -> Status {
    let dir = config_home.join("noctalia");
    let current = dir.join("config.toml");
    let legacy = dir.join("templates.toml");

    let target = if current.is_file() {
        current
    } else if legacy.is_file() {
        legacy
    } else {
        return Status::NoNoctalia;
    };

    match fs::read_to_string(target) {
        Ok(raw) if has_nota_section(&raw) => Status::Registered,
        _ => Status::NotRegistered,
    }
}

/// Registra la plantilla de `nota` en Noctalia si aún no está registrada.
///
/// Escribe `noctalia/templates/nota-colors.toml` y añade la sección
/// `[theme.templates.user.nota]` al final de `config.toml` (o, en versiones antiguas,
/// de `templates.toml`) para conservar comentarios y orden del usuario. Antes de tocar
/// el archivo crea una copia `*.bak-nota-<timestamp>` y valida que el resultado siga
/// siendo TOML válido; si no, restaura la copia y devuelve error.
///
/// Devuelve `Ok(true)` si la sección se añadió en esta llamada y `Ok(false)` si ya existía.
pub fn register(config_home: &Path) -> Result<bool, String> {
    let dir = config_home.join("noctalia");
    let current = dir.join("config.toml");
    let legacy = dir.join("templates.toml");

    let target = if current.is_file() {
        current
    } else if legacy.is_file() {
        legacy
    } else {
        return Err(format!(
            "No se encontró Noctalia en {} (falta config.toml o templates.toml)",
            dir.display()
        ));
    };

    let templates_dir = dir.join("templates");
    fs::create_dir_all(&templates_dir)
        .map_err(|err| format!("No se pudo crear {}: {err}", templates_dir.display()))?;
    let template_path = templates_dir.join("nota-colors.toml");
    fs::write(&template_path, TEMPLATE_BODY)
        .map_err(|err| format!("No se pudo escribir {}: {err}", template_path.display()))?;

    let original = fs::read_to_string(&target)
        .map_err(|err| format!("No se pudo leer {}: {err}", target.display()))?;
    if has_nota_section(&original) {
        return Ok(false);
    }

    let backup = backup_path(&target);
    fs::copy(&target, &backup)
        .map_err(|err| format!("No se pudo crear la copia {}: {err}", backup.display()))?;

    let mut updated = original.clone();
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(&format!(
        "\n# nota: escribe la paleta en theme.toml; nota lo vigila y se recolorea en vivo\n\
         {SECTION}\n\
         input_path = \"{INPUT_PATH}\"\n\
         output_path = \"{OUTPUT_PATH}\"\n"
    ));

    if let Err(err) = toml::from_str::<toml::Value>(&updated) {
        let _ = fs::copy(&backup, &target);
        return Err(format!(
            "El archivo {} no quedaría como TOML válido: {err}",
            target.display()
        ));
    }

    fs::write(&target, updated)
        .map_err(|err| format!("No se pudo escribir {}: {err}", target.display()))?;
    Ok(true)
}

/// Ejecuta `noctalia msg templates-apply` para generar `theme.toml` de inmediato.
///
/// Si el binario `noctalia` no está en PATH no es un error (simplemente no se aplica).
/// Se usa un tiempo máximo de espera para no dejar colgada la tarea en segundo plano.
pub fn apply_templates() -> Result<(), String> {
    let mut child = match Command::new("noctalia")
        .args(["msg", "templates-apply"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("No se pudo ejecutar noctalia: {err}")),
    };

    let deadline = Instant::now() + APPLY_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("noctalia msg templates-apply tardó más de 10 s".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Error esperando a noctalia: {err}"));
            }
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|err| format!("No se pudo leer la salida de noctalia: {err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(format!(
                "noctalia msg templates-apply falló ({})",
                output.status
            ))
        } else {
            Err(format!("noctalia msg templates-apply falló: {stderr}"))
        }
    }
}

fn has_nota_section(raw: &str) -> bool {
    raw.lines().any(|line| {
        line.split('#')
            .next()
            .unwrap_or("")
            .trim()
            == SECTION
    })
}

fn backup_path(target: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let mut name: OsString = target.as_os_str().to_os_string();
    name.push(format!(".bak-nota-{stamp}"));
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_home(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("nota_noctalia_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear directorio temporal");
        dir
    }

    fn write_current_config(dir: &Path) -> PathBuf {
        let noctalia_dir = dir.join("noctalia");
        fs::create_dir_all(&noctalia_dir).expect("crear noctalia");
        let config = noctalia_dir.join("config.toml");
        fs::write(
            &config,
            r##"# Configuración real del usuario con Strata
[theme.templates.user.strata]
input_path = "$XDG_CONFIG_HOME/noctalia/templates/strata.toml"
output_path = "$XDG_CONFIG_HOME/strata/themes/noctalia.toml"

[theme.templates]
enable_builtin_templates = true
builtin_ids = [ "niri" ]
"##,
        )
        .expect("escribir config de Noctalia");
        config
    }

    fn backup_count(dir: &Path) -> usize {
        fs::read_dir(dir)
            .expect("leer noctalia")
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .contains(".bak-nota-")
            })
            .count()
    }

    #[test]
    fn detect_without_noctalia_is_no_noctalia() {
        let dir = temp_config_home("sin_noctalia");
        assert_eq!(detect(&dir), Status::NoNoctalia);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_current_format_creates_template_backup_and_valid_toml() {
        let dir = temp_config_home("registro_actual");
        let config = write_current_config(&dir);

        assert_eq!(detect(&dir), Status::NotRegistered);
        assert!(register(&dir).expect("registrar primera vez"));
        assert_eq!(detect(&dir), Status::Registered);

        let template = dir.join("noctalia/templates/nota-colors.toml");
        let body = fs::read_to_string(&template).expect("leer plantilla");
        assert!(body.contains("{{ colors.surface.default.hex }}"));
        assert!(body.contains("{{ colors.on_surface.default.hex }}"));
        assert!(body.contains("{{ colors.primary.default.hex }}"));
        assert!(body.contains("{{ colors.surface_container_lowest.default.hex }}"));

        let raw = fs::read_to_string(&config).expect("leer config actualizado");
        assert_eq!(raw.matches(SECTION).count(), 1);
        let parsed: toml::Value = toml::from_str(&raw).expect("el config debe seguir siendo TOML");
        let strata = &parsed["theme"]["templates"]["user"]["strata"];
        assert_eq!(
            strata["input_path"].as_str(),
            Some("$XDG_CONFIG_HOME/noctalia/templates/strata.toml")
        );
        let nota = &parsed["theme"]["templates"]["user"]["nota"];
        assert_eq!(nota["input_path"].as_str(), Some(INPUT_PATH));
        assert_eq!(nota["output_path"].as_str(), Some(OUTPUT_PATH));
        assert_eq!(backup_count(&dir.join("noctalia")), 1);
        assert!(raw.contains("# Configuración real del usuario con Strata"));
        assert!(!raw.contains("opacity ="), "no debe reescribir el archivo con otro parser");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_is_idempotent_and_does_not_duplicate_section_or_backup() {
        let dir = temp_config_home("idempotente");
        let config = write_current_config(&dir);

        assert!(register(&dir).expect("primer registro"));
        let first = fs::read_to_string(&config).expect("leer config");
        assert!(!register(&dir).expect("segundo registro"));
        let second = fs::read_to_string(&config).expect("leer config");

        assert_eq!(first, second);
        assert_eq!(second.matches(SECTION).count(), 1);
        assert_eq!(backup_count(&dir.join("noctalia")), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_legacy_templates_toml_when_only_legacy_exists() {
        let dir = temp_config_home("legacy");
        let noctalia_dir = dir.join("noctalia");
        fs::create_dir_all(&noctalia_dir).expect("crear noctalia");
        let legacy = noctalia_dir.join("templates.toml");
        fs::write(&legacy, "builtin_ids = [ \"niri\" ]\n").expect("escribir templates.toml");

        assert_eq!(detect(&dir), Status::NotRegistered);
        assert!(register(&dir).expect("registrar en templates.toml"));
        assert_eq!(detect(&dir), Status::Registered);

        let raw = fs::read_to_string(&legacy).expect("leer templates.toml");
        assert_eq!(raw.matches(SECTION).count(), 1);
        let parsed: toml::Value = toml::from_str(&raw).expect("templates.toml válido");
        assert_eq!(
            parsed["theme"]["templates"]["user"]["nota"]["output_path"].as_str(),
            Some(OUTPUT_PATH)
        );
        assert_eq!(backup_count(&noctalia_dir), 1);
        assert!(dir.join("noctalia/templates/nota-colors.toml").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn register_without_noctalia_returns_error() {
        let dir = temp_config_home("error_sin_noctalia");
        assert!(register(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
