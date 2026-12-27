use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::Component;
use crate::diagnostic::{Constraint, Diagnostic, Severity};

const DEFAULT_SYSTEM_DIR: &str = "/etc/foxycat";
const CONFIG_DIR_NAME: &str = "foxycat";

/// Typed component configuration schema consumed by [`load`].
///
/// Implementations provide built-in defaults via [`Default`], serialization
/// for layer merging, deserialization for the merged table, and optional
/// validation constraints (range checks, conflicts, component-specific
/// warnings).
pub trait ConfigSchema: Serialize + DeserializeOwned + Default + Sized {
    /// Component identifier used for file names and diagnostics.
    const COMPONENT: Component;

    /// Component-specific validation run on the merged configuration.
    ///
    /// Errors cause fallback to built-in defaults (`SPEC-CFG-001`
    /// FR-CFG-006); warnings are reported and the configuration is kept.
    fn validate(&self) -> Vec<Constraint> {
        Vec::new()
    }
}

/// Options controlling configuration discovery for one component.
#[derive(Debug, Clone)]
pub struct LoadOptions {
    component: Component,
    system_dir: PathBuf,
    user_config_dir: Option<PathBuf>,
    config_override: Option<PathBuf>,
}

impl LoadOptions {
    /// Options with the standard system directory and no user layer yet.
    ///
    /// Call [`LoadOptions::from_env`] for normal process use or
    /// [`LoadOptions::with_user_config_dir`] / [`LoadOptions::with_xdg_config_home`]
    /// for explicit paths (tests, tooling).
    pub fn new(component: Component) -> Self {
        Self {
            component,
            system_dir: PathBuf::from(DEFAULT_SYSTEM_DIR),
            user_config_dir: None,
            config_override: None,
        }
    }

    /// Standard options resolved from the environment:
    /// system `/etc/foxycat`, user `$XDG_CONFIG_HOME/foxycat` (falling back to
    /// `$HOME/.config/foxycat` when `XDG_CONFIG_HOME` is unset/empty).
    pub fn from_env(component: Component) -> Self {
        let mut options = Self::new(component);
        options.user_config_dir = user_config_dir_from_env();
        options
    }

    /// Standard environment-resolved options for schema `T`.
    pub fn for_schema<T: ConfigSchema>() -> Self {
        Self::from_env(T::COMPONENT)
    }

    pub fn with_system_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.system_dir = dir.into();
        self
    }

    /// Sets the user layer directory to the full FoxyCat config directory
    /// (normally `$XDG_CONFIG_HOME/foxycat`).
    pub fn with_user_config_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.user_config_dir = Some(dir.into());
        self
    }

    /// Sets the user layer using an XDG config home (appends `foxycat`).
    pub fn with_xdg_config_home(mut self, xdg_config_home: impl Into<PathBuf>) -> Self {
        self.user_config_dir = Some(xdg_config_home.into().join(CONFIG_DIR_NAME));
        self
    }

    /// Loads only this file over built-in defaults instead of the system and
    /// user layers (`SPEC-CFG-001` FR-CFG-009).
    pub fn with_config_override(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_override = Some(path.into());
        self
    }

    pub fn component(&self) -> Component {
        self.component
    }

    pub fn system_config_path(&self) -> PathBuf {
        self.system_dir.join(self.component.config_file_name())
    }

    /// User config path, or `None` for `foxycat-dm` (system-only) or when no
    /// user config directory is available.
    pub fn user_config_path(&self) -> Option<PathBuf> {
        if self.component == Component::Dm {
            return None;
        }
        self.user_config_dir
            .as_ref()
            .map(|dir| dir.join(self.component.config_file_name()))
    }

    pub fn config_override(&self) -> Option<&Path> {
        self.config_override.as_deref()
    }
}

/// Result of loading one component configuration.
#[derive(Debug, Clone)]
pub struct Loaded<T> {
    /// Effective configuration: validated merged layers, or built-in defaults
    /// when any error diagnostic was produced.
    pub config: T,
    /// All diagnostics in deterministic order.
    pub diagnostics: Vec<Diagnostic>,
    /// True when errors forced the built-in defaults to be used.
    pub used_defaults: bool,
}

