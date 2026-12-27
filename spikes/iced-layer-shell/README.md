# iced + layer-shell integration spike (FR-COMMON-021)

This spike validates `iced_exwlshell` (`0.21.4`, waycrate) with `iced 0.14` as the
Wayland shell integration behind `foxycat-ui` (`SPEC-COMMON-001` FR-COMMON-015,
016, 017, 018, 021).

It is **not** part of the workspace build/CI (it has its own `[workspace]` and
pulls iced + wgpu + tiny-skia). It is kept as executable evidence for
`ADR-0010` in the `foxycat` meta repository.

## What it does

- Creates a layer-shell top bar on all outputs (`StartMode::AllScreens`, Top
  layer, exclusive zone 32, keyboard interactivity None, anchored
  Top+Left+Right, `fill_width(32)`).
- Creates an extra bottom-anchored keyboard-interactive layer surface
  (`KeyboardInteractivity::Exclusive`, exclusive zone 36) containing a
  `text_input` widget.
- Creates a normal xdg-shell toplevel window with
  `client_side_decorations = false` (server-side decorations requested through
  xdg-decoration) and an `app_id`.
- Subscribes to the shell/output broadcast (`OutputAdded`/`OutputUpdated`/
  `OutputRemoved`/`NewShell`/`Closed`/lock events) and logs every event plus
  `on_new_shell` callbacks.

## Build and run

```sh
cd spikes/iced-layer-shell
cargo build
# default renderer (wgpu primary, tiny-skia fallback):
timeout 6s ./target/debug/iced-layer-shell-spike
# force the CPU software renderer (tiny-skia):
ICED_BACKEND=tiny-skia timeout 6s ./target/debug/iced-layer-shell-spike
```

Requires a Wayland session with `wlr-layer-shell-unstable-v1` and xdg-shell.
`ICED_BACKEND=tiny-skia` (or `tiny_skia`) selects the software renderer; the
default `iced` fallback compositor tries wgpu first and tiny-skia second.

## Results (2026-12-27)

Environment: KDE Plasma 6 KWin Wayland session (eDP-1, 1366x768, scale 1, wgpu
and tiny-skia runs on the developer machine). Build: Rust 1.101, 4 cores.

- Clean debug build: **2m17s**, `target/` 2.2 GB, debug binary 345 MB;
  incremental rebuild ~8 s.
- wgpu run (timeout exit 124 after running): created the auto top bar
  (`LayerShell`, `on_new_shell` fired, `WindowOutputChanged` delivered), the
  extra layer surface, and the normal `XdgTopLevel`; `OutputAdded` delivered
  `eDP-1` with `logical_size=1366x768`, `scale_factor=1`; no errors/panics.
- tiny-skia run (`ICED_BACKEND=tiny-skia`): identical surface creation and
  output events; no errors/panics.
- iced feature note: with `default-features = false` you **must** enable iced's
  `wayland` feature (or another platform feature); otherwise `softbuffer`
  fails to compile (no platform backend selected).
- `iced_exwlshell` 0.21.4 supports: layer-shell properties (anchors, margins,
  layers, exclusive zone, keyboard interactivity, output targeting
  `OutputOption`), multiple surfaces and per-output surfaces, popup/menu APIs
  (`popup_open`, `menu_open`), xdg toplevels with xdg-decoration
  (`client_side_decorations` defaults to server-side), session-lock actions
  (`Message::Lock` / `Message::UnLock`, `ShellType::SessionLock`), output
  broadcast and activation/foreign-toplevel helpers, clipboard module, IME
  preedit support module.
- Not available in the crate's event loop: Wayland `wl_data_device` drag &
  drop wiring (`FileDropped` exists in iced core, but no data-device/DnD
  handling was found in `iced_exwlshell` 0.21.4; only cursor shapes and
  clipboard). External `text/uri-list` DnD (FR-FILES-020) therefore needs a
  thin FoxyCat layer in `foxycat-ui` over the shared Wayland connection.

## Not yet verified at runtime (follow-ups)

- `ext-session-lock-v1`: KWin in this session does not advertise
  `ext_session_lock_manager_v1` (globe grep of `wayland-info`); verify on
  `foxycat-wm` (which implements FR-WM-014).
- Popup/menu runtime behaviour and typing into the keyboard-interactive layer
  (surface creation verified; pointer/keyboard interaction smoke test on a
  real seat pending).
- Multi-output hotplug: the session had a single output; verify per-output
  surfaces when `foxycat-wm` has two outputs/test backend.
- `zwlr_screencopy`-dependent portal screenshot path also waits for
  `foxycat-wm`.
