# P00 baseline

Windows x64 build 26300, Rust base 4fa62d1. [Source pin and feature checks](P00-parity.md).

## P00.2 installed tools

- git --version and git lfs version returned 2.56.1.windows.2 and 3.8.1. rustup --version and toolchain list returned 1.29.4 and active stable-x86_64-pc-windows-msvc. Direct installed toolchain rustc and cargo --version both returned 1.101.0. No sync or Cargo resolution.
- Get-Item under Visual Studio 18 Community found VC Tools 14.52.37025 Hostx64/x64/link.exe version 14.52.37032.0 outside PATH. Windows Kits/10/Lib/10.0.28000.0/um/x64/kernel32.lib present. Discovery only, no link or Linux SDK test.
- node -p "process.version+' ABI '+process.versions.modules" returned v24.24.0 ABI 137 from bundled runtime. No npm on PATH. Existing temporary npm package.json reports 11.6.2. Prior temporary node_modules has Vitest 5.1.2, jsdom 29.1.1, Vue plugin 6.1.1 and better-sqlite3 13.2.0 without build/Release/better_sqlite3.node. Only use existing packages as tools, never the modified temporary source or manifest.
- Pinned .nvmrc selects 24. package.json uses Vitest run, no-op lint and Castlabs Electron 45.5.0+wvcus. .github/workflows/test.yml uses Ubuntu npm ci, Node SQLite rebuild then coverage. linux-build.yml tolerates a failed source rebuild before x64 make. release.yml publishes from Ubuntu 22.04 and Windows 2022 only, contradicting BETA-EXIT on current macOS releases. Forge forces rebuild for Electron. Keep ABI trees separate.
- Avoid npm start (prestart fetch), package/make (prePackage fetch-engine.mjs, postPackage Castlabs EVS except Linux), and publish. engineManifest targets Windows/Linux x64, engine.js protocol 1. Makers include Squirrel, DMG, deb and AppImage. Future clean package checks must verify engine integrity, offline launch, schema availability, device selection, playback and update channel.

## P00.3 focused Vitest, Windows x64

Git archive at the parity pin exported src, scripts, package.json, package-lock.json, vitest.config.mjs and enhancer-manifest.json into a new .p00-cbc6a4c. Linked node_modules to existing temporary tools by junction (sandbox denied creation, escalated retry succeeded). This was a reduced dependency set, not a clean lockfile install. No downloads or installs. Inspection of lib/binding.js corrected the initial build/Release check. The existing prebuilds/win32-x64.node worked under ABI 137, opening :memory: and returning SQLite 3.54.1 from select sqlite_version(). Electron ABI untested.

After reviewing setup mocks and fixtures, redirected TEMP, TMP, HOME, USERPROFILE, APPDATA and LOCALAPPDATA to the export's empty profile directory, set CI=1 and npm_config_offline=true. Ran from the export with synthetic data and in-memory databases.

    node node_modules/vitest/vitest.mjs run --maxWorkers=3 src/backend/main/player.test.js src/frontend/store/player src/frontend/audio/ src/backend/main/apple src/backend/main/engine src/backend/main/scanner.test.js src/backend/main/playlists.test.js src/frontend/store/playlists.test.js src/backend/db/migrations.test.js

- Unmodified run exited 1 in 13.53 s. 12 files passed, 313 tests passed. Includes player, playback backends, engine, frontend playlists and migrations. Eight backend suites failed collection because electron-log/main required absent electron. No failed assertions.
- Diagnostic only. In the export's backend/test-setup.js mock electron-log/main with default info, warn, error and debug spies. Repeat the same runner with filters src/backend/main/apple, src/backend/main/engineHandlers.test.js, src/backend/main/engineScan.test.js, src/backend/main/scanner.test.js and src/backend/main/playlists.test.js. All eight files passed, 100 tests in 1.94 s (Apple client, playback, sign-in, stream, engine handlers and scan, scanner and playlists). Logging integration untested. Retry untouched setup only when a complete approved legacy environment is available. No evidence of an application regression from the collection failure.

## P00.4 measurement protocol

No measured app numbers. Windows lacks the full Electron runtime in this export. Linux x64 needs a separate native host. Neither has verified physical output, authorized subscription playback or packaged startup here. Follow [architecture §9](../ARCHITECTURE.md#9-evidence-and-shipping) on each OS.

1. Record OS build, CPU, RAM, GPU/driver, refresh rate, power mode, package revision, install bytes with/without optional assets, output interface and driver, negotiated format and processing. Use identical generated fixtures and disposable clean and upgraded profiles. Count the full process tree including helpers.
2. Time process start to interactive library and separately first audible generated signal. Collect 20 cold launches after reboot and 30 warm relaunches with primed caches. Report p50, p95, sample count and outliers against the tentative 1 s cold goal.
3. Seed 100k deterministic tracks including duplicates, English and Japanese text. Replay 100 fixed hit, miss and prefix queries cold and warm. Measure input to painted local results separately from network replies (p95 goal under 50 ms). Record dropped frames and frame times scrolling at 60 Hz.
4. Sample tree memory and CPU each second over five minutes after settling, idle then local playback then separately authorized Apple playback. Use private working set on Windows and PSS on Linux, label metrics separately. Report p50/p95 and peaks, idle CPU relative to one core. Hypotheses are idle below 80 MiB and 0.5% CPU, local below 120 MiB.
5. Test default and selected devices, unplug/reconnect, seek, pause and transitions in both directions. Record source, processing and sink separately, gaps, overlap and duplicate advances. Run network interruptions separately from device loss. Reserve a 72-hour authorized local soak for release and record underruns and memory drift. No catalog or simulated result proves lossless delivery.
