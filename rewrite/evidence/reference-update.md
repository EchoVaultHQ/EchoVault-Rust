# Reference update and outstanding parity work

The user authorized a safe update of the separate original repository. A non-forced atomic fetch of main advanced both local main and origin/main from cbc6a4c9d99c707e72f3c81298f46ade6ca03635 to a2beea9a243f8e840fed724469a6681c7b827156 by 18 commits. Version 2.10.12-beta. The checked-out branch stayed at rewrite/rust-gpui 179fd14 and the same four untracked paths remained. No checkout, merge, install or build there. Use Git objects at the new pin. Earlier P00 and P16 evidence still describes the older revision.

| Scope | Updated reference and outstanding checks |
|---|---|
| P10 | Home and shelves align to the content edge. SideNav groups Sources and Playlists and adds Map and Stats. Settings search moved to the top bar, command list expands on request. Review sorting, filters, full and mini controls, clipboard and locale behavior. |
| P08 to P11 | Compare migrations, deduplication, library scans, source paths, artists and search. Add source-aware state for Navidrome, Jellyfin and YouTube Music alongside Apple. Require explicit permission before accessing accounts, real libraries or sending identifiers for external lookup. |
| P10 and P11 | Review insights and genre/album data with generated local records, location consent, manual artist corrections and cache persistence. Exercise connectors, playback and cross-source handover with authorized resources only. |
| P13 to P16 | Check tray and update changes. Engine manifest adds macOS arm64. Windows and Linux pins unchanged. Re-run regression, portable packaging and release assessment against the new pin. No release clearance. |

## Windows input checks

After 835d48d, Home margin changes follow the new HomePage and Shelf. Frozen strict all-feature workspace Clippy, desktop snapshots build and target/debug/echovault.exe --fixture --verify passed. GPUI mouse down, move and release hit the paused scrubber at 25% (3 s), the compact vertical volume slider at 36% and wide horizontal slider at 72%. The same occurrence remained paused. Tested logical window widths 790 and 1280 at 150% scale with a generated profile. This exercises GPUI dispatch, not a physical mouse. The compact rail clips after playlist creation. Replace the old inline playlist shortcut with the new panels. Logs target/parity-pin.log and target/parity-pin-ui.log.

## P10 Library, Artists and albums

[Library](P10/album-sort.png) · [Artists](P10/artists.png) · [Artist detail](P10/artist.png) · [Album](P10/album.png) · [Japanese compact layout](P10/compact.png)

After e838d45 the desktop caches title order, group membership and artist totals separately from database ID order. Album grouping follows Library.vue by name across artists. Artist spelling normalization, per-artist album and title order, format summaries, keyboard-independent letter jumps, six persisted sort choices, detail playback and shuffle were added. ICU4X 2.4 from crates.io provides accent-insensitive numeric ordering and normalization. Tint is sampled once per album visit from the rendered BGRA cover. The animated aurora and exact text metrics, all catalog states, live remote results and matching Electron captures remain open.

Windows frozen desktop and storage tests with snapshots passed 29 with one native test excluded. Strict all-target all-feature workspace Clippy passed. The GPUI fixture verified sort preferences, artist selection and queue contents, shuffle and the input probes. Fixed an undersized album header, a borrow check and a pixel chunk lint. Logs target/parity-hero3.log and target/parity-hero3-ui.log.

## P10 Search

[Command list](P10/commands.png) · [Local results](P10/search.png)

After 8263f23, desktop Cargo.toml and Cargo.lock resolve cached unicode-segmentation for the GPUI field. Desktop field.rs, main.rs, search.rs, surfaces.rs and browse.rs implement text editing, selected ranges in UTF-16, a 400 ms local search delay, compact song, artist and playlist matches, expanded songs and the top bar menu. Strict workspace Clippy, 30 desktop/storage tests with one ignored, and the isolated Windows app passed. Corrected a verification borrow, lint findings and a popup offset. The final run included keyboard wrap, selection, text dispatch, Escape and two tracks plus one artist matching Haru. See target/parity-search2*.log and target/parity-command*.log. Physical IME, full settings destinations, provider suggestions and visual comparison remain outstanding.

## P10 Apple Music, Profile and Settings

[Apple Music](P10/apple-unavailable.png) · [Profile](P10/profile.png) · [Japanese](P10/general-ja.png) · [Connectors](P10/connectors.png)

