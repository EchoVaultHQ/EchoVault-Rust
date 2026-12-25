# P05 Apple adapter · 2026-12-25

Base 04ccaf6. [P01 decision and retry criteria](P01-apple.md) remain in effect. Local Rust contracts only in crates/apple-music. No Apple SDK, external service, credentials, session or media used. The application-facing transport reports UnsupportedPlatform and rejects start and controls. A stop with no renderer is a no-op. Playback doubles remain in test or demonstration paths.

cargo test --locked --offline -p echovault-apple-music covers synthetic denial, signed out, stale authorization, account-scoped refresh and expiry, cursor progression, retry deadlines, cancellation, region, offline handling, sign-out and unsupported controls. These exercise state transitions at the provider boundary. No authorized sign-in or catalog network client is available. No live request attempted.

| Target | Real gate | Evidence still required |
|---|---|---|
| Windows x64 | Blocked | Approved native renderer, distribution permission and account interface. Fresh login, user-selected full track, actual ALAC, pause, resume, seek, device changes, offline recovery, logout and bidirectional local handover untested. P04 used a simulated Apple source. |
| Linux x64 | Blocked | Same independent requirements. Native host unavailable. No WSL substitution. |

No Apple process-tree or runtime footprint measurement exists on either platform. Catalog, selected codec, processing and actual device output remain separate unknowns. Retry only with the rights, diagnostics and test access specified in P01. Carry both release blockers forward while independent work proceeds.
