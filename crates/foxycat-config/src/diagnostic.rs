use std::fmt;
use std::path::PathBuf;

use crate::Component;

/// Severity of a configuration diagnostic (`SPEC-CFG-001` FR-CFG-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Warning,
    Error,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

/// A configuration diagnostic with the fields required by FR-CFG-007.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub component: Component,
    pub source: Option<PathBuf>,
    pub key_path: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl Diagnostic {
    pub fn warning(
        component: Component,
        source: Option<PathBuf>,
        key_path: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            component,
            source,
            key_path,
            line: None,
            column: None,
            message: message.into(),
        }
    }

    pub fn error(
        component: Component,
        source: Option<PathBuf>,
        key_path: Option<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            component,
            source,
            key_path,
            line: None,
            column: None,
            message: message.into(),
        }
    }

    pub fn with_location(mut self, line: usize, column: usize) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: foxycat-{}: ",
            self.severity.as_str(),
            self.component.as_str()
        )?;
        if let Some(source) = &self.source {
            write!(f, "{}", source.display())?;
            if let Some(line) = self.line {
                write!(f, ":{line}")?;
                if let Some(column) = self.column {
                    write!(f, ":{column}")?;
                }
            }
            write!(f, ": ")?;
        }
        if let Some(key_path) = &self.key_path {
            write!(f, "{key_path}: ")?;
        }
        f.write_str(&self.message)
    }
}

/// A schema validation issue returned by [`crate::ConfigSchema::validate`].
///
/// Errors cause the loader to fall back to built-in defaults; warnings are
/// reported but do not discard the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constraint {
    pub severity: Severity,
    pub key_path: Option<String>,
    pub message: String,
}

impl Constraint {
    pub fn error(key_path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            key_path: Some(key_path.into()),
            message: message.into(),
        }
    }

    pub fn warning(key_path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            key_path: Some(key_path.into()),
            message: message.into(),
        }
    }

    pub fn global_error(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            key_path: None,
            message: message.into(),
        }
    }
}