impl<T> Loaded<T> {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics.iter().filter(|d| d.is_error())
    }

    pub fn warnings(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
    }
}

/// Loads, merges, deserializes, and validates configuration for `T` without
/// logging. Components must log the returned diagnostics (use [`load_and_log`]
/// for stderr logging).
pub fn load<T: ConfigSchema>(options: &LoadOptions) -> Loaded<T> {
    debug_assert_eq!(T::COMPONENT, options.component);
    let component = options.component;
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    let defaults = match defaults_object::<T>() {
        Ok(defaults) => defaults,
        Err(message) => {
            diagnostics.push(Diagnostic::error(component, None, None, message));
            return Loaded {
                config: T::default(),
                diagnostics,
                used_defaults: true,
            };
        }
    };

    // Resolve candidate layer paths in increasing precedence order.
    let candidate_paths: Vec<PathBuf> = if let Some(path) = &options.config_override {
        vec![path.clone()]
    } else {
        let mut paths = vec![options.system_config_path()];
        if let Some(user_path) = options.user_config_path() {
            paths.push(user_path);
        }
        paths
    };

    let mut layers: Vec<Layer> = Vec::new();
    for path in candidate_paths {
        match read_layer(&path, component, &mut diagnostics) {
            LayerRead::Loaded(layer) => layers.push(layer),
            LayerRead::Missing | LayerRead::Failed => {}
        }
    }

    // Unknown-key warnings per layer (FR-CFG-005): each layer is merged over
    // defaults on its own so duplicate typos in different layers are each
    // reported against the layer that introduced them.
    for layer in &layers {
        collect_unknown_key_warnings::<T>(&defaults, layer, component, &mut diagnostics);
    }

    // Final merge of all layers over built-in defaults with provenance tracking.
    let mut merged = defaults;
    let mut provenance: HashMap<String, PathBuf> = HashMap::new();
    for layer in &layers {
        merge_table(
            &mut merged,
            &layer.value,
            &layer.source,
            &mut provenance,
            component,
            &mut diagnostics,
            "",
        );
    }

    if has_errors(&diagnostics) {
        return Loaded {
            config: T::default(),
            diagnostics,
            used_defaults: true,
        };
    }

    let config = match deserialize_merged::<T>(Value::Object(merged)) {
        Ok(config) => config,
        Err(failure) => {
            let source = failure
                .key_path
                .as_deref()
                .and_then(|path| provenance_for(&provenance, path));
            diagnostics.push(Diagnostic::error(
                component,
                source,
                failure.key_path,
                failure.message,
            ));
            return Loaded {
                config: T::default(),
                diagnostics,
                used_defaults: true,
            };
        }
    };

    for constraint in config.validate() {
        let source = constraint
            .key_path
            .as_deref()
            .and_then(|path| provenance_for(&provenance, path));
        let diagnostic = match constraint.severity {
            Severity::Error => {
                Diagnostic::error(component, source, constraint.key_path, constraint.message)
            }
            Severity::Warning => {
                Diagnostic::warning(component, source, constraint.key_path, constraint.message)
            }
        };
        diagnostics.push(diagnostic);
    }

    if has_errors(&diagnostics) {
        return Loaded {
            config: T::default(),
            diagnostics,
            used_defaults: true,
        };
    }

    Loaded {
        config,
        diagnostics,
        used_defaults: false,
    }
}

/// Loads configuration and logs every diagnostic to stderr (FR-CFG-007).
pub fn load_and_log<T: ConfigSchema>(options: &LoadOptions) -> Loaded<T> {
    let loaded = load::<T>(options);
    for diagnostic in &loaded.diagnostics {
        eprintln!("{diagnostic}");
    }
    loaded
}

#[derive(Debug, Clone)]
struct Layer {
    source: PathBuf,
    value: Map<String, Value>,
}

enum LayerRead {
    Missing,
    Loaded(Layer),
    Failed,
}

fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics.iter().any(Diagnostic::is_error)
}

