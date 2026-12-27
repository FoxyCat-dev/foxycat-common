//! Bundled symbolic icon helpers (FR-COMMON-022).
//!
//! FoxyCat icons are shipped with `foxycat-theme` as 24x24 white PNG glyphs;
//! [`icon_handle`] and [`icon`] build iced image handles directly from those
//! embedded bytes, so FoxyCat UI never depends on an installed icon theme.
//! Theme tokens (`foxycat_theme::Theme::icons`) select the semantic glyphs.

use foxycat_theme::{BUNDLED_ICONS, IconRef, bundled_icon_for};
use iced::widget::image::{Handle, Image};

/// Returns the iced image handle for a semantic icon reference from the
/// bundled FoxyCat icon set. Unknown references fall back to the generic
/// launcher glyph instead of failing.
pub fn icon_handle(icon_ref: &IconRef) -> Handle {
    let bytes = bundled_icon_for(icon_ref)
        .unwrap_or_else(|| &BUNDLED_ICONS[4]) // "launcher" generic fallback
        .png;
    Handle::from_bytes(bytes)
}

/// Builds an iced image widget rendered from the bundled FoxyCat icon set.
pub fn icon(icon_ref: &IconRef) -> Image {
    Image::new(icon_handle(icon_ref))
}

/// Convenience helper accepting a selector over [`foxycat_theme::IconTokens`],
/// for example `icon_from(&theme, |icons| &icons.close)`.
pub fn icon_from<'a>(
    theme: &'a foxycat_theme::Theme,
    select: impl FnOnce(&'a foxycat_theme::IconTokens) -> &'a IconRef,
) -> Image {
    icon(select(&theme.icons))
}
