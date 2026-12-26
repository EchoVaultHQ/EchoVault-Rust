//! Explicit, local inference only. Startup never fetches or launches assets.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[cfg(test)]
use std::fs;
const PIN: &str = include_str!("../enhancer-manifest.json");

pub fn digest(path: &Path) -> Result<String> {
    let mut sha = Sha256::new();
    let mut file = File::open(path)?;
    let mut buf = [0; 32768];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn check(path: &Path, spec: &Value) -> Result<()> {
    if path.is_symlink()
        || !path.is_file()
        || Some(path.metadata()?.len()) != spec["bytes"].as_u64()
        || spec["sha256"] != digest(path)?
    {
        return Err("asset integrity failed".into());
    }
    Ok(())
}
pub struct Assets {
    binary: PathBuf,
    model: PathBuf,
    config: PathBuf,
}
impl Assets {
    pub fn open(root: &Path, manifest: &str) -> Result<Self> {
        let pin: Value = serde_json::from_str(PIN)?;
        if serde_json::from_str::<Value>(manifest)? != pin {
            return Err("manifest mismatch".into());
        }
        let os = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => "win32-x64",
            ("linux", "x86_64") => "linux-x64",
            _ => return Err("unsupported runtime".into()),
        };
        let load = |spec: &Value| -> Result<PathBuf> {
            let file = root.join(spec["file"].as_str().ok_or("missing asset")?);
            check(&file, spec)?;
            Ok(file.canonicalize()?)
        };
        Ok(Self {
            binary: load(&pin["binary"][os])?,
            model: load(&pin["model"])?,
            config: load(&pin["config"])?,
        })
    }

    pub fn run(
        &self,
        allowed: &Path,
        input: &Path,
        output_dir: &Path,
        cancel: impl Fn() -> bool,
        mut progress: impl FnMut(u8),
        validate: impl FnOnce(&Path) -> bool,
    ) -> Result<PathBuf> {
        let input = input.canonicalize()?;
        if !input.starts_with(allowed.canonicalize()?) || !input.is_file() || cancel() {
            return Err("ineligible input".into());
        }
        let dir = output_dir.canonicalize()?;
        let work = tempfile::tempdir_in(&dir)?;
        let out = work.path().join("output.flac");
        let mut cmd = Command::new(&self.binary);
        cmd.env_clear()
            .current_dir(work.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(system) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", system);
        }
        cmd.args(["--model"])
            .arg(&self.model)
            .arg("--config")
            .arg(&self.config)
            .arg("--input")
            .arg(&input)
            .arg("--output")
            .arg(&out)
            .args(["--provider", "auto"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000 | 0x00004000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("launch failed {e}"))?;
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(128);
        let worker = std::thread::spawn(move || {
            for line in BufReader::new(stdout.take(1024 * 1024))
                .lines()
                .map_while(std::result::Result::ok)
            {
                if let Some(n) = line
                    .trim()
                    .strip_prefix("PROGRESS ")
                    .and_then(|s| s.parse::<u8>().ok())
                    .filter(|n| *n <= 100)
                {
                    let _ = tx.try_send(n);
                }
            }
        });
        let start = Instant::now();
        let status = loop {
            for pct in rx.try_iter() {
                progress(pct);
            }
            if cancel() || start.elapsed() > Duration::from_secs(3600) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = worker.join();
                return Err("cancelled".into());
            }
            match child.try_wait() {
                Ok(Some(exit)) => break exit,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e.into());
                }
            }
        };
        worker.join().map_err(|_| "progress reader")?;
        for pct in rx.try_iter() {
            progress(pct);
        }
        let mut magic = [0; 4];
        if !status.success()
            || cancel()
            || out.is_symlink()
            || !out.is_file()
            || out.metadata()?.len() <= 42
        {
            return Err("invalid result".into());
        }
        File::open(&out)?.read_exact(&mut magic)?;
        if &magic != b"fLaC" || !validate(&out) {
            return Err("output verification failed".into());
        }
        let stem = input
            .file_stem()
            .ok_or("missing filename")?
            .to_string_lossy();
        let mut stage = tempfile::TempPath::try_from_path(out)?;
        for n in 1..=10000 {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!(" ({n})")
            };
            let file = dir.join(format!("{stem}_reconstructed{suffix}.flac"));
            if file.try_exists()? {
                continue;
            }
            match stage.persist_noclobber(&file) {
                Ok(()) => return Ok(file),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    stage = e.path;
                    continue;
                }
                Err(e) => return Err(format!("publish failed {e}").into()),
            }
        }
        Err("filename exhausted".into())
    }
}

#[test]
fn manifest_and_interruption() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    assert!(Assets::open(tmp.path(), "{}").is_err());
    let path = tmp.path().join("file");
    fs::write(&path, b"good")?;
    let spec = serde_json::json!({"bytes":4,"sha256":digest(&path)?});
    check(&path, &spec)?;
    for invalid in [b"bad".as_slice(), b"fake"] {
        fs::write(&path, invalid)?;
        assert!(check(&path, &spec).is_err());
    }
    Ok(())
}

#[test]
fn disposable_child_and_restore() -> Result<()> {
    use echovault_storage::library::Library;
    let dir = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))?;
    let root = dir.path();
    let exe = root.join(format!("test-child{}", std::env::consts::EXE_SUFFIX));
    let status = Command::new("rustc")
        .args(["--edition=2024", "tests/fixtures/inference.rs", "-o"])
        .arg(&exe)
        .status()?;
    assert!(status.success());
    let input = root.join("source.wav");
    fs::write(&input, b"original")?;
    let assets = Assets {
        binary: exe,
        model: root.join("fake"),
        config: root.join("fake"),
    };
    let file = root.join("jobs.db");
    let db = Library::open(&file)?;
    let id = db.queue_input(root, &input)?;
    assert_eq!(id, db.queue_input(root, &input)?);
    drop(db);
    let mut db = Library::open(&file)?;
    assert_eq!(db.paused()?.len(), 1);
    let occupied = root.join("source_reconstructed.flac");
    fs::write(&occupied, b"keep")?;
    assert!(
        assets
            .run(root, &input, root, || false, |_| {}, |_| false)
            .is_err()
    );
    let mut events = vec![];
    let out = assets.run(
        root,
        &input,
        root,
        || false,
        |p| events.push(p),
        |path| path.metadata().unwrap().len() == 52,
    )?;
    assert_eq!(events, [10, 95]);
    assert_eq!(out.file_name().unwrap(), "source_reconstructed (2).flac");
    let hash = digest(&out)?;
    assert!(db.finish_job(id, &out, &hash)?);
    assert!(!db.finish_job(id, &out, &hash)?);
    assert!(db.paused()?.is_empty());
    assert_eq!(fs::read(input)?, b"original");
    assert_eq!(fs::read(occupied)?, b"keep");
    Ok(())
}
