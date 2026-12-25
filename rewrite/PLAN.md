# EchoVault 3.0 | Codex execution plan

[Live checkpoint](STATE.md) · [Architecture and migration rules](ARCHITECTURE.md)

Codex owns every step, from environment discovery to tests and handoff. The user does not need to run commands, maintain a checklist or reconstruct the conversation. Work is local to EchoVault-rust. A planning commit does not count as a working application.

## Resume protocol

1. Read [AGENTS.md](../AGENTS.md), [STATE.md](STATE.md) and the local [conventions](../CLAUDE.md). Check the working tree before editing. Run from the EchoVault-rust root in PowerShell or use equivalent Git commands on Linux.

```powershell
$git = (Get-Command git -ErrorAction SilentlyContinue).Source
if (-not $git) { $git = 'C:\Program Files\Git\cmd\git.exe' }
$root = & $git rev-parse --show-toplevel
if (-not $root -or (Get-Item $root).FullName -ne (Get-Location).Path) { throw 'Open the Rust repository root' }
if ((& $git remote get-url origin) -ne 'https://github.com/EchoVaultHQ/EchoVault-rust.git') { throw 'Verify the Rust checkout' }
if ((& $git branch --show-current) -ne 'main') { throw 'Verify the intended local branch before editing' }
& $git status --short --branch
& $git log -4 --format='%h %s'
& $git diff --stat
& $git diff --cached --stat
```

2. These repositories have independent histories. Never check Electron ancestry against the Rust HEAD. Do not switch, edit or build in the original checkout. Treat all JS, Vue, npm, design and legacy CI paths as references to the pinned 2.x repository. New Rust code, evidence and handoff files belong to EchoVault-rust. Read pinned Git objects regardless of the current sibling branch.

```powershell
$reference = Join-Path (Split-Path $root -Parent) 'EchoVault'
$baseline = 'cbc6a4c9d99c707e72f3c81298f46ade6ca03635'
& $git --no-optional-locks -C $reference cat-file -e "$baseline^{commit}"
if ($LASTEXITCODE -ne 0) { throw 'Check the sibling location or use the pinned GitHub reference' }
& $git --no-optional-locks -C $reference show "${baseline}:src/backend/main/ipcHandlers.js"
```

