# EchoVault Rust

This is the independent repository for the Rust + GPUI rewrite of EchoVault. The [product contract](rewrite/ARCHITECTURE.md#1-product-contract) requires one-to-one replication of the original UI and UX. The workspace currently contains Rust capability and layout models plus a separate GPUI stress example. The example uses synthetic data and has no playback.

## Offline development

Use an installed Rust 1.101.0 toolchain and the cached dependencies. Check installed toolchains first because rustup may auto-install a missing version even with Cargo offline. On this Windows host the verified installed toolchain is named stable. Use the process-local override below only while it matches the pin. On this Windows host set the [local SDK environment](rewrite/evidence/P03-playback.md#sdk-recovery-on-633e443) first.

```powershell
$env:RUSTUP_AUTO_INSTALL = "0"
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
$env:CARGO_PROFILE_DEV_DEBUG = "0"
cargo test --workspace --locked --offline
cargo run --locked --offline --features desktop --example grid_probe
```

See [P02 evidence](rewrite/evidence/P02-gpui.md) for validation and remaining gaps.

## Start a new Codex chat

Open **EchoVault-rust** as the project. This checkout is on local `main`. The initial handoff has not been pushed, so a fresh clone will not contain it.

> Read AGENTS.md and rewrite/STATE.md. Resume at the recorded substep and follow rewrite/PLAN.md in order. Keep EchoVault read-only. Work locally, do not push, and ask before installing dependencies.

After the initial session, “continue the rewrite” resumes from the [current checkpoint](rewrite/STATE.md). The checkpoint and Git history travel with this checkout. There is no background worker.

| Document | Purpose |
|---|---|
| [Agent instructions](AGENTS.md) | Repository boundaries, approvals and interruption recovery |
| [Checkpoint](rewrite/STATE.md) | Current step, evidence, unresolved issues and exact next action |
| [Execution plan](rewrite/PLAN.md) | P00 through P16, checks and completion criteria |
| [Architecture](rewrite/ARCHITECTURE.md) | 2.x behavior, target modules, data migration and playback requirements |

The [Electron reference](https://github.com/EchoVaultHQ/EchoVault/tree/cbc6a4c9d99c707e72f3c81298f46ade6ca03635) stays in its own repository. Local playback and Apple Music share one roadmap. Native Apple Music lossless remains an open feasibility question on Windows and Linux.
