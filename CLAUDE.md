# EchoVault Rust | Project conventions

[AGENTS.md](AGENTS.md) governs work in this checkout. Start with the [live checkpoint](rewrite/STATE.md) and follow the [execution plan](rewrite/PLAN.md). The Electron repository's CLAUDE.md describes its own 2.x application. Its npm, packaging and IPC instructions do not govern this repository.

- The proposed Rust workspace starts at the repository root in P02. Create modules with their first tested behavior. Keep GPUI out of the domain and playback logic.
- Keep a single authoritative playback state and queue. Verify the source, output and processing path separately. Never report a mock, catalog badge or AAC stream as lossless playback.
- Use deterministic fixtures, a fake clock and disposable profiles. Keep network, hardware and account checks separate from repeatable tests. Preserve English and Japanese localization, keyboard access and reduced motion.
- Use Git from this checkout for local work. Read a pinned reference file with the procedure in PLAN.md. Never run a command that mutates the sibling checkout.
- No dependency installations without explicit user approval. No pushes unless requested. Update STATE.md at every handoff.
