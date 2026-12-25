# EchoVault 3.0 | From Electron to Rust and GPUI

[Resume](STATE.md) · [Execution plan](PLAN.md) · [2.x architecture](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/docs/ARCHITECTURE.md)

This is the target design for the standalone EchoVaultHQ/EchoVault-rust repository. Its Git history is independent of the Electron reference. The reference build is 2.10.11-beta at `cbc6a4c`. A milestone is complete only with evidence in the plan. Source and tests at that revision take precedence over older proposals.

## 1. Product contract

Replicate the pinned 2.x UI and UX one-to-one. Preserve screen composition, styling, density, typography, icons, navigation, defaults, controls, shortcuts, feedback, transitions and workflows across window sizes, themes and locales. Compare equivalent states using generated data before accepting each surface. Keep engineering probes separate from product UI. Match or improve responsiveness, smoothness and resource use. Exact scroll physics and frame timings are outside the replication requirement. Write all first-party code, including tests and tooling, in Rust.

A listener can search for an album, choose a local or Apple Music edition, queue both kinds of track, switch windows, pause with a hardware key, and see the same position and source everywhere. A network failure must leave local playback available. A local import must leave the UI responsive. Only one owner advances the queue.

- Write first-party desktop UI, application logic, adapters and storage in Rust. GPUI owns windows. No Electron or browser dependency in the target playback path. Read 2.x behavior from the pinned EchoVault repository without modifying its checkout.
- Windows x64 and Linux x64 are the first acceptance platforms. Track macOS separately until the existing engine ships a compatible binary and platform testing is possible. Do not claim cross-platform parity from a single machine.
- Apple Music is part of every vertical milestone. The requested outcome includes full native lossless subscription playback on both targets without WSL or an installed Apple Music app. No supported route has been verified. Resolve this early. If unavailable, preserve an explicit blocker throughout the plan. A working local player alone cannot qualify as 3.0.
- Rust ownership permits audited system APIs, SQLite, device libraries and separately distributed inference or provider runtimes. Document ownership, version, license, supported OS, size, failure modes and update policy before adding a binary. An external runtime cannot silently reintroduce a prohibited prerequisite.
- Preserve music files, account privacy, library edits, playlists and existing user choice. Keep file access and provider actions explicit. No automatic uploads, new subscriptions or cloud library edits during validation.

## 2. Current system and what changes

In the pinned Electron build, `src/main.js` creates the Electron shell. Vue calls `window.api` in `src/preload.js`. Domain handlers registered in `src/backend/main/ipcHandlers.js` own main-process work. Pinia also owns playback policy. The native engine is already a separate executable. The goal is to move policy out of windows, keep proven engine behavior and eliminate duplicate state.

