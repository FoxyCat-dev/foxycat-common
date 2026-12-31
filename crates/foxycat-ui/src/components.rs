//! Reusable FoxyCat UI components built on iced (`SPEC-COMMON-001`
//! FR-COMMON-024/025).
//!
//! Every builder accepts a [`FoxyTheme`] value and derives colors, radii,
//! spacing, and typography from its tokens. Returned widgets are standard iced
//! widgets so callers can still configure ids, widths, and callbacks.

use foxycat_theme::{Color as TokenColor, Theme as FoxyTheme};
use iced::widget::button::Button;
use iced::widget::container::{Container, Style as ContainerStyle};
use iced::widget::image;
use iced::widget::text_input::TextInput;
use iced::widget::{button, column, container, image as image_widget, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::style;

fn action_padding(tokens: &FoxyTheme) -> [f32; 2] {
    [
        tokens.spacing.xs + tokens.spacing.small,
        tokens.spacing.large,
    ]
}

fn field_padding(tokens: &FoxyTheme) -> [f32; 2] {
    [
        tokens.spacing.xs + tokens.spacing.small,
        tokens.spacing.large,
    ]
}

fn row_padding(tokens: &FoxyTheme) -> [f32; 2] {
    [
        tokens.spacing.medium,
        tokens.spacing.medium + tokens.spacing.xs,
    ]
}

/// Visual family for [`action_button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionButtonKind {
    Primary,
    Secondary,
    Destructive,
    Toggle { active: bool },
}

/// Options for [`action_button`]. Padding defaults to the token-derived action
/// padding when `None`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionButtonOptions {
    pub kind: ActionButtonKind,
    pub focused: bool,
    pub padding: Option<[f32; 2]>,
}

impl ActionButtonOptions {
    pub fn primary() -> Self {
        Self {
            kind: ActionButtonKind::Primary,
            focused: false,
            padding: None,
        }
    }

    pub fn secondary() -> Self {
        Self {
            kind: ActionButtonKind::Secondary,
            focused: false,
            padding: None,
        }
    }

    /// Destructive action (neutral fill, error-colored label).
    pub fn destructive() -> Self {
        Self {
            kind: ActionButtonKind::Destructive,
            focused: false,
            padding: None,
        }
    }

    pub fn toggle(active: bool) -> Self {
        Self {
            kind: ActionButtonKind::Toggle { active },
            focused: false,
            padding: None,
        }
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn padding(mut self, padding: [f32; 2]) -> Self {
        self.padding = Some(padding);
        self
    }
}

/// Action button with arbitrary content (labels, icon+label rows, icons),
/// token-derived styling and an explicit keyboard focus ring.
pub fn action_button<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    content: impl Into<Element<'a, Message>>,
    message: Message,
    options: ActionButtonOptions,
) -> Button<'a, Message> {
    let style_tokens = tokens.clone();
    let padding = options.padding.unwrap_or_else(|| action_padding(tokens));
    let kind = options.kind;
    let focused = options.focused;
    button(content.into())
        .on_press(message)
        .padding(padding)
        .style(move |_, status| {
            let base = match kind {
                ActionButtonKind::Primary => style::primary_button(&style_tokens, status),
                ActionButtonKind::Secondary => style::secondary_button(&style_tokens, status),
                ActionButtonKind::Destructive => style::destructive_button(&style_tokens, status),
                ActionButtonKind::Toggle { active } => {
                    style::toggle_button(&style_tokens, active, status)
                }
            };
            style::with_focus_ring(&style_tokens, base, focused)
        })
}

/// Primary action button (filled FoxyCat accent, borderless, compact radius).
pub fn primary_button<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    label: impl Into<String>,
    message: Message,
) -> Button<'a, Message> {
    action_button(
        tokens,
        text(label.into())
            .size(tokens.typography.font_size_body)
            .font(style::medium_font(tokens)),
        message,
        ActionButtonOptions::primary(),
    )
}

