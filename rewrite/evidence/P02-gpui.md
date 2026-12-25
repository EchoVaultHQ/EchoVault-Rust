# P02 GPUI feasibility · 2026-12-25

## Reproduction

Base 968b1f0, [Windows tools](P00-baseline.md), installed stable rustc 1.101.0. Set the process-local overrides in [README](../../README.md#offline-development). The exact version pin is not separately installed under its numeric alias. No global defaults changed.

[GPUI 0.3.0](https://docs.rs/crate/gpui/0.3.0) and [gpui_platform 0.3.0](https://docs.rs/crate/gpui_platform/0.3.0) are Apache-2.0. [Upstream](https://github.com/zed-industries/gpui) recommends matching releases and current stable Rust. Compatibility established by Windows build only. [Windows build reference](https://zed.dev/docs/development/windows) covers MSVC and SDK requirements for the wider Zed project. GPUI uses DirectX 11 on Windows. No additional SDK or CMake installation was performed. [Linux reference](https://zed.dev/docs/development/linux) covers Wayland and X11. Both features are enabled, native system libraries, graphics support and actual Linux build remain unverified. Audit transitive licenses before packaging.

Approved only GPUI and required Cargo dependencies. Sandbox DNS failed for cargo fetch --target x86_64-pc-windows-msvc. Escalated retry succeeded. Enabling Linux display features required a second index resolution for accesskit_unix. Cargo.lock includes both display paths. No optional Git patches. Checked cached build scripts for downloads and built offline. Initial compiler failures on range inference and lifetime capture resolved with explicit Range and precise capture.

- cargo fmt --all --check and cargo clippy --locked --offline --workspace --all-targets -- -D warnings passed with default features.
- cargo test --offline --locked --workspace --all-features --all-targets passed six tests. Includes provider evidence and expiry, three synthetic grid tests and two pinned layout tests.
- cargo build --offline --locked --features desktop --example grid_probe passed. apps/desktop/examples/grid_probe.rs is solely a stress harness. No production binary or playback yet.

## Observations

Windows debug smoke before moving the harness into examples. The window opened at scale 1.5, displayed local and Apple rows, Japanese titles and fixed transport status. End reached item 10000. Typing b filtered to 4286. Corrected row width to fill available space. Tab hid details and changed four columns to six. Maximize invoked but resized geometry not verified. Alt+F4 closed the window. No animation in fixture. A single process sample after filtering showed working set 121298944 bytes and private committed bytes 86220800. These metrics differ from private working set.

Temporary Rust instrumentation initially failed because request_animation_frame requires a paint context. Using refresh from on_next_frame instead, discard the first interval and sort the next 60 forced refresh callback intervals. Observed p50 6.283 ms and p95 7.300 ms. Instrumentation removed. These are callback timings, insufficient to measure displayed frames, scrolling or product performance. No actual cover textures were loaded. Texture eviction, repeated open/close memory, multiple DPI settings, IME and system motion preference remain open. Linux x64 has no native test host in this session.

## Replication baseline

Follow the [product contract](../ARCHITECTURE.md#1-product-contract). Use pinned screenshots/library.png as a visual reference and src/frontend/App.vue, components/Library.vue, store/layout.js, utils/themes.js and styles/{tokens,motion}.css at the [source pin](P00-parity.md) for current behavior. Never import screenshot contents as fixtures.

- Match Obsidian defaults, top navigation and search, left rail, Library heading and counts, sort modes, square covers, recent and playlist shelves and player controls. Library uses auto-fill with a 176 px minimum and 0.25 rem gaps. Preserve empty, loading and error states. Keep the library shelves distinct from the global right panel.
- The tested Rust layout model reserves 64 + 8 logical pixels on the left. The right side starts closed, uses 380 + 8 when docked and overlays at 900 or narrower. Lyrics replaces queue or now playing. Closing lyrics leaves no panel. Grid transition is 420 ms or zero under reduced motion. Rendering fidelity is still open.
- Compare equivalent fixture states on the same viewport, scale, locale, theme and font set. Check screenshots and keyboard/pointer workflows against the pin, including focus, mode changes and restored state. Require smooth interaction and compare resource use with the [measurement protocol](P00-baseline.md#p004-measurement-protocol). No exact scroll trajectory requirement. No matched legacy runtime available yet.

## P02.3 follow-up on 6c6d484

The grid_probe example now generates BGRA covers with the existing locked image 0.25.10 library. Cargo metadata offline added one direct edge to the existing package. No software fetched. Reproduce after the README environment overrides with cargo build --offline --locked --features desktop --example grid_probe followed by target/debug/examples/grid_probe.exe --verify.

On Windows x64 the self-closing run exited 0 at native scale 1.5. Initial width 1080 had 4 columns and 16 tracked covers. Jumping to album 10000 produced 20 covers and 12 drops. A 580 logical pixel window produced 3 columns and 7 covers. Resizing to 1040 restored 4 columns and 16 covers with the last selection retained. Clearing results expired all 16 weak image references, with 41 cumulative successful Window::drop_image requests. The first album returned after resetting search. Captured in target/p02-smoke.log locally.

GPUI may defer atlas eviction for painted frames. The test verifies release requests and decoded image lifetimes. Physical VRAM reclamation remains unmeasured. The Windows D3D11 atlas does not implement the optional contains probe in this version. The fixture has no animated transitions. Reduced-motion timing is covered at model level only. Native multi-monitor scale transitions, OS preference changes and Linux remain unverified. Repeat the probe on a native Linux host with an approved build environment. These limitations remain open while reversible provider work proceeds.
Final cargo test --locked --offline --workspace --all-features --all-targets passed eight tests, including logical grid and pixel sizing at simulated 100%, 125%, 150% and 200%. Final locked example build passed.
