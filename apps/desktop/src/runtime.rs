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

mod watch;
struct Timer(Instant);
impl Clock for Timer {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

pub struct Runtime {
    scan_lock: Arc<std::sync::Mutex<()>>,
    pub youtube: super::youtube_player::Bridge,
    pub db: Library,
    profile_dir: PathBuf,
    pub(super) binary: PathBuf,
    paths: Arc<std::sync::RwLock<std::collections::HashMap<u64, PathBuf>>>,
    pub images: std::collections::HashMap<i64, std::sync::Arc<gpui::RenderImage>>,
    pub lyrics: std::collections::HashMap<i64, Vec<(u64, String)>>,
    pub songs: Vec<Song>,
    pub catalog: std::collections::HashMap<SourceId, echovault_storage::catalog::CatalogSong>,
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
        // The GUI can no longer acknowledge a WebView close while joining the worker.
        self.youtube.disconnect();
        self.done.store(true, Ordering::Release);
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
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
        let profile = if fixture {
            None
        } else {
            #[cfg(windows)]
            let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            #[cfg(not(windows))]
            let root = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share"))
                });
            Some(
                root.ok_or("missing local application data")?
                    .join("EchoVault-3"),
            )
        };
        Self::open(fixture, root, profile)
    }
    fn open(fixture: bool, root: Option<PathBuf>, profile: Option<PathBuf>) -> Result<Self> {
        let exe = std::env::current_exe()?;
        let target = exe.parent().ok_or("missing runtime directory")?;
        #[cfg(debug_assertions)]
        let target = if target.join("engine").exists() {
            target.to_owned()
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .canonicalize()?
        };
        let binary = target.join(if cfg!(windows) {
            "engine/echovault-engine-win32-x64.exe"
        } else {
            "engine/echovault-engine-linux-x64"
        });
        let work = tempfile::tempdir()?;
        let dir = profile.as_deref().unwrap_or(work.path());
        if dir.is_symlink() {
            return Err("profile link rejected".into());
        }
        fs::create_dir_all(dir)?;
        let mut db = Library::open(&dir.join(echovault_storage::DATABASE))?;
        let mut paths = vec![];
        let songs: Vec<Song> = if fixture {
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
                    audio: echovault_storage::library::AudioFacts {
                        extension: "wav".into(),
                        size: 2_304_044,
                        depth: 16,
                        rate: 48_000,
                        ..Default::default()
                    },
                }
            })
            .collect()
        } else {
            if let Some(root) = root {
                scan(&binary, dir, &mut db, root, &Progress::default())?;
            }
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
        };
        if fixture {
            let rows=songs.iter().map(|s|serde_json::json!({"event":"library_file","path":dir.join(format!("{}.wav",s.id)),"tags":{"title":s.title,"artist":s.artist,"album":s.album,"year":1995+2*s.id,"genres":[(["Ambient","Folk","Jazz","Electronic"][(s.id%4)as usize])]}})).collect::<Vec<_>>();
            db.ingest(dir, &rows, || false)?;
        }
        let (images, lyrics) = load_media(&db, dir, &paths, fixture)?;
        let paths = Arc::new(std::sync::RwLock::new(
            paths
                .into_iter()
                .collect::<std::collections::HashMap<_, _>>(),
        ));
        let resolve = paths.clone();
        let fallback = dir.join(echovault_storage::DATABASE);
        let local = NativeTransport::new(binary.clone(), work.path().to_owned(), move |id| {
            let cached = resolve.read().ok()?.get(&id).cloned();
            if cached.as_ref().is_some_and(|p| p.is_file()) {
                return cached;
            }
            let survivor = Library::open(&fallback)
                .ok()?
                .paths(id as i64)
                .ok()?
                .into_iter()
                .find(|p| p.is_file())?;
            resolve.write().ok()?.insert(id, survivor.clone());
            Some(survivor)
        });
        let (port, owner) = Player::new(Timer(Instant::now()), local, UnsupportedTransport);
        let (renderer, youtube) = super::youtube_player::pair();
        let mut owner = if fixture {
            owner
        } else {
            owner.with_youtube(renderer)
        };
        let saved = dir.join("playback-v1.json");
        let preserve =
            !fixture && (saved.is_symlink() || (saved.is_file() && owner.restore(&saved).is_err()));
        let view = owner.view();
        if !preserve {
            db.prune_catalog(
                &view
                    .latest()
                    .queue
                    .entries()
                    .iter()
                    .map(|e| e.source.clone())
                    .collect(),
            )?;
        }
        let catalog = db
            .catalog_songs()?
            .into_iter()
            .map(|s| (s.source.clone(), s))
            .collect();
        let serial = view
            .latest()
            .queue
            .entries()
            .iter()
            .map(|e| e.occurrence.0)
            .max()
            .unwrap_or(0);
        let done = Arc::new(AtomicBool::new(false));
        let quit = done.clone();
        let stop = port.clone();
        // Disk latency must not stall playback commands or engine events.
        let history = Library::open(&dir.join(echovault_storage::DATABASE))?;
        let (counts, plays) = std::sync::mpsc::sync_channel::<i64>(64);
        let writer = thread::spawn(move || {
            for id in plays {
                if history.record_play(id).is_err() {
                    eprintln!("Unable to update listening history");
                }
            }
        });
        let worker = thread::spawn(move || {
            while !quit.load(Ordering::Acquire) {
                owner.drain();
                if let Some(Entry {
                    source: SourceId::Local { content },
                    ..
                }) = owner.take_started()
                    && counts.try_send(*content as i64).is_err()
                {
                    eprintln!("Listening history writer unavailable");
                }
                thread::park_timeout(Duration::from_millis(
                    if owner.snapshot().phase == echovault_core::Phase::Stopped {
                        100
                    } else {
                        12
                    },
                ));
            }
            owner.drain();
            if !fixture && !preserve && owner.save(&saved).is_err() {
                eprintln!("Unable to save playback session");
            }
            let _ = stop.try_send(Command::Stop);
            owner.drain();
            drop(counts);
            let _ = writer.join();
        });
        Ok(Self {
            scan_lock:Default::default(),
            youtube,
            images,
            catalog,
            lyrics,
            db,
            songs,
            view,
            port,
            fixture,
            error: preserve.then(||"Could not restore playback. The original session was preserved. Session saving is disabled.".into()),
            serial,
            profile_dir: dir.to_owned(),
            binary,
            paths,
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
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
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
        let SourceId::Local { content } = self.view.latest().entry.as_ref()?.source else {
            return None;
        };
        self.songs.iter().position(|s| s.id as u64 == content)
    }
    pub fn current_catalog(&self) -> Option<&echovault_storage::catalog::CatalogSong> {
        let snap = self.view.latest();
        self.catalog.get(&snap.entry.as_ref()?.source)
    }
    pub fn catalog_entry(&mut self, song: &echovault_storage::catalog::CatalogSong) -> Entry {
        self.serial += 1;
        // Positive SQLite local IDs never occupy the upper half.
        let id = song.id as u64 | (1u64 << 63);
        Entry {
            occurrence: QueueEntryId(self.serial),
            recording: RecordingId(id),
            edition: TrackId(id),
            source: song.source.clone(),
        }
    }
}

