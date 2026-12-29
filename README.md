# EchoVault Rust

This is the independent repository for the Rust + GPUI rewrite of EchoVault. The [product contract](rewrite/ARCHITECTURE.md#1-product-contract) requires one-to-one replication of the original UI and UX. The Windows development app can play local files through the pinned engine. Normal launches use a separate EchoVault-3 application data directory. Local playlists, likes, theme, language and the paused session can survive exit. Fixture runs use a disposable database. Apple playback and complete visual parity remain open. Keep 2.x installed.

## Apple Music in the Windows test build

Choose Apple Music in the sidebar, then Browse public charts. Songs can be saved on this device, found in library search and added to the shared queue. Saved in EchoVault is local to the current profile. Album charts currently show metadata only. Use `--apple-inspect` for a disposable library with public charts. It does not import your normal profile or retain saves on exit.

### Connecting your account

Windows builds with the sign-in adapter use a private WebView2 window for MusicKit authorization. Library browsing and queue actions run in the native Rust UI. Public charts work without an account. The adapter has passed an SDK startup check only. Account consent and personal library reads still require live testing. Protected playback and lossless audio remain unavailable.

1. Have the app developer provision a valid [MusicKit developer token](https://developer.apple.com/documentation/applemusicapi/generating-developer-tokens) for EchoVault. Keep the signing key outside the app. A personal subscription alone cannot supply this token.
2. For the Windows test build, open Credential Manager → Windows Credentials → Add a generic credential. Use `EchoVault.MusicKit.Developer` for the address, `developer` for the username and the signed developer JWT as the password. Never use your Apple password, web cookies or signing key here. Replace the JWT on expiry. Do not send it in chat or commit it.
3. Launch the packaged `echovault.exe` normally. Select **Apple Music → Sign in → Continue with Apple Music**. Complete authorization directly with Apple. EchoVault verifies the storefront before saving the Music User Token in `EchoVault.MusicKit.User`. Select **Library** to browse songs, albums, artists or playlists. Pages are loaded on demand. Only explicit saves and queue selections can retain catalog metadata locally.
4. **Sign out** clears the active library and removes the stored user grant. It leaves the app credential, saved catalog references and queue intact. If the credential store is unavailable, check the user entry manually. Fixture runs never use those credentials.

### Building the optional Windows authorization adapter

Use the pinned Rust toolchain with the `wasm32-unknown-unknown` standard library, the official [wasm-bindgen CLI 0.2.131](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.131) and its matching Rust crates. Once approved and provisioned, cache the separate lockfile with `cargo fetch --locked --manifest-path apps/apple-login/Cargo.toml --target wasm32-unknown-unknown`. Set the following variable before the desktop build below, adjusting for the verified binary location.

```powershell
$env:ECHOVAULT_WASM_BINDGEN = (Resolve-Path "target/wasm-bindgen-0.2.131-x86_64-pc-windows-msvc/wasm-bindgen.exe").Path
```

The build script compiles the Rust login module offline and embeds the WebAssembly and generated browser bindings. Without the variable, the build omits the adapter. WebView2 loads Apple's official MusicKit JS SDK at runtime for sign-in only. `echovault.exe --apple-auth-check` checks this path online without reading credentials or requesting authorization. See [integration evidence](rewrite/evidence/P05-apple.md) and [test package](rewrite/evidence/P16-readiness.md).

## Offline development

Use an installed Rust 1.101.0 toolchain and the cached dependencies. Check installed toolchains first because rustup may auto-install a missing version even with Cargo offline. On this Windows host the verified installed toolchain is named stable. Use the process-local override below only while it matches the pin. On this Windows host set the [local SDK environment](rewrite/evidence/P03-playback.md#sdk-recovery-on-633e443) first.

```powershell
$env:RUSTUP_AUTO_INSTALL = "0"
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
$env:CARGO_PROFILE_DEV_DEBUG = "0"
cargo test --workspace --locked --offline
cargo run --locked --offline --features desktop --example grid_probe
```

For the actual app, place the matching [pinned engine](rewrite/evidence/P04-engine.md) in target/engine and build with the desktop feature. The fixture uses generated silence and artwork. The optional snapshots feature writes GPUI scenes only during fixture verification.

```powershell
cargo build --offline --locked -p echovault-desktop --features desktop
target/debug/echovault.exe --fixture --verify
cargo build --offline --locked --release -p echovault-desktop --features desktop
cargo run --offline --locked -p echovault-engine --example package
```

The last command creates a new unsigned target/EchoVault-3-*-x64-* folder with a sibling engine directory, license inventory and checksums. Keep the folder together. Run the packaged binary with `--probe-offline` for an isolated engine and database check, or `--fixture` to explore the generated library. Use `--folder <directory>` only with authorized input. Folder imports accumulate in the 3.x library. The fixture flag takes precedence over the folder argument. A second launch activates the first window. Run the same executable with `--control status` or `--control toggle-play` to control it. Include `--fixture` for the separate synthetic instance.

The manual CI configuration runs validation only. Its explicit `--fetch-pinned-engine` flag uses the official engine release. Local packaging defaults to the previously verified binary. Neither path fetches inference assets. No signing, installer, updater, publication or production profile migration is enabled.

See [P10 evidence](rewrite/evidence/P00-parity.md#p10-windows-fixture-checkpoint) for the current screen comparison.

## Start a new Codex chat

Open **EchoVault-rust** as the project. This checkout is on local `main`. Check the local branch against the rewrite origin. Generated test packages are local only.

> Read AGENTS.md and rewrite/STATE.md. Resume at the recorded substep and follow rewrite/PLAN.md in order. Keep EchoVault read-only. Work locally, do not push, and check the dependency approvals in STATE.md.

After the initial session, “continue the rewrite” resumes from the [current checkpoint](rewrite/STATE.md). The checkpoint and Git history travel with this checkout. There is no background worker.

| Document | Purpose |
|---|---|
| [Agent instructions](AGENTS.md) | Repository boundaries, approvals and interruption recovery |
| [Checkpoint](rewrite/STATE.md) | Current step, evidence, unresolved issues and exact next action |
| [Execution plan](rewrite/PLAN.md) | P00 through P16, checks and completion criteria |
| [Architecture](rewrite/ARCHITECTURE.md) | 2.x behavior, target modules, data migration and playback requirements |

The [Electron reference](https://github.com/EchoVaultHQ/EchoVault/tree/a2beea9a243f8e840fed724469a6681c7b827156) stays in its own repository. Local playback and Apple Music share one roadmap. Native Apple Music lossless remains an open feasibility question on Windows and Linux.
