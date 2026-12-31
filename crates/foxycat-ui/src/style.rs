//! Theme-aware iced styling helpers (FR-COMMON-019, FR-COMMON-006).
//!
//! Every helper takes a [`foxycat_theme::Theme`] value and derives colors,
//! radii, typography, and states from its tokens. Components pass the theme as
//! data (no compile-time global) so a future theme system can swap themes
//! without changing component APIs.

use foxycat_theme::{Color as TokenColor, Theme as FoxyTheme};
use iced::font::{Family, Weight};
use iced::theme::Palette;
use iced::widget::button;
use iced::widget::container::Style as ContainerStyle;
use iced::widget::text::Style as TextStyle;
use iced::widget::text_input::{Status as TextInputStatus, Style as TextInputStyle};
use iced::{Background, Border, Color, Font, Shadow, Theme as IcedTheme};

/// Builds an iced [`Theme`] with FoxyCat's palette tokens for widgets that use
/// the catalog defaults.
pub fn iced_theme(tokens: &FoxyTheme) -> IcedTheme {
    let colors = &tokens.colors;
    IcedTheme::custom(
        "FoxyCat",
        Palette {
            background: to_iced_color(colors.background),
            text: to_iced_color(colors.text),
            primary: to_iced_color(colors.primary),
            success: to_iced_color(colors.success),
            warning: to_iced_color(colors.warning),
            danger: to_iced_color(colors.error),
        },
    )
}

/// Converts a theme sRGB token color into an iced color.
pub fn to_iced_color(color: TokenColor) -> Color {
    Color::from_rgba8(color.r, color.g, color.b, f32::from(color.a) / 255.0)
}

/// Maps numeric font weights (100–900) to the closest iced [`Weight`].
pub fn weight_from_u16(value: u16) -> Weight {
    match value {
        0..=149 => Weight::Thin,
        150..=249 => Weight::ExtraLight,
        250..=349 => Weight::Light,
        350..=499 => Weight::Normal,
        500..=549 => Weight::Medium,
        550..=649 => Weight::Semibold,
        650..=749 => Weight::Bold,
        750..=849 => Weight::ExtraBold,
        _ => Weight::Black,
    }
}

/// UI (non-monospace) font from the theme typography tokens.
pub fn ui_font(tokens: &FoxyTheme) -> Font {
    Font {
        weight: weight_from_u16(tokens.typography.font_weight_regular),
        ..Font::DEFAULT
    }
}

/// Medium-weight UI font used for control labels and headings.
pub fn medium_font(tokens: &FoxyTheme) -> Font {
    Font {
        weight: weight_from_u16(tokens.typography.font_weight_medium),
        ..Font::DEFAULT
    }
}

/// Bold-weight UI font used for prominent headings and titles.
pub fn bold_font(tokens: &FoxyTheme) -> Font {
    Font {
        weight: weight_from_u16(tokens.typography.font_weight_bold),
        ..Font::DEFAULT
    }
}

/// Monospace font from the theme typography tokens.
pub fn mono_font(tokens: &FoxyTheme) -> Font {
    Font {
        family: Family::Monospace,
        weight: weight_from_u16(tokens.typography.font_weight_regular),
        ..Font::DEFAULT
    }
}

/// Iconic text style using the theme's text color.
pub fn text_style(tokens: &FoxyTheme) -> TextStyle {
    TextStyle {
        color: Some(to_iced_color(tokens.colors.text)),
    }
}

/// Muted text style using the theme's `text_muted` color.
pub fn muted_text_style(tokens: &FoxyTheme) -> TextStyle {
    TextStyle {
        color: Some(to_iced_color(tokens.colors.text_muted)),
    }
}

/// Text style with an explicit token color (for example `error`/`success`).
pub fn colored_text_style(color: TokenColor) -> TextStyle {
    TextStyle {
        color: Some(to_iced_color(color)),
    }
}

/// Base container style: inherits the theme text color, transparent surface.
pub fn container(tokens: &FoxyTheme) -> ContainerStyle {
    ContainerStyle {
        text_color: Some(to_iced_color(tokens.colors.text)),
        ..Default::default()
    }
}

