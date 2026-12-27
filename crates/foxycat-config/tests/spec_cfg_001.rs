use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use foxycat_config::{
    Component, ConfigSchema, Constraint, Diagnostic, LoadOptions, Severity, load,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Bar {
    height: u32,
    position: String,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            height: 32,
            position: "top".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct OutputConfig {
    enabled: bool,
    scale: f64,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct TestConfig {
    bar: Bar,
    items: Vec<String>,
    outputs: BTreeMap<String, OutputConfig>,
    actions: BTreeMap<String, String>,
}

impl Default for TestConfig {
    fn default() -> Self {
        let mut actions = BTreeMap::new();
        actions.insert("open".to_owned(), "Super+O".to_owned());
        Self {
            bar: Bar::default(),
            items: vec!["a".to_owned(), "b".to_owned()],
            outputs: BTreeMap::new(),
            actions,
        }
    }
}

impl ConfigSchema for TestConfig {
    const COMPONENT: Component = Component::Wm;

    fn validate(&self) -> Vec<Constraint> {
        let mut issues = Vec::new();
        if self.bar.height > 512 {
            issues.push(Constraint::error(
                "bar.height",
                "height must be at most 512",
            ));
        }
        if self.bar.position != "top" && self.bar.position != "bottom" {
            issues.push(Constraint::error(
                "bar.position",
                "position must be \"top\" or \"bottom\"",
            ));
        }
        for action in self.actions.keys() {
            if action != "open" && action != "close" {
                issues.push(Constraint::warning(
                    format!("actions.{action}"),
                    "unknown action (ignored)",
                ));
            }
        }
        issues
    }
}

fn options(component: Component, root: &Path) -> LoadOptions {
    LoadOptions::new(component)
        .with_system_dir(root.join("etc"))
        .with_xdg_config_home(root.join("xdg"))
}

fn write_file(root: &Path, relative: &str, content: &str) -> std::path::PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

#[test]
fn missing_files_yield_builtin_defaults_without_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load::<TestConfig>(&options(Component::Wm, dir.path()));

    assert_eq!(loaded.config, TestConfig::default());
    assert!(loaded.diagnostics.is_empty());
    assert!(!loaded.used_defaults);
    assert!(!loaded.has_errors());
}

#[test]
fn user_layer_overrides_system_layer_and_tables_deep_merge() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_file(root, "etc/wm.toml", "[bar]\nheight = 40\n");
    write_file(
        root,
        "xdg/foxycat/wm.toml",
        "[bar]\nposition = \"bottom\"\nitems_are_ignored_here = true\n",
    );

    // The last key (`items_are_ignored_here`) is an unknown key: warning only.
    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(!loaded.used_defaults);
    assert_eq!(loaded.config.bar.height, 40);
    assert_eq!(loaded.config.bar.position, "bottom");
    assert_eq!(loaded.config.items, vec!["a", "b"]);
    assert_eq!(loaded.warnings().count(), 1);
    assert_eq!(loaded.errors().count(), 0);

    let warning = loaded.warnings().next().unwrap();
    assert_eq!(warning.severity, Severity::Warning);
    assert_eq!(warning.component, Component::Wm);
    assert_eq!(
        warning.source.as_deref(),
        Some(root.join("xdg/foxycat/wm.toml").as_path())
    );
    assert_eq!(
        warning.key_path.as_deref(),
        Some("bar.items_are_ignored_here")
    );
}

#[test]
fn arrays_and_scalars_are_replaced_not_concatenated() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_file(root, "etc/wm.toml", "items = [\"a\", \"b\", \"c\"]\n");
    write_file(root, "xdg/foxycat/wm.toml", "items = [\"z\"]\n");

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(!loaded.used_defaults);
    assert_eq!(loaded.config.items, vec!["z"]);
    assert!(loaded.diagnostics.is_empty());
}

