//! Paleta y estilos inspirados en Strata (Tokyo Night) con fondo translúcido y texto/UI opacos.

use crate::config::{Config, ExternalTheme, ThemeColors, ThemeMode};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::widget::{button, container, slider, text_editor, text_input};
use iced::{
    mouse, Background, Border, Color, Element, Event, Font, Length, Point, Rectangle, Shadow,
    Size, Theme,
};

/// Paleta resuelta para pintar la interfaz manteniendo texto y barras 100% opacos.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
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
    /// Construye la paleta a partir de la configuración, un tema externo opcional y la polaridad del sistema.
    pub fn from_effective(
        config: &Config,
        external: Option<&ExternalTheme>,
        system_is_dark: Option<bool>,
    ) -> Self {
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

        let ext_has_bg = external.and_then(|t| t.background.as_deref()).is_some();
        let bg_raw = external
            .and_then(|t| t.background.as_deref())
            .map(|hex| parse_hex_color(hex, base_bg))
            .unwrap_or(base_bg);
        let text_raw = external
            .and_then(|t| t.text.as_deref())
            .map(|hex| parse_hex_color(hex, base_text))
            .unwrap_or(base_text);
        let accent_raw = external
            .and_then(|t| t.accent.as_deref())
            .map(|hex| parse_hex_color(hex, base_accent))
            .unwrap_or(base_accent);
        let bar_raw = external
            .and_then(|t| t.bar.as_deref())
            .map(|hex| parse_hex_color(hex, base_bar))
            .unwrap_or_else(|| {
                if ext_has_bg {
                    if is_dark_color(bg_raw) {
                        blend(bg_raw, Color::BLACK, 0.22)
                    } else {
                        blend(bg_raw, Color::BLACK, 0.08)
                    }
                } else {
                    base_bar
                }
            });

        let source_is_dark = is_dark_color(bg_raw);
        let target_is_dark = match config.theme_mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::Auto => {
                if ext_has_bg || !config.follow_external_theme {
                    source_is_dark
                } else {
                    system_is_dark.unwrap_or(source_is_dark)
                }
            }
        };

        let (bg_base, bar, text, accent) = if source_is_dark == target_is_dark {
            (bg_raw, bar_raw, text_raw, accent_raw)
        } else {
            adapt_palette_polarity(bg_raw, bar_raw, text_raw, accent_raw, target_is_dark)
        };

        let opacity = external
            .and_then(|t| t.opacity)
            .unwrap_or(config.opacity)
            .clamp(0.05, 1.0);

        Self {
            is_dark: target_is_dark,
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
            danger: if target_is_dark {
                Color::from_rgb8(0xf7, 0x76, 0x8e)
            } else {
                Color::from_rgb8(0xc9, 0x38, 0x55)
            },
        }
    }
}

/// Luminancia relativa WCAG para distinguir fondos oscuros y claros.
fn relative_luminance(c: Color) -> f32 {
    let to_linear = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * to_linear(c.r) + 0.7152 * to_linear(c.g) + 0.0722 * to_linear(c.b)
}

fn is_dark_color(c: Color) -> bool {
    relative_luminance(c) < 0.25
}

/// Convierte RGB sRGB (`0..=1`) a HSL (`h` en `0..360`, `s` y `l` en `0..=1`).
fn rgb_to_hsl(c: Color) -> (f32, f32, f32) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let delta = max - min;
    let l = (max + min) * 0.5;

    if delta <= f32::EPSILON {
        return (0.0, 0.0, l);
    }

    let s = if l < 0.5 {
        delta / (max + min)
    } else {
        delta / (2.0 - max - min)
    };

    let mut h = if (max - c.r).abs() <= f32::EPSILON {
        ((c.g - c.b) / delta).rem_euclid(6.0)
    } else if (max - c.g).abs() <= f32::EPSILON {
        (c.b - c.r) / delta + 2.0
    } else {
        (c.r - c.g) / delta + 4.0
    };
    h *= 60.0;
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Convierte HSL (`h` en `0..360`, `s` y `l` en `0..=1`) a RGB opaco.
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c * 0.5;

    let (r, g, b) = match (h / 60.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    Color::from_rgb(
        (r + m).clamp(0.0, 1.0),
        (g + m).clamp(0.0, 1.0),
        (b + m).clamp(0.0, 1.0),
    )
}

