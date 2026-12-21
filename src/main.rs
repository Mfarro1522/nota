//! Punto de entrada de `nota`: CLI, carga de configuración y arranque de la ventana translúcida.

mod app;
mod autosave;
mod config;
mod files;
mod markdown;
mod noctalia;
mod spell;
mod syntax;
mod theme;

use app::NotaState;
use iced::{window, Color, Size, Theme};
use std::path::PathBuf;

fn main() -> iced::Result {
    let cli_path: Option<PathBuf> = std::env::args_os().nth(1).map(PathBuf::from);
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
