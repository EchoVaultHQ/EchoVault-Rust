# P01 Apple Music decision · 2026-12-25

Windows x64 and Linux x64 are both **blocked** for native subscription lossless. No supported desktop renderer, redistribution grant, approved auth integration or stream diagnostics for these two targets were identified in the public materials or tracked Rust files. This is a finding about available evidence. Private partner agreements and accounts were not inspected.

## Candidates

[Apple MusicKit](https://developer.apple.com/musickit/) documents Apple platforms, Android and browser playback. The [Apple Developer Program License Agreement, MusicKit subsection D, page 33](https://developer.apple.com/support/downloads/terms/apple-developer-program/Apple-Developer-Program-License-Agreement-English.pdf) limits rendering to documented MusicKit paths, requires user-initiated full playback and controls, and restricts repackaging JS. Require product-specific clearance before distribution. No separate asset reuse, custom protected-audio processing or subscription enhancement.

| Target | Candidate and sign-in | Distribution and footprint | Stream and controls |
|---|---|---|---|
| Windows x64 | Public MusicKit, reviewed above, no native Windows SDK version identified | No approved Rust desktop runtime or redistribution terms identified. Official app excluded. | No verified native ALAC, pause, seek, stop or invalidation. |
| Linux x64 | Same public review, no native Linux SDK version identified | No documented redistributable runtime. No WSL or browser fallback. | All five capabilities unverified independently. |
| Both | Apple Music API v1, developer authorization for catalog, user authorization for personal data | HTTP metadata only, permitted use and developer access must be confirmed | No playback transport or controls. |
| Both | Web MusicKit, public overview unversioned, browser authorization | Requires JS and browser, outside Rust-only scope. No bundled copy. | Browser playback offers no native codec or control evidence here. |
| Both | [2.10.11-beta source](P00-parity.md), Electron 45.5.0+wvcus, account sign-in | Chromium, Castlabs and Widevine, distinct packaging requirements. No reuse authorization inferred. | AAC up to 256 kbps. AppleEmeBackend pauses, seeks and disposes element/session. Sign-out exists, revocation and stop unproved on hardware. |
| Both | InkCitrus f732912, [validation](https://github.com/InkCitrus/apple-music-native-core/blob/f732912783bce13e49a4521af73cbe18356972ff/docs/VALIDATION.md) and [notices](https://github.com/InkCitrus/apple-music-native-core/blob/f732912783bce13e49a4521af73cbe18356972ff/THIRD_PARTY.md) unavailable during review | Runtime footprint, sign-in rights and redistribution unverified | No accepted stream, control or session evidence. |

Pinned Git show/grep traced appleClient.js catalog versus personalized requests, apple.js sign-in, library and resolution, applePlayback.js asset selection, drm.js component readiness, AppleEmeBackend.js browser EME and forge.config.js hooks. Source codec alone cannot establish device format or bit-perfect output. Local ALAC decoding proves no subscription entitlement.

## Contract and retry

For Local and AppleMusic report each capability independently as Unavailable(reason), Simulated or Verified. Include catalog, authorization, playback, pause, seek, stop, session invalidation and lossless. Use Unknown until evaluated, distinct from a known failure. MissingRenderer for local without engine, UnsupportedPlatform for Apple native here. Simulated never satisfies a verified check. Expiry or revocation must invalidate old session events without disabling local playback.

Reopen per OS when Apple supplies documented native access, distribution rights and authorized test access. Record runtime version and size. On clean independent hosts without companion apps verify fresh sign-in, expiry, revocation, logout, account and storefront change, offline recovery, full-track ALAC diagnostics, sink and processing, controls and mixed transitions both ways. Keep Hi-Res and bit-perfect separate. Until then shared Rust work and synthetic tests may proceed. Release remains blocked.
