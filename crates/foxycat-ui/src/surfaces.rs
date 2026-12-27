//! FoxyCat layer-surface presets for shell, greeter, and overlays
//! (FR-COMMON-015/FR-COMMON-017).
//!
//! These helpers return the re-exported iced_exwlshell settings types so
//! components stay on FoxyCat-owned facades (FR-COMMON-018) and use consistent
//! anchors/layers/exclusive zones.

use crate::shell::{
    Anchor, ExWlSettings, KeyboardInteractivity, Layer, LayerShellSettings, LayerSize,
    NewLayerShellSettings, OutputOption, ShellSender, StartMode,
};

/// Vertical screen edge for panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalEdge {
    Top,
    Bottom,
}

impl VerticalEdge {
    pub fn anchor(self) -> Anchor {
        match self {
            VerticalEdge::Top => Anchor::Top,
            VerticalEdge::Bottom => Anchor::Bottom,
        }
    }
}

/// Panel layer surface anchored to the chosen edge, spanning the output width
/// with an exclusive zone equal to `height` and no keyboard interactivity.
pub fn panel_layer(edge: VerticalEdge, height: u32, output: OutputOption) -> NewLayerShellSettings {
    NewLayerShellSettings {
        size: LayerSize::fill_width(height),
        layer: Layer::Top,
        anchor: Anchor::Left | Anchor::Right | edge.anchor(),
        exclusive_zone: Some(exclusive_zone(height)),
        margin: None,
        keyboard_interactivity: KeyboardInteractivity::None,
        output_option: output,
        ..Default::default()
    }
}

/// Background layer surface filling an output (background layer, no
/// exclusive zone, no keyboard interactivity).
pub fn background_layer(output: OutputOption) -> NewLayerShellSettings {
    NewLayerShellSettings {
        size: LayerSize::FILL,
        layer: Layer::Background,
        anchor: Anchor::all(),
        exclusive_zone: None,
        margin: None,
        keyboard_interactivity: KeyboardInteractivity::None,
        output_option: output,
        ..Default::default()
    }
}

/// Full-output overlay layer surface (launcher, notification scrim, screenshot
/// selection overlay, etc.) with the requested keyboard interactivity.
pub fn overlay_layer(
    keyboard_interactivity: KeyboardInteractivity,
    output: OutputOption,
) -> NewLayerShellSettings {
    NewLayerShellSettings {
        size: LayerSize::FILL,
        layer: Layer::Overlay,
        anchor: Anchor::all(),
        exclusive_zone: None,
        margin: None,
        keyboard_interactivity,
        output_option: output,
        ..Default::default()
    }
}

/// Automatic layer-shell settings for `ExWlSettings`/`LayerShellSettings`
/// (for example the shell's initial panel created with `StartMode::AllScreens`).
pub fn auto_panel_settings(
    edge: VerticalEdge,
    height: u32,
    keyboard_interactivity: KeyboardInteractivity,
    start_mode: StartMode,
) -> LayerShellSettings {
    LayerShellSettings {
        anchor: Anchor::Left | Anchor::Right | edge.anchor(),
        layer: Layer::Top,
        exclusive_zone: exclusive_zone(height),
        size: LayerSize::fill_width(height),
        keyboard_interactivity,
        start_mode,
        ..Default::default()
    }
}

/// Builds `ExWlSettings` with the given automatic layer settings and shell
/// broadcast sender.
pub fn wl_settings(
    layer_settings: LayerShellSettings,
    shell_broadcast: ShellSender,
) -> ExWlSettings {
    ExWlSettings {
        layer_settings,
        shell_broadcast,
        ..Default::default()
    }
}

fn exclusive_zone(height: u32) -> i32 {
    i32::try_from(height).unwrap_or(i32::MAX)
}
