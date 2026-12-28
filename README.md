# foxycat-common

Shared Rust crates for the FoxyCat desktop environment.

Implements `SPEC-COMMON-001` (and `SPEC-CFG-001` for configuration):

| Crate | Responsibility | Spec |
| --- | --- | --- |
| `foxycat-config` | TOML configuration discovery, layered merge, validation, diagnostics | `SPEC-CFG-001` |
| `foxycat-theme` | Theme tokens and the built-in default theme (dark base, fluorescent orange/blue accents) | `SPEC-COMMON-001` |
| `foxycat-ipc` | Runtime-agnostic WM↔client IPC protocol types, framing codec, and transport helpers | `SPEC-COMMON-001` |
| `foxycat-ui` | iced + layer-shell/session-lock UI integration, theme-aware styling helpers, shared component builders (`components::buttons/fields/cards/banners/rows/headings`), outputs, live `wl_data_device` drag-and-drop transport and URI-list helpers | `SPEC-COMMON-001` |

No Qt or GTK. Shared crates are consumed by other FoxyCat repositories via pinned git revisions/tags; crates.io publication is deferred (`FR-COMMON-023`).

## Build and test

```sh
cargo test --workspace
```

## License

MIT — see [LICENSE](LICENSE).
