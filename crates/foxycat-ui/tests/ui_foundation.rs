use foxycat_theme::Theme;
use foxycat_ui::shell::{Anchor, KeyboardInteractivity, Layer, OutputOption, StartMode};
use foxycat_ui::surfaces::{
    VerticalEdge, auto_panel_settings, background_layer, overlay_layer, panel_layer, wl_settings,
};

#[test]
fn panel_layer_uses_edge_anchor_and_exclusive_zone() {
    let top = panel_layer(VerticalEdge::Top, 32, OutputOption::LastOutput);
    assert_eq!(top.layer, Layer::Top);
    assert!(top.anchor.contains(Anchor::Top));
    assert!(top.anchor.contains(Anchor::Left));
    assert!(top.anchor.contains(Anchor::Right));
    assert!(!top.anchor.contains(Anchor::Bottom));
    assert_eq!(top.exclusive_zone, Some(32));
    assert_eq!(top.keyboard_interactivity, KeyboardInteractivity::None);

    let bottom = panel_layer(
        VerticalEdge::Bottom,
        40,
        OutputOption::OutputName("DP-1".into()),
    );
    assert!(bottom.anchor.contains(Anchor::Bottom));
    assert!(!bottom.anchor.contains(Anchor::Top));
    assert_eq!(bottom.exclusive_zone, Some(40));
    assert_eq!(
        bottom.output_option,
        OutputOption::OutputName("DP-1".into())
    );
}

#[test]
fn background_and_overlay_layers_fill_outputs() {
    let background = background_layer(OutputOption::GlobalName(64));
    assert_eq!(background.layer, Layer::Background);
    assert_eq!(background.anchor, Anchor::all());
    assert_eq!(background.exclusive_zone, None);
    assert_eq!(
        background.keyboard_interactivity,
        KeyboardInteractivity::None
    );

    let overlay = overlay_layer(KeyboardInteractivity::Exclusive, OutputOption::LastOutput);
    assert_eq!(overlay.layer, Layer::Overlay);
    assert_eq!(overlay.anchor, Anchor::all());
    assert_eq!(overlay.exclusive_zone, None);
    assert_eq!(
        overlay.keyboard_interactivity,
        KeyboardInteractivity::Exclusive
    );
}

#[test]
fn auto_panel_and_wl_settings_helpers_compose() {
    let layer_settings = auto_panel_settings(
        VerticalEdge::Top,
        32,
        KeyboardInteractivity::None,
        StartMode::AllScreens,
    );
    assert_eq!(layer_settings.layer, Layer::Top);
    assert_eq!(layer_settings.exclusive_zone, 32);
    assert!(layer_settings.anchor.contains(Anchor::Top));
    assert!(matches!(layer_settings.start_mode, StartMode::AllScreens));

    let (sender, _receiver) = foxycat_ui::shell::channel();
    let settings = wl_settings(layer_settings, sender);
    assert_eq!(settings.layer_settings.exclusive_zone, 32);
}

#[test]
fn all_icon_tokens_render_from_bundled_set() {
    use foxycat_theme::{BUNDLED_ICONS, bundled_icon_for, decode_bundled_icon};

    let tokens = Theme::default();
    for (token, icon_ref) in tokens.icons.all() {
        let asset = bundled_icon_for(icon_ref)
            .unwrap_or_else(|| panic!("missing bundled icon for {token}"));
        let decoded = decode_bundled_icon(asset)
            .unwrap_or_else(|error| panic!("failed to decode {token}: {error}"));
        assert_eq!((decoded.width, decoded.height), (24, 24));
        let _handle = foxycat_ui::icons::icon_handle(icon_ref);
        let _widget = foxycat_ui::icons::icon(icon_ref);
        let _themed = foxycat_ui::icons::icon_from(&tokens, |icons| &icons.close);
    }
    // Generic fallback for an unknown reference uses the bundled set.
    let unknown = foxycat_theme::IconRef::new("not-in-the-bundle");
    assert!(bundled_icon_for(&unknown).is_none());
    let _fallback = foxycat_ui::icons::icon_handle(&unknown);
    assert_eq!(BUNDLED_ICONS.len(), 18);
    let large = foxycat_ui::icons::icon_handle_sized(&tokens.icons.files, 48);
    let small = foxycat_ui::icons::icon_handle(&tokens.icons.files);
    assert_ne!(large, small, "large sizes select the 96px bundled variant");
    let _ = foxycat_ui::icons::icon_sized_from(&tokens, 40, |icons| &icons.terminal);
}

#[test]
fn renders_with_both_style_and_iced_theme_helpers() {
    let tokens = Theme::default();
    let _pretty = foxycat_ui::style::iced_theme(&tokens);
    let _surface = foxycat_ui::style::surface(&tokens);
    let _button = foxycat_ui::style::primary_button(
        &tokens,
        foxycat_ui::iced::widget::button::Status::Active,
    );
    let _input = foxycat_ui::style::text_input(
        &tokens,
        foxycat_ui::iced::widget::text_input::Status::Active,
    );
    let _dnd_uri = foxycat_ui::dnd::file_uri_from_path(std::path::Path::new("/tmp/x")).unwrap();
}
