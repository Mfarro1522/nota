//! Renderizado de documentos Markdown con la estética de `nota`.

use crate::app::Message;
use crate::theme::Palette;
use iced::widget::{
    checkbox, column, container, markdown, rich_text, row, rule, scrollable, text,
};
use iced::{alignment, Background, Border, Color, Element, Font, Length, Padding};
use std::path::Path;

/// Indica si la ruta corresponde a un documento Markdown por su extensión.
pub fn is_markdown_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
        })
}

/// Convierte el Markdown ya parseado en una vista de solo lectura con la paleta de la app.
pub fn view<'a>(
    items: &'a [markdown::Item],
    font: Font,
    palette: Palette,
    text_size: f32,
) -> Element<'a, Message> {
    let viewer = NotaViewer {
        text: palette.text_opaque,
        accent: palette.accent_opaque,
        border: palette.border_subtle,
        code_bg: palette.bar_opaque,
    };
    let style = markdown::Style {
        font,
        inline_code_highlight: markdown::Highlight {
            background: Background::Color(palette.bar_opaque),
            border: Border {
                color: palette.border_subtle,
                width: 1.0,
                radius: 3.0.into(),
            },
        },
        inline_code_padding: Padding::new(0.0).left(3.0).right(3.0),
        inline_code_color: palette.accent_opaque,
        inline_code_font: font,
        code_block_font: font,
        link_color: palette.accent_opaque,
    };
    let settings = markdown::Settings::with_text_size(text_size, style);

    let body = markdown::view_with(items, settings, &viewer);

    container(
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([14, 18])),
        )
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[derive(Debug, Clone, Copy)]
struct NotaViewer {
    text: Color,
    accent: Color,
    border: Color,
    code_bg: Color,
}

impl<'a> markdown::Viewer<'a, Message> for NotaViewer {
    fn on_link_click(_url: markdown::Uri) -> Message {
        Message::Noop
    }

    fn heading(
        &self,
        settings: markdown::Settings,
        level: &'a markdown::HeadingLevel,
        text: &'a markdown::Text,
        index: usize,
    ) -> Element<'a, Message> {
        let size = match level {
            markdown::HeadingLevel::H1 => settings.h1_size,
            markdown::HeadingLevel::H2 => settings.h2_size,
            markdown::HeadingLevel::H3 => settings.h3_size,
            markdown::HeadingLevel::H4 => settings.h4_size,
            markdown::HeadingLevel::H5 => settings.h5_size,
            markdown::HeadingLevel::H6 => settings.h6_size,
        };
        let padding = if index > 0 {
            Padding::ZERO.top(settings.text_size / 2.0)
        } else {
            Padding::ZERO
        };

        container(
            rich_text(text.spans(settings.style))
                .on_link_click(Self::on_link_click)
                .font(settings.style.font)
                .size(size)
                .color(self.accent),
        )
        .padding(padding)
        .into()
    }

    fn paragraph(
        &self,
        settings: markdown::Settings,
        text: &markdown::Text,
    ) -> Element<'a, Message> {
        rich_text(text.spans(settings.style))
            .on_link_click(Self::on_link_click)
            .font(settings.style.font)
            .size(settings.text_size)
            .color(self.text)
            .into()
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        _language: Option<&'a str>,
        _code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let font = settings.style.code_block_font;
        let (text_color, code_bg, border) = (self.text, self.code_bg, self.border);
        let code = scrollable(
            container(column(lines.iter().map(|line| {
                rich_text(line.spans(settings.style))
                    .on_link_click(Self::on_link_click)
                    .font(font)
                    .size(settings.code_size)
                    .color(self.text)
                    .into()
            })))
            .padding(settings.code_size),
        )
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::default()
                .width(settings.code_size / 2.0)
                .scroller_width(settings.code_size / 2.0),
        ));

        container(code)
            .width(Length::Fill)
            .padding(settings.code_size / 4.0)
            .style(move |_theme| container::Style {
                text_color: Some(text_color),
                background: Some(Background::Color(code_bg)),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    fn unordered_list(
        &self,
        settings: markdown::Settings,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, Message> {
        column(bullets.iter().map(|bullet| {
            let items = bullet_items(bullet);
            let marker: Element<'a, Message> = match bullet {
                markdown::Bullet::Point { .. } => text("•")
                    .size(settings.text_size)
                    .font(settings.style.font)
                    .color(self.accent)
                    .into(),
                markdown::Bullet::Task { done, .. } => container(
                    checkbox(*done).size(settings.text_size),
                )
                .center_y(
                    text::LineHeight::default()
                        .to_absolute(settings.text_size),
                )
                .into(),
            };

            row![
                marker,
                nested_items(self, settings, items),
            ]
            .spacing(settings.spacing)
            .into()
        }))
        .spacing(settings.spacing * 0.75)
        .padding([0.0, settings.spacing.0])
        .into()
    }

    fn ordered_list(
        &self,
        settings: markdown::Settings,
        start: u64,
        bullets: &'a [markdown::Bullet],
    ) -> Element<'a, Message> {
        let digits = ((start + bullets.len() as u64).max(1) as f32)
            .log10()
            .ceil();

        column(bullets.iter().enumerate().map(|(i, bullet)| {
            let items = bullet_items(bullet);
            row![
                text!("{}.", i as u64 + start)
                    .size(settings.text_size)
                    .font(settings.style.font)
                    .color(self.accent)
                    .align_x(alignment::Horizontal::Right)
                    .width(settings.text_size * ((digits / 2.0).ceil() + 1.0)),
                nested_items(self, settings, items),
            ]
            .spacing(settings.spacing)
            .into()
        }))
        .spacing(settings.spacing * 0.75)
        .into()
    }

    fn quote(
        &self,
        settings: markdown::Settings,
        contents: &'a [markdown::Item],
    ) -> Element<'a, Message> {
        let accent = self.accent;
        let bar = rule::vertical(4).style(move |_theme| rule::Style {
            color: accent,
            radius: 2.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        });

        row![
            bar,
            column(
                contents
                    .iter()
                    .enumerate()
                    .map(|(i, item)| markdown::item(self, settings, item, i)),
            )
            .spacing(settings.spacing.0),
        ]
        .height(Length::Shrink)
        .spacing(settings.spacing.0)
        .into()
    }

    fn rule(&self, _settings: markdown::Settings) -> Element<'a, Message> {
        let color = self.border;
        rule::horizontal(1)
            .style(move |_theme| rule::Style {
                color,
                radius: 0.0.into(),
                fill_mode: rule::FillMode::Full,
                snap: true,
            })
            .into()
    }
}

fn bullet_items(bullet: &markdown::Bullet) -> &[markdown::Item] {
    match bullet {
        markdown::Bullet::Point { items } | markdown::Bullet::Task { items, .. } => items,
    }
}

fn nested_items<'a>(
    viewer: &NotaViewer,
    settings: markdown::Settings,
    items: &'a [markdown::Item],
) -> Element<'a, Message> {
    markdown::view_with(
        items,
        markdown::Settings {
            spacing: settings.spacing * 0.6,
            ..settings
        },
        viewer,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn detects_markdown_extensions() {
        assert!(is_markdown_path(&PathBuf::from("nota.md")));
        assert!(is_markdown_path(&PathBuf::from("nota.MARKDOWN")));
        assert!(!is_markdown_path(&PathBuf::from("nota.txt")));
        assert!(!is_markdown_path(&PathBuf::from("nota")));
    }
}
