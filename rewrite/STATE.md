# EchoVault Rust | Resume here

**Current step** — P00 ready, not started. The transfer is documentation only. No active jobs, Rust workspace, baseline report or verified implementation.

**Next action in the new chat** — In the existing `EchoVault-rust` checkout, follow the [resume protocol](PLAN.md#resume-protocol). Mark P00.1 active here. Create `rewrite/evidence/P00-parity.md` and begin with the player, engine and Apple handlers in the pinned Electron source. Map the remaining handlers and renderer features as specified in [P00](PLAN.md#p00--baseline-and-toolchain). The first pass is read-only source inspection and needs no install.

## Repository boundaries

| Role | Location and revision |
|---|---|
| Writable project | `C:\Users\koushik\Developer\EchoVault-rust`, local `main`, origin `https://github.com/EchoVaultHQ/EchoVault-rust.git` |
| Read-only reference | Sibling `../EchoVault`, version 2.10.11-beta at `cbc6a4c9d99c707e72f3c81298f46ade6ca03635` |
| Planning provenance | Adapted from EchoVault planning commit `179fd14`. The old branch and its checkpoint have no authority over this checkout. |

- No push unless the user asks. No dependency installation without explicit approval, even in temporary directories. No automatic downloads or toolchain upgrades.
- Codex owns all work and verification. Follow [PLAN.md](PLAN.md) in order. [ARCHITECTURE.md](ARCHITECTURE.md) describes the target. Keep Apple Music and local playback together.
- Windows Git fallback is `C:\Program Files\Git\cmd\git.exe`. An empty remote can show a missing upstream until publication. No push or upstream repair is needed.
- Before this handoff the earlier session probed tools and ran a temporary, reduced npm install with scripts disabled under `%TEMP%\echovault-p00-cbc6a4c`. It ended with 215 packages added outside both checkouts. The exported manifest was modified there. Do not treat that copy as the reference or its dependencies as a tested baseline. No Vitest or application tests ran.

## Progress

| Step | Status | Evidence required |
|---|---|---|
| P00 | Ready | Feature inventory, toolchain discovery, test results or specific limitations |
| P01–P05 | Pending | Provider feasibility, GPUI and playback evidence for each OS |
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