type Images = std::collections::HashMap<i64, Arc<gpui::RenderImage>>;
type ScanRequest = Option<(Vec<PathBuf>, Arc<Progress>)>;
type Lyrics = std::collections::HashMap<i64, Vec<(u64, String)>>;
pub struct Update {
    pub songs: Vec<Song>,
    pub images: Images,
    pub lyrics: Lyrics,
}
fn load_media(
    db: &Library,
    dir: &Path,
    paths: &[(u64, PathBuf)],
    fixture: bool,
) -> Result<(Images, Lyrics)> {
    let mut images = std::collections::HashMap::new();
    let mut lyrics = std::collections::HashMap::new();
    let mut cache = echovault_desktop::services::Cache::new(8 << 20);
    let covers_root = dir.join("covers").canonicalize().ok();
    for (id, file) in db.covers()? {
        let Ok(file) = PathBuf::from(file).canonicalize() else {
            continue;
        };
        if !covers_root
            .as_ref()
            .is_some_and(|root| file.starts_with(root))
            || file.metadata()?.len() > 8 << 20
        {
            continue;
        }
        let Ok(bytes) = fs::read(file) else { continue };
        let key = echovault_desktop::services::Key(SourceId::Local { content: id as u64 }, 0, 192);
        if let Some(art) = cache.load(key, &bytes, 0) {
            let mut pixels = art.pixels.clone();
            for p in pixels.pixels_mut() {
                p.0.swap(0, 2);
            }
            images.insert(
                id,
                Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)])),
            );
        }
    }
    if !fixture {
        for (id, path) in paths.iter().take(128) {
            let sidecar = path.with_extension("lrc");
            if sidecar.is_symlink()
                || !sidecar
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 65536)
            {
                continue;
            }
            if let Ok(text) = fs::read_to_string(sidecar) {
                lyrics.insert(*id as i64, echovault_desktop::services::lyrics(&text));
            }
        }
    }

    Ok((images, lyrics))
}
const IMPORT_EXTENSIONS: &[&str] = &[".mp3", ".flac", ".m4a", ".wav", ".ogg", ".aac", ".opus"];

