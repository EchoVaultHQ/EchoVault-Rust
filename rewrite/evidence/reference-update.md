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
