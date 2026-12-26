# P16 release decision — blocked

Windows x64 development build only. Retain 2.x. Do not publish, migrate a live profile, replace the installed player or change updater channels. The numbered assessment reached P16 with open work. The product has not met the 3.0 requirements.

## Provenance and checks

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
