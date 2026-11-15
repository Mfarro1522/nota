//! Paleta y estilos inspirados en Strata (Tokyo Night) con fondo translúcido y texto/UI opacos.

use crate::config::{Config, ExternalTheme, ThemeColors};
use iced::widget::{button, container, slider, text_editor, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme};

/// Paleta resuelta para pintar la interfaz manteniendo texto y barras 100% opacos.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background_translucent: Color,
    pub bar_opaque: Color,
    pub menu_surface_opaque: Color,
    pub text_opaque: Color,
    pub text_muted: Color,
    pub accent_opaque: Color,
    pub selection: Color,
    pub border_subtle: Color,
    pub hover_bg: Color,
    pub danger: Color,
}

impl Palette {
    /// Construye la paleta a partir de la configuración y un tema externo opcional por encima.
    pub fn from_effective(config: &Config, external: Option<&ExternalTheme>) -> Self {
        let defaults = ThemeColors::default();
        let default_bg =
            parse_hex_color(&defaults.background, Color::from_rgb8(0x1a, 0x1b, 0x26));
        let default_text = parse_hex_color(&defaults.text, Color::from_rgb8(0xc0, 0xca, 0xf5));
        let default_accent =
            parse_hex_color(&defaults.accent, Color::from_rgb8(0x7a, 0xa2, 0xf7));
        let default_bar = parse_hex_color(&defaults.bar, Color::from_rgb8(0x16, 0x16, 0x1e));

        let base_bg = parse_hex_color(&config.colors.background, default_bg);
        let base_text = parse_hex_color(&config.colors.text, default_text);
        let base_accent = parse_hex_color(&config.colors.accent, default_accent);
        let base_bar = parse_hex_color(&config.colors.bar, default_bar);

        let bg_base = external
            .and_then(|t| t.background.as_deref())
            .map(|hex| parse_hex_color(hex, base_bg))
            .unwrap_or(base_bg);
        let text = external
            .and_then(|t| t.text.as_deref())
            .map(|hex| parse_hex_color(hex, base_text))
            .unwrap_or(base_text);
        let accent = external
            .and_then(|t| t.accent.as_deref())
            .map(|hex| parse_hex_color(hex, base_accent))
            .unwrap_or(base_accent);
        let bar = external
            .and_then(|t| t.bar.as_deref())
            .map(|hex| parse_hex_color(hex, base_bar))
            .unwrap_or_else(|| {
                if external.and_then(|t| t.background.as_deref()).is_some() {
                    blend(bg_base, Color::BLACK, 0.22)
                } else {
                    base_bar
                }
            });

        let opacity = external
            .and_then(|t| t.opacity)
            .unwrap_or(config.opacity)
            .clamp(0.05, 1.0);

        Self {
            background_translucent: Color {
                a: opacity,
                ..bg_base
            },
            bar_opaque: Color { a: 1.0, ..bar },
            menu_surface_opaque: blend(bar, bg_base, 0.45),
            text_opaque: Color { a: 1.0, ..text },
            text_muted: blend(text, bar, 0.48),
            accent_opaque: Color { a: 1.0, ..accent },
            selection: Color { a: 0.30, ..accent },
            border_subtle: blend(bar, text, 0.16),
            hover_bg: blend(bar, accent, 0.22),
            danger: Color::from_rgb8(0xf7, 0x76, 0x8e),
        }
    }
}

/// Parsea `#RRGGBB` o `RRGGBB` a `iced::Color` con respaldo seguro.
pub fn parse_hex_color(hex: &str, fallback: Color) -> Color {
    let trimmed = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if trimmed.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&trimmed[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&trimmed[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&trimmed[4..6], 16) else {
        return fallback;
    };
    Color::from_rgb8(r, g, b)
}

/// Mezcla dos colores manteniendo opacidad completa (`a = 1.0`).
fn blend(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: 1.0,
    }
}

/// Resuelve la fuente configurada a `iced::Font`, cacheando nombres personalizados una sola vez.
pub fn resolve_font(name: &str) -> Font {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    static CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();

    let trimmed = name.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "" | "monospace" => Font::MONOSPACE,
        "sans-serif" | "sans" | "default" => Font::DEFAULT,
        "serif" => Font {
            family: iced::font::Family::Serif,
            ..Font::DEFAULT
        },
        _ => {
            let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
            let static_name = if let Ok(mut guard) = map.lock() {
                if let Some(&cached) = guard.get(trimmed) {
                    cached
                } else {
                    let leaked: &'static str = Box::leak(trimmed.to_owned().into_boxed_str());
                    guard.insert(trimmed.to_owned(), leaked);
                    leaked
                }
            } else {
                return Font::MONOSPACE;
            };
            Font::with_name(static_name)
        }
    }
}