fn user_config_dir_from_env() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join(CONFIG_DIR_NAME));
    }
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".config").join(CONFIG_DIR_NAME))
}

fn defaults_object<T: ConfigSchema>() -> Result<Map<String, Value>, String> {
    match serde_json::to_value(T::default()) {
        Ok(Value::Object(defaults)) => Ok(defaults),
        Ok(other) => Err(format!(
            "built-in defaults must serialize to a table, got {other}"
        )),
        Err(error) => Err(format!("built-in defaults are not serializable: {error}")),
    }
}

fn read_layer(path: &Path, component: Component, diagnostics: &mut Vec<Diagnostic>) -> LayerRead {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return LayerRead::Missing,
        Err(error) => {
            diagnostics.push(Diagnostic::error(
                component,
                Some(path.to_path_buf()),
                None,
                format!("cannot read configuration: {error}"),
            ));
            return LayerRead::Failed;
        }
    };

    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            diagnostics.push(Diagnostic::error(
                component,
                Some(path.to_path_buf()),
                None,
                format!("invalid UTF-8: {}", error.utf8_error()),
            ));
            return LayerRead::Failed;
        }
    };

    let table: toml::Table = match toml::from_str(&text) {
        Ok(table) => table,
        Err(error) => {
            let mut diagnostic = Diagnostic::error(
                component,
                Some(path.to_path_buf()),
                None,
                format!("invalid TOML: {}", error.message()),
            );
            if let Some((line, column)) = line_column(&text, error.span()) {
                diagnostic = diagnostic.with_location(line, column);
            }
            diagnostics.push(diagnostic);
            return LayerRead::Failed;
        }
    };

    match serde_json::to_value(&table) {
        Ok(Value::Object(value)) => LayerRead::Loaded(Layer {
            source: path.to_path_buf(),
            value,
        }),
        Ok(other) => {
            diagnostics.push(Diagnostic::error(
                component,
                Some(path.to_path_buf()),
                None,
                format!("configuration must be a TOML table, got {other}"),
            ));
            LayerRead::Failed
        }
        Err(error) => {
            diagnostics.push(Diagnostic::error(
                component,
                Some(path.to_path_buf()),
                None,
                format!("cannot convert TOML to configuration data: {error}"),
            ));
            LayerRead::Failed
        }
    }
}

fn line_column(source: &str, span: Option<Range<usize>>) -> Option<(usize, usize)> {
    let span = span?;
    let position = span.start.min(source.len());
    // Ensure we only slice on a char boundary.
    let mut position = position;
    while position > 0 && !source.is_char_boundary(position) {
        position -= 1;
    }
    let before = &source[..position];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let line_start = before.rfind('\n').map(|index| index + 1).unwrap_or(0);
    let column = source[line_start..position].chars().count() + 1;
    Some((line, column))
}

fn merge_table(
    base: &mut Map<String, Value>,
    overlay: &Map<String, Value>,
    source: &Path,
    provenance: &mut HashMap<String, PathBuf>,
    component: Component,
    diagnostics: &mut Vec<Diagnostic>,
    prefix: &str,
) {
    for (key, overlay_value) in overlay {
        let path = join_path(prefix, key);
        match base.get_mut(key) {
            None => {
                record_provenance(&path, overlay_value, source, provenance);
                base.insert(key.clone(), overlay_value.clone());
            }
            Some(base_value) => match overlay_value {
                Value::Object(overlay_map) => match base_value {
                    Value::Object(base_map) => {
                        merge_table(
                            base_map,
                            overlay_map,
                            source,
                            provenance,
                            component,
                            diagnostics,
                            &path,
                        );
                        provenance.insert(path, source.to_path_buf());
                    }
                    _ => {
                        diagnostics.push(Diagnostic::error(
                            component,
                            Some(source.to_path_buf()),
                            Some(path),
                            "table conflicts with non-table value in another layer",
                        ));
                    }
                },
                _ => match base_value {
                    Value::Object(_) => {
                        diagnostics.push(Diagnostic::error(
                            component,
                            Some(source.to_path_buf()),
                            Some(path),
                            "table conflicts with non-table value in another layer",
                        ));
                    }
                    _ => {
                        record_provenance(&path, overlay_value, source, provenance);
                        *base_value = overlay_value.clone();
                    }
                },
            },
        }
    }
}

