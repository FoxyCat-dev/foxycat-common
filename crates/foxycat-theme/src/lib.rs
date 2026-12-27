//! Theme tokens and the built-in default theme for FoxyCat.
//!
//! Implements the theme-token parts of `SPEC-COMMON-001` (FR-COMMON-004 to
//! FR-COMMON-007). The final theme system is deferred; components consume a
//! [`Theme`] value as data so themes can later be swapped without changing
//! component APIs.
//!
//! The built-in default theme is a dark base with fluorescent orange as
//! [`Colors::primary`] and fluorescent blue as [`Colors::secondary`].

use std::fmt;

use serde::{Deserialize, Serialize};

/// sRGB color with 8-bit channels and straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` (case-insensitive, leading `#` required).
    pub fn from_hex(text: &str) -> Result<Self, ColorParseError> {
        let hex = text
            .strip_prefix('#')
            .ok_or_else(|| ColorParseError::new("color must start with '#'"))?;
        if hex.len() != 6 && hex.len() != 8 {
            return Err(ColorParseError::new("color must be #RRGGBB or #RRGGBBAA"));
        }
        if !hex.is_ascii() {
            return Err(ColorParseError::new("color contains non-ASCII characters"));
        }
        let parse = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&hex[range], 16)
                .map_err(|_| ColorParseError::new("color contains non-hex digits"))
        };
        let r = parse(0..2)?;
        let g = parse(2..4)?;
        let b = parse(4..6)?;
        let a = if hex.len() == 8 { parse(6..8)? } else { 255 };
        Ok(Self { r, g, b, a })
    }

    /// Formats as `#RRGGBB` when opaque, otherwise `#RRGGBBAA`.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    /// sRGB channels in `0.0..=1.0` as `(r, g, b, a)`.
    pub fn channels_f64(self) -> (f64, f64, f64, f64) {
        (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
            f64::from(self.a) / 255.0,
        )
    }

    /// WCAG 2.x relative luminance (alpha ignored; intended for opaque colors).
    pub fn relative_luminance(self) -> f64 {
        fn linearize(channel: u8) -> f64 {
            let c = f64::from(channel) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }

    /// WCAG contrast ratio between two opaque colors (1.0..=21.0).
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
        (lighter + 0.05) / (darker + 0.05)
    }
}

/// Error returned by [`Color::from_hex`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorParseError {
    message: &'static str,
}

impl ColorParseError {
    const fn new(message: &'static str) -> Self {
        Self { message }
    }
}

impl fmt::Display for ColorParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for ColorParseError {}

/// Semantic color roles for the default theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub background: Color,
    pub surface: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub secondary: Color,
    pub on_secondary: Color,
    pub text: Color,
    pub text_muted: Color,
    pub border: Color,
    pub focus_ring: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
    pub scrim: Color,
}

/// Corner radii in logical pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Radii {
    pub small: f32,
    pub medium: f32,
    pub large: f32,
    pub pill: f32,
}

/// Spacing scale in logical pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spacing {
    pub xs: f32,
    pub small: f32,
    pub medium: f32,
    pub large: f32,
    pub xl: f32,
}

/// Typography tokens (logical pixel sizes, numeric font weights).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Typography {
    pub font_family_ui: String,
    pub font_family_mono: String,
    pub font_size_small: f32,
    pub font_size_body: f32,
    pub font_size_large: f32,
    pub font_size_title: f32,
    pub font_weight_regular: u16,
    pub font_weight_medium: u16,
    pub font_weight_bold: u16,
    pub line_height_body: f32,
}

/// Semantic icon identifier resolved to a bundled symbolic icon asset.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IconRef(String);