/// Estilo del contenedor raíz translúcido con esquinas suaves.
pub fn root_container(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: Some(palette.text_opaque),
        background: Some(Background::Color(palette.background_translucent)),
        border: Border {
            color: palette.border_subtle,
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Estilo sólido/opaco para barra de menús y barra de estado.
pub fn bar_container(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: Some(palette.text_opaque),
        background: Some(Background::Color(palette.bar_opaque)),
        border: Border {
            color: palette.border_subtle,
            width: 0.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Estilo opaco para menús desplegables y tarjeta modal.
pub fn popup_container(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: Some(palette.text_opaque),
        background: Some(Background::Color(palette.menu_surface_opaque)),
        border: Border {
            color: palette.border_subtle,
            width: 1.0,
            radius: 8.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        snap: true,
    }
}

/// Fondo transparente para el modal de configuración (permite previsualizar la opacidad real).
pub fn transparent_backdrop() -> impl Fn(&Theme) -> container::Style {
    |_theme| container::Style {
        text_color: None,
        background: None,
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Fondo oscuro semitransparente para resaltar el modal de confirmación.
pub fn modal_backdrop() -> impl Fn(&Theme) -> container::Style {
    |_theme| container::Style {
        text_color: None,
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.45))),
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Estilo del área de edición: fondo interno transparente para preservar el alfa único del contenedor raíz.
pub fn editor_style(palette: Palette) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_theme, _status| text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: palette.text_muted,
        value: palette.text_opaque,
        selection: palette.selection,
    }
}

/// Estilo de botón para la barra de menús y elementos desplegables.
pub fn menu_button_style(
    palette: Palette,
    active: bool,
    disabled: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let background = if disabled {
            None
        } else if active || matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(palette.hover_bg))
        } else {
            None
        };

        let text_color = if disabled {
            palette.text_muted
        } else {
            palette.text_opaque
        };

        button::Style {
            background,
            text_color,
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Estilo de botón para acciones del modal de confirmación.
pub fn modal_button_style(
    palette: Palette,
    accent: bool,
    danger: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let base_bg = if accent {
            palette.accent_opaque
        } else if danger {
            palette.danger
        } else {
            palette.bar_opaque
        };

        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => {
                if accent || danger {
                    blend(base_bg, Color::WHITE, 0.14)
                } else {
                    palette.hover_bg
                }
            }
            _ => base_bg,
        };

        let text_color = if accent || danger {
            palette.bar_opaque
        } else {
            palette.text_opaque
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: palette.border_subtle,
                width: if accent || danger { 0.0 } else { 1.0 },
                radius: 6.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Estilo de chip/botón de selección rápida en configuración (temas y fuentes).
pub fn chip_button_style(
    palette: Palette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let bg = if selected {
            palette.hover_bg
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            blend(palette.bar_opaque, palette.text_opaque, 0.08)
        } else {
            palette.bar_opaque
        };

        button::Style {
            background: Some(Background::Color(bg)),
            text_color: palette.text_opaque,
            border: Border {
                color: if selected {
                    palette.accent_opaque
                } else {
                    palette.border_subtle
                },
                width: if selected { 1.5 } else { 1.0 },
                radius: 6.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Pequeño indicador de color para mostrar la paleta de un tema.
pub fn swatch_container(color: Color, border_color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        text_color: None,
        background: Some(Background::Color(Color { a: 1.0, ..color })),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 4.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Estilo para los deslizadores de opacidad y tamaño de fuente.
pub fn slider_style(palette: Palette) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_theme, status| {
        let active_color = match status {
            slider::Status::Hovered | slider::Status::Dragged => {
                blend(palette.accent_opaque, Color::WHITE, 0.12)
            }
            slider::Status::Active => palette.accent_opaque,
        };

        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(active_color),
                    Background::Color(palette.border_subtle),
                ),
                width: 4.0,
                border: Border {
                    radius: 2.0.into(),
                    ..Border::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 7.0 },
                background: Background::Color(palette.text_opaque),
                border_width: 2.0,
                border_color: active_color,
            },
        }
    }
}

/// Estilo opaco para campos de texto del panel de configuración.
pub fn text_input_style(
    palette: Palette,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => palette.accent_opaque,
            text_input::Status::Hovered => blend(palette.border_subtle, palette.accent_opaque, 0.4),
            _ => palette.border_subtle,
        };

        text_input::Style {
            background: Background::Color(palette.bar_opaque),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            icon: palette.text_muted,
            placeholder: palette.text_muted,
            value: palette.text_opaque,
            selection: palette.selection,
        }
    }
}