#[test]
fn table_vs_non_table_conflict_reports_error_and_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_file(root, "etc/wm.toml", "[bar]\nheight = 40\n");
    let user_path = write_file(root, "xdg/foxycat/wm.toml", "bar = 7\n");

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(loaded.used_defaults);
    assert_eq!(loaded.config, TestConfig::default());
    assert_eq!(loaded.errors().count(), 1);
    let error = loaded.errors().next().unwrap();
    assert_eq!(error.key_path.as_deref(), Some("bar"));
    assert_eq!(error.source.as_deref(), Some(user_path.as_path()));
    assert!(error.message.contains("conflicts"));
}

#[test]
fn unknown_keys_warn_once_per_layer_including_duplicate_typos() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let system_path = write_file(root, "etc/wm.toml", "[bar]\nhieght = 40\n");
    let user_path = write_file(
        root,
        "xdg/foxycat/wm.toml",
        "[bar]\nhieght = 50\ncolor = \"red\"\n",
    );

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(!loaded.used_defaults);
    assert_eq!(loaded.config, TestConfig::default());

    let warnings: Vec<&Diagnostic> = loaded.warnings().collect();
    assert_eq!(warnings.len(), 3, "warnings: {warnings:#?}");

    let system_warnings: Vec<_> = warnings
        .iter()
        .filter(|d| d.source.as_deref() == Some(system_path.as_path()))
        .collect();
    assert_eq!(system_warnings.len(), 1);
    assert_eq!(system_warnings[0].key_path.as_deref(), Some("bar.hieght"));
    assert_eq!(system_warnings[0].message, "unknown key (ignored)");

    let user_warnings: Vec<_> = warnings
        .iter()
        .filter(|d| d.source.as_deref() == Some(user_path.as_path()))
        .collect();
    assert_eq!(user_warnings.len(), 2);
    let mut user_keys: Vec<_> = user_warnings
        .iter()
        .map(|d| d.key_path.clone().unwrap())
        .collect();
    user_keys.sort();
    assert_eq!(user_keys, vec!["bar.color", "bar.hieght"]);
}

#[test]
fn unknown_keys_inside_dynamic_maps_are_warned_with_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_path = write_file(
        root,
        "xdg/foxycat/wm.toml",
        "[outputs.\"DP-1\"]\nscale = 2.0\nbogus = true\n",
    );

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(!loaded.used_defaults);
    assert_eq!(loaded.config.outputs["DP-1"].scale, 2.0);
    assert!(loaded.config.outputs["DP-1"].enabled);

    let warning = loaded.warnings().next().expect("unknown key warning");
    assert_eq!(warning.key_path.as_deref(), Some("outputs.DP-1.bogus"));
    assert_eq!(warning.source.as_deref(), Some(user_path.as_path()));
}

#[test]
fn type_error_reports_key_path_source_and_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_path = write_file(root, "xdg/foxycat/wm.toml", "[bar]\nheight = \"tall\"\n");

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(loaded.used_defaults);
    assert_eq!(loaded.config, TestConfig::default());
    let error = loaded.errors().next().expect("type error");
    assert_eq!(error.source.as_deref(), Some(user_path.as_path()));
    assert_eq!(error.key_path.as_deref(), Some("bar.height"));
    assert!(!error.message.is_empty());
}

#[test]
fn type_error_in_dynamic_map_reports_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_path = write_file(
        root,
        "xdg/foxycat/wm.toml",
        "[outputs.\"DP-1\"]\nscale = \"big\"\n",
    );

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(loaded.used_defaults);
    let error = loaded.errors().next().expect("type error");
    assert_eq!(error.source.as_deref(), Some(user_path.as_path()));
    let key_path = error.key_path.as_deref().unwrap_or_default();
    assert!(key_path.contains("outputs"), "key path was {key_path:?}");
    assert!(key_path.contains("scale"), "key path was {key_path:?}");
}

