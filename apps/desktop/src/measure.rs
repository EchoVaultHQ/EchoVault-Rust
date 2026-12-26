//! Only entered with --fixture. No media paths, remote calls or live profile data.
use super::*;
use std::{io::Write, time::Instant};
pub fn launch(start: Instant, w: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(w, move |_, w, cx| {
        cx.on_next_frame(w, move |_, w, _| {
            println!("ready_us={}", start.elapsed().as_micros());
            w.remove_window();
        });
        cx.notify();
    });
}
pub fn frames(mut samples: Vec<u128>, last: Instant, w: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(w, move |s, w, cx| {
        let now = Instant::now();
        if samples.len() == 301 {
            samples.remove(0);
            samples.sort();
            println!(
                "frame_us count=300 p50={} p95={} peak={}",
                samples[149], samples[284], samples[299]
            );
            w.remove_window();
            return;
        }
        samples.push(now.duration_since(last).as_micros());
        s.page = if samples.len() % 60 < 30 {
            Page::Songs
        } else {
            Page::Library
        };
        cx.notify();
        frames(samples, now, w, cx);
    });
}

#[derive(Default)]
struct Monitor {
    last_position: Option<u64>,
    last_progress: u64,
    confirmed: u64,
    failed: bool,
}
impl Monitor {
    fn sample(&mut self, t: u64, phase: Phase, position: u64) {
        if phase == Phase::Playing && self.last_position != Some(position) {
            self.last_position = Some(position);
            self.last_progress = t;
            self.confirmed += 1;
        }
        self.failed |=
            matches!(phase, Phase::Failed(_)) || t.saturating_sub(self.last_progress) > 5;
    }
    fn passed(&self, expected: u64) -> bool {
        !self.failed && self.confirmed > 0 && self.confirmed * 10 >= expected * 9
    }
}
pub struct Soak {
    start: Instant,
    idle: u64,
    play: u64,
    last: u64,
    began: bool,
    file: std::fs::File,
    monitor: Monitor,
}
impl Soak {
    pub fn from_args() -> Option<Self> {
        let mut args = std::env::args().skip_while(|s| s != "--soak").skip(1);
        let idle = args.next()?.parse::<u64>().ok()?.min(3600);
        let play = args.next()?.parse::<u64>().ok()?.clamp(1, 259200);
        let path = std::env::current_exe()
            .ok()?
            .parent()?
            .join("fixture-soak.log");
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()?;
        writeln!(
            file,
            "start pid={} idle={idle} play={play}",
            std::process::id()
        )
        .ok()?;
        Some(Self {
            start: Instant::now(),
            idle,
            play,
            last: u64::MAX,
            began: false,
            file,
            monitor: Monitor::default(),
        })
    }
    pub fn tick(&mut self, s: &mut Shell, w: &mut Window) {
        let t = self.start.elapsed().as_secs();
        if self.last == t {
            return;
        }
        self.last = t;
        if t >= self.idle && !self.began {
            s.act(Intent::Play(0), w);
            s.player.send(Command::Repeat(echovault_core::Repeat::One));
            self.began = true;
        }
        let snap = s.player.view.latest();
        if self.began {
            self.monitor.sample(
                t - self.idle,
                snap.phase,
                snap.position.elapsed.as_millis() as u64,
            );
        }
        let failed = self.monitor.failed;
        let _ = writeln!(
            self.file,
            "second={t} phase={:?} position_ms={} revision={}",
            snap.phase,
            snap.position.elapsed.as_millis(),
            snap.revision
        );
        if t.is_multiple_of(30) {
            let _ = self.file.sync_data();
        }
        if failed || t >= self.idle + self.play {
            let ok = self.monitor.passed(self.play);
            let _ = writeln!(
                self.file,
                "end ok={ok} confirmed={}",
                self.monitor.confirmed
            );
            let _ = self.file.sync_data();
            w.remove_window();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Monitor, Phase};
    #[test]
    fn paused_or_stalled_is_not_a_soak_pass() {
        let mut monitor = Monitor::default();
        for t in 1..=12 {
            monitor.sample(t, if t > 1 { Phase::Paused } else { Phase::Playing }, 1);
        }
        assert!(monitor.failed);
        let mut stalled = Monitor::default();
        for t in 1..=12 {
            stalled.sample(t, Phase::Playing, 1);
        }
        assert!(stalled.failed);
        let mut repeated = Monitor::default();
        for t in 1..=120 {
            repeated.sample(
                t,
                if t % 12 == 0 {
                    Phase::Resolving
                } else {
                    Phase::Playing
                },
                t,
            );
        }
        assert!(!repeated.failed);
        assert!(repeated.passed(120));
    }
}
