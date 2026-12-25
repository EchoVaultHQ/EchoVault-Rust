# EchoVault Rust | Codex instructions

Read [rewrite/STATE.md](rewrite/STATE.md) first, then the [resume protocol](rewrite/PLAN.md#resume-protocol). See [CLAUDE.md](CLAUDE.md) for project conventions. Load only the current numbered step and the relevant [architecture](rewrite/ARCHITECTURE.md) sections. Do not depend on previous chats.

## Scope and permissions

- Work in the existing local **EchoVaultHQ/EchoVault-rust** checkout on `main`. Verify root, origin, branch, status and diffs before editing. This repository has independent history. Keep all rewrite work, evidence and checkpoints here.
- The sibling `../EchoVault` is read-only reference material. Never switch its branches, edit its documents, run installs or builds there, or change its Git state. Never merge the histories. Use the pinned Electron revision in STATE.md for baseline comparisons.
- Keep work local. Local commits with explicit file lists are allowed. Do not push, publish, open a PR, change remote settings or switch GitHub accounts unless explicitly asked.
- **Obtain explicit user approval before installing dependencies**, including temporary installs, package managers, toolchains, SDKs, native libraries and project packages. Check for automatic downloads in scripts, Cargo and rustup first. A sandbox approval alone does not grant installation permission. If blocked, record what is needed and continue permissible checks within the step.
- Never access real music, accounts, credentials or live profiles for tests without authorization. Keep credentials and personal data out of fixtures, logs, reports and commits.

## Execution and recovery

- Codex owns execution, tests, documentation and handoff. Follow P00 through P16 in order. Complete or explicitly record blockers for the current step before moving on. Do not mark an unmet gate passed. Local playback and Apple Music stay in the same milestones.
- Mark the step active in STATE.md before work. After each tested slice record changed paths, command, result, remaining gaps and exact next action. Checkpoint failures and incomplete work too. Before expensive operations note how to identify any running job.
- On restart reconcile the checkpoint with Git history, uncommitted changes and test results. Preserve other work. Avoid repeating expensive checks without a reason. Do not assume an automatic restart or require the user to recreate context.
