//! iced + Wayland shell integration and theme-aware styling helpers for FoxyCat.
//!
//! Implements the UI-integration parts of `SPEC-COMMON-001`:
//! - FR-COMMON-015/016/017/018/021: iced 0.14 + iced_exwlshell 0.21.4 behind
//!   FoxyCat-owned facades (`shell`, `surfaces`, `outputs`), with layer-shell,
//!   session-lock, xdg-decoration toplevels, output metadata and hotplug events
//!   re-exported so components do not depend on the underlying crates directly
//!   (ADR-0010);
//! - FR-COMMON-019: [`style`] helpers mapping [`foxycat_theme::Theme`] tokens to
//!   iced container/button/text/text_input styles (theme passed as data);
//! - FR-COMMON-020: renderers selectable via Cargo features (`wgpu`,
//!   `tiny-skia`; default both, with iced's built-in fallback compositor);
//! - `SPEC-FILES-001` FR-FILES-020: [`dnd`] implements `text/uri-list`
//!   encoding/decoding and the live `wl_data_device` drag-and-drop transport
//!   ([`dnd::DndClient`] / [`dnd::DndEvent`]) on the shared iced_exwlshell
//!   Wayland connection.
//!
//! The final theme system is deferred; components consume [`foxycat_theme::Theme`]
//! values through these helpers.

pub mod components;
pub mod dnd;
pub mod icons;
pub mod outputs;
pub mod shell;
pub mod style;
pub mod surfaces;

/// Theme tokens and default theme used by the style helpers.
pub use foxycat_theme as theme;
/// Re-export of iced so components use the exact same iced version without
/// depending on it directly.
pub use iced;
