# P07 output verification

Windows x64, pinned 0.1.0-beta.2, generated silence only.

- cargo test --locked --offline -p echovault-engine --test native -- --ignored --nocapture --test-threads=1 passed four tests. Default and null output reported 48 kHz, 32-bit stereo for 48 kHz 16-bit stereo WAV. Both reported the requested 1250 ms seek. A single default-output process received load, set_next and play. Track changes arrived at 205 ms and 4185 ms without an intervening end notification. This tests the engine protocol. The queue owner still uses stop/start for ordinary switches. No acoustic gap or sample continuity measurement.
- Native 44.1 kHz local playback handed off to simulated Apple and back. Active control capabilities describe engine commands. Actual exclusive output, DoP, ReplayGain effect, hardware rate and bit-perfect output remain unverified. No real Apple playback or Linux run.
- Domain fixtures check eligibility, pins, independent quality evidence and incompatible processing. Core tests simulate device removal, suspend, provider crash, recovery, rapid changes, stale events and refused release. The incoming renderer waits for successful stop. Hardware removal and OS sleep remain untested.
- cargo test --offline --locked --workspace --all-targets --all-features passed 47 tests, four native tests excluded. Workspace Clippy passed with the existing gpui_platform manifest warning.