#[derive(Default)]
pub struct Progress {
    stop: AtomicBool,
    total: std::sync::atomic::AtomicU64,
    checked: std::sync::atomic::AtomicU64,
}
impl Progress {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release)
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn counts(&self) -> (u64, u64) {
        (
            self.checked.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }
}
fn scan(
    binary: &Path,
    dir: &Path,
    db: &mut Library,
    root: PathBuf,
    progress: &Progress,
) -> Result<()> {
    let root = root.canonicalize()?;
    scan_batch(
        binary,
        dir,
        db,
        &root,
        &[root.to_str().ok_or("invalid root")?],
        progress,
    )?;
    if root.is_dir() {
        db.watch_root(&root)?;
    }
    Ok(())
}
fn scan_batch(
    binary: &Path,
    dir: &Path,
    db: &mut Library,
    root: &Path,
    inputs: &[&str],
    progress: &Progress,
) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let covers = dir.join("covers");
    fs::create_dir_all(&covers)?;
    let mut batch = vec![];
    library_scan(
        binary,
        scratch.path(),
        inputs,
        IMPORT_EXTENSIONS,
        covers.to_str().ok_or("invalid profile")?,
        |e| {
            if progress.cancelled() {
                return Err(echovault_engine::Error::Closed);
            }
            if e["event"] == "library_total" {
                progress
                    .total
                    .fetch_add(e["total"].as_u64().unwrap_or(0), Ordering::Relaxed);
            }
            if e["event"] != "library_file" {
                return Ok(());
            }
            progress.checked.fetch_add(1, Ordering::Relaxed);
            batch.push(e);
            if batch.len() >= 256 {
                db.ingest(root, &batch, || progress.cancelled())
                    .map_err(|_| echovault_engine::Error::Malformed)?;
                batch.clear();
            }
            Ok(())
        },
    )
    .map_err(|e| format!("scan failed {e:?}"))?;
    db.ingest(root, &batch, || progress.cancelled())?;

    Ok(())
}

