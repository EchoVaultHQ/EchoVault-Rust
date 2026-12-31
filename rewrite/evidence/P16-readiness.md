# P16 release decision — blocked

Windows x64 development build only. Retain 2.x. Do not publish, migrate a live profile, replace the installed player or change updater channels. The numbered assessment reached P16 with open work. The product has not met the 3.0 requirements.

## Windows x64 test package with source browsing and shared queue

Unsigned local archive `target/EchoVault-3-windows-x64-2b51443ae3b5.zip` contains 14,538,977 bytes. Extract all five entries together. SHA-256 for the archive is `a8924843ae0b5e43e7b6126d647f5f63ff1c3e2bb0c6b605f6ca911c0bd5261e`. The executable hash is `2b51443ae3b56e50ee8daf965718a0660d9d3d0822fc8673c622aeebff5aea88`. Checked the four file hashes against SHA256SUMS and compared all five entries in the ZIP.

- Frozen workspace tests passed 109 with 10 opt-in checks. All 10 passed separately before the final YouTube paging and artist shortcut changes. Reran the two affected public metadata checks successfully afterward. Workspace formatting and strict Clippy passed. See target/queue-tests.log, target/queue-opt-in.log and target/queue-clippy.log.
- Frozen release build with desktop features and the local wasm-bindgen override. The package example passed the offline probe. See target/queue-release.log and target/queue-package.log.
- Packaged --fixture --verify passed desktop navigation and player checks. --youtube-sdk-check confirmed the player SDK and Rust command bridge without a video. --apple-auth-check verified SDK loading. --apple-login-check exercised signed-out navigation, Back, resume and close. The debug snapshots build additionally passed --youtube-ui-check for synthetic shelves, albums, artists, history and a shared queue with repeated entries.
- See [source comparison](source-parity.md) for functional differences and [Apple checks](P05-apple.md) for account and playback limits. The app remains a development build.

## Previous Windows x64 test package · Private sign-in · 2026-12-30

