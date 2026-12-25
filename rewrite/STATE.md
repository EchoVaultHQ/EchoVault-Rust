# EchoVault Rust | Resume here

**Current step** — P04.2 blocked pending approval for pinned Windows engine. Local checkpoint “Implement and test native engine protocol v1 routing”. P03 verified at 86661c1. No jobs.

**Next action** — After approval verify the [P04 binary](evidence/P04-engine.md) against the pinned manifest and implement Rust child supervision. Use [SDK paths](evidence/P03-playback.md#sdk-recovery-on-633e443) and README offline settings. No other downloads.

## Repository boundaries

- User direction: write all rewrite code in Rust, including tooling and tests. Legacy JavaScript and better-sqlite3 are for disposable baseline tests only. No dependency downloads needed for SQLite. GPUI 0.3.0, gpui_platform and required Cargo dependencies approved. Windows SDK x64 required components restored under target/windows-sdk-x64 with approval. No further software approved. Use [offline overrides](../README.md#offline-development) before invoking Cargo.

| Role | Location and revision |
|---|---|
| Writable project | `C:\Users\koushik\Developer\EchoVault-rust`, local `main`, origin `https://github.com/EchoVaultHQ/EchoVault-rust.git` |
| Read-only reference | Sibling `../EchoVault`, version 2.10.11-beta at `cbc6a4c9d99c707e72f3c81298f46ade6ca03635` |
| Planning provenance | Adapted from EchoVault planning commit `179fd14`. The old branch and its checkpoint have no authority over this checkout. |

- Never push to main. No other push unless explicitly requested. No dependency installation without explicit approval, even in temporary directories. No automatic downloads or toolchain upgrades.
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
| P04 | Partial | [Six protocol tests passed](evidence/P04-engine.md). No native executable available. |
| P05 | Pending | Apple playback evidence for each OS |
| P06–P09 | Pending | Queue, audio, migration and library tests |
| P10–P13 | Pending | UI, services and desktop parity |
| P14–P16 | Pending | Packaging, performance, recovery and release decision |

**Open release requirement** — Full native Apple Music lossless subscription playback on Windows x64 and Linux x64 without WSL or the official app is unverified. Catalog access, synthetic tests and AAC playback cannot close this gate. Track each platform separately.

## Checkpoint format

Replace the current step and next action at each boundary. Keep this file short. Link to durable evidence and record the latest verified commit or its subject. If interrupted, reconcile the actual diff and tests first.

    Step / substep / active, partial, blocked or verified
    Last verified commit / changed files / pending edits
    Platform / test command / result / untested cases
    Blocker or approval needed / condition to retry / safe independent work
    Next file and symbol or command / active job and log path if any

The next chat resumes from this file. No scheduler restarts a stopped session.