fn record_provenance(
    path: &str,
    value: &Value,
    source: &Path,
    provenance: &mut HashMap<String, PathBuf>,
) {
    provenance.insert(path.to_owned(), source.to_path_buf());
    if let Value::Object(map) = value {
        for (key, child) in map {
            let child_path = join_path(path, key);
            record_provenance(&child_path, child, source, provenance);
        }
    }
}

fn join_path(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_owned()
    } else {
        format!("{prefix}.{key}")
    }
}

fn provenance_for(provenance: &HashMap<String, PathBuf>, key_path: &str) -> Option<PathBuf> {
    if let Some(source) = provenance.get(key_path) {
        return Some(source.clone());
    }

    let mut candidate = key_path.to_owned();
    loop {
        // Strip trailing array indices (e.g. `items[0]` -> `items`).
        let mut stripped = false;
        while candidate.ends_with(']') {
            if let Some(open) = candidate.rfind('[') {
                candidate.truncate(open);
                stripped = true;
                if let Some(source) = provenance.get(&candidate) {
                    return Some(source.clone());
                }
            } else {
                break;
            }
        }
        // Also handle indices in the middle of a serde path such as `items[0].name`.
        let simplified: String = {
            let mut out = String::with_capacity(candidate.len());
            let mut depth = 0usize;
            for ch in candidate.chars() {
                match ch {
                    '[' => depth += 1,
                    ']' => depth = depth.saturating_sub(1),
                    _ if depth == 0 => out.push(ch),
                    _ => {}
                }
            }
            out
        };
        if simplified != candidate {
            candidate = simplified;
            if let Some(source) = provenance.get(&candidate) {
                return Some(source.clone());
            }
            stripped = true;
        }
        if let Some((parent, _)) = candidate.rsplit_once('.') {
            candidate = parent.to_owned();
            if let Some(source) = provenance.get(&candidate) {
                return Some(source.clone());
            }
        } else if stripped {
            continue;
        } else {
            break;
        }
    }
    None
}

fn collect_unknown_key_warnings<T: ConfigSchema>(
    defaults: &Map<String, Value>,
    layer: &Layer,
    component: Component,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut temp = defaults.clone();
    let mut temp_provenance = HashMap::new();
    let mut temp_diagnostics = Vec::new();
    merge_table(
        &mut temp,
        &layer.value,
        &layer.source,
        &mut temp_provenance,
        component,
        &mut temp_diagnostics,
        "",
    );
    if has_errors(&temp_diagnostics) {
        // The main merge reports this conflict as an error.
        return;
    }

    let mut ignored_paths: Vec<String> = Vec::new();
    let result: Result<T, _> = serde_ignored::deserialize(Value::Object(temp), |path| {
        ignored_paths.push(path.to_string())
    });
    if result.is_err() {
        // Type/enum errors are reported by the main deserialization; avoid
        // emitting misleading unknown-key warnings for a layer that fails to decode.
        return;
    }

    for path in ignored_paths {
        let source = provenance_for(&temp_provenance, &path);
        match source {
            Some(source) if source == layer.source => {
                diagnostics.push(Diagnostic::warning(
                    component,
                    Some(source),
                    Some(path),
                    "unknown key (ignored)",
                ));
            }
            // Unknown keys belonging to lower layers were already reported there.
            _ => {}
        }
    }
}

struct DeserializeFailure {
    key_path: Option<String>,
    message: String,
}

fn deserialize_merged<T: ConfigSchema>(value: Value) -> Result<T, DeserializeFailure> {
    match serde_path_to_error::deserialize::<_, T>(value) {
        Ok(config) => Ok(config),
        Err(error) => {
            let path = error.path().to_string();
            let key_path = if path.is_empty() { None } else { Some(path) };
            let message = error.inner().to_string();
            Err(DeserializeFailure { key_path, message })
        }
    }
}
