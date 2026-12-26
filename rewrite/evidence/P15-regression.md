# P15 Windows regression log

This is development evidence from the local Windows laptop. The P00 checkout had no comparable Electron measurements. No relative performance or UI parity claim follows from these numbers.

## Environment

Windows 11 Home Single Language build 26300, AMD Ryzen 7 250, 32,827,764 KiB visible memory, Balanced power plan. Windows reports an RTX 5060 Laptop GPU driver 32.0.16.2147 and Radeon 780M driver 32.0.21028.2002, both at 165 Hz. The selected GPU and physical audio device driver were not independently identified. GPUI scale 1.5. Rust 1.101.0 MSVC x64. Optimized builds, pinned engine 0.1.0-beta.2, generated 48 kHz PCM silence, no account or user media.

## Startup and frame callbacks

Unsigned build 8462d4c31a6d, 30 successive --fixture --timing starts after priming. Rust main entry through second GPUI frame callback, nearest-rank median 207.837 ms, p95 216.064 ms, peak 219.933 ms. This excludes OS process creation. No reboot, first audible signal, large library startup or cold-launch result. --fixture --frames alternated collection views every 30 callbacks. Excluding the initial frame, n=300, median 6.054 ms, p95 6.398 ms, peak 8.584 ms. Callback intervals do not establish compositor presentation or 60 Hz scrolling behavior.

## Scan and search

The initial release native suite passed five tests. The 100k synthetic import took 2.492 seconds. Alternating two prefix terms for 170 queries during playback gave median 2.096 ms, p95 3.106 ms and peak 3.574 ms. There were 28 engine position reports with a largest delta of 110 ms. This measures query execution, not input-to-paint. Sound continuity and physical device changes remain unmeasured.

## Recovery and sustained playback

The first 315 s idle plus 315 s playback run ended without a completion marker at second 389, paused. No process remained on resumption. The monitor now rejects a lack of forward progress for more than five seconds and requires at least 90% of scheduled playback samples to show changed positions. The first 300 idle samples in the interrupted run showed a median 46.82 MiB private working set, p95 47.12 MiB and mean formatted CPU of 3.02% of a logical core. Idle polling was subsequently reduced. Preserve this run as incomplete.

Repeat measurements use the unsigned 7476cfee47de build before subsequent profile and search changes. Windows Win32_PerfFormattedData_PerfProc_Process samples at one-second intervals sum private working sets and CPU for EchoVault-named processes. Helpers with unrelated process names and very brief transition children can be missed. Concurrent compilation affected the host, and unrelated EchoVault test processes can inflate peaks. The OS trimmed resident pages during the run. Resident working sets do not measure heap allocations. Use a controlled clean host before treating these as release numbers.

## Outstanding

No authorized Apple session, native Linux host, multi-device recovery lab, 72-hour release run, network fault injection, actual 2.x application rollback or clean installation test. A short synthetic run cannot close any of those requirements.

## Repeat run

The instrumented Windows app ran with --fixture --soak 315 315 for 630 seconds and exited normally. The monitor observed 311 changed playing positions in 315 scheduled playback seconds. All inputs were generated silence, with repeat-one transitions. No EchoVault process remained on the elevated process inventory. The durable local logs are target/p15-repeat.csv and the candidate folder fixture-soak.log.

| Seconds | Samples | Median private MiB | p95 private MiB | Peak private MiB | Mean CPU % | p95 CPU % |
|---|---:|---:|---:|---:|---:|---:|
| Idle 11–310 | 300 | 19.86 | 29.15 | 30.72 | 2.32 | 11 |
| Local 326–625 | 300 | 15.84 | 23.21 | 24.78 | 4.56 | 16 |

The main process CPU time delta alone averaged 2.17% during idle and 4.02% during playback. Idle CPU misses the 0.5% goal. One idle interval included a second test process, and one playback interval captured only one process. The lower playback working set follows OS trimming. It does not imply lower memory requirements. Raw counters include unrelated compilation load on this machine. No underrun counter or loopback signal was available.

The offline workspace passed 69 tests with six opt-in tests excluded. The additional desktop integration test scanned a second generated directory during native playback, preserved session identity, detected the alternate path, retained a like and restored the paused occurrence after restart. The malformed-session regression now opens with a warning and preserves the original bytes.

## Final package and concurrent scan

Rebuilt after adding persistent profile handling, infix search, session recovery and an isolated migration drill. Local unsigned directory target/EchoVault-3-windows-x64-900a54ab97a9. Application SHA-256 900a54ab97a995ab2f15c47f4ec6211e31730362cabcf5644a604ace2c6b0008, 18,762,240 bytes. Pinned engine 4,427,264 bytes. No inference assets included. The package passed --probe-offline including both generated 2.x schemas, --fixture --verify including stale-search replacement and a portable copy/reject/rollback rehearsal. The GUI reported Windows media and tray attachment. No remaining process detected.

The five release native tests passed with the new search schema. 100k synthetic tracks plus 100 duplicate locations, initial insert 4.529 s. While playing generated silence an independent engine scanned 24 files. Two consecutive passes over the same 100 queries covering English, Japanese, prefixes, hits and misses reported p50/p95 of 0.287/2.885 ms then 0.251/2.735 ms. Combined p95 2.789 ms, peak 3.697 ms, 28 positions with 110 ms maximum step. Database API only, no OS cache flush. The separate desktop infix query worker has behavior tests, no measured input-to-paint latency.

Reproduce with the README environment followed by cargo test --offline --locked --workspace --all-features --all-targets, cargo test --offline --locked -p echovault-desktop --features desktop --bin echovault -- generated_folder_during_playback --ignored and cargo test --offline --locked --release -p echovault-engine --test native -- --ignored --nocapture --test-threads=1. Run the package example, then the rehearse example with the new candidate directory. Only the disposable integration tests use generated audio.