impl IconRef {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Semantic icon tokens used by FoxyCat UI (FR-COMMON-004, FR-COMMON-022).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IconTokens {
    pub power: IconRef,
    pub reboot: IconRef,
    pub suspend: IconRef,
    pub search: IconRef,
    pub launcher: IconRef,
    pub terminal: IconRef,
    pub files: IconRef,
    pub settings: IconRef,
    pub network: IconRef,
    pub volume: IconRef,
    pub battery: IconRef,
    pub lock: IconRef,
    pub logout: IconRef,
    pub close: IconRef,
    pub minimize: IconRef,
    pub maximize: IconRef,
}

impl IconTokens {
    /// All icon tokens as `(token name, icon reference)` pairs.
    pub fn all(&self) -> [(&'static str, &IconRef); 16] {
        [
            ("power", &self.power),
            ("reboot", &self.reboot),
            ("suspend", &self.suspend),
            ("search", &self.search),
            ("launcher", &self.launcher),
            ("terminal", &self.terminal),
            ("files", &self.files),
            ("settings", &self.settings),
            ("network", &self.network),
            ("volume", &self.volume),
            ("battery", &self.battery),
            ("lock", &self.lock),
            ("logout", &self.logout),
            ("close", &self.close),
            ("minimize", &self.minimize),
            ("maximize", &self.maximize),
        ]
    }
}

/// The complete FoxyCat theme token set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub colors: Colors,
    pub radii: Radii,
    pub spacing: Spacing,
    pub typography: Typography,
    pub icons: IconTokens,
}

impl Default for Theme {
    fn default() -> Self {
        Self::default_theme()
    }
}

impl Theme {
    /// Built-in default theme: dark base, fluorescent orange primary,
    /// fluorescent blue secondary.
    pub fn default_theme() -> Self {
        Self {
            colors: Colors {
                background: Color::opaque(0x0B, 0x0D, 0x12),
                surface: Color::opaque(0x14, 0x18, 0x21),
                primary: Color::opaque(0xFF, 0x8A, 0x1F),
                on_primary: Color::opaque(0x0B, 0x0D, 0x12),
                secondary: Color::opaque(0x00, 0xB8, 0xFF),
                on_secondary: Color::opaque(0x0B, 0x0D, 0x12),
                text: Color::opaque(0xF4, 0xF7, 0xFA),
                text_muted: Color::opaque(0xA6, 0xB0, 0xBF),
                border: Color::opaque(0x5D, 0x6B, 0x84),
                focus_ring: Color::opaque(0x5C, 0xE1, 0xFF),
                error: Color::opaque(0xFF, 0x5C, 0x74),
                warning: Color::opaque(0xFF, 0xC8, 0x57),
                success: Color::opaque(0x3E, 0xE0, 0x89),
                scrim: Color::new(0x00, 0x00, 0x00, 0xB3),
            },
            radii: Radii {
                small: 4.0,
                medium: 8.0,
                large: 14.0,
                pill: 999.0,
            },
            spacing: Spacing {
                xs: 2.0,
                small: 4.0,
                medium: 8.0,
                large: 12.0,
                xl: 16.0,
            },
            typography: Typography {
                font_family_ui: "Noto Sans".to_owned(),
                font_family_mono: "Noto Sans Mono".to_owned(),
                font_size_small: 12.0,
                font_size_body: 14.0,
                font_size_large: 18.0,
                font_size_title: 24.0,
                font_weight_regular: 400,
                font_weight_medium: 500,
                font_weight_bold: 700,
                line_height_body: 20.0,
            },
            icons: IconTokens {
                power: IconRef::new("power"),
                reboot: IconRef::new("reboot"),
                suspend: IconRef::new("suspend"),
                search: IconRef::new("search"),
                launcher: IconRef::new("launcher"),
                terminal: IconRef::new("terminal"),
                files: IconRef::new("files"),
                settings: IconRef::new("settings"),
                network: IconRef::new("network"),
                volume: IconRef::new("volume"),
                battery: IconRef::new("battery"),
                lock: IconRef::new("lock"),
                logout: IconRef::new("logout"),
                close: IconRef::new("close"),
                minimize: IconRef::new("minimize"),
                maximize: IconRef::new("maximize"),
            },
        }
    }
}
