# P03 playback contract · Windows x64 · 2026-12-25

Base b775712. Existing stable 1.101.0 override from README, Cargo offline. Only workspace packages and their local dependency edges added to Cargo.lock. No external credentials, media, network service, installation or download.

- P03.1 crates/domain/src/lib.rs and playback.rs. cargo test --locked --offline -p echovault-domain passed three tests for capability evidence, account and storefront scope and monotonic position. Source, recording, edition and queue occurrence use distinct types.
- P03.2 crates/providers. cargo test --offline -p echovault-providers passed two tests for query retirement, account scope and simulated transport states. Fake clock and transports are feature-gated. No authorized playback is inferred.
- P03.3 crates/core and apps/desktop/examples/grid_probe.rs with grid_probe/simulation.rs. One bounded command inbox, confirmed playback, occurrence and generation checks, stop confirmation, source handover, pause/seek state and revisioned snapshots. Enter and F8 in the example are simulation controls only. Future real adapters must avoid running blocking operations in the GPUI executor.

## Blocker

The first core test compile failed E0308 on the stop command. Fixed that branch. cargo check --locked --offline --workspace --tests passed. Linking the core tests failed LNK1181 for dbghelp.lib inside and outside the sandbox. The previously installed Windows SDK 10.0.28000.0 library tree disappeared and KitsRoot10 was no longer registered. Subsequent cargo test --locked --offline -p echovault-core could not discover link.exe even though the MSVC 14.52.37025 executable was present. Separate installer activity was observed. Cause unknown. No system changes attempted.

Recheck SDK registration, x64 UM and UCRT files and linker discovery before any repair. If still missing, require explicit user approval for Windows SDK restoration. Then run cargo test --locked --offline -p echovault-core and cargo test --locked --offline --workspace --all-features --all-targets. Verify the rebuilt fixture switches between local and Apple simulations, pauses, resumes and closes cleanly. Mixed queue, repeated occurrence, rapid next, duplicate ends, stale failures, stop, seek, logout and bounded inbox tests remain unexecuted. Do not advance to P04 until reconciled.

Final cargo check --offline --locked --all-targets --all-features --workspace -j 4 passed with one manifest warning for gpui_platform (used by example only). cargo fmt --all --check passed. cargo clippy --locked --offline -p echovault-core -p echovault-providers -p echovault-domain --all-targets -- -D warnings passed. These checks do not verify runtime behavior.