Current implementation paths are relative to `src/` in the reference repository unless prefixed with a slash for its root. See the [read-only source lookup](PLAN.md#resume-protocol). Proposed Rust modules live in this repository.

| Area | Current implementation | Rust target and compatibility requirement |
|---|---|---|
| Shell | main.js, preload.js, Electron window/tray IPC | GPUI app lifetime, platform adapters for tray, media controls, window sizing, shortcuts and close-to-tray. Closing mini view cannot stop playback. |
| UI | frontend/App.vue, router, 86 Vue files, CSS tokens | GPUI views, typed navigation and reusable controls. Preserve left rail, resizable panels, player bar, keyboard focus, themes, EN/JA and reduced motion. Use DESIGN.md and screenshots for comparison. |
| State | frontend/store/player.js, apple.js, layout.js and other Pinia stores | Core owns playback, accounts, library and jobs. GPUI owns transient layout, focus, scroll and animations. Commands in, revisions and immutable views out. |
| Transport | preload wrappers and Electron IPC | Typed in-process commands for trusted modules. Versioned IPC only across genuine process boundaries. Keep native paths as OS paths until a defined serialization boundary. |
| Local playback | WebAudioBackend default plus optional EngineBackend, backend/main/player.js file reads | Make existing engine the primary local renderer after codec and device tests. Eliminate renderer byte transfer. Surface missing engine, unsupported codec and device loss explicitly. |
| Engine | backend/main/engine.js, engineLease.js, engineManifest.js, /scripts/fetch-engine.mjs | Rust supervisor initially keeps version 0.1.0-beta.2 protocol v1 and verifies packaging hashes. Retain timeouts, feature negotiation, restart and leases. Source lives in another repository. Evaluate embedding only after profiling and reviewing its API and license. |
| Apple Music | backend/main/apple*.js, drm.js, frontend/audio/AppleEmeBackend.js, Castlabs Electron | Authorized account, catalog, user library and playback adapters. Existing Widevine path selects AAC up to 256 kbps. Preserve as 2.x reference. GPUI offers no implicit replacement for EME. |
| Queue and device policy | player.js parks local backend while Apple plays, separate web/native device IDs | One coordinator handles handovers, per-provider capabilities, repeat, shuffle and interruption. Preserve device namespaces. Never pass Chromium IDs to a native device API. |
| Scan and watch | scanner.js, engineScan.js, watcher.js, chokidar, music-metadata fallback | Retain separate scan worker, size/mtime fast path, recursive folders, hash dedupe, fallback tag coverage, batched writes and completed-scan deletion rules. |
| Persistence | backend/db/schema.sql, index.js, migrations.js, queries.js, better-sqlite3 | rusqlite, numbered migrations, single writer and bounded readers. Import into isolated 3.x profile. Replace Node ABI rebuilds with platform-native build tests. |
| Search and playlists | backend/main/search.js, playlists.js, frontend/store/playlists.js, playlistPicker.js | Local index plus cancelable provider results. One playlist operation service shared by every surface. Keep remote mutations distinct from local edits. |
| Artwork | echovault URL handler, backend/utils/coverThumb.js, palette and dynamicColor store | Bounded thumbnail and texture caches, background decoding, palette derived once per cover revision. Preserve album theme, ambient option and invalidation. |
| Analysis | loudnessScan.js, loudnessStore.js and engine events | Persist measured gains, peaks, analysis status and output facts. Gate ReplayGain, EQ, DSD and DoP by backend support. |
| Enhance | enhance*.js, downloader.js, /enhancer-manifest.json | Rust job supervisor reuses verified on-demand inference executable and progress contract. Recover unfinished inputs paused. Never feed subscription audio into enhancement. |
| Extras | Last.fm, lyrics, profile, updates, CLI installer, tour and shortcuts | Preserve opt-in behavior, scrobble once per listening session, account isolation, profile assets, update checks and CLI compatibility. Record gaps explicitly. |
| Distribution | /forge.config.js, Vite, Electron rebuilds, Widevine signing, /.github/workflows | Cargo workspace, locked dependencies, platform installers and package smoke tests. Preserve 2.x CI and updater channel. Keep rewrite builds local until the user authorizes a push. No production release from rewrite CI. |

## 3. Modules and ownership

In P02 start a small Cargo workspace at the root of EchoVault-rust. The npm build and installer remain in the separate Electron repository. Commit Cargo.lock and a verified toolchain pin. Add packages only with their first tested behavior. Names describe intended boundaries, not directories to scaffold up front.

```text
EchoVault-rust/
  apps/desktop           GPUI startup, composition, window lifetime
  apps/cli               thin client once the existing CLI contract is mapped
  crates/domain          IDs, durations, errors, capabilities, DTOs
  crates/core            use cases, playback actor, queue, background scheduling
  crates/providers       common catalog, account and transport contracts
  crates/engine          supervisor, local playback and scan protocol adapters
  crates/apple-music     authorized account, catalog, library, playback
  crates/library         matching, indexing, reconciliation, playlists
  crates/storage         SQLite, imports, transactions, profile settings
  crates/ui              design tokens, virtual lists, controls, views
  crates/platform        credential store, media keys, tray, update integration
  crates/artwork         fetch, decode, resize, palette and cache
  crates/enhance         verified assets and recoverable jobs
  tests/fixtures         generated data and sanitized protocol transcripts
```

Dependency direction is toward domain types. Provider contracts use domain types. Core consumes contracts. Concrete implementations are injected at application startup. Views depend on a small command and snapshot API. Neither domain nor core imports GPUI. No database handle in a view. Avoid a process-wide mutable application mutex. No HTTP server, plugin ABI or mandatory extra daemon for ordinary desktop playback. Use an OS-local single-instance endpoint for CLI control only when needed.

```mermaid
flowchart TD
  V[GPUI windows] --> C[Core command port]
  K[Media keys and CLI] --> C
  C --> P[Playback actor and queue]
  C --> L[Library and search]
  P --> R[Source selection]
  R --> E[Local engine supervisor]
  R --> A[Authorized Apple renderer]
  L --> D[SQLite writer and readers]
  L --> B[Apple catalog and library]
  E --> O[OS audio output]
  A --> O
  P --> S[Versioned snapshots]
  S --> V
  S --> K
```

## 4. Track identity and provider contracts

Keep four distinct identities. A recording may have several editions. An edition has a stable local TrackId. SourceId identifies an exact provider item or local content record. QueueEntryId identifies an occurrence, so playing the same track twice remains two actions. File locations belong to local sources. Apple catalog IDs are scoped by storefront. User-library IDs are scoped by account and are distinct from catalog IDs.

1. Resolve an explicitly selected source first. Check availability, region, entitlement, device and format support before promising playback.
2. Otherwise prefer a verified local copy by default. Store explicit preferences. Consider ISRC, title, credited artists, duration, release and edition for suggestions. Never merge by title or ISRC alone. Preserve live, explicit, clean, remastered and enhanced variants.
3. Keep reversible links and a reason for each match. Ambiguous items remain separate. Missing network or file paths do not erase history. Offer an alternative only when edition and access match. Do not silently replace a pinned source.
4. A local playlist can reference mixed sources and repeated occurrences. An Apple playlist operation requires supported IDs, permission and an explicit remote action. Reconcile uncertain writes before retrying. Never silently turn local edits into remote writes.

Split provider contracts by behavior. Catalog searches return pages with cursors and request generations. Account state exposes signed-out, authorizing, ready, expired and unavailable. Transport accepts source, start offset and playback generation. Capabilities carry seek, queue hints, gapless, device selection, normalization, EQ, exclusive mode and quality evidence. Represent unknown separately from unavailable. Mock providers exercise each transition without secrets.

## 5. Playback, handover and audio quality

Core serializes play, pause, resume, seek, next, previous, source change, queue edits, shuffle, repeat, volume and device changes. Use bounded command channels. Deliver terminal events reliably. Coalesce progress and expose the latest snapshot with a monotonic revision. Use Duration internally and convert seconds, milliseconds and volume scales exactly once at adapter boundaries.

| Transition | Owner and invariant |
|---|---|
| Idle to resolving to buffering | Allocate a new generation, select an eligible source and acquire output. Acknowledgment means accepted. Only confirmed playback enters playing. |
| Playing to paused or seeking | Preserve play intent. Seek while paused stays paused. Ignore stale completion and position updates. Keep confirmed position separate from a dragged slider. |
| Local to Apple or reverse | Cancel outdated preparation, stop or park the old renderer, release exclusive output, then start the next renderer. Preserve local device settings. If old output cannot be confirmed stopped, surface a recoverable failure before starting another. |
| Natural end | Advance exactly once for the current entry and generation. A next-track hint alone provides no gapless guarantee. Only use seamless transitions when the engine confirms support. |
| Failure or cancellation | Classify missing file, expired account, offline, device loss, unsupported format, timeout and crash. Preserve queue and last valid position. Bound retries and avoid reissuing uncertain writes. Ignore events from retired processes. |
| Restart | Persist queue order, repeat, shuffle order, selected occurrence and safe position. Restore paused. Recheck availability and account scope. Do not resurrect a dismissed job. |

Render position from a monotonic clock anchored to confirmed state. Stop interpolation while paused, buffering or disconnected. Scrobbling, play counts, lyrics and OS controls follow the same session. Test duplicate ends, repeated tracks, rapid next, stale auth errors, seek while paused and device removal with a fake clock.

The local engine owns decoding and output. Keep real-time callbacks free of blocking, allocation, logging, network, database and UI work. Preserve the engine's supported DSP modes. Disable incompatible processing during bit-perfect operation. Keep protected playback on its permitted renderer. Do not assume access to PCM or claim EchoVault EQ on provider playback.

Report catalog availability, selected stream, decoded source format, processing, backend output rate and verified device behavior separately. A 96 kHz source with 48 kHz output is not bit-perfect. A 96 kHz device setting cannot establish the source codec. Unknown stays unknown. Count underruns and handover latency without recording audio.

## 6. Apple Music acceptance

The legacy [Apple design](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/docs/superpowers/specs/2026-12-20-apple-music-design.md) is superseded. The current [playback selector](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/src/backend/main/applePlayback.js) and [EME backend](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/src/frontend/audio/AppleEmeBackend.js) establish the AAC baseline. A Rust decoder for a local ALAC file does not supply subscription playback authorization.

Check [Apple MusicKit](https://developer.apple.com/musickit/) and the [developer agreement](https://developer.apple.com/support/downloads/terms/apple-developer-program/Apple-Developer-Program-License-Agreement-English.pdf) at feasibility time. Record dated, platform-specific evidence for sign-in, permitted playback, runtime distribution and supported stream diagnostics. Treat upstream [InkCitrus validation](https://github.com/InkCitrus/apple-music-native-core/blob/f732912783bce13e49a4521af73cbe18356972ff/docs/VALIDATION.md) and [notices](https://github.com/InkCitrus/apple-music-native-core/blob/f732912783bce13e49a4521af73cbe18356972ff/THIRD_PARTY.md) as background. The reported Windows/Linux prototype and synthetic decoder tests do not establish current shipped behavior or permission to redistribute Apple dependencies.

- Test fresh sign-in, revocation, expiry, logout, storefront changes, network loss and account switching. Use an approved sign-in surface. Secrets stay in OS credential storage. No Apple passwords, tokens, session files, signed URLs or listening history in fixtures or logs.
- Verify authorized full-track ALAC playback independently on clean Windows and Linux hosts without WSL, Apple Music app or an undeclared web runtime. Require actual stream evidence, controls and mixed-queue transitions in both directions. Separate Hi-Res and bit-perfect claims. Use only authorized test access.
- If there is no supported path, keep the gate blocked with the precise missing capability. Continue reusable contracts, UI, catalog work where allowed and fixture tests. Do not relabel simulated, preview, AAC or companion playback as success. Do not bundle unlicensed runtimes or implement DRM bypasses.

## 7. Storage, migration and rollback

The source of truth includes [schema.sql](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/src/backend/db/schema.sql), [startup upgrades](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/src/backend/db/index.js), [runtime columns](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/src/backend/db/migrations.js), query ordering, browser preferences and job files. Inspect actual columns. Never assume one source schema. Test only generated fixtures and authorized copies.

| 2.x data | Migration rule |
|---|---|
| folders, tracks, track_locations | Keep legacy ID mapping, path spelling, alternate locations, hash, size, mtime and missing folders. Preserve proper path boundaries and case behavior across OSes. |
| artists, album strings, metadata | Preserve original text and missing values. Build edition links conservatively. Never discard rows with missing artist or artwork. |
| isLiked, isEnhanced, noOfPlays, last_played_at | Preserve flags, aggregates and timestamps. Do not invent historical plays. Keep enhanced copies distinct. |
| bitDepth, sampleRate, bitrate, loudness columns | Preserve null versus zero and measured versus unmeasurable. Keep album and track gains distinct. |
| playlists, playlist_tracks, profile | Preserve IDs, membership, observed query order, added times, profile name and asset references. Resolve ties deterministically. Report orphans. |
| apple_prefs, localStorage, JSON files | Explicit allowlist for harmless settings. Export browser values through a versioned 2.x export on a disposable copy. Separate web and native device preferences. Mark unsupported keys in the report. |
| apple-auth.json, browser sessions, Last.fm secrets | Exclude credentials from import and logs. Reauthorize through supported flows. Remove account-scoped caches on logout. |
| Pending enhancement inputs | Import only validated local inputs. Restore stopped, deduplicate by job identity and never repeat a completed write. |

1. Acquire an exclusive migration lock for the new profile. Detect existing 3.x state and sufficient space. Identify the 2.x path without writing it. Keep releases and application IDs distinct.
2. Use a consistent SQLite online backup including committed WAL data. Snapshot approved companion data while 2.x is quiescent. Never copy a live main database file alone. Record source schema, counts, checksums and migration version privately.
3. Build a staging database using numbered transactions, foreign keys and old-to-new mappings. Batch inserts, defer search index construction and keep an interruption marker. On repeat, reuse validated stages or restart from the snapshot without duplicating rows.
4. Verify integrity, foreign keys, playlist order, likes, play counts, alternate paths, account separation and representative playback resolution. Abort promotion on unexplained differences. Close handles and checkpoint WAL before switching the active profile pointer atomically.
5. Keep 2.x data intact. Roll back by reopening 2.x against its unchanged profile. Never overwrite 3.x edits on retry. Explicitly report that newer edits do not automatically sync back. Test failure at every boundary, low disk, Unicode, ties, legacy missing columns and migration twice.

## 8. Scheduling, UI and resource limits

GPUI owns view objects and input. Tokio runs network and orchestration outside the UI thread. Send results back through a bounded bridge. Use a bounded CPU pool for images and fallback metadata work. Engine processes perform expensive scans. Use one SQLite writer, short transactions, read snapshots and paginated queries. Enforce timeouts and cancellation at every boundary. Coalesce watcher bursts and reconcile missed changes. Never delete unseen files after cancellation, permission errors or an offline root.

Search returns indexed local results immediately and merges provider pages by current query generation. Virtualize track rows and album grids. Decode at requested size. Cap decoded CPU bytes and GPU textures independently, release hidden-window resources and cancel obsolete requests. Key artwork by source, revision and thumbnail size. Never close playback when a view drops. Follow system accessibility settings and test keyboard traversal, Japanese text, DPI changes and reduced motion.

Keep enhancements below playback priority. Verify size and digest before activating a downloaded executable. Bound retries, parse progress safely, handle cancellation, prevent input overwrite and re-scan successful local outputs exactly once. Preserve CLI, media controls, single-instance activation, tray behavior and clean shutdown with no orphaned children.

## 9. Evidence and shipping

Use generated fixtures for CI. Never fetch subscriber recordings or use production accounts in CI. Keep app logs structured, bounded and redacted. Test both packaged targets from clean profiles and upgrades. Track installation size with and without optional assets. Compare the entire process tree including helpers. Leave the 2.x updater feed and GitHub Pages in the original repository untouched.

Initial goals for measurement are cold launch under 1 s, idle memory under 80 MiB, local playback under 120 MiB, idle CPU under 0.5% of one logical core, local search p95 under 50 ms on 100k tracks and 60 fps scrolling at 60 Hz. These are hypotheses. Report OS, build, hardware, GPU, dataset, cold and warm method, sample count, p50/p95, memory metric and outliers. Measure Apple playback separately including runtime overhead. Run a 72-hour authorized local soak before release, with controlled network and device interruptions in separate scenarios. Any unexplained data loss, secret exposure, playback overlap or unverified mandatory Apple gate blocks release.
