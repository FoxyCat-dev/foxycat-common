use std::fmt;
use std::str::FromStr;

/// Configuration component identifiers defined by `SPEC-CFG-001`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Component {
    Wm,
    Shell,
    Dm,
    Portal,
    Terminal,
    Files,
}

impl Component {
    /// All component identifiers in documentation order.
    pub const ALL: [Component; 6] = [
        Component::Wm,
        Component::Shell,
        Component::Dm,
        Component::Portal,
        Component::Terminal,
        Component::Files,
    ];

    /// Lowercase identifier used in file names (`<component>.toml`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Component::Wm => "wm",
            Component::Shell => "shell",
            Component::Dm => "dm",
            Component::Portal => "portal",
            Component::Terminal => "terminal",
            Component::Files => "files",
        }
    }

    /// File name for this component's configuration file.
    pub fn config_file_name(self) -> String {
        format!("{}.toml", self.as_str())
    }
}

impl fmt::Display for Component {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unknown component identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownComponent(pub String);

impl fmt::Display for UnknownComponent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown component identifier: {}", self.0)
    }
}

impl std::error::Error for UnknownComponent {}

impl FromStr for Component {
    type Err = UnknownComponent;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "wm" => Ok(Component::Wm),
            "shell" => Ok(Component::Shell),
            "dm" => Ok(Component::Dm),
            "portal" => Ok(Component::Portal),
            "terminal" => Ok(Component::Terminal),
            "files" => Ok(Component::Files),
            other => Err(UnknownComponent(other.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_names_round_trip() {
        for component in Component::ALL {
            assert_eq!(component.as_str().parse::<Component>().unwrap(), component);
            assert_eq!(
                component.config_file_name(),
                format!("{}.toml", component.as_str())
            );
        }
        assert!("unknown".parse::<Component>().is_err());
    }
}