/// Secondary dialog/action button with a subtle borderless fill.
pub fn secondary_button<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    label: impl Into<String>,
    message: Message,
) -> Button<'a, Message> {
    action_button(
        tokens,
        text(label.into())
            .size(tokens.typography.font_size_body)
            .font(style::medium_font(tokens)),
        message,
        ActionButtonOptions::secondary(),
    )
}

/// Destructive action button (neutral fill, error-colored label).
pub fn destructive_button<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    label: impl Into<String>,
    message: Message,
) -> Button<'a, Message> {
    action_button(
        tokens,
        text(label.into())
            .size(tokens.typography.font_size_body)
            .font(style::medium_font(tokens)),
        message,
        ActionButtonOptions::destructive(),
    )
}

/// Toggle/selectable button: transparent or softly hovered when inactive,
/// secondary-blue tinted when active.
pub fn toggle_button<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    label: impl Into<String>,
    message: Message,
    active: bool,
) -> Button<'a, Message> {
    action_button(
        tokens,
        text(label.into())
            .size(tokens.typography.font_size_body)
            .font(style::medium_font(tokens)),
        message,
        ActionButtonOptions::toggle(active),
    )
}

/// Icon + body label content for [`action_button`] (image handle based, never
/// a text glyph icon).
pub fn icon_label<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    icon: image::Handle,
    icon_size: f32,
    label: impl Into<String>,
) -> Element<'a, Message> {
    let label_tokens = tokens.clone();
    row![
        image_widget(icon)
            .width(Length::Fixed(icon_size))
            .height(Length::Fixed(icon_size)),
        text(label.into())
            .size(tokens.typography.font_size_body)
            .style(move |_| style::text_style(&label_tokens)),
    ]
    .spacing(tokens.spacing.medium)
    .align_y(Alignment::Center)
    .into()
}

/// Square flat icon button using an image handle and the toggle-button states.
pub fn icon_button<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    icon: image::Handle,
    message: Message,
    active: bool,
) -> Button<'a, Message> {
    let padding = tokens.spacing.xs + tokens.spacing.small;
    let icon_size = tokens.typography.font_size_large + tokens.spacing.xs;
    icon_button_sized(tokens, icon, icon_size, padding, message, active)
}

/// Compact/custom-sized icon button preserving the shared toggle-button style.
pub fn icon_button_sized<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    icon: image::Handle,
    icon_size: f32,
    padding: f32,
    message: Message,
    active: bool,
) -> Button<'a, Message> {
    action_button(
        tokens,
        image_widget(icon)
            .width(Length::Fixed(icon_size))
            .height(Length::Fixed(icon_size)),
        message,
        ActionButtonOptions::toggle(active).padding([padding, padding]),
    )
}

/// Full-width flat menu/list row with an icon image, label, optional secondary
/// line, and selected tint.
#[allow(clippy::too_many_arguments)]
pub fn icon_menu_row<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    icon: image::Handle,
    icon_size: f32,
    label: impl Into<String>,
    secondary: Option<String>,
    selected: bool,
    message: Message,
) -> Button<'a, Message> {
    let style_tokens = tokens.clone();
    let label_size = tokens.typography.font_size_body;
    let label_font = style::medium_font(tokens);
    let secondary_tokens = tokens.clone();
    let mut labels: Vec<Element<'a, Message>> = vec![
        text(label.into())
            .size(label_size)
            .font(label_font)
            .style(move |_| style::text_style(tokens))
            .into(),
    ];
    if let Some(secondary) = secondary {
        labels.push(
            text(secondary)
                .size(secondary_tokens.typography.font_size_small)
                .style(move |_| style::muted_text_style(&secondary_tokens))
                .into(),
        );
    }
    let content = row![
        image_widget(icon)
            .width(Length::Fixed(icon_size))
            .height(Length::Fixed(icon_size)),
        column(labels)
            .spacing(tokens.spacing.xs / 2.0)
            .width(Length::Fill),
    ]
    .spacing(tokens.spacing.small)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    button(content)
        .on_press(message)
        .padding(row_padding(tokens))
        .width(Length::Fill)
        .style(move |_, status| style::toggle_button(&style_tokens, selected, status))
}

