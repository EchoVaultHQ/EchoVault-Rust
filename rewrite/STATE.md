# EchoVault Rust | Resume here

**Current step** — P05 partial, P16 local test handoff. See commit “Open Apple Music sign-in directly in a private WebView2 panel” after b2ff20c. The optimized Windows build in target/EchoVault-3-windows-x64-f630855f5388.zip opens Apple's own sign-in form without a token prompt. Signed-out UI verified. The web session does not connect the native library or provide playback.

**Next action** — Await the listener's manual test in the running private preview. Record only success or the visible error category after sign-in, never account information. Review [P05](evidence/P05-apple.md) before continuing. A supported native library connection still needs app authorization. No further pushes authorized.

## Repository boundaries

- User direction: write all rewrite code in Rust, including tooling and tests. Legacy JavaScript and better-sqlite3 are for disposable baseline tests only. P00 used an existing Node SQLite prebuild. P08 uses rusqlite 0.44.0 with bundled SQLite. GPUI 0.3.0, gpui_platform and required Cargo dependencies approved. Windows SDK x64 required components restored under target/windows-sdk-x64 with approval. The pinned Windows x64 engine 0.1.0-beta.2 was approved and verified in target/engine. User approved rusqlite, bundled SQLite and routine necessary software from official vendors and well-known registries. Use [offline overrides](../README.md#offline-development) before invoking Cargo.

| Role | Location and revision |
|---|---|
| Writable project | `C:\Users\koushik\Developer\EchoVault-rust`, local `main`, origin `https://github.com/EchoVaultHQ/EchoVault-rust.git` |
| Read-only reference | Sibling `../EchoVault`, version 2.10.12-beta at `a2beea9a243f8e840fed724469a6681c7b827156` (local main fast-forwarded by user request, original working tree preserved). [Delta](evidence/reference-update.md) |
| Planning provenance | Adapted from EchoVault planning commit `179fd14`. The old branch and its checkpoint have no authority over this checkout. |

- Never push to the original repository. The user authorized one push of the MusicKit checkpoint and test handoff to EchoVaultHQ/EchoVault-rust main from dcf9823. Check git status -sb and git log -2 on resume. No further pushes unless requested. Keep installs within user-approved scope. No automatic downloads or toolchain upgrades.
- Codex owns all work and verification. Follow [PLAN.md](PLAN.md) in order. [ARCHITECTURE.md](ARCHITECTURE.md) describes the target. Keep Apple Music and local playback together.
- Windows Git fallback is `C:\Program Files\Git\cmd\git.exe`. An empty remote can show a missing upstream until publication. No push or upstream repair is needed.
- Before this handoff the earlier session probed tools and ran a temporary, reduced npm install with scripts disabled under `%TEMP%\echovault-p00-cbc6a4c`. It ended with 215 packages added outside both checkouts. The exported manifest was modified there. Do not treat that copy as the reference or its dependencies as a tested baseline. No Vitest or application tests ran.

## Progress

| Step | Status | Evidence required |
|---|---|---|
| P00 | Documented | Windows 313 tests passed, 8 suites blocked on Electron import, 100 passed only on mocked retry. Linux and hardware untested. |
| P01 | Blocked | [Public SDK and terms review](evidence/P01-apple.md), no authorized native renderer on either OS. |
| P02 | Partial | [Windows evidence](evidence/P02-gpui.md). Windows image release requests verified. Linux and matched UI/performance still open. |
| P03 | Verified for simulations | [Playback contract](evidence/P03-playback.md). Windows suite 19/19 plus native GPUI simulation. |
| P04 | Windows verified | [Engine evidence](evidence/P04-engine.md). 28 workspace and 3 native tests passed. Linux untested. |
| P05 | Partial | [Private Apple web sign-in](evidence/P05-apple.md). Direct login form, Back, resume, close and separate SDK startup verified. Account completion, native library sync, protected playback, lossless and Linux remain open. |
| P06 | Core verified | 15 core tests, shared full/mini snapshot API, simulated GPUI consumer, paused recovery and scrobble guard. Final UI and live reporting untested. |
| P07 | Partial | [Audio evidence](evidence/P07-audio.md). Windows engine transition passed. Hardware and native Apple gates open. |
| P08 | Windows fixtures passed | Six tests, including WAL, child exit, rollback, disk preflight and export-preferences stdin. Memory backup scales with DB size. Pending jobs excluded. Disposable browser JSON and SQLite reopen tested, full 2.x app launch untested. |
| P09 | Partial | Windows debug 100k ingest 4.61s, 159 searches p50 3.67 ms p95 5.18 ms max 5.56 ms, 28 position reports max delta 120 ms. Apple simulated. P15 added local desktop search. OS watcher, changed-hash reconciliation and merged Apple results open. |
| P10 | Partial | [Windows captures and gaps](evidence/P00-parity.md#p10-windows-fixture-checkpoint). One player across modes, 1.5 scale. |
| P11 | Partial | 60 workspace tests, 5 native excluded. Picker smoke, SQLite profile and membership, simulated reconciliation, cache and LRC, consent and dedup tested. Normal launches use an isolated persistent 3.x profile since P15. Fixtures stay disposable. Limited to first 128 art and lyric candidates. Live Last.fm, Apple edits, full settings, tour persistence and artwork lifecycle open. |
| P12 | Partial | Real null output silent loudness, measured group fixture, two inference contract tests and Clippy passed. Pinned metadata only, no model startup download. Fake output checks, no real inference, download UI, or full scheduling integration. |
| P13 | Partial | Foreground Windows scale 1.5, tray and media attached. CLI playing → paused → playing. No leftover child. OS buttons, hotplug/sleep, hidden startup, update checks, Linux MPRIS and tray remain open. |
| P14 | Local Windows candidate | Latest optimized package target/EchoVault-3-windows-x64-69a8d398b08b supersedes 900a54ab97a9. Offline, GUI, truncated-engine rejection and disposable rollback passed. Clean install, actual updater, license clearance, Linux and CI unverified. |
| P15 | Partial | [Measurement and recovery](evidence/P15-regression.md). 69 offline and six native tests passed. 630s generated run, idle CPU 2.17% main process, no release soak. Profile persistence and substring search now wired. |
| P16 | Release blocked | [Windows x64 test package](evidence/P16-readiness.md). Build f630855f5388. Formatting, strict Clippy and 96 tests passed. Seven opt-in tests skipped. Verified ZIP and packaged GPUI, login and SDK checks. Logs target/parity-direct-*.log. |

**Open release requirement** — Full native Apple Music lossless subscription playback on Windows x64 and Linux x64 without WSL or the official app is unverified. Catalog access, synthetic tests and AAC playback cannot close this gate. Track each platform separately.

## Checkpoint format

Replace the current step and next action at each boundary. Keep this file short. Link to durable evidence and record the latest verified commit or its subject. If interrupted, reconcile the actual diff and tests first.

    Step / substep / active, partial, blocked or verified
    Last verified commit / changed files / pending edits
    Platform / test command / result / untested cases
    Blocker or approval needed / condition to retry / safe independent work
    Next file and symbol or command / active job and log path if any

The next chat resumes from this file. No scheduler restarts a stopped session.