After 029357b, apps/desktop settings.rs, field.rs, main.rs, surfaces.rs, search.rs, icons.rs and assets implement the unsupported state, six-tab layout, settings search, profile editing and links to existing controls. Storage library.rs validates the remembered tab. Reused cached base64 0.23.1 via desktop Cargo.toml and Cargo.lock. Avatar thumbnails are stored inside the generated profile database as bounded PNG data URIs. No original avatar paths opened. Apple discovery and playback are blocked. Missing controls, connector workflows, shortcut customization and exact theme/layout parity remain open. The pinned Widevine restart advice cannot enable playback here and was omitted.

Strict workspace Clippy passed after resolving the test attribute import. 31 desktop and storage tests passed, one ignored. Windows GPUI fixture passed display name Enter, selection persistence, JA and earlier regression checks. Image test uses generated pixels. File picker and physical IME untested. Logs target/parity-settings*.log.

## P10 SideNav, local insights and P08 tag storage

[Stats](P10/stats.png) · [Map](P10/map.png) · [Sources](P10/sources.png) · [Compact playlists](P10/playlist-panel.png)

After fa08e2a, desktop navigation.rs, insights.rs, icons.rs and assets, main.rs, home.rs, settings.rs, search.rs, surfaces.rs, field.rs and runtime.rs implement the grouped rail, two popovers, playlist filtering and creation, initial flat map with zoom, and local Stats view. assets/land.svg uses the public-domain Natural Earth paths from src/frontend/assets/worldMap.json at a2beea9. crates/storage/src/library.rs upgrades disposable Rust databases from v5 to v6 with a track_tags table, stores available genre and year tags, and reads play counts. No live migration. The generated records include tags. Existing untagged files still need a reader and scan.

Frozen strict all-target all-feature workspace Clippy passed after year type and fixture corrections. Frozen workspace tests with desktop snapshots passed 79 with 6 ignored including native tests. The v5 generated upgrade retains play counts and rescan tags. Windows fixture passed the prior regressions plus counts, playlist creation and filtering, and rail navigation. Captures checked at 150%. Logs target/parity-nav-lint.log, target/parity-nav.log, target/parity-nav-ui.log. Open gaps include lookup, 3D view, detailed genre and year lists, timeline beyond 80 covers, full source connectors, keyboard focus and reference comparisons.

## P10 country lookups

[Generated country groups](P10/countries.png). After 4c09192, desktop countries.rs, navigation.rs, insights.rs, settings.rs, main.rs, surfaces.rs and assets/countries.json add an opt-in, country markers, cache and grouped song lists. Centers are from the pinned Natural Earth geometry. Storage library.rs now upgrades v6 to v7 in a transaction. Manual corrections take precedence at the storage layer. Disabling lookup cancels the task and prevents future automatic writes. It cannot recall a request already in flight.

Cargo.lock and crates/providers Cargo.toml, lib.rs and countries.rs add ureq with rustls, static web roots and ring. rustls marks ring deprecated for lack of post-quantum support. Revisit provider before release. Confirmed initial dependency fetch and offline compile. No service requests in tests. Four provider tests passed using synthetic data, followed by strict workspace Clippy and frozen workspace tests with snapshots (82 passed, 6 ignored). Windows fixture exercised opt-in, synthetic assignments for three countries, song lists, opt-out and cache. Logs target/parity-map-{deps,client,provider}.log and target/parity-countries*.log. Live HTTP behavior, matching, retry behavior, full country presentation and 3D interaction remain unverified.

## P10 Map rendering

[2D](P10/flat.png) · [Mesh](P10/mesh.png) · [Satellite](P10/satellite.png) · [Night](P10/night.png)

After 5e290ec, desktop globe.rs, countries.rs, insights.rs, navigation.rs, main.rs, assets and Cargo manifests add flat and orthographic map rendering with selection, pan, zoom, rotation and day/night textures. The SVG country masks encode an index into sorted country codes. The two pinned NASA textures were copied from the read-only commit and verified against their Git blob IDs. The Natural Earth data comes from worldMap.json and globeMap.json. All first-party rendering is Rust, using cached resvg and image.

Strict workspace Clippy and frozen desktop/storage tests with snapshots passed after two pixel loop corrections. The first GPUI checks passed with stale screenshots and edge artifacts. Repeated Clippy, build and GPUI checks passed after synchronizing with paint and disabling mask interpolation. Reviewed all four captures. Logs target/parity-globe*.log. Automatic camera movement, richer tooltips, keyboard country navigation and comparison with original captures remain open.
