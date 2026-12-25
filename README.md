# EchoVault Rust

This is the independent repository for the Rust + GPUI rewrite of EchoVault. The current handoff contains plans and operating rules only. There is no application to build yet.

## Start a new Codex chat

Open **EchoVault-rust** as the project. This checkout is on local `main`. The initial handoff has not been pushed, so a fresh clone will not contain it.

> Read AGENTS.md and rewrite/STATE.md. Start at P00 and follow rewrite/PLAN.md in order. Keep EchoVault read-only. Work locally, do not push, and ask before installing dependencies.

After the initial session, “continue the rewrite” resumes from the [current checkpoint](rewrite/STATE.md). The checkpoint and Git history travel with this checkout. There is no background worker.

| Document | Purpose |
|---|---|
| [Agent instructions](AGENTS.md) | Repository boundaries, approvals and interruption recovery |
| [Checkpoint](rewrite/STATE.md) | Current step, evidence, unresolved issues and exact next action |
| [Execution plan](rewrite/PLAN.md) | P00 through P16, checks and completion criteria |
| [Architecture](rewrite/ARCHITECTURE.md) | 2.x behavior, target modules, data migration and playback requirements |

The [Electron reference](https://github.com/EchoVaultHQ/EchoVault/tree/cbc6a4c9d99c707e72f3c81298f46ade6ca03635) stays in its own repository. Local playback and Apple Music share one roadmap. Native Apple Music lossless remains an open feasibility question on Windows and Linux.