impl Runtime {
    pub fn index_path(&self) -> PathBuf {
        self.profile_dir.join(echovault_storage::DATABASE)
    }
    pub fn liked(&self) -> Vec<usize> {
        let liked = self.db.liked_ids().unwrap_or_default();
        self.songs
            .iter()
            .enumerate()
            .filter_map(|(n, s)| liked.binary_search(&s.id).is_ok().then_some(n))
            .collect()
    }
    pub fn importer(&self) -> impl FnOnce(ScanRequest) -> Result<Option<Update>> + Send + use<> {
        let lock = self.scan_lock.clone();
        let dir = self.profile_dir.clone();
        let binary = self.binary.clone();
        let paths = self.paths.clone();
        move |root| {
            let _guard = lock.lock().map_err(|_| "scanner unavailable")?;
            let mut db = Library::open(&dir.join(echovault_storage::DATABASE))?;
            if let Some((roots, progress)) = root {
                let mut incomplete = false;
                for root in roots {
                    if progress.cancelled() {
                        break;
                    }
                    if scan(&binary, &dir, &mut db, root, &progress).is_err()
                        && !progress.cancelled()
                    {
                        incomplete = true
                    }
                }
                if incomplete {
                    return Err("incomplete scan".into());
                }
            } else if !watch::refresh(&binary, &dir, &mut db)? {
                return Ok(None);
            }
            let mut songs = vec![];
            let mut available = Vec::new();
            loop {
                let page = db.search("", 200, songs.len() as u32)?;
                if page.is_empty() {
                    break;
                }
                for song in &page {
                    if let Some(path) = db.paths(song.id)?.into_iter().find(|p| p.is_file()) {
                        available.push((song.id as u64, path));
                    }
                }
                songs.extend(page);
            }
            let (images, lyrics) = load_media(&db, &dir, &available, false)?;
            *paths.write().map_err(|_| "path lookup unavailable")? =
                available.into_iter().collect();
            Ok(Some(Update {
                songs,
                images,
                lyrics,
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_electron_import_formats() {
        for line in include_str!("../../../rewrite/evidence/P09-import-cases.jsonl").lines() {
            let case: serde_json::Value = serde_json::from_str(line).unwrap();
            if case["fn"] == "importExtensions" {
                assert_eq!(case["ok"], serde_json::json!(IMPORT_EXTENSIONS));
            } else {
                let path = Path::new(case["args"][0].as_str().unwrap());
                let matched = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| {
                        IMPORT_EXTENSIONS
                            .iter()
                            .any(|suffix| ext.eq_ignore_ascii_case(&suffix[1..]))
                    });
                assert_eq!(case["ok"], matched, "{line}");
            }
        }
    }
    #[test]
    #[ignore = "requires the pinned engine and default device"]
    fn generated_folder_during_playback() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let profile = dir.path().join("new");
        let one = dir.path().join("first");
        let two = dir.path().join("second");
        fs::create_dir(&one)?;
        fs::create_dir(&two)?;
        silence(&one.join("rain.wav"))?;
        fs::copy(one.join("rain.wav"), two.join("alternate.wav"))?;
        let mut app = Runtime::open(false, Some(one), Some(profile.clone()))?;
        assert_eq!(app.songs.len(), 1);
        let entry = app.entry(0);
        app.send(Command::Play(entry.clone()));
        let until = Instant::now() + Duration::from_secs(5);
        while app.view.latest().phase != echovault_core::Phase::Playing {
            assert!(Instant::now() < until, "no confirmed playback");
            thread::sleep(Duration::from_millis(30));
        }
        let session = app.view.latest().session;
        let more = app.importer()(Some((vec![two], Default::default())))?
            .unwrap()
            .songs;
        assert_eq!(more.len(), 1);
        assert_eq!(app.db.paths(more[0].id)?.len(), 2);
        assert_eq!(app.view.latest().session, session);
        assert_eq!(app.view.latest().phase, echovault_core::Phase::Playing);
        app.db.like(more[0].id, true)?;
        drop(app);
        let restored = Runtime::open(false, None, Some(profile))?;
        assert_eq!(restored.view.latest().phase, echovault_core::Phase::Paused);
        assert_eq!(restored.view.latest().entry, Some(entry));
        assert_eq!(restored.liked(), [0]);
        assert_eq!(restored.db.home_shelves()?[0], [more[0].id]);
        Ok(())
    }
    #[test]
    fn malformed_session_preserved() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("playback-v1.json");
        fs::write(&file, b"incomplete")?;
        let app = Runtime::open(false, None, Some(dir.path().to_owned()))?;
        assert!(app.error.is_some());
        assert!(app.view.latest().entry.is_none());
        drop(app);
        assert_eq!(fs::read(file)?, b"incomplete");
        Ok(())
    }
    #[test]
    fn isolated_restart_keeps_library_and_settings() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("3.x");
        let original = dir.path().join("2.x");
        fs::create_dir(&original)?;
        let app = Runtime::open(false, None, Some(path.clone()))?;
        app.db.create_list("夜")?;
        app.db.set_profile("Test", None)?;
        app.db.preference("locale", Some("ja"))?;
        drop(app);
        let reopened = Runtime::open(false, None, Some(path))?;
        assert_eq!(reopened.db.playlists()?[0].name, "夜");
        assert_eq!(reopened.db.profile()?.0, "Test");
        assert_eq!(
            reopened.db.preference("locale", None)?.as_deref(),
            Some("ja")
        );
        assert_eq!(original.read_dir()?.count(), 0);
        assert!(reopened.view.latest().entry.is_none());
        Ok(())
    }
}
