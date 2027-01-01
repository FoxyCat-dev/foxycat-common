// Temporary benchmark example (NFR-CFG-002) - removed after measurement.
use std::collections::BTreeMap;
use std::fs;
use std::time::Instant;

use foxycat_config::{Component, ConfigSchema, LoadOptions, load};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct TypicalConfig {
    renderer: String,
    panel_position: String,
    background: String,
    keyboard_layout: String,
    keyboard_variant: String,
    font_family: String,
    font_size: f64,
    scrollback: u32,
    colors: BTreeMap<String, String>,
    keybindings: BTreeMap<String, String>,
}

impl ConfigSchema for TypicalConfig {
    const COMPONENT: Component = Component::Wm;
}

fn main() {
    let root = std::env::temp_dir().join(format!("foxycat-config-bench-{}", std::process::id()));
    let system = root.join("etc");
    let user = root.join("user");
    fs::create_dir_all(&system).unwrap();
    fs::create_dir_all(&user).unwrap();
    fs::write(
        system.join("wm.toml"),
        "[input.keyboard]\nlayout = \"us\"\nvariant = \"\"\n\n[outputs.DP-1]\nenabled = true\nscale = 1.0\nprimary = true\n\n[keybindings]\n",
    )
    .unwrap();
    let mut user_toml = String::from(
        "[input.keyboard]\nlayout = \"us\"\nvariant = \"intl\"\noptions = \"caps:escape\"\n\n[keybindings]\n",
    );
    let actions = [
        "spawn_terminal",
        "spawn_files",
        "toggle_launcher",
        "lock_session",
        "cycle_next_window",
        "cycle_prev_window",
        "close_window",
        "workspace_next",
        "workspace_prev",
        "move_window_to_next_workspace",
        "move_window_to_prev_workspace",
        "snap_left",
        "snap_right",
        "toggle_maximize",
        "restore_or_minimize",
    ];
    for (i, action) in actions.iter().enumerate() {
        user_toml.push_str(&format!("{action} = \"Super+Alt+F{}\"\n", i + 1));
    }
    user_toml.push_str("\n[panel]\nposition = \"bottom\"\n");
    user_toml.push_str("[colors]\nprimary = \"#ff8a1f\"\nsecondary = \"#38bdf8\"\n");
    fs::write(user.join("wm.toml"), user_toml).unwrap();
    let options = LoadOptions::new(Component::Wm)
        .with_system_dir(&system)
        .with_user_config_dir(&user);
    // Warm filesystem/page cache and deserializer.
    for _ in 0..50 {
        let loaded: foxycat_config::Loaded<TypicalConfig> = load(&options);
        assert!(!loaded.has_errors(), "{:?}", loaded.diagnostics);
    }
    let mut samples = Vec::with_capacity(2000);
    for _ in 0..2000 {
        let start = Instant::now();
        let loaded: foxycat_config::Loaded<TypicalConfig> = load(&options);
        samples.push(start.elapsed().as_nanos() as u64);
        assert!(!loaded.has_errors());
    }
    samples.sort_unstable();
    let p50 = samples[samples.len() / 2] as f64 / 1000.0;
    let p95 = samples[(samples.len() * 95) / 100] as f64 / 1000.0;
    let max = *samples.last().unwrap() as f64 / 1000.0;
    let mean = samples.iter().map(|&v| v as f64).sum::<f64>() / samples.len() as f64 / 1000.0;
    println!(
        "config_load_us {{ mean: {:.1}, p50: {:.1}, p95: {:.1}, max: {:.1} }}",
        mean, p50, p95, max
    );
    let _ = fs::remove_dir_all(&root);
}
