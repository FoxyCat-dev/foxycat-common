//! Shared TOML configuration loading, validation, and diagnostics for FoxyCat.
//!
//! Implements `SPEC-CFG-001` (Configuration Loading and Validation):
//!
//! - layers: built-in defaults < `/etc/foxycat/<component>.toml` <
//!   `$XDG_CONFIG_HOME/foxycat/<component>.toml`;
//! - `foxycat-dm` is system-only (the user layer is never read);
//! - tables merge recursively; scalars/arrays are replaced by higher layers;
//! - unknown keys produce warnings; read/syntax/type/merge/constraint errors
//!   produce errors and make the loader fall back to built-in defaults.
//!
//! The loader itself performs no logging so it is deterministic and testable;
//! components should call [`load_and_log`] (or log returned diagnostics to
//! stderr/journald themselves).

mod component;
mod diagnostic;
mod loader;

pub use component::{Component, UnknownComponent};
pub use diagnostic::{Constraint, Diagnostic, Severity};
pub use loader::{ConfigSchema, LoadOptions, Loaded, load, load_and_log};