#[test]
fn validation_warning_keeps_config_and_reports_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_path = write_file(
        root,
        "xdg/foxycat/wm.toml",
        "[bar]\nheight = 64\n[actions]\nmystery = \"Super+M\"\n",
    );

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(!loaded.used_defaults);
    assert_eq!(loaded.config.bar.height, 64);
    assert_eq!(loaded.config.actions["mystery"], "Super+M");

    let warning = loaded.warnings().next().expect("unknown action warning");
    assert_eq!(warning.key_path.as_deref(), Some("actions.mystery"));
    assert_eq!(warning.source.as_deref(), Some(user_path.as_path()));
    assert!(warning.message.contains("unknown action"));
}

#[test]
fn validation_error_falls_back_with_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_path = write_file(root, "xdg/foxycat/wm.toml", "[bar]\nheight = 999\n");

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(loaded.used_defaults);
    assert_eq!(loaded.config, TestConfig::default());
    let error = loaded.errors().next().expect("validation error");
    assert_eq!(error.key_path.as_deref(), Some("bar.height"));
    assert_eq!(error.source.as_deref(), Some(user_path.as_path()));
    assert!(error.message.contains("512"));
}

#[test]
fn syntax_error_reports_line_column_and_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user_path = write_file(root, "xdg/foxycat/wm.toml", "[bar]\nheight = [\n");

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(loaded.used_defaults);
    let error = loaded.errors().next().expect("syntax error");
    assert_eq!(error.source.as_deref(), Some(user_path.as_path()));
    assert!(error.message.starts_with("invalid TOML:"));
    assert!(error.line.is_some(), "line number expected");
    assert!(error.column.is_some(), "column expected");
    let rendered = error.to_string();
    assert!(
        rendered.contains(&format!(
            ":{}:{}",
            error.line.unwrap(),
            error.column.unwrap()
        )),
        "rendered: {rendered}"
    );
}

#[test]
fn invalid_utf8_is_reported_as_error() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("xdg/foxycat/wm.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();

    let loaded = load::<TestConfig>(&options(Component::Wm, root));
    assert!(loaded.used_defaults);
    let error = loaded.errors().next().expect("utf-8 error");
    assert_eq!(error.source.as_deref(), Some(path.as_path()));
    assert!(error.message.contains("invalid UTF-8"));
}

#[test]
fn unreadable_file_is_error_and_missing_file_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = write_file(root, "etc/wm.toml", "[bar]\nheight = 40\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();

    let loaded = load::<TestConfig>(&options(Component::Wm, root));

    // Restore permissions before assertions so tempdir cleanup works everywhere.
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

    if fs::read(&path).is_ok() {
        // Running with privileges that bypass permission bits: skip this assertion.
        return;
    }
    assert!(loaded.used_defaults);
    let error = loaded.errors().next().expect("read error");
    assert_eq!(error.source.as_deref(), Some(path.as_path()));
    assert!(error.message.contains("cannot read"));
}

#[test]
fn dm_ignores_user_layer_and_is_system_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();

    // TestConfig::COMPONENT is Wm, but LoadOptions::new(Dm) selects the dm file
    // and disables the user layer; debug_assert in load() requires matching
    // component, so use a Dm-specific schema here.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
    #[serde(default)]
    struct DmConfig {
        bar: Bar,
    }
    impl ConfigSchema for DmConfig {
        const COMPONENT: Component = Component::Dm;
    }

    let system_path = write_file(root, "etc/dm.toml", "[bar]\nheight = 40\n");
    let user_path = write_file(root, "xdg/foxycat/dm.toml", "[bar]\nheight = 99\n");

    let opts = options(Component::Dm, root);
    assert_eq!(opts.user_config_path(), None);
    assert_eq!(opts.system_config_path(), root.join("etc/dm.toml"));

    let loaded = load::<DmConfig>(&opts);
    assert!(!loaded.used_defaults);
    assert!(loaded.diagnostics.is_empty());
    assert_eq!(loaded.config.bar.height, 40);
    assert_eq!(loaded.config.bar.position, "top");
    assert!(system_path.exists() && user_path.exists());
}

