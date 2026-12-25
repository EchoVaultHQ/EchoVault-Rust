# P04 native engine · Windows x64

## P04.1 protocol fixtures

Rust base 86661c1. Inspected pinned cbc6a4c src/backend/main/{engine,engineLease,engineFeatures,engineScan,fakeEngine}.js and src/frontend/audio/EngineBackend.js with their relevant engine, lease, scan and backend tests via git show. Also checked scripts/fetch-engine.mjs and [engineManifest.js](https://github.com/EchoVaultHQ/EchoVault/blob/cbc6a4c9d99c707e72f3c81298f46ade6ca03635/src/backend/main/engineManifest.js). No Electron scripts run.

crates/engine uses the already cached serde_json 1.0.157. The only new lockfile package is the local Rust crate. cargo test --locked --offline -p echovault-engine passed six tests with synthetic messages. cargo clippy --locked --offline -p echovault-engine --all-targets -- -D warnings and cargo fmt --all --check passed. Fixture coverage includes protocol 1 ready/hello, zero-band spectrum feature detection, escaped paths, typed requests, correlated and unnumbered replies, notifications, idle scan timeout renewal and malformed input. A timed-out connection is retired to prevent a late unnumbered reply matching a newer request.

## P04.2 blocker

No matching executable in the Rust workspace, expected reference resources/engine directory, PATH or configured override. No live profile searched. No executable downloaded. The pinned Windows x64 candidate is [echovault-engine-win32-x64.exe](https://github.com/EchoVaultHQ/Echovault-Engine/releases/download/v0.1.0-beta.2/echovault-engine-win32-x64.exe), version 0.1.0-beta.2. Before executing require exactly 4427264 bytes and SHA-256 27804217627409e559cc4063016a44799b149bc3cb0550cd11026e751be5f667. Reject any mismatch. Use an ignored target/engine location and a disposable profile. Only download after explicit approval. No distribution authorization assumed.

Next implement and test bounded process IO, stderr redaction, EOF, restart and child cleanup. Keep library_scan on a separate child from loudness scan and playback. Check output leases, generated silence, pause, seek, stop, reported format and simulated Apple handover. Protocol fixtures provide no evidence of actual playback. Linux remains untested.