/// Opened/plain surface container (borderless BreezeDark-style surface with
/// medium radius). Elevation is expressed by the surface token, not outlines.
pub fn surface(tokens: &FoxyTheme) -> ContainerStyle {
    ContainerStyle {
        text_color: Some(to_iced_color(tokens.colors.text)),
        background: Some(Background::Color(to_iced_color(tokens.colors.surface))),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: tokens.radii.large.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

/// Desktop/background container (background color, no border).
pub fn background(tokens: &FoxyTheme) -> ContainerStyle {
    ContainerStyle {
        text_color: Some(to_iced_color(tokens.colors.text)),
        background: Some(Background::Color(to_iced_color(tokens.colors.background))),
        ..Default::default()
    }
}

/// Dimmed scrim container used behind launcher/modal overlays.
pub fn scrim(tokens: &FoxyTheme) -> ContainerStyle {
    ContainerStyle {
        text_color: Some(to_iced_color(tokens.colors.text)),
        background: Some(Background::Color(to_iced_color(tokens.colors.scrim))),
        ..Default::default()
    }
}

/// Applies the token-derived focus ring border to an action button style when
/// `focused` is set (FR-SHELL-017 / FR-PORTAL-009 keyboard focus feedback).
pub fn with_focus_ring(
    tokens: &FoxyTheme,
    mut base: button::Style,
    focused: bool,
) -> button::Style {
    if focused {
        base.border = Border {
            color: to_iced_color(tokens.colors.focus_ring),
            width: 2.0,
            radius: tokens.radii.medium.into(),
        };
    }
    base
}

/// Primary accent button style (fluorescent orange by default) with
/// state-dependent background/text colors and compact borderless radius.
pub fn primary_button(tokens: &FoxyTheme, status: button::Status) -> button::Style {
    let colors = &tokens.colors;
    let background = match status {
        button::Status::Active => colors.primary,
        button::Status::Hovered => mix(colors.primary, colors.text, 0.14),
        button::Status::Pressed => mix(colors.primary, colors.background, 0.22),
        button::Status::Disabled => mix(colors.surface, colors.background, 0.35),
    };
    let text_color = match status {
        button::Status::Disabled => colors.text_muted,
        _ => colors.on_primary,
    };
    button::Style {
        background: Some(Background::Color(to_iced_color(background))),
        text_color: to_iced_color(text_color),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: tokens.radii.medium.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

/// Destructive action button style: neutral surface with error-colored label
/// and a restrained error tint on hover/press (macOS alert destructive role).
pub fn destructive_button(tokens: &FoxyTheme, status: button::Status) -> button::Style {
    let colors = &tokens.colors;
    let background = match status {
        button::Status::Active => mix(colors.surface, colors.text, 0.05),
        button::Status::Hovered => mix(colors.surface, colors.error, 0.16),
        button::Status::Pressed => mix(colors.surface, colors.error, 0.26),
        button::Status::Disabled => mix(colors.surface, colors.background, 0.3),
    };
    let text_color = match status {
        button::Status::Disabled => colors.text_muted,
        _ => colors.error,
    };
    button::Style {
        background: Some(Background::Color(to_iced_color(background))),
        text_color: to_iced_color(text_color),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: tokens.radii.medium.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

/// Borderless secondary button style: a subtle raised fill at rest, brighter
/// on hover, darker while pressed, matching BreezeDark/dialog controls.
pub fn secondary_button(tokens: &FoxyTheme, status: button::Status) -> button::Style {
    let colors = &tokens.colors;
    let background = match status {
        button::Status::Active => mix(colors.surface, colors.text, 0.05),
        button::Status::Hovered => mix(colors.surface, colors.text, 0.12),
        button::Status::Pressed => mix(colors.surface, colors.text, 0.19),
        button::Status::Disabled => mix(colors.surface, colors.background, 0.3),
    };
    let text_color = match status {
        button::Status::Disabled => colors.text_muted,
        _ => colors.text,
    };
    button::Style {
        background: Some(Background::Color(to_iced_color(background))),
        text_color: to_iced_color(text_color),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: tokens.radii.medium.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

/// Flat selectable/toggle action (tabs, launcher rows, segmented choices):
/// transparent or softly hovered when inactive, with a restrained
/// secondary-blue tint when active. Never outlined.
pub fn toggle_button(tokens: &FoxyTheme, active: bool, status: button::Status) -> button::Style {
    let colors = &tokens.colors;
    let base = colors.surface;
    let ink = colors.text;
    let (background, text_color) = match (active, status) {
        (true, button::Status::Active) => (Some(mix(base, colors.secondary, 0.28)), ink),
        (true, button::Status::Hovered) => (Some(mix(base, colors.secondary, 0.36)), ink),
        (true, button::Status::Pressed) => (Some(mix(base, colors.secondary, 0.46)), ink),
        (true, button::Status::Disabled) => (None, colors.text_muted),
        (false, button::Status::Active) => (None, ink),
        (false, button::Status::Hovered) => (Some(mix(base, ink, 0.09)), ink),
        (false, button::Status::Pressed) => (Some(mix(base, ink, 0.15)), ink),
        (false, button::Status::Disabled) => (None, colors.text_muted),
    };
    button::Style {
        background: background.map(|color| Background::Color(to_iced_color(color))),
        text_color: to_iced_color(text_color),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: tokens.radii.medium.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

/// BreezeDark-style line edit: dark inset field with a faint resting edge and
/// a clear focus ring (resting/hover edges stay low-contrast, not outlined).
pub fn text_input(tokens: &FoxyTheme, status: TextInputStatus) -> TextInputStyle {
    let colors = &tokens.colors;
    let focused = matches!(status, TextInputStatus::Focused { .. });
    let hovered = matches!(status, TextInputStatus::Hovered)
        || matches!(status, TextInputStatus::Focused { is_hovered: true });
    let disabled = matches!(status, TextInputStatus::Disabled);

    let background = if disabled {
        mix(colors.surface, colors.background, 0.5)
    } else {
        colors.background
    };
    let border_color = if focused {
        colors.focus_ring
    } else if hovered {
        mix(colors.background, colors.border, 0.42)
    } else if disabled {
        mix(colors.background, colors.surface, 0.4)
    } else {
        mix(colors.background, colors.border, 0.26)
    };
    let border_width = if focused { 2.0 } else { 1.0 };

    TextInputStyle {
        background: Background::Color(to_iced_color(background)),
        border: Border {
            color: to_iced_color(border_color),
            width: border_width,
            radius: tokens.radii.medium.into(),
        },
        icon: to_iced_color(if disabled {
            colors.text_muted
        } else {
            colors.text
        }),
        placeholder: to_iced_color(colors.text_muted),
        value: to_iced_color(if disabled {
            colors.text_muted
        } else {
            colors.text
        }),
        selection: to_iced_color(TokenColor::new(
            colors.secondary.r,
            colors.secondary.g,
            colors.secondary.b,
            0x73,
        )),
    }
}

/// Linearly mixes two token colors (`amount` 0.0 = `a`, 1.0 = `b`). Used for
/// hover/pressed variants and derived surfaces.
pub fn mix(a: TokenColor, b: TokenColor, amount: f32) -> TokenColor {
    let t = amount.clamp(0.0, 1.0);
    let channel =
        |x: u8, y: u8| -> u8 { (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8 };
    TokenColor::new(
        channel(a.r, b.r),
        channel(a.g, b.g),
        channel(a.b, b.b),
        channel(a.a, b.a),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn as_rgba8(color: Color) -> (u8, u8, u8, u8) {
        (
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
            (color.a * 255.0).round() as u8,
        )
    }

    #[test]
    fn converts_theme_colors_including_alpha() {
        let rgba = TokenColor::new(0xFF, 0x8A, 0x1F, 0xFF);
        assert_eq!(as_rgba8(to_iced_color(rgba)), (0xFF, 0x8A, 0x1F, 0xFF));
        let translucent = TokenColor::new(0x00, 0xB8, 0xFF, 0x80);
        let (r, g, b, a) = as_rgba8(to_iced_color(translucent));
        assert_eq!((r, g, b), (0x00, 0xB8, 0xFF));
        assert!((f32::from(a) - 127.5).abs() <= 1.5, "alpha was {a}");
    }

    #[test]
    fn weights_and_fonts_follow_theme_tokens() {
        let tokens = FoxyTheme::default();
        assert_eq!(weight_from_u16(400), Weight::Normal);
        assert_eq!(weight_from_u16(500), Weight::Medium);
        assert_eq!(weight_from_u16(600), Weight::Semibold);
        assert_eq!(weight_from_u16(700), Weight::Bold);
        assert_eq!(weight_from_u16(900), Weight::Black);
        assert_eq!(ui_font(&tokens).weight, Weight::Normal);
        assert_eq!(mono_font(&tokens).family, Family::Monospace);

        let mut heavy = tokens.clone();
        heavy.typography.font_weight_regular = 700;
        assert_eq!(ui_font(&heavy).weight, Weight::Bold);
    }

    #[test]
    fn styles_derive_from_tokens_not_globals() {
        let tokens = FoxyTheme::default();
        let mut alternate = FoxyTheme::default();
        alternate.colors.background = TokenColor::opaque(0x22, 0x11, 0x33);
        alternate.colors.surface = TokenColor::opaque(0x44, 0x33, 0x22);
        alternate.colors.primary = TokenColor::opaque(0x11, 0xEE, 0x22);
        alternate.colors.text = TokenColor::opaque(0xAA, 0xBB, 0xCC);
        alternate.colors.border = TokenColor::opaque(0x55, 0x66, 0x77);
        alternate.colors.focus_ring = TokenColor::opaque(0x00, 0xFF, 0xFF);
        alternate.radii.small = 11.0;
        alternate.radii.medium = 17.0;

        let base_surface = surface(&tokens);
        let alt_surface = surface(&alternate);
        assert_eq!(
            base_surface.background,
            Some(Background::Color(to_iced_color(tokens.colors.surface)))
        );
        assert_eq!(
            alt_surface.background,
            Some(Background::Color(to_iced_color(alternate.colors.surface)))
        );
        assert_eq!(alt_surface.border.width, 0.0);
        assert_eq!(alt_surface.border.color, Color::TRANSPARENT);
        assert_eq!(alt_surface.border.radius, alternate.radii.large.into());
        assert_ne!(base_surface, alt_surface);

        let base_button = primary_button(&tokens, button::Status::Active);
        let alt_button = primary_button(&alternate, button::Status::Active);
        assert_eq!(
            base_button.background,
            Some(Background::Color(to_iced_color(tokens.colors.primary)))
        );
        assert_eq!(
            alt_button.background,
            Some(Background::Color(to_iced_color(alternate.colors.primary)))
        );
        assert_eq!(
            base_button.text_color,
            to_iced_color(tokens.colors.on_primary)
        );
        assert_eq!(base_button.border.width, 0.0);
        assert_eq!(alt_button.border.radius, alternate.radii.medium.into());
        assert_ne!(base_button, alt_button);
    }

    #[test]
    fn button_states_are_distinct_and_disabled_uses_muted_tokens() {
        let tokens = FoxyTheme::default();
        let active = primary_button(&tokens, button::Status::Active);
        let hovered = primary_button(&tokens, button::Status::Hovered);
        let pressed = primary_button(&tokens, button::Status::Pressed);
        let disabled = primary_button(&tokens, button::Status::Disabled);
        assert_ne!(active.background, hovered.background);
        assert_ne!(active.background, pressed.background);
        assert_ne!(active.background, disabled.background);
        assert_eq!(disabled.text_color, to_iced_color(tokens.colors.text_muted));
        assert_eq!(disabled.border.width, 0.0);

        let secondary = secondary_button(&tokens, button::Status::Active);
        let secondary_hover = secondary_button(&tokens, button::Status::Hovered);
        assert_ne!(secondary.background, secondary_hover.background);
        assert_eq!(
            secondary.border.width, 0.0,
            "secondary buttons are borderless"
        );
        assert_eq!(
            secondary.border.radius,
            tokens.radii.medium.into(),
            "secondary buttons use the standard control radius"
        );

        let destructive = destructive_button(&tokens, button::Status::Active);
        let destructive_hover = destructive_button(&tokens, button::Status::Hovered);
        let destructive_disabled = destructive_button(&tokens, button::Status::Disabled);
        assert_eq!(destructive.text_color, to_iced_color(tokens.colors.error));
        assert_eq!(destructive.border.width, 0.0);
        assert_ne!(destructive.background, destructive_hover.background);
        assert_eq!(
            destructive_disabled.text_color,
            to_iced_color(tokens.colors.text_muted)
        );

        let toggle_active = toggle_button(&tokens, true, button::Status::Active);
        let toggle_idle = toggle_button(&tokens, false, button::Status::Active);
        let toggle_hover = toggle_button(&tokens, false, button::Status::Hovered);
        assert!(toggle_active.background.is_some());
        assert!(toggle_idle.background.is_none());
        assert!(toggle_hover.background.is_some());
        assert_eq!(toggle_active.border.width, 0.0);
        assert_eq!(
            toggle_active.background,
            Some(Background::Color(to_iced_color(mix(
                tokens.colors.surface,
                tokens.colors.secondary,
                0.28
            ))))
        );
    }

    #[test]
    fn text_input_states_use_focus_ring_and_accent_selection() {
        let tokens = FoxyTheme::default();
        let active = text_input(&tokens, TextInputStatus::Active);
        let hovered = text_input(&tokens, TextInputStatus::Hovered);
        let focused = text_input(&tokens, TextInputStatus::Focused { is_hovered: false });
        let disabled = text_input(&tokens, TextInputStatus::Disabled);

        assert_eq!(
            active.border.color,
            to_iced_color(mix(tokens.colors.background, tokens.colors.border, 0.26))
        );
        assert_eq!(active.border.width, 1.0);
        assert_eq!(
            hovered.border.color,
            to_iced_color(mix(tokens.colors.background, tokens.colors.border, 0.42))
        );
        assert_eq!(
            focused.border.color,
            to_iced_color(tokens.colors.focus_ring)
        );
        assert_eq!(focused.border.width, 2.0);
        assert_eq!(
            focused.background,
            Background::Color(to_iced_color(tokens.colors.background))
        );
        assert_eq!(
            disabled.placeholder,
            to_iced_color(tokens.colors.text_muted)
        );
        let selection = as_rgba8(focused.selection);
        assert_eq!((selection.0, selection.1, selection.2), (0x00, 0xB8, 0xFF));
    }

    #[test]
    fn text_and_iced_theme_helpers_reflect_theme() {
        let tokens = FoxyTheme::default();
        assert_eq!(
            text_style(&tokens).color,
            Some(to_iced_color(tokens.colors.text))
        );
        assert_eq!(
            muted_text_style(&tokens).color,
            Some(to_iced_color(tokens.colors.text_muted))
        );
        assert_eq!(
            colored_text_style(tokens.colors.error).color,
            Some(to_iced_color(tokens.colors.error))
        );

        let iced = iced_theme(&tokens);
        assert_eq!(
            iced.palette().background,
            to_iced_color(tokens.colors.background)
        );
        assert_eq!(iced.palette().text, to_iced_color(tokens.colors.text));
        assert_eq!(iced.palette().primary, to_iced_color(tokens.colors.primary));
        assert_eq!(iced.palette().danger, to_iced_color(tokens.colors.error));

        assert_eq!(
            scrim(&tokens).background,
            Some(Background::Color(to_iced_color(tokens.colors.scrim)))
        );
        assert_eq!(
            background(&tokens).background,
            Some(Background::Color(to_iced_color(tokens.colors.background)))
        );
    }

    #[test]
    fn mix_interpolates_channels() {
        let a = TokenColor::opaque(0, 0, 0);
        let b = TokenColor::opaque(255, 255, 255);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        let mid = mix(a, b, 0.5);
        assert!((127..=128).contains(&mid.r));
        assert_eq!(mid.a, 255);
        assert_eq!(mix(a, b, 5.0), b);
    }
}