Local unsigned build from “Open Apple Music sign-in directly in a private WebView2 panel” after b2ff20c. [P05 scope and limits](P05-apple.md) and [testing instructions](../../README.md#connecting-your-account). Extract the entire ZIP before launching echovault.exe. No installer or remote publication.

- Local archive `target/EchoVault-3-windows-x64-f630855f5388.zip`, 14,225,256 bytes. SHA-256 `d6765a324417893325087072e170154040092b71fd3a52a0adb8ee703a42f19d`. Executable SHA-256 `f630855f5388e61a019552e1ab4f90c5d150fd6f77253f84fd4d1c9ce53eacb6`. Verified all four hashes from SHA256SUMS and compared all five archive entries against the packaged files.
- With the Windows environment and ECHOVAULT_WASM_BINDGEN from the preceding package, formatting and strict Clippy passed for the workspace and sign-in adapter. `cargo test --workspace --all-features --frozen` passed 96 with 7 ignored. `cargo build --frozen --release -p echovault-desktop --features desktop` and `cargo run --frozen -p echovault-engine --example package` passed the release build and offline engine/storage probe. See target/parity-direct-fit.log.
- Packaged `--apple-login-check` exercised Apple navigation, Back, resume and close without granting access. `--apple-auth-check` independently checked the optional MusicKit SDK. `--fixture --verify` passed GPUI checks at scale 1.5. See target/parity-direct-final.log.
- The first build 90d9d4ea6dd4 required scrolling to reach Continue. In the final build a centered WebView2 viewport fits the whole signed-out Apple form at the default size. Visually verified in `--apple-login-preview` and left open for the listener. No credentials entered. Two-factor authentication and successful account access are untested. This web view cannot supply native library authorization or audio.

## Previous Windows x64 test package · 2026-12-30

Source `9ff8109`. Unsigned optimized Windows build for local evaluation. No installer or binary publication. [Apple status](P05-apple.md) and [build environment](../../README.md#building-the-optional-windows-authorization-adapter).

- Folder `target/EchoVault-3-windows-x64-8e048c02e093`. Keep the engine directory alongside echovault.exe. Executable SHA-256 `8e048c02e0930809528229f6e705716ebb9f2d7380a00ba80bc5697ad38b7e6e`.
- Local archive `target/EchoVault-3-windows-x64-8e048c02e093.zip`, 14,212,817 bytes. SHA-256 `8fd5617d6f349190021e2e805797af0baf09dec544968d6c31dbdf0c4a1b3a49`. Recomputed all four SHA256SUMS entries and verified all five ZIP members against disk.
- Used the existing pinned Windows toolchain plus wasm32-unknown-unknown and official wasm-bindgen CLI 0.2.131 MSVC archive SHA-256 `35616827d8492f35aaca103a83ef0fe8a8f6b09b0f3996b892a79b80e5aebae2`. Cargo.lock and apps/desktop/Cargo.toml add keyring 3.6.3. Sign-in uses a separate apps/apple-login/Cargo.lock. Build with ECHOVAULT_WASM_BINDGEN set through packaging.
- Formatting checks passed for both workspaces. Strict Clippy passed for the WASM release target and workspace with all features and targets. Fixed an unnecessary URI conversion and a GPUI test macro collision. `cargo test --workspace --all-features --frozen` passed 94, failed 0 and ignored 7. Separately reran `cargo test --frozen -p echovault-apple-music public_chart_smoke -- --ignored --nocapture` successfully for all six US, IN and JP album/song feeds and sample artwork. The other six opt-in tests were not repeated. See target/parity-mk-{final2,checks,public}.log.
- `cargo build --frozen --release -p echovault-desktop --features desktop` succeeded. `crates/engine/examples/package.rs` includes WASM dependency licenses. Fixed an empty separator that failed the first license review. `cargo run --frozen -p echovault-engine --example package` passed engine verification and the offline storage/migration probe. See target/parity-mk-package.log.
- Packaged `--fixture --verify` passed navigation, controls, search, settings, Apple unavailable state, language, library and map checks at scale 1.5. `--apple-auth-check` passed WebView2 startup with the Apple-hosted SDK and Rust module. See target/parity-mk-{gui,auth-final}.log. Launched `--apple-inspect` with 25 public entries and 25 covers (target/inspection-mk.log). Disposable preview disables account access. No live credentials, library or playback tested.

## Previous Windows x64 test package · 2026-12-29

Source `324b0c5` on main. The user requested a production build for testing. The optimized Cargo release is packaged locally and unsigned. No installer, update publication or live migration. Distribution clearance and Apple playback remain open. Earlier package paths below are historical. All commands use the README's pinned Windows SDK and toolchain overrides.

- Local folder `target/EchoVault-3-windows-x64-69a8d398b08b`. Run echovault.exe with the engine subfolder beside it. The executable SHA-256 is `69a8d398b08b5cba89489eddcc5048f99188681ec45f376d9d2a4597789358f1`.
- Portable test archive `target/EchoVault-3-windows-x64-69a8d398b08b.zip`. SHA-256 `198a2be7db3267222b93a5027ff818b6d15cd348b328fa241fee3f17c0d7aa08`. The archive contains the app, pinned engine, notices, dependency inventory and SHA256SUMS. All four payload hashes matched. Keep the binaries, logs and screenshot under ignored target, outside Git.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features --frozen -- -D warnings`, `cargo build --frozen --release -p echovault-desktop --features desktop` and `cargo test --workspace --all-features --frozen` passed. 89 tests passed, 7 opted out by default. See target/parity-native-ready.log.
- All 7 opt-in cases passed separately. `cargo test --frozen -p echovault-apple-music public_chart_smoke -- --ignored --nocapture` verified 25 entries and one sampled JPEG for each US, IN and JP songs and albums feed. No account or music accessed. `cargo test --frozen -p echovault-engine --test native -- --ignored --test-threads=1` passed 5, including a simulated Apple handover. `cargo test --frozen -p echovault-desktop --all-features generated_folder_during_playback -- --ignored --test-threads=1` passed 1. These use generated silence. See target/parity-native-{feeds,extra}.log.
- `cargo run --frozen -p echovault-engine --example package` verified the engine and ran the packaged offline engine, migration, storage and rollback check. `echovault.exe --fixture --verify` passed GPUI navigation, controls, search, profiles, panels, stats, map, language and scale 1.5 at the packaged path. Logs target/parity-native-{package,release-gui}.log.
- Launched `echovault.exe --apple-inspect` from the package. 25 entries and 25 covers rendered in GPUI. Verified Save, Add to queue and Saved in EchoVault on a disposable profile. The matching title and Apple Music label appeared in the queue without starting audio. Local evidence target/inspection-native.log and target/EchoVault-native-69a8d398b08b.jpg. See [current P05 blockers](P05-apple.md). No signed-in or protected content test. The test preview was left open for inspection.

## Historical provenance and checks

- Application source `cb952ba`, local main. The subsequent desktop dependency feature cleanup produced the same release SHA-256. Rust and Cargo 1.101.0, MSVC x64, GPUI 0.3.0, rusqlite 0.44.0 with bundled SQLite. [2.x reference and capability inventory](P00-parity.md) at `cbc6a4c9d99c707e72f3c81298f46ade6ca03635`. No shared history or original checkout writes.
- Unsigned package under `target/EchoVault-3-windows-x64-900a54ab97a9`. Application 18,762,240 bytes. SHA-256 `900a54ab97a995ab2f15c47f4ec6211e31730362cabcf5644a604ace2c6b0008`. EchoVaultHQ engine 0.1.0-beta.2, 4,427,264 bytes. [Pinned platform verification](P04-engine.md). Missing, incompatible and modified binaries block local playback. Package metadata includes SHA256SUMS, NOTICE.txt and DEPENDENCIES.txt. No model assets shipped. License declarations are an inventory. Runtime distribution rights, complete notices and signing remain open.
- All five [plan verification commands](../PLAN.md#verification-commands-after-p02) exited successfully. Frozen workspace Clippy with all targets and features and warnings denied passed. All-feature workspace tests passed 69 with six opt-in tests excluded. All six passed separately on Windows. [Measurements and command details](P15-regression.md). Local logs include target/p16-checks.log, target/p16-features.log, target/p15-scan.log, target/p15-folder.log, target/p15-rehearse.log and target/p15-verify.log.
- The final package passed offline database, engine and migration checks. The fixture UI run, including replacement of an outstanding search and full/mini playback identity, passed at scale 1.5. A disposable package rehearsal rejected a truncated engine and reopened the verified package. CI is manual and has not run. The laptop has developer software installed. Clean installer, upgrade and uninstall validation is missing.

## Mandatory gates

| Target | Subscription playback and rights | Support decision |
|---|---|---|
| Windows x64 | No authorized native Apple renderer or confirmed full-track ALAC subscription path. No real sign-in, expiry, revocation, hardware switching or mixed-provider session. | Blocked. Generated local playback verified on one Windows host. |
| Linux x64 | Same Apple requirements independently outstanding. No native Linux host validation. | Blocked. Neither the desktop nor MPRIS nor a packaged Linux build was exercised. |
| macOS | No matching pinned local engine path in this build. | Outside the first acceptance pair. |

See [P01](P01-apple.md) and [P05](P05-apple.md). A documented native renderer with distribution rights and authorized account testing on both target systems is required. No credentials or protected recordings were used. Check fresh sign-in, logout, entitlement loss, full-track codec diagnostics, device behavior and handover both ways. Synthetic provider checks give no proof of subscription playback. No release authorization is implied.

## 2.x capability reconciliation

Each row corresponds to the [pinned handler inventory](P00-parity.md). Partial means at least one acceptance behavior is missing or unverified.

| Handler | Executable evidence | Gaps and changes |
|---|---|---|
| player | core tests, generated_folder_during_playback, [P07](P07-audio.md) | Shared revision, paused restore, stale event rejection and failure recovery. Full queue editing, mixed real playback and continuous queued local output in the owner remain open. |
| engineHandlers | engine protocol tests and all five native probes | Windows transport, two output modes, scan and set_next exercised. Independent device rate, gap measurement, hardware switching, exclusive, DoP and bit-perfect claims open. |
| apple | apple-music tests, scoped page cache, no_blind_retry | Simulation and unavailable state only. No Apple discovery, remote mutation, native subscription playback or verified rights. |
| artists | GPUI fixture navigation and desktop_substring_preview | Artist grid and detail present. Full metadata, artwork and sort parity open. |
| tracks | scans_and_editions, generated_folder_during_playback, lrc_tags | Local rows, likes and timed sidecars. Embedded and online sources, all filters, precise lyrics layout and editing open. |
| library | storage WAL, interruption and restart tests, real generated scans | Normal app now uses a separate 3.x profile. Automatic watcher, changed-file reconciliation, full fallback parsing and migration UI open. |
| search | desktop_substring_preview, search_during_playback, replacement query smoke | Asynchronous infix preview and expansion verified. Full section ordering, playlist and artist previews, Apple merge and latency through paint open. |
| window | [P10 fixture scenes](P00-parity.md#p10-windows-fixture-checkpoint), desktop layout tests | Compact mode resizes the main window. Independent window behavior, resizable panels, drag/drop and full restoration parity open. |
| tray | Windows attachment and CLI probe in P13 | OS attachment succeeded. Real button, hide, minimize, sleep, reconnect and Linux behavior need direct validation. |
| playlists | isolated_playlist and picker smoke | Local occurrence identities, basic picker, repeated items, covers and privacy tests. Full name, cover, reorder and account UI and authorized remote updates open. |
| enhance | manifest_and_interruption, disposable_child_and_restore | Rust test double only. Asset download, real inference and FLAC output remain untested. Model rights and inference UI are unresolved. |
| enhanceQueueHandlers | same child test and stored paused inputs | No automatic inference. Full scheduling, interruption recovery between output creation and indexing, pending legacy jobs and queue UI open. |
| lastfm | opt_in_listen_per_occurrence, core restore tests | Consent, session and threshold logic only. No live connector, account storage or submissions. |
| update | rehearse example | Damaged portable copy rejected. No feed changes, in-app update checks, installer or signed rollback. |
| profile | isolated_restart_keeps_library_and_settings, isolated_playlist | Local name and avatar storage. Editing, image selection and profile presentation incomplete. |
| covers | repeated_browsing, [P02](P02-gpui.md) | Decode and revision budgets tested. Desktop preloads a bounded subset. Full lazy loading, collision behavior, atlas lifecycle and album-derived color parity open. |
| loudnessHandlers | measured_or_silent_and_paused and native null_output | Silence notification and independent album/track persistence tested. End-to-end scheduling and controls open. |
| cliHandlers | ownership_version_and_redaction, two-process playing → paused → playing | Versioned local controls replace the installation helper. CLI feature parity, stale mailbox cleanup and Linux isolation require review. |

## Renderer, platform and data risks

The original Home, Library, Search, settings and player layouts are references. The GPUI implementation differs in typography, art, icons, spacing, controls, motion, waveform, accessibility, keyboard traversal, feedback, sorting, panel handling, settings and source-specific states. Light/dark and partial Japanese routing were exercised. Complete English/Japanese equivalence, dynamic themes, focus after reordering, toast and listener lifecycle, drag and drop, shortcuts and hardware interaction remain open. The earlier captures predate some service changes. Repeat matched-state comparisons against the pinned runtime. UI/UX parity is a release blocker.

The earlier 7476cfee47de build completed 315 seconds idle and 315 seconds of generated playback. The main process averaged 2.17% of one logical core while idle, above the 0.5% target. Repeat on the final candidate. The controlled 72-hour soak, reboot measurements, comparable 2.x runs, 60 Hz scroll traces and fault injection are missing. Treat performance and coverage separately from correctness. The exercised scenarios showed no playback overlap or source data loss. Broader safety is unverified. A confirmed overlap, data loss, exposed secret or unexplained session mix-up blocks release independently.

## Rollback and next verification

1. Close the development window and check the associated engine child has exited. Keep the old application and original 2.x profile unchanged. Preserve the new EchoVault-3 directory and any migration journal separately.
2. Reopen the installed 2.x application with its original profile. New 3.x edits stay separate. Never copy the new database over the 2.x database or discard its WAL. The drill reopened generated 2.x SQLite data. No live app or profile was launched.
3. Keep the unsigned portable directory out of updater and installer paths. The tested package rollback used disposable copies. No registry, startup, global CLI or signing changes were made.
4. Resume independent work at the first mismatched UI workflow using the pinned HomePage, player bar and settings references. Re-run generated fixture comparisons, both native host suites and long-duration tests on a stable candidate. Reopen P01/P05 only with native provider rights, diagnostics and authorized test access. Reassess every mandatory gate before seeking publication authorization.
