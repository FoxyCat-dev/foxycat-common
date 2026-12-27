# FoxyCat bundled symbolic icons

This directory contains FoxyCat's minimal MIT-licensed symbolic icon set
(`SPEC-COMMON-001` FR-COMMON-022). The icons are FoxyCat-owned, monochrome
(white glyphs with alpha), 24x24 PNGs designed for use with theme colors, and
cover every semantic icon token in [`Theme::icons`](../../src/lib.rs).

When adding a new icon token, add the PNG here and register it in the
`BUNDLED_ICONS` table in `foxycat-theme`.