/// Theme-styled inset text input (dark field, subtle resting edge, focus ring).
pub fn text_input<'a, Message: Clone + 'a>(
    tokens: &'a FoxyTheme,
    placeholder: &'a str,
    value: &'a str,
) -> TextInput<'a, Message> {
    let input_tokens = tokens.clone();
    iced::widget::text_input(placeholder, value)
        .padding(field_padding(tokens))
        .size(tokens.typography.font_size_body)
        .width(Length::Fill)
        .style(move |_, status| style::text_input(&input_tokens, status))
}

/// Labeled form field: muted small label, supplied input widget, optional
/// inline error text. Returns a full-width column element.
pub fn form_field<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    label: impl Into<String>,
    input: impl Into<Element<'a, Message>>,
    error: Option<String>,
) -> Element<'a, Message> {
    let label_tokens = tokens.clone();
    let mut items: Vec<Element<'a, Message>> = vec![
        text(label.into())
            .size(tokens.typography.font_size_small)
            .style(move |_| style::muted_text_style(&label_tokens))
            .into(),
        input.into(),
    ];
    if let Some(error) = error {
        let error_color = tokens.colors.error;
        items.push(
            text(error)
                .size(tokens.typography.font_size_small)
                .style(move |_| style::colored_text_style(error_color))
                .into(),
        );
    }
    column(items)
        .spacing(tokens.spacing.small)
        .width(Length::Fill)
        .into()
}

/// Borderless rounded surface container used for cards and dialog surfaces.
pub fn card<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    content: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    let card_tokens = tokens.clone();
    container(content)
        .padding(tokens.spacing.xl + tokens.spacing.small)
        .width(Length::Fill)
        .style(move |_| style::surface(&card_tokens))
}

/// Borderless token-derived style for tinted status/error/notice banners.
pub fn banner_style(tokens: &FoxyTheme, color: TokenColor) -> ContainerStyle {
    ContainerStyle {
        text_color: Some(style::to_iced_color(tokens.colors.text)),
        background: Some(Background::Color(style::to_iced_color(style::mix(
            tokens.colors.surface,
            color,
            0.16,
        )))),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: tokens.radii.medium.into(),
        },
        ..Default::default()
    }
}

/// Tinted flat status/error/notice banner.
pub fn banner<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    message: impl Into<String>,
    color: TokenColor,
) -> Container<'a, Message> {
    let style_tokens = tokens.clone();
    container(
        text(message.into())
            .size(tokens.typography.font_size_small)
            .style(move |_| style::colored_text_style(color)),
    )
    .padding(row_padding(tokens))
    .width(Length::Fill)
    .style(move |_| banner_style(&style_tokens, color))
}

