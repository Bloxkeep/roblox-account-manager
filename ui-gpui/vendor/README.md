# GPUI Kit on Windows

The desktop app uses GPUI Kit 1.0.0 with the official GPUI 0.3.0 backend. Both the app and the screenshot harness use the same GPUI types and renderer. Cargo.toml aliases gpui_platform_windows to gpui_windows so the existing device bridge has a single name.

## Local changes

These crates start from the corresponding crates.io packages. Keep the Apache licenses with the sources. The vendored manifests omit example and test targets whose files are outside the shipped source tree.

| Directory | Upstream | Integration to preserve |
| --- | --- | --- |
| gpui | gpui 0.3.0 | Synchronous window creation, shared textures, clipping at fractional scales, line clamping, image and glyph memory management, rendering diagnostics, hover and input behavior |
| gpui_platform_windows | gpui_platform_windows 0.3.0 | Borderless tray and popup windows, embedded window activation, display and DPI handling, device export |
| gpui_renderer_d3d11 | gpui_renderer_d3d11 0.3.0 | Shared texture drawing, hardware video and keyed mutex support, rounded clips, offscreen rendering, atlas accounting |
| gpui-macros | gpui-macros 0.3.0 | Stable Rust compatibility for the inspector |
| gpui-pre-macros | gpui-pre-macros 0.3.16 | Kit 1.0.0 still uses this compile-time dependency for derives through its facade. It does not load the older GPUI runtime. |

## Checking a toolkit upgrade

- Use `cargo tree --locked --features core,shot -i gpui` to check that the release and screenshot builds agree on the backend. Check the active dependency graph instead of inferring enabled backends from Cargo.lock.
- Build the application with `cargo build --locked --features core --profile alpha`. Build the screenshot harness separately with `cargo build --locked --features shot --profile alpha` in a different target directory.
- Check the core executable with `--tray-window-check <output-file>` and `--clip-window-check <silent-video> --seconds 5`. Verify the tray client area, GPU frame flag and video output.
- Check dropdown placement near the bottom edge, dialog entrance frames, text clipping and game statistics using dev/mockhost.mjs. Test display scales with BLOXKEEP_SHOT_SCALE and a mid-session scale change with BLOXKEEP_SHOT_DPI_TO.
- Preserve the upstream invalidation signal when evicting glyphs. Both the headless atlas and D3D atlas now store their tiles under the named state field.

See the [Kit release notes](https://gpui-kit.com/releases/) and [upstream GPUI sources](https://github.com/zed-industries/gpui).