#[test]
fn config_override_replaces_system_and_user_layers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_file(root, "etc/wm.toml", "[bar]\nheight = 40\n");
    write_file(root, "xdg/foxycat/wm.toml", "[bar]\nheight = 50\n");
    let override_path = root.join("custom.toml");
    fs::write(&override_path, "[bar]\nposition = \"bottom\"\n").unwrap();

    let opts = options(Component::Wm, root).with_config_override(&override_path);
    let loaded = load::<TestConfig>(&opts);
    assert!(!loaded.used_defaults);
    assert!(loaded.diagnostics.is_empty());
    assert_eq!(loaded.config.bar.height, 32);
    assert_eq!(loaded.config.bar.position, "bottom");
    assert_eq!(loaded.config.items, vec!["a", "b"]);
}

#[test]
fn missing_override_file_is_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("does-not-exist.toml");
    let opts = options(Component::Wm, dir.path()).with_config_override(&missing);
    let loaded = load::<TestConfig>(&opts);
    assert!(!loaded.used_defaults);
    assert!(loaded.diagnostics.is_empty());
    assert_eq!(loaded.config, TestConfig::default());
}

#[test]
fn diagnostics_render_in_documented_format() {
    let warning = Diagnostic::warning(
        Component::Wm,
        Some("/home/alice/.config/foxycat/wm.toml".into()),
        Some("bar.hieght".into()),
        "unknown key (ignored)",
    );
    assert_eq!(
        warning.to_string(),
        "warning: foxycat-wm: /home/alice/.config/foxycat/wm.toml: bar.hieght: unknown key (ignored)"
    );

    let error = Diagnostic::error(
        Component::Shell,
        Some("/etc/foxycat/shell.toml".into()),
        None,
        "invalid TOML: expected `=`",
    )
    .with_location(12, 5);
    assert_eq!(
        error.to_string(),
        "error: foxycat-shell: /etc/foxycat/shell.toml:12:5: invalid TOML: expected `=`"
    );
}

#[test]
fn malformed_inputs_never_panic_and_always_produce_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let malformed = [
        "bar = \n",
        "[bar\n",
        "[bar]\nheight = \"unterminated\n",
        "bar = { height = 1\n",
        "bar = [1, 2,\n",
        "= 1\n",
        "bar = @\n",
        "bar = 0x\n",
    ];
    for (index, content) in malformed.iter().enumerate() {
        let case_root = root.join(format!("case-{index}"));
        fs::create_dir_all(case_root.join("xdg/foxycat")).unwrap();
        fs::write(case_root.join("xdg/foxycat/wm.toml"), content).unwrap();
        let loaded = load::<TestConfig>(&options(Component::Wm, &case_root));
        assert!(loaded.used_defaults, "case {index} should fall back");
        assert!(loaded.has_errors(), "case {index} should report an error");
    }
}

#[test]
fn load_options_paths_follow_xdg_and_component_rules() {
    let opts = LoadOptions::from_env(Component::Wm);
    assert!(opts.system_config_path().ends_with("wm.toml"));
    if let Some(user) = opts.user_config_path() {
        assert!(
            user.ends_with("foxycat/wm.toml"),
            "user path: {}",
            user.display()
        );
    }

    let explicit = LoadOptions::new(Component::Terminal)
        .with_system_dir("/tmp/etc-foxycat")
        .with_xdg_config_home("/tmp/xdg");
    assert_eq!(
        explicit.system_config_path(),
        Path::new("/tmp/etc-foxycat/terminal.toml")
    );
    assert_eq!(
        explicit.user_config_path().unwrap(),
        Path::new("/tmp/xdg/foxycat/terminal.toml")
    );
}
