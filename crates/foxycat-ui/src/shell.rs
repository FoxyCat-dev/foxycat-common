//! Wayland shell integration facade for FoxyCat components (FR-COMMON-018).
//!
//! Re-exports the subset of `iced_exwlshell` / `iced_wayland_subscriber` that
//! FoxyCat components need (layer-shell, session-lock, xdg toplevels with
//! xdg-decoration, shell macro and output broadcasts). Components import these
//! items from `foxycat_ui::shell` rather than depending on the underlying crate,
//! so replacing the integration only affects `foxycat-ui`.

pub use iced_exwlshell::actions::{
    ExWlShellCustomAction, ExWlShellCustomActionWithId, IcedNewMenuSettings, IcedNewPopupSettings,
    IcedXdgWindowSettings,
};
pub use iced_exwlshell::get_wlconnection;
pub use iced_exwlshell::redraw::Scope as RedrawScope;
pub use iced_exwlshell::reexport::{
    Anchor, IcedId, KeyboardInteractivity, Layer, LayerSize, Margin, NewLayerShellSettings,
    OutputOption, PixelSize, PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupPlacement,
    Position, Task,
};
pub use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
pub use iced_exwlshell::{
    Error as ShellError, daemon, layershell, sessionlock, to_exwlshell_message, to_layer_message,
    to_sessionlock_message,
};
pub use iced_wayland_subscriber::shell::{
    ShellEvent, ShellInfo, ShellReceiver, ShellSender, ShellType, channel,
};
