//! Output metadata and targeting helpers (FR-COMMON-017).
//!
//! `iced_exwlshell` reports connected outputs and per-window output changes via
//! [`crate::shell::ShellEvent`] (`OutputAdded`, `OutputUpdated`, `OutputRemoved`,
//! `WindowOutputChanged`), and layer surfaces can target an output by global
//! id or by connector name via [`OutputOption`].

pub use iced_wayland_subscriber::{ExWlOutputInfo, OutputId};

use crate::shell::OutputOption;

/// Targets an output by its `wl_registry` global name.
pub fn target_by_global(info: &ExWlOutputInfo) -> OutputOption {
    OutputOption::GlobalName(info.id)
}

/// Targets an output by connector name when the compositor advertises one.
pub fn target_by_name(info: &ExWlOutputInfo) -> Option<OutputOption> {
    info.name.clone().map(OutputOption::OutputName)
}

/// Logical size of the output in compositor space, when advertised.
pub fn logical_size(info: &ExWlOutputInfo) -> Option<(i32, i32)> {
    info.logical_size
}

/// Logical position of the output in compositor space, when advertised.
pub fn logical_position(info: &ExWlOutputInfo) -> Option<(i32, i32)> {
    info.logical_position
}

/// Integer scale factor advertised by the compositor (at least 1).
pub fn scale_factor(info: &ExWlOutputInfo) -> i32 {
    info.scale_factor.max(1)
}

/// Human-readable name/connector or fallback.
pub fn display_name(info: &ExWlOutputInfo) -> String {
    info.name
        .clone()
        .or_else(|| (!info.model.is_empty()).then(|| info.model.clone()))
        .unwrap_or_else(|| format!("output-{}", info.id))
}
