//! Punto de entrada de `nota`: CLI, carga de configuración y arranque de la ventana translúcida.

mod app;
mod autosave;
mod config;
mod files;
mod markdown;
mod mime_assoc;
mod noctalia;
mod spell;
mod syntax;
mod theme;

use app::NotaState;
use iced::{window, Color, Size, Theme};
use std::ffi::OsString;
use std::path::PathBuf;

/// Convierte el argumento CLI a ruta local, decodificando URIs `file://` si aplica.
fn parse_cli_arg(arg: OsString) -> PathBuf {
    let Some(raw) = arg.to_str() else {
        return PathBuf::from(arg);
    };
    let Some(rest) = raw.strip_prefix("file://") else {
        return PathBuf::from(arg);
    };
    let path_part = if let Some(after_host) = rest.strip_prefix("localhost/") {
        format!("/{after_host}")
    } else if rest.starts_with('/') {
        rest.to_string()
    } else {
        return PathBuf::from(arg);
    };

    let bytes = path_part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                decoded.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }

    match String::from_utf8(decoded) {
        Ok(path) => PathBuf::from(path),
        Err(_) => PathBuf::from(path_part),
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn main() -> iced::Result {
    let cli_path: Option<PathBuf> = std::env::args_os().nth(1).map(parse_cli_arg);
    let (cfg, config_warning) = config::load_or_create();
    let default_font = theme::resolve_font(&cfg.font);

    iced::application(
        move || NotaState::boot(cfg.clone(), config_warning.clone(), cli_path.clone()),
        NotaState::update,
        NotaState::view,
    )
    .title(NotaState::title)
    .subscription(NotaState::subscription)
    .theme(NotaState::iced_theme)
    .style(|state: &NotaState, _theme: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: state.text_color(),
    })
    .default_font(default_font)
    .window(window::Settings {
        size: Size::new(820.0, 620.0),
        min_size: Some(Size::new(360.0, 240.0)),
        transparent: true,
        exit_on_close_request: false,
        // Igual que el nombre del .desktop, para que el escritorio asocie icono y ventana.
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "nota".to_string(),
            ..Default::default()
        },
        ..window::Settings::default()
    })
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_paths_and_file_uris() {
        assert_eq!(
            parse_cli_arg(OsString::from("/home/user/nota.md")),
            PathBuf::from("/home/user/nota.md")
        );
        assert_eq!(
            parse_cli_arg(OsString::from("file:///home/user/mi%20nota%20%C3%A9.md")),
            PathBuf::from("/home/user/mi nota é.md")
        );
        assert_eq!(
            parse_cli_arg(OsString::from("file://localhost/tmp/archivo%2B1.txt")),
            PathBuf::from("/tmp/archivo+1.txt")
        );
        assert_eq!(
            parse_cli_arg(OsString::from("file:///tmp/invalido%ZZ.txt")),
            PathBuf::from("/tmp/invalido%ZZ.txt")
        );
        assert_eq!(
            parse_cli_arg(OsString::from("file://example.com/archivo.txt")),
            PathBuf::from("file://example.com/archivo.txt")
        );
    }
}