If the sibling is absent, read the [pinned source tree](https://github.com/EchoVaultHQ/EchoVault/tree/cbc6a4c9d99c707e72f3c81298f46ade6ca03635) when available. Record inaccessible evidence. Do not guess from a different revision. A missing remote upstream on this initially empty repository is expected until publication.

3. Read the active step and relevant numbered architecture sections only. Inspect changed files and the last commit. Recover interrupted work by verifying the smallest relevant test or probe before resuming edits. Preserve unrelated files. Never blanket clean, reset, stash or stage all.
4. Update STATE.md to **active** with the exact paths, next action and expected check before substantial work. Start with one observable behavior. Test the smallest coherent change and update the checkpoint before starting the next slice.
5. Work in step order. Record pass, failure, skipped platform and missing dependency separately. If a check is blocked, identify the retry condition and finish independent checks within the current step. Only proceed past a blocker where the plan permits reversible work. Keep the unmet gate visible.
6. Inspect staged changes and commit only explicit paths to local Rust `main` at verified boundaries. Refer to a checkpoint commit by subject until its hash is known. No pushes unless explicitly requested. No remote administration, publication, PRs or external messages without authorization.
7. Update the checkpoint before long operations and after each tested slice, including failures. Leave the next action precise enough for another chat to resume without repeating discovery. No automatic restart or scheduled work.

## Approval and isolation

Do not install dependencies without explicit user approval. This includes temporary installs, package managers, native modules, toolchains, SDKs and runtime components. Check scripts, rustup overrides, Cargo dependency resolution and first-run downloads before executing. Prefer already installed tools and offline checks. If an install is necessary, record what, where and why, then ask before proceeding. Do not infer approval from permission to work on a step. Never install into the Electron reference checkout.

The writable workspace is the root of this repository. No Rust workspace is required before P02. Keep credentials, generated reports with user data, dependency caches and disposable copies out of version control.


## Keep the context small

- Use STATE.md as a short working record. Keep it under roughly 80 lines. Move durable test results to `rewrite/evidence/Pxx-*.md` only when CI or a checked-in test cannot capture them. Record platform, commit, commands, fixture, result and remaining risk. Redact paths, private metadata, account data and URLs containing tokens.
- Search for a symbol or test before reading whole modules. Use targeted diffs and short output. Never read generated bundles, binary models, music libraries or huge lockfiles into context. Reuse Cargo build caches. Do not repeat the entire architecture in progress reports.
- For a long check record start time, process or job identifier, log path and expected result first. On return check whether it exists and read its tail. A missing process is not evidence of success. Rerun only the missing check.
- A later user instruction overrides this plan. Update the affected decision and dependencies once. Avoid simultaneous competing implementations. When a decision requires external authorization, state exactly what is missing and preserve all unrelated progress.

## Milestone order

| Steps | Outcome | Required evidence |
|---|---|---|
| P00–P05 | Feasibility across both sources | Baseline, Apple support decision, GPUI probe, actual renderer status by OS |
| P06–P09 | Durable playback and library | Queue races, mixed transitions, crash-safe import and account-aware search |
| P10–P13 | End-to-end desktop parity | Screens, device behavior, playlists, background services and integrations |
| P14–P16 | Distribution readiness | Reproducible builds, clean installations, migration drill, measured performance, gate report |

Each numbered step can span sessions. Record substeps individually. P01 and P05 remain open until real evidence exists. If blocked, mark later tests that use fakes as simulated. Avoid irreversible cutover, removal of legacy functionality and unsupported provider commitments.

## P00 — Baseline and toolchain

1. Create `rewrite/evidence/P00-parity.md` in EchoVault-rust. Read the 2.x files with the pinned reference commands above. Map every domain registered in `src/backend/main/ipcHandlers.js` to its preload API, stores, current tests, observable behavior, target module and acceptance test. Include renderer-only features, preload listeners, CLI, platform settings, update checks and packaging hooks. Start with player, engine and Apple behavior. Compare BETA-EXIT.md with actual code and record stale assumptions.
2. Discover installed Git/LFS, rustup, rustc, cargo, linker, platform SDKs, Node v24 and npm with versions. Inspect the pinned 2.x CI and manifests. This discovery step installs nothing. Record unavailable tools and seek explicit approval before any dependency installation. Keep Node and Electron native-module builds separate. Never overwrite an existing user installation or switch a global default just to run tests.
3. Use a separate disposable export of the pinned files for any 2.x test execution. Use disposable profiles and generated or authorized local fixtures only. Inspect scripts before running. Establish focused Vitest results for player, Apple, engine, scanner, playlists and migration. Record the better-sqlite3 ABI for backend tests and existing failures separately. Lint is a no-op. Do not let an Electron prestart fetch or modify user assets unexpectedly.
4. Capture baseline device, startup, search, memory and playback methodology from architecture §9. State clearly when the current host cannot run a platform test.

**Exit** — Capability inventory links to evidence. Toolchain and baseline limitations are reproducible. Document any checks blocked by installation approval or unavailable hardware. The legacy checkout stays unchanged.

## P01 — Apple Music support decision

1. Review architecture §6 and existing `appleClient.js`, `apple.js`, `applePlayback.js`, `AppleEmeBackend.js`, `drm.js` and Forge packaging. Identify what is catalog-only, account-dependent, browser-dependent and output-dependent.
2. Create `rewrite/evidence/P01-apple.md`. Check current Apple documentation, applicable terms and any existing authorized SDK access. For each Windows and Linux candidate record version, platform, authentication surface, distribution rights, dependency footprint, codec evidence and support for pause, seek, stop and session invalidation.
3. Reject any proposed native-lossless pass based on an AAC stream, badge, fake, source-file decoder, unapproved runtime or third-party marketing claim. Record the specific absent API or authorization. Keep a dated retry condition. No credential collection, DRM workarounds or unapproved account access.
4. Define machine-testable capability states for both sources, including unavailable with reason. Use those contracts immediately in P02–P04. Distinguish a completed feasibility report from a passed product gate.

**Exit** — Evidence-backed decision per OS. A blocked result permits shared implementation and simulated tests while preventing release sign-off.

## P02 — GPUI and build feasibility

1. Verify compatible GPUI revision, Rust toolchain, licenses and platform prerequisites from maintained sources. Create the Cargo workspace at the root of EchoVault-rust with a verified toolchain pin and Cargo.lock. Start with `apps/desktop` and `crates/domain`. Add scoped ignores for build outputs. Keep the Electron installer and assets outside this workspace.
2. Render the shell, a virtualized grid with 10k synthetic album items, local and Apple rows, persistent transport bar and a switchable right panel. Exercise typing, keyboard traversal, resize, DPI and reduced motion. Clearly mark fixture data.
3. Verify launch, shutdown, scrolling and texture release on available targets. Record unsupported hosts. Add a headless model test independent of GPU access.

**Exit** — Reproducible locked build, working window where available, measured frame and memory observations, separate per-OS result. Remove throwaway code after retaining useful tests.

## P03 — Domain and playback contract

1. Implement typed IDs for recording, edition, source and queue occurrence. Add explicit quality evidence, capabilities, errors, account scope, cancellation and timestamps. Use architecture §§4–5.
2. Build deterministic local and Apple test doubles with a fake clock. Test unavailable, offline, expired, unsupported, buffered and failed states before adding adapters.
3. Add one playback actor, a bounded command API and versioned snapshots. Wire GPUI to that API. Reject stale results after source, account or query changes. Assert duplicate ends advance once and a position update cannot revive stopped playback.

**Exit** — Headless tests cover local → Apple → local, repeated same track, rapid next, seek while paused, stale failures and logout. No external network or account.

## P04 — Existing native engine

1. Read `engine.js`, `engineLease.js`, `fakeEngine.js`, `EngineBackend.js` and their tests. Recreate protocol v1 handshake, request correlation, event routing and supported feature detection with sanitized fixtures.
2. Start the pinned, verified executable as a supervised child. Cover timeouts, malformed messages, EOF, restart limits, stderr redaction, missing binaries and child cleanup. Reuse the engine for a separate scan process. Avoid a new decoder.
3. Test pause, seek, stop, format reporting and local device release before a simulated Apple handover. Check generated silence or permitted test fixtures for codec coverage. Document real-device checks separately.

**Exit** — Fixture suite plus OS-specific smoke test of local playback and clean teardown. No leaked output lease or child.

## P05 — Apple adapter and real feasibility gate

1. Implement the account and catalog contract through supported interfaces identified by P01. Cover signed out, denied, expired, refresh, pagination, request cancellation, rate limits, unavailable region and logout. Keep credentials out of views, logs, snapshots and fixtures.
2. Implement permitted native transport controls when available. Otherwise return explicit unsupported status in production. Keep test doubles confined to tests or clearly labeled demos.
3. On each authorized clean target, independently verify fresh authentication, user-selected full playback, actual ALAC source evidence, pause/resume, seek, device behavior, logout, offline recovery and both directions of local handover. Do not acquire subscriptions, send messages or play protected material without authorized access.
4. Record runtime dependencies, source/output distinction and process-tree footprint. Mark each missing check blocked or untested. If no supported path exists, preserve P01 findings and continue independent work without declaring full feasibility.

**Exit** — Real evidence on both targets is required for a pass. Keep platform-specific blockers visible through P16.

## P06 — Queue and session recovery

1. Port queue semantics from `src/frontend/store/player.js` and its tests. Implement next, previous, play next, remove current, repeat modes, deterministic shuffle and undoable source preference.
2. Persist queue occurrence IDs, ordering, source pins, safe position and volume. Restore paused after restart. Invalidate session-only IDs and unavailable accounts.
3. Test simultaneous media keys and UI commands, empty queues, removed files, revoked tracks and late engine or provider replies.

**Exit** — One observable queue shared by full and mini players. No double scrobbles or phantom playback after restart.

## P07 — Output arbitration and audio reporting

1. Implement source resolution and generation-safe ownership handover. Ensure outgoing renderer releases exclusive mode before incoming audio. Require confirmation before setting playing.
2. Exercise local gapless transitions and mixed-provider boundaries. Report transitions honestly. Add capability-based controls for EQ, ReplayGain, device selection, exclusive output, DoP and bit-perfect mode.
3. Test rate mismatch, unplug, suspend/resume, rapid skip, unsupported Apple controls and recovery after provider crashes. Compare fixture results with real device evidence. Verify source, output and processing labels independently.

**Exit** — No overlapping renderers. Simulated and hardware test results remain distinguishable. Missing P05 keeps real mixed playback open.

## P08 — Database and safe migration

1. Implement architecture §7 using a separate 3.x profile. Generate 2.x fixtures from schema and runtime migrations. Include old columns, duplicate copies, missing paths, WAL data, profile, playlist ties, enhanced copies and loudness states.
2. Implement read-only inspection, SQLite backup, staging, migration journal, validation and atomic promotion. Include a tested non-secret preference export path for browser-only settings. Never point development imports at live user data.
3. Simulate process loss, disk exhaustion, malformed rows, repeated migration and restart. Compare counts and membership by ID. Verify source content remains unchanged and rollback opens 2.x with its original profile.

**Exit** — Idempotent fixture suite, integrity and foreign key checks, migration report, explicit unsupported data and successful rollback rehearsal.

## P09 — Unified library, indexing and search

1. Reuse scanner behavior from `scanner.js`, `engineScan.js`, `watcher.js`, `trackDedupe.js` and tests. Compare cold import, unchanged scan, renamed files, corrupt tags, nested folders and burst updates. Never purge unseen entries after failed scans.
2. Implement SQLite indexed local search and paginated Apple results with distinct account/storefront cache keys, cancellation, offline status and query revisions. Prevent stale responses replacing current views.
3. Test reversible recording links, equal ISRC with different masters, clean/explicit variants, duplicate local paths and explicit source overrides. Benchmark on 100k synthetic rows during playback.

**Exit** — Stable mixed results and source choices with no unexpected merges, deletion or playback stalls.

## P10 — GPUI product surfaces

1. Inventory existing tokens and views against DESIGN.md, PRODUCT.md and current screenshots. Build shared cover, shelf, track row, focus, menus, dialog, slider and status controls.
2. Implement Home, Library, artist, album, search, Apple discovery, profile and settings in that order. Each slice covers local and Apple states including loading, empty, offline, partial and restricted.
3. Add now playing, mini player, queue, lyrics, resizable panels and keyboard navigation. Compare EN/JA, light/dark/album themes, reduced motion, compact widths and high DPI. Capture deterministic screenshots using fixture artwork.

**Exit** — Update P00 inventory with reachable screens, screenshot evidence and interaction tests. All windows show the same track and position.

## P11 — Playlists, artwork and user services

1. Port one playlist picker and service for creation, add/remove, likes, covers and refresh. Test repeated items, remote write errors, permissions and reconciliation with simulated endpoints. Avoid actual account mutations in tests.
2. Implement bounded image caches and palette extraction. Verify invalidation, missing art, decoded size limits, scroll cancellation and stable memory after repeated browsing.
3. Restore lyrics, opt-in Last.fm, profile, keyboard shortcuts, theme, motion, first-run tour and settings. Test session expiry, localization and scrobble deduplication across sources.

**Exit** — P00 service parity traced to focused tests. Account switches cannot expose prior account content.

## P12 — Analysis and enhancement

1. Port loudness jobs, cancellation and persisted results. Give playback priority over scanning, artwork and inference. Preserve measured and unmeasurable states.
2. Reuse existing manifest and external binary contract. Test stale manifests, checksum mismatch, interrupted downloads, progress parsing, queue persistence, filename collision and output validation with a fake executable.
3. Restrict enhancement to authorized local inputs. Restore unfinished jobs paused, integrate completed outputs once and test failure cleanup without touching source files.

**Exit** — Offline local functionality remains usable without inference assets. Confirm no implicit model download at startup.

## P13 — Desktop and CLI integration

1. Verify existing CLI scope before replacing installation helpers. Add typed local commands using user-scoped OS IPC, single-instance activation and version negotiation. Restrict the exposed command set.
2. Wire tray, shortcuts, Windows media controls and Linux MPRIS to core snapshots. Test close, minimize, quit, suspend, hotplug and shutdown while switching sources.
3. Verify update checks, profile isolation, no leaked children, thread termination and resources released after window closure. Exercise logs with synthetic secrets and assert redaction.

**Exit** — Desktop, CLI and media controls converge on one active session. No duplicated playback or phantom device ownership.

## P14 — Build and package

1. Add isolated CI for the Rust workspace on Windows and Linux. Keep Electron jobs, app identity, GitHub Pages, signing credentials and updater channels separate. Run formatting, checks, tests, dependency review and packaged smoke tests.
2. Verify dependency notices, platform binaries, architecture, checksums, runtime prerequisites, installer paths and offline startup. Use clean machines without existing toolchains or undeclared streaming dependencies.
3. Install side by side with 2.x in disposable environments. Test update failure, rollback and uninstall without removing either profile. Never trigger publishing workflows during routine validation.

**Exit** — Reproducible candidate artifacts with dependency manifests, launch logs and clean-install evidence per target.

## P15 — Regression, performance and recovery

1. Compare against P00 using architecture §9. Capture cold/warm startup, frame times, process-tree memory, search p95, device switching, concurrent scanning and long playback. Report missing data rather than estimating.
2. Run migration and rollback against packaged fixtures. Test clean account sign-in where authorized. Compare local and Apple handover tests against P05 and P07 including network and output failures.
3. Run the local soak with durable logs. Record progress and resume monitoring without duplicate jobs. Fix demonstrated regressions with a test first. Repeat affected checks.

**Exit** — Measured report by platform and scenario, explicit open defects, verified backups and recovery.

## P16 — Release decision

1. Reconcile every P00 capability with its executable test or evidence. List changes from 2.x, unresolved risks, support boundaries and rollback steps. Verify required Apple Music gates on both targets.
2. Block release on missing mandatory features, unverified lossless playback, unresolved runtime rights, data loss, secret exposure or reproducible playback overlap. Distinguish performance misses from correctness failures.
3. Produce `rewrite/evidence/P16-readiness.md` with commit, toolchain, artifacts, checks and decision. Keep the 2.x repository untouched and the 3.x commits local. Release publication requires separate authorization.

**Exit** — Auditable ready or blocked decision. No automatic merge, release or deletion.

## Verification commands after P02

Run from the EchoVault-rust root once the workspace exists and the required toolchain and dependencies are available. The commands assume an installed matching toolchain. Check rustup overrides first to prevent automatic toolchain installation. Use the narrowest package and test filter first. Run the full set at milestone boundaries and before a handoff that claims a green workspace. Record failures instead of suppressing them.

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets --frozen
cargo test --workspace --frozen
cargo clippy --workspace --all-targets --frozen -- -D warnings
git diff --check
```

These checks cannot prove audio output, rendering, sign-in, packaging or migration against an actual build. Keep those observations separate.
