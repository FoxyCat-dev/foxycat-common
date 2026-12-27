use std::collections::HashSet;

use foxycat_theme::{Color, Theme};

#[test]
fn default_theme_has_dark_base_and_neon_accents() {
    let theme = Theme::default();
    assert_eq!(theme, Theme::default_theme());

    let c = &theme.colors;
    // Dark base surfaces: luminance well below mid-gray.
    assert!(c.background.relative_luminance() < 0.02);
    assert!(c.surface.relative_luminance() < 0.03);
    assert!(c.surface.relative_luminance() >= c.background.relative_luminance());

    // Fluorescent orange primary and fluorescent blue secondary.
    let (pr, pg, pb, _) = c.primary.channels_f64();
    assert!(
        pr > 0.9 && pg > 0.4 && pg < 0.7 && pb < 0.2,
        "primary is orange"
    );
    let (sr, sg, sb, _) = c.secondary.channels_f64();
    assert!(sr < 0.2 && sg > 0.6 && sb > 0.9, "secondary is blue/cyan");
    assert!(c.scrim.a < 255, "scrim is translucent");
}

#[test]
fn default_theme_meets_contrast_targets() {
    let c = Theme::default().colors;

    // Normal text against background/surface: >= 4.5:1.
    for (name, color) in [
        ("text/background", c.text.contrast_ratio(c.background)),
        ("text/surface", c.text.contrast_ratio(c.surface)),
        (
            "text_muted/background",
            c.text_muted.contrast_ratio(c.background),
        ),
        ("text_muted/surface", c.text_muted.contrast_ratio(c.surface)),
        ("on_primary/primary", c.on_primary.contrast_ratio(c.primary)),
        (
            "on_secondary/secondary",
            c.on_secondary.contrast_ratio(c.secondary),
        ),
    ] {
        assert!(color >= 4.5, "{name} contrast {color:.2} < 4.5");
    }

    // Large text, focus indicators, UI boundaries, status colors: >= 3:1.
    for (name, color) in [
        ("primary/background", c.primary.contrast_ratio(c.background)),
        (
            "secondary/background",
            c.secondary.contrast_ratio(c.background),
        ),
        (
            "focus_ring/background",
            c.focus_ring.contrast_ratio(c.background),
        ),
        ("focus_ring/surface", c.focus_ring.contrast_ratio(c.surface)),
        ("border/background", c.border.contrast_ratio(c.background)),
        ("border/surface", c.border.contrast_ratio(c.surface)),
        ("error/background", c.error.contrast_ratio(c.background)),
        ("warning/background", c.warning.contrast_ratio(c.background)),
        ("success/background", c.success.contrast_ratio(c.background)),
    ] {
        assert!(color >= 3.0, "{name} contrast {color:.2} < 3.0");
    }
}

#[test]
fn default_theme_scale_tokens_are_positive_and_ordered() {
    let theme = Theme::default();
    let r = &theme.radii;
    assert!(r.small > 0.0 && r.small < r.medium && r.medium < r.large && r.large < r.pill);

    let s = &theme.spacing;
    assert!(
        s.xs > 0.0 && s.xs < s.small && s.small < s.medium && s.medium < s.large && s.large < s.xl
    );

    let t = &theme.typography;
    assert!(!t.font_family_ui.is_empty());
    assert!(!t.font_family_mono.is_empty());
    assert!(t.font_size_small > 0.0 && t.font_size_small < t.font_size_body);
    assert!(t.font_size_body < t.font_size_large && t.font_size_large < t.font_size_title);
    assert!(
        t.font_weight_regular < t.font_weight_medium && t.font_weight_medium < t.font_weight_bold
    );
    assert!(t.line_height_body >= t.font_size_body);
}

#[test]
fn default_theme_defines_every_icon_token() {
    let icons = Theme::default().icons;
    let all = icons.all();
    assert_eq!(all.len(), 16);
    let mut seen = HashSet::new();
    for (token, icon_ref) in all {
        assert!(!icon_ref.as_str().is_empty(), "icon token {token} is empty");
        assert!(
            seen.insert(icon_ref.as_str().to_owned()),
            "duplicate icon asset for {token}"
        );
    }
}

#[test]
fn color_hex_round_trip_and_validation() {
    let opaque = Color::from_hex("#FF8A1F").unwrap();
    assert_eq!(opaque, Color::opaque(0xFF, 0x8A, 0x1F));
    assert_eq!(opaque.to_hex(), "#FF8A1F");

    let translucent = Color::from_hex("#00b8ff80").unwrap();
    assert_eq!(translucent, Color::new(0x00, 0xB8, 0xFF, 0x80));
    assert_eq!(translucent.to_hex(), "#00B8FF80");

    for invalid in ["FF8A1F", "#FFF", "#GGGGGG", "#1234567", "#１２３４５６"] {
        assert!(
            Color::from_hex(invalid).is_err(),
            "{invalid} should be rejected"
        );
    }
}

#[test]
fn contrast_ratio_is_symmetric_and_bounded() {
    let black = Color::opaque(0, 0, 0);
    let white = Color::opaque(255, 255, 255);
    assert!((black.contrast_ratio(white) - 21.0).abs() < 0.001);
    assert!((white.contrast_ratio(black) - 21.0).abs() < 0.001);
    assert!((white.contrast_ratio(white) - 1.0).abs() < 0.001);
}