/// Invierte la polaridad (oscuro ↔ claro) conservando los matices y carácter de la paleta.
fn adapt_palette_polarity(
    bg: Color,
    bar: Color,
    text: Color,
    accent: Color,
    target_is_dark: bool,
) -> (Color, Color, Color, Color) {
    let (bg_h, bg_s, bg_l) = rgb_to_hsl(bg);
    let (bar_h, bar_s, _bar_l) = rgb_to_hsl(bar);
    let (text_h, text_s, text_l) = rgb_to_hsl(text);
    let (accent_h, accent_s, accent_l) = rgb_to_hsl(accent);

    // Si el fondo es casi neutro pero el texto tiene tinte marcado (p. ej. Gruvbox),
    // conserva un matiz suave del texto para no perder el carácter de la paleta.
    let borrow_text_tint = bg_s < 0.04 && text_s > 0.25;
    let eff_bg_h = if borrow_text_tint { text_h } else { bg_h };
    let eff_bar_h = if borrow_text_tint { text_h } else { bar_h };

    if target_is_dark {
        let new_bg_s = if borrow_text_tint {
            0.12
        } else {
            (bg_s * 0.70).min(0.32)
        };
        let new_bg_l = (0.09 + (1.0 - bg_l) * 0.30).clamp(0.09, 0.16);

        let new_bar_s = if borrow_text_tint {
            0.14
        } else {
            (bar_s * 0.75).min(0.32)
        };
        let new_bar_l = (new_bg_l - 0.032).clamp(0.055, 0.12);

        let new_text_s = (text_s * 0.55).min(0.32);
        let new_text_l = (0.86 - text_l * 0.18).clamp(0.76, 0.88);

        let new_accent_s = if accent_s < 0.08 {
            accent_s
        } else {
            accent_s.clamp(0.42, 0.90)
        };
        let new_accent_l = accent_l.clamp(0.66, 0.78);

        (
            hsl_to_rgb(eff_bg_h, new_bg_s, new_bg_l),
            hsl_to_rgb(eff_bar_h, new_bar_s, new_bar_l),
            hsl_to_rgb(text_h, new_text_s, new_text_l),
            hsl_to_rgb(accent_h, new_accent_s, new_accent_l),
        )
    } else {
        let new_bg_s = if borrow_text_tint {
            0.10
        } else {
            (bg_s * 0.65).min(0.28)
        };
        let new_bg_l = (0.97 - bg_l * 0.25).clamp(0.89, 0.96);

        let new_bar_s = if borrow_text_tint {
            0.12
        } else {
            (bar_s * 0.70).min(0.30)
        };
        let new_bar_l = (new_bg_l - 0.065).clamp(0.81, 0.91);

        let new_text_s = (text_s * 0.55).min(0.32);
        let new_text_l = (0.14 + (1.0 - text_l) * 0.25).clamp(0.14, 0.26);

        let new_accent_s = if accent_s < 0.08 {
            accent_s
        } else {
            accent_s.clamp(0.45, 0.85)
        };
        let new_accent_l = accent_l.clamp(0.28, 0.42);

        (
            hsl_to_rgb(eff_bg_h, new_bg_s, new_bg_l),
            hsl_to_rgb(eff_bar_h, new_bar_s, new_bar_l),
            hsl_to_rgb(text_h, new_text_s, new_text_l),
            hsl_to_rgb(accent_h, new_accent_s, new_accent_l),
        )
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
            color: Color::from_rgba(0.0, 0.0, 0.0, if palette.is_dark { 0.45 } else { 0.18 }),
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
                    let shade = if palette.is_dark {
                        Color::WHITE
                    } else {
                        Color::BLACK
                    };
                    blend(base_bg, shade, 0.14)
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
                let shade = if palette.is_dark {
                    Color::WHITE
                } else {
                    Color::BLACK
                };
                blend(palette.accent_opaque, shade, 0.12)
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

/// Botón minimalista con icono vectorial de sol (en tema oscuro) o luna (en tema claro).
///
/// Usa primitivas `fill_quad` con radios circulares para renderizar nítido tanto con
/// `wgpu` como con `tiny-skia`, sin depender de fuentes ni crates externos.
pub fn theme_toggle_button<'a, Message: Clone + 'a>(
    palette: Palette,
    on_press: Message,
) -> Element<'a, Message> {
    Element::new(ThemeToggleButton { palette, on_press })
}

struct ThemeToggleButton<Message> {
    palette: Palette,
    on_press: Message,
}

impl<Message: Clone> Widget<Message, Theme, iced::Renderer> for ThemeToggleButton<Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(22.0), Length::Fixed(20.0))
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fixed(22.0), Length::Fixed(20.0), Size::new(22.0, 20.0));
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let hovered = cursor.is_over(bounds);
        let bg = if hovered {
            self.palette.hover_bg
        } else {
            self.palette.bar_opaque
        };
        let icon_color = if hovered {
            self.palette.accent_opaque
        } else {
            self.palette.text_muted
        };

        if hovered {
            renderer::Renderer::fill_quad(
                renderer,
                renderer::Quad {
                    bounds,
                    border: Border {
                        radius: 4.0.into(),
                        ..Border::default()
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(bg),
            );
        }

        let center = Point::new(bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5);
        let fill_circle = |renderer: &mut iced::Renderer, cx: f32, cy: f32, radius: f32, color: Color| {
            let d = radius * 2.0;
            renderer::Renderer::fill_quad(
                renderer,
                renderer::Quad {
                    bounds: Rectangle::new(Point::new(cx - radius, cy - radius), Size::new(d, d)),
                    border: Border {
                        radius: radius.into(),
                        ..Border::default()
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(color),
            );
        };

        if self.palette.is_dark {
            // Sol: indica que al pulsar se cambia a tema claro.
            fill_circle(renderer, center.x, center.y, 2.8, icon_color);
            let ray_dist = 5.1;
            let ray_r = 0.95;
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let rx = center.x + angle.cos() * ray_dist;
                let ry = center.y + angle.sin() * ray_dist;
                fill_circle(renderer, rx, ry, ray_r, icon_color);
            }
        } else {
            // Luna creciente: indica que al pulsar se cambia a tema oscuro.
            fill_circle(renderer, center.x - 0.3, center.y + 0.2, 5.2, icon_color);
            fill_circle(renderer, center.x + 2.3, center.y - 1.9, 4.4, bg);
        }
    }

    fn update(
        &mut self,
        _tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if cursor.is_over(layout.bounds()) {
                shell.publish(self.on_press.clone());
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::THEME_PRESETS;

    fn hue_diff(a: f32, b: f32) -> f32 {
        let d = (a - b).abs().rem_euclid(360.0);
        d.min(360.0 - d)
    }

    fn contrast_ratio(a: Color, b: Color) -> f32 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn dark_presets_adapt_to_light_preserving_accent_hue_and_contrast() {
        for preset in THEME_PRESETS {
            let cfg = Config {
                colors: preset.to_colors(),
                theme_mode: ThemeMode::Light,
                follow_external_theme: false,
                ..Config::default()
            };
            let dark_accent = parse_hex_color(preset.accent, Color::BLACK);
            let light_palette = Palette::from_effective(&cfg, None, Some(true));

            assert!(!light_palette.is_dark, "{} debe ser claro", preset.name);
            assert!(
                relative_luminance(light_palette.background_translucent) > 0.65,
                "{} fondo claro",
                preset.name
            );
            assert!(
                contrast_ratio(light_palette.background_translucent, light_palette.text_opaque)
                    > 7.0,
                "{} contraste suficiente",
                preset.name
            );

            let (orig_h, _, _) = rgb_to_hsl(dark_accent);
            let (new_h, _, _) = rgb_to_hsl(light_palette.accent_opaque);
            assert!(
                hue_diff(orig_h, new_h) < 5.0,
                "{}: matiz del acento cambiado de {orig_h} a {new_h}",
                preset.name
            );
        }
    }

    #[test]
    fn light_external_theme_adapts_to_dark_preserving_hue_and_contrast() {
        let cfg = Config {
            theme_mode: ThemeMode::Dark,
            follow_external_theme: true,
            ..Config::default()
        };
        let ext = ExternalTheme {
            background: Some("#fdf6e3".to_string()),
            text: Some("#4d4133".to_string()),
            accent: Some("#d35400".to_string()),
            bar: Some("#f0e6cc".to_string()),
            ..ExternalTheme::default()
        };
        let palette = Palette::from_effective(&cfg, Some(&ext), Some(false));
        assert!(palette.is_dark);
        assert!(relative_luminance(palette.background_translucent) < 0.08);
        assert!(contrast_ratio(palette.background_translucent, palette.text_opaque) > 7.0);

        let (orig_h, _, _) = rgb_to_hsl(parse_hex_color("#d35400", Color::BLACK));
        let (new_h, _, _) = rgb_to_hsl(palette.accent_opaque);
        assert!(
            hue_diff(orig_h, new_h) < 5.0,
            "matiz del acento cambiado de {orig_h} a {new_h}"
        );
    }

    #[test]
    fn auto_mode_follows_external_or_system_appropriately() {
        let cfg_auto = Config::default();
        assert!(Palette::from_effective(&cfg_auto, None, Some(true)).is_dark);
        assert!(!Palette::from_effective(&cfg_auto, None, Some(false)).is_dark);

        // Con theme.toml explícito claro, auto respeta su polaridad aunque el sistema esté oscuro.
        let ext_light = ExternalTheme {
            background: Some("#f7f4ee".to_string()),
            text: Some("#2b2620".to_string()),
            accent: Some("#3a7bd5".to_string()),
            ..ExternalTheme::default()
        };
        let p = Palette::from_effective(&cfg_auto, Some(&ext_light), Some(true));
        assert!(!p.is_dark);
        assert_eq!(
            p.background_translucent,
            Color {
                a: cfg_auto.opacity,
                ..parse_hex_color("#f7f4ee", Color::BLACK)
            }
        );

        // Con tema externo desactivado (preset manual), auto no invierte el preset.
        let cfg_manual = Config {
            follow_external_theme: false,
            theme_mode: ThemeMode::Auto,
            ..Config::default()
        };
        assert!(Palette::from_effective(&cfg_manual, None, Some(false)).is_dark);
    }
}