/// Theme-colored section heading.
pub fn section_heading<'a, Message: 'a>(
    tokens: &'a FoxyTheme,
    label: impl Into<String>,
) -> Element<'a, Message> {
    let heading_tokens = tokens.clone();
    text(label.into())
        .size(tokens.typography.font_size_body)
        .font(style::medium_font(tokens))
        .style(move |_| style::text_style(&heading_tokens))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::button::Status as ButtonStatus;
    use iced::widget::image::Handle;

    fn alternate_theme() -> FoxyTheme {
        let mut alternate = FoxyTheme::default();
        alternate.colors.surface = TokenColor::opaque(0x22, 0x33, 0x44);
        alternate.colors.background = TokenColor::opaque(0x05, 0x06, 0x07);
        alternate.colors.primary = TokenColor::opaque(0xAA, 0xBB, 0xCC);
        alternate.colors.secondary = TokenColor::opaque(0x11, 0x22, 0x33);
        alternate.colors.text = TokenColor::opaque(0xEE, 0xEE, 0xEE);
        alternate.radii.small = 11.0;
        alternate.radii.medium = 13.0;
        alternate.spacing.large = 21.0;
        alternate.spacing.xl = 25.0;
        alternate
    }

    fn sample_icon() -> Handle {
        Handle::from_bytes(foxycat_theme::BUNDLED_ICONS[0].png)
    }

    /// REQ: FR-COMMON-024 — all shared component builders construct with the
    /// default and an alternate theme, and override token-derived styles.
    #[test]
    fn builders_construct_with_default_and_alternate_themes() {
        let default = FoxyTheme::default();
        let alternate = alternate_theme();
        for tokens in [&default, &alternate] {
            let _: Element<'_, ()> = primary_button(tokens, "Save", ()).into();
            let _: Element<'_, ()> = secondary_button(tokens, "Cancel", ()).into();
            let _: Element<'_, ()> = destructive_button(tokens, "Delete", ()).into();
            let _: Element<'_, ()> = toggle_button(tokens, "Top", (), true).into();
            let _: Element<'_, ()> = icon_button(tokens, sample_icon(), (), false).into();
            let _: Element<'_, ()> =
                icon_button_sized(tokens, sample_icon(), 14.0, 5.0, (), false).into();
            let _: Element<'_, ()> = action_button(
                tokens,
                icon_label::<()>(tokens, sample_icon(), 18.0, "Icon label"),
                (),
                ActionButtonOptions::secondary()
                    .focused(true)
                    .padding([4.0, 8.0]),
            )
            .into();
            let _: Element<'_, ()> = action_button(
                tokens,
                text("Toggle"),
                (),
                ActionButtonOptions::toggle(true),
            )
            .into();
            let _: Element<'_, ()> = icon_menu_row(
                tokens,
                sample_icon(),
                20.0,
                "Row",
                Some("Detail".into()),
                true,
                (),
            )
            .into();
            let input = text_input::<()>(tokens, "Path", "/tmp");
            let field = form_field(tokens, "Label", input, Some("Invalid".into()));
            let _: Element<'_, ()> = field;
            let _: Element<'_, ()> = card(tokens, text("Card")).into();
            let _: Element<'_, ()> = banner(tokens, "Notice", tokens.colors.error).into();
            let _: Element<'_, ()> = section_heading(tokens, "Section");
        }

        let base_banner = banner_style(&default, default.colors.error);
        let alt_banner = banner_style(&alternate, alternate.colors.error);
        assert_ne!(base_banner.background, alt_banner.background);
        assert_eq!(alt_banner.border.width, 0.0);
        assert_eq!(alt_banner.border.radius, alternate.radii.medium.into());
        assert_ne!(
            style::primary_button(&default, ButtonStatus::Active),
            style::primary_button(&alternate, ButtonStatus::Active)
        );
        assert_ne!(
            style::toggle_button(&default, true, ButtonStatus::Active),
            style::toggle_button(&alternate, true, ButtonStatus::Active)
        );
        let plain = style::primary_button(&default, ButtonStatus::Active);
        assert_eq!(style::with_focus_ring(&default, plain, false), plain);
        let focused = style::with_focus_ring(&default, plain, true);
        assert_eq!(
            focused.border.color,
            style::to_iced_color(default.colors.focus_ring)
        );
        assert_eq!(focused.border.width, 2.0);
        assert_eq!(focused.border.radius, default.radii.medium.into());
    }

    /// REQ: FR-COMMON-024 — icon-bearing components accept image handles and
    /// never require textual glyph icons.
    #[test]
    fn icon_components_take_image_handles() {
        let tokens = FoxyTheme::default();
        let handle = sample_icon();
        let _: Element<'_, ()> = icon_button(&tokens, handle.clone(), (), true).into();
        let _: Element<'_, ()> =
            icon_menu_row(&tokens, handle, 24.0, "App", None, false, ()).into();
    }
}
