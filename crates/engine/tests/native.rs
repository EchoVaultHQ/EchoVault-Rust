use echovault_engine::{
    Command,
    process::{Engine, Mode, library_scan},
};
use std::{fs, path::PathBuf, time::Duration};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn silence(rate: u32) -> Vec<u8> {
    let bytes = rate * 4 * 4;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 4).to_le_bytes());
    wav.extend(4u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.resize(bytes as usize + 44, 0);
    wav
}

fn smoke(mode: Mode) {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .canonicalize()
        .unwrap();
    let binary = target.join(if cfg!(windows) {
        "engine/echovault-engine-win32-x64.exe"
    } else {
        "engine/echovault-engine-linux-x64"
    });
    let path = target.join(format!("engine-smoke-{}-{mode:?}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let fixture = Fixture(path);
    let work = &fixture.0;
    let library = work.join("library");
    let covers = work.join("covers");
    fs::create_dir(&library).unwrap();
    fs::create_dir(&covers).unwrap();
    let track = library.join("silence.wav");
    fs::write(&track, silence(48000)).unwrap();
    let mut player = Engine::start(&binary, work, mode).expect("handshake");
    println!("mode={mode:?} phase4={}", player.phase4);
    let mut files = 0;
    let mut index = echovault_storage::library::Library::open(&work.join("scan.db")).unwrap();
    library_scan(
        &binary,
        work,
        &[library.to_str().unwrap()],
        &[".wav"],
        covers.to_str().unwrap(),
        |data| {
            if data["event"] == "library_file" {
                files += 1;
                index
                    .ingest(&library, std::slice::from_ref(&data), || false)
                    .unwrap();
                println!(
                    "scan sample_rate={} bits={}",
                    data["tags"]["sample_rate"], data["tags"]["bit_depth"]
                );
            }
            Ok(())
        },
    )
    .expect("scan");
    assert_eq!(files, 1);
    assert_eq!(index.paths(1).unwrap(), vec![track.clone()]);
    drop(index);
    if mode == Mode::NullOutput {
        let mut measured = 0;
        player
            .request(Command::Scan(&[track.to_str().unwrap()]), |ev| {
                if ev["event"] == "scanned" {
                    measured += 1;
                    println!("silent loudness {:?}", ev["loudness"]["integrated_lufs"]);
                }
            })
            .expect("scan silence");
        assert_eq!(measured, 1);
    }
    let mut output = false;
    let mut position = false;
    for cmd in [
        Command::Load(track.to_str().unwrap()),
        Command::Play,
        Command::Pause,
        Command::Seek(Duration::from_millis(1250)),
        Command::Play,
        Command::Stop,
    ] {
        let play = matches!(cmd, Command::Play);
        player
            .request(cmd, |ev| match ev["event"].as_str() {
                Some("output_info") => {
                    println!(
                        "output rate={} bits={} channels={}",
                        ev["sample_rate"], ev["bit_depth"], ev["channels"]
                    );
                    output = ev["sample_rate"].as_u64().is_some_and(|hz| hz > 0);
                }
                Some("position") => {
                    println!("position_ms={}", ev["position_ms"]);
                    position |= ev["position_ms"].as_u64().is_some_and(|ms| ms >= 1250);
                }
                _ => {}
            })
            .expect("transport");
        if play {
            std::thread::sleep(Duration::from_millis(420));
        }
    }
    player
        .shutdown()
        .expect("clean shutdown before simulated handover");
    println!("stopped and reaped, output={output} seek={position}");
    assert!(position);
    if mode == Mode::Playback {
        assert!(output);
    }
}

#[test]
#[ignore = "requires pinned engine"]
fn null_output() {
    smoke(Mode::NullOutput)
}

#[test]
#[ignore = "requires pinned engine and available default audio device"]
fn default_output() {
    smoke(Mode::Playback)
}

#[test]
#[ignore = "requires pinned engine and available default audio device"]
fn real_local_to_simulated_apple_and_back() {
    use echovault_core::{Command as Action, Phase, Player};
    use echovault_domain::*;
    use echovault_engine::transport::NativeTransport;
    use echovault_providers::{
        Event, Operation,
        fixtures::{FakeClock, FakeTransport},
    };
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .canonicalize()
        .unwrap();
    let binary = target.join(if cfg!(windows) {
        "engine/echovault-engine-win32-x64.exe"
    } else {
        "engine/echovault-engine-linux-x64"
    });
    let dir = target.join(format!("engine-handover-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let track = fixture.0.join("generated.wav");
    fs::write(&track, silence(44100)).unwrap();
    let local = NativeTransport::new(binary, fixture.0.clone(), move |id| {
        (id == 1).then(|| track.clone())
    });
    let (tx, mut owner) = Player::new(
        FakeClock::default(),
        local,
        FakeTransport::new(Source::AppleMusic),
    );
    let entry = |n| Entry {
        occurrence: QueueEntryId(n),
        recording: RecordingId(1),
        edition: TrackId(1),
        source: if n == 2 {
            SourceId::Catalog {
                storefront: "jp".into(),
                song: "fixture".into(),
            }
        } else {
            SourceId::Local { content: 1 }
        },
    };
    tx.send(Action::Account(Account::Ready {
        id: AccountId(1),
        storefront: "jp".into(),
    }))
    .unwrap();
    tx.send(Action::Play(entry(1))).unwrap();
    tx.send(Action::Enqueue(entry(2))).unwrap();
    tx.send(Action::Enqueue(entry(3))).unwrap();
    for n in [1, 3] {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            owner.drain();
            if owner.snapshot().phase == Phase::Playing {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "{:?}",
                owner.snapshot().phase
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(owner.snapshot().entry, Some(entry(n)));
        assert_eq!(owner.snapshot().capabilities.playback, Capability::Verified);
        assert!(owner.snapshot().quality.output_hz.is_some());
        tx.send(Action::Control(Operation::Pause)).unwrap();
        owner.drain();
        assert_eq!(owner.snapshot().phase, Phase::Paused);
        tx.send(Action::Control(Operation::Seek(Duration::from_secs(1))))
            .unwrap();
        owner.drain();
        assert_eq!(owner.snapshot().phase, Phase::Paused);
        if n == 1 {
            tx.send(Action::Next).unwrap();
            owner.drain();
            assert_eq!(owner.snapshot().entry, Some(entry(2)));
            assert_eq!(
                owner.snapshot().capabilities.playback,
                Capability::Simulated
            );
            let session = owner.snapshot().session.unwrap();
            tx.send(Action::Report(session, Event::Playing(Quality::default())))
                .unwrap();
            owner.drain();
            assert_eq!(owner.snapshot().phase, Phase::Playing);
            tx.send(Action::Next).unwrap();
            owner.drain();
        }
    }
    tx.send(Action::Stop).unwrap();
    owner.drain();
    assert_eq!(owner.snapshot().phase, Phase::Stopped);
}

#[test]
#[ignore = "requires pinned engine and available default audio device"]
fn queued_local_transition() {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .canonicalize()
        .unwrap();
    let binary = target.join(if cfg!(windows) {
        "engine/echovault-engine-win32-x64.exe"
    } else {
        "engine/echovault-engine-linux-x64"
    });
    let dir = target.join(format!("engine-transition-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let first = fixture.0.join("first.wav");
    let second = fixture.0.join("second.wav");
    for path in [&first, &second] {
        fs::write(path, silence(48000)).unwrap();
    }
    let mut engine = Engine::start(&binary, &fixture.0, Mode::Playback).unwrap();
    let mut changes = 0;
    let start = std::time::Instant::now();
    let mut observe = |ev: serde_json::Value| {
        match ev["event"].as_str() {
            Some("track_changed") => {
                changes += 1;
                println!("change {changes} at {:?}", start.elapsed());
            }
            Some("ended" | "error") => panic!("unexpected event {}", ev["event"]),
            _ => {}
        }
        changes
    };
    for cmd in [
        Command::Load(first.to_str().unwrap()),
        Command::SetNext(Some(second.to_str().unwrap())),
        Command::Play,
    ] {
        engine
            .request(cmd, |ev| {
                observe(ev);
            })
            .unwrap();
    }
    while start.elapsed() < Duration::from_secs(7) {
        if let Some(ev) = engine.poll().unwrap() {
            if observe(ev) == 2 {
                break;
            }
        } else {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    engine.request(Command::Stop, |_| {}).unwrap();
    engine.shutdown().unwrap();
    assert_eq!(changes, 2);
}

#[test]
#[ignore = "100k fixture and pinned engine with default device"]
fn search_during_playback() {
    use std::time::Instant;
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .canonicalize()
        .unwrap();
    let binary = target.join(if cfg!(windows) {
        "engine/echovault-engine-win32-x64.exe"
    } else {
        "engine/echovault-engine-linux-x64"
    });
    let dir = target.join(format!("engine-search-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let root = &fixture.0;
    let database = root.join("library.db");
    let mut db = echovault_storage::library::Library::open(&database).unwrap();
    let started = Instant::now();
    for block in 0..400 {
        let rows:Vec<_>=(block*250..block*250+250).map(|i|serde_json::json!({"event":"library_file","path":root.join(format!("{i}.wav")),"hash":i.to_string(),"tags":{"title":format!("Rain track{i}"),"artist":"音楽"}})).collect();
        db.ingest(root, &rows, || false).unwrap();
    }
    println!("100k ingest {:?}", started.elapsed());
    // Distinct file locations with identical content must not alter result counts.
    let copies=(0..100).map(|i|serde_json::json!({"event":"library_file","path":root.join(format!("copy-{i}.wav")),"hash":i.to_string()})).collect::<Vec<_>>();
    db.ingest(root, &copies, || false).unwrap();
    assert_eq!(db.paths(1).unwrap().len(), 2);
    drop(db);
    let db = echovault_storage::library::Library::open(&database).unwrap();
    let scan_root = root.join("generated");
    let covers = root.join("covers");
    fs::create_dir(&scan_root).unwrap();
    fs::create_dir(&covers).unwrap();
    let silent = silence(48000);
    for i in 0..24 {
        fs::write(scan_root.join(format!("copy{i}.wav")), &silent).unwrap();
    }
    let file = root.join("silence.wav");
    fs::write(&file, silence(48000)).unwrap();
    let mut engine = Engine::start(&binary, root, Mode::Playback).unwrap();
    engine
        .request(Command::Load(file.to_str().unwrap()), |_| {})
        .unwrap();
    engine.request(Command::Play, |_| {}).unwrap();
    let mut samples = vec![];
    let mut positions = vec![];
    let binary_copy = binary.clone();
    let work = root.to_path_buf();
    let (start_scan, wait) = std::sync::mpsc::channel();
    let mut trigger = Some(start_scan);
    let scanner = std::thread::spawn(move || {
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut events = vec![];
        library_scan(
            &binary_copy,
            &work,
            &[scan_root.to_str().unwrap()],
            &[".wav"],
            covers.to_str().unwrap(),
            |data| {
                if data["event"] == "library_file" {
                    events.push(data);
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(events.len(), 24);
        let mut writer = echovault_storage::library::Library::open(&database).unwrap();
        writer.ingest(&scan_root, &events, || false).unwrap();
    });
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        while let Some(ev) = engine.poll().unwrap() {
            assert_ne!(ev["event"], "error");
            if let Some(ms) = ev["position_ms"].as_u64() {
                positions.push(ms);
            }
        }
        if !positions.is_empty() && samples.len() < 200 {
            if let Some(tx) = trigger.take() {
                tx.send(()).unwrap();
            }
            let n = samples.len() % 100;
            let (query, expected) = match n % 5 {
                0 => ("音楽".to_owned(), 50),
                1 => ("rain".to_owned(), 50),
                2 => (format!("track{}", 10000 + n), 1),
                3 => (format!("missing{n}"), 0),
                _ => (format!("track{}", 100 + n), 50),
            };
            let now = Instant::now();
            assert_eq!(db.search(&query, 50, 0).unwrap().len(), expected);
            samples.push(now.elapsed());
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    engine.request(Command::Stop, |_| {}).unwrap();
    engine.shutdown().unwrap();
    scanner.join().unwrap();
    assert_eq!(samples.len(), 200);
    for (i, run) in samples.as_chunks::<100>().0.iter().enumerate() {
        let mut sorted = run.to_vec();
        sorted.sort();
        println!(
            "query pass {} n100 p50 {:?} p95 {:?} peak {:?}",
            i + 1,
            sorted[49],
            sorted[94],
            sorted[99]
        );
    }
    samples.sort();
    assert!(positions.len() > 10);
    let gap = positions
        .windows(2)
        .map(|pair| pair[1].saturating_sub(pair[0]))
        .max()
        .unwrap();
    println!(
        "{} queries p50 {:?} p95 {:?} max {:?}, {} positions max delta {gap} ms",
        samples.len(),
        samples[samples.len() / 2],
        samples[samples.len() * 95 / 100],
        samples.last().unwrap(),
        positions.len()
    );
    assert!(positions.last().unwrap() > &2000 && gap < 500);
}
