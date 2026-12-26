use echovault_apple_music::UnsupportedTransport;
use echovault_core::{Command, PlaybackView, Player, Port};
use echovault_domain::*;
use echovault_engine::{process::library_scan, transport::NativeTransport};
use echovault_providers::Clock;
use echovault_storage::{
    Result,
    library::{Library, Song},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct Timer(Instant);
impl Clock for Timer {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

pub struct Runtime {
    pub songs: Vec<Song>,
    pub view: PlaybackView,
    pub port: Port,
    pub fixture: bool,
    pub error: Option<String>,
    serial: u64,
    done: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    _work: tempfile::TempDir,
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn silence(path: &Path) -> Result<()> {
    let n = 48000u32 * 4 * 12;
    let mut wav = b"RIFF".to_vec();
    wav.extend((n + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(48000u32.to_le_bytes());
    wav.extend(192000u32.to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(n.to_le_bytes());
    wav.resize(n as usize + 44, 0);
    fs::write(path, wav)?;
    Ok(())
}
impl Runtime {
    pub fn new(fixture: bool, root: Option<PathBuf>) -> Result<Self> {
        let target = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .canonicalize()?;
        let binary = target.join(if cfg!(windows) {
            "engine/echovault-engine-win32-x64.exe"
        } else {
            "engine/echovault-engine-linux-x64"
        });
        let work = tempfile::tempdir_in(&target)?;
        let dir = work.path();
        let mut db = Library::open(&dir.join("library.sqlite"))?;
        let mut paths = vec![];
        let songs = if fixture {
            let file = dir.join("silence.wav");
            silence(&file)?;
            [
                "Still Water",
                "Afterlight",
                "Paper Moon",
                "Northern Line",
                "Daybreak",
                "In Transit",
                "Midsummer",
                "Night Train",
                "First Snow",
                "A Quiet Sea",
                "Signals",
                "Distant Light",
            ]
            .iter()
            .enumerate()
            .map(|(i, title)| {
                paths.push((i as u64 + 1, file.clone()));
                Song {
                    id: i as i64 + 1,
                    title: title.to_string(),
                    artist: [
                        "Haru",
                        "Mira Vale",
                        "Aster",
                        "Sora",
                        "Eli West",
                        "June Lake",
                    ][i % 6]
                        .into(),
                    album: title.to_string(),
                    duration: 12.,
                }
            })
            .collect()
        } else if let Some(root) = root {
            let root = root.canonicalize()?;
            let covers = dir.join("covers");
            fs::create_dir(&covers)?;
            let mut batch = vec![];
            library_scan(
                &binary,
                dir,
                &[root.to_str().ok_or("invalid root")?],
                &[".wav", ".flac", ".mp3", ".m4a", ".ogg", ".opus", ".aiff"],
                covers.to_str().ok_or("invalid profile")?,
                |e| {
                    batch.push(e);
                    if batch.len() >= 256 {
                        db.ingest(&root, &batch, || false)
                            .map_err(|_| echovault_engine::Error::Malformed)?;
                        batch.clear();
                    }
                    Ok(())
                },
            )
            .map_err(|e| format!("scan failed {e:?}"))?;
            db.ingest(&root, &batch, || false)?;
            let mut songs = vec![];
            loop {
                let page = db.search("", 200, songs.len() as u32)?;
                if page.is_empty() {
                    break;
                }
                for song in &page {
                    if let Some(path) = db.paths(song.id)?.into_iter().find(|p| p.is_file()) {
                        paths.push((song.id as u64, path));
                    }
                }
                songs.extend(page);
            }
            songs
        } else {
            vec![]
        };
        let local = NativeTransport::new(binary, dir.to_owned(), move |id| {
            paths.iter().find(|p| p.0 == id).map(|p| p.1.clone())
        });
        let (port, mut owner) = Player::new(Timer(Instant::now()), local, UnsupportedTransport);
        let view = owner.view();
        let done = Arc::new(AtomicBool::new(false));
        let quit = done.clone();
        let stop = port.clone();
        let worker = thread::spawn(move || {
            while !quit.load(Ordering::Acquire) {
                owner.drain();
                thread::park_timeout(Duration::from_millis(12));
            }
            owner.drain();
            let _ = stop.try_send(Command::Stop);
            owner.drain();
        });
        Ok(Self {
            songs,
            view,
            port,
            fixture,
            error: None,
            serial: 0,
            done,
            worker: Some(worker),
            _work: work,
        })
    }
    pub fn send(&mut self, cmd: Command) {
        self.error = self
            .port
            .try_send(cmd)
            .err()
            .map(|_| "Playback busy".into());
    }
    pub fn entry(&mut self, index: usize) -> Entry {
        self.serial += 1;
        let id = self.songs[index].id as u64;
        Entry {
            occurrence: QueueEntryId(self.serial),
            recording: RecordingId(id),
            edition: TrackId(id),
            source: SourceId::Local { content: id },
        }
    }
    pub fn current(&self) -> Option<usize> {
        let id = self.view.latest().entry.as_ref()?.edition;
        self.songs.iter().position(|s| s.id as u64 == id.0)
    }
}
