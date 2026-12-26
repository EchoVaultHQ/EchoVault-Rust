//! Per-user mailbox. The OS lock elects one owner, each launch gets a fresh inbox.
use echovault_storage::Result;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Control {
    Show,
    Status,
    Toggle,
    Next,
    Previous,
    Stop,
    Louder,
    Quieter,
    Shuffle,
}
impl Control {
    pub fn parse(name: &str) -> Result<Self> {
        Ok(match name {
            "show" => Self::Show,
            "status" => Self::Status,
            "toggle-play" => Self::Toggle,
            "next" => Self::Next,
            "previous" => Self::Previous,
            "stop" => Self::Stop,
            "volume-up" => Self::Louder,
            "volume-down" => Self::Quieter,
            "toggle-shuffle" => Self::Shuffle,
            _ => return Err("unknown control".into()),
        })
    }
    fn wire(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Status => "status",
            Self::Toggle => "toggle-play",
            Self::Next => "next",
            Self::Previous => "previous",
            Self::Stop => "stop",
            Self::Louder => "volume-up",
            Self::Quieter => "volume-down",
            Self::Shuffle => "toggle-shuffle",
        }
    }
}
pub fn directory(fixture: bool) -> Result<PathBuf> {
    if fixture {
        return Ok(std::env::current_exe()?
            .parent()
            .ok_or("missing executable directory")?
            .join("fixture-ipc"));
    }
    #[cfg(windows)]
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("no user directory")?);
    #[cfg(not(windows))]
    let root =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("no private runtime directory")?);
    Ok(root.join("EchoVault-3-ipc"))
}
pub struct Owner {
    inbox: tempfile::TempDir,
    _lock: File,
}
fn atomic(dir: &Path, target: &Path, text: &str) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(text.as_bytes())?;
    f.persist(target)?;
    Ok(())
}
fn read(path: &Path) -> Result<String> {
    if path.is_symlink() || !path.is_file() {
        return Err("invalid message".into());
    }
    let mut msg = String::new();
    File::open(path)?.take(128).read_to_string(&mut msg)?;
    if msg.len() >= 128 {
        return Err("message too long".into());
    }
    Ok(msg)
}
fn lock(dir: &Path) -> Result<Option<File>> {
    if dir.is_symlink() {
        return Err("invalid directory".into());
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.recursive(true).create(dir) {
        Ok(()) => (),
        Err(e) => return Err(e.into()),
    }
    let path = dir.join("owner");
    if path.is_symlink() {
        return Err("invalid lock".into());
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}
impl Owner {
    pub fn claim(dir: &Path) -> Result<Option<Self>> {
        let Some(file) = lock(dir)? else {
            return Ok(None);
        };
        let inbox = tempfile::Builder::new().prefix("v1-").tempdir_in(dir)?;
        atomic(
            dir,
            &dir.join("active"),
            inbox.path().file_name().unwrap().to_str().unwrap(),
        )?;
        Ok(Some(Self { inbox, _lock: file }))
    }
    pub fn poll(&self, mut apply: impl FnMut(Control) -> &'static str) -> Result<()> {
        for entry in fs::read_dir(self.inbox.path())?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|s| s == "request"))
            .take(8)
        {
            let path = entry.path();
            let Ok(text) = read(&path) else { continue };
            fs::remove_file(&path)?;
            let response = match text.strip_prefix("1 ").and_then(|n| Control::parse(n).ok()) {
                Some(c) => apply(c),
                None => "unsupported",
            };
            atomic(self.inbox.path(), &path.with_extension("reply"), response)?;
        }
        Ok(())
    }
}
pub fn send(dir: &Path, command: Control) -> Result<String> {
    if lock(dir)?.is_some() {
        return Err("EchoVault is not running".into());
    }
    let name = read(&dir.join("active"))?;
    if !name.starts_with("v1-") || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("incompatible IPC version".into());
    }
    let inbox = dir.join(name);
    if inbox.is_symlink() {
        return Err("invalid mailbox".into());
    }
    let token = tempfile::NamedTempFile::new_in(&inbox)?;
    let request = token.path().with_extension("request");
    let reply = request.with_extension("reply");
    atomic(&inbox, &request, &format!("1 {}", command.wire()))?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if reply.try_exists()? {
            let result = read(&reply)?;
            fs::remove_file(reply)?;
            return Ok(result);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let _ = fs::remove_file(request);
    Err("command timeout".into())
}
#[test]
fn ownership_version_and_redaction() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let owner = Owner::claim(dir.path())?.unwrap();
    assert!(Owner::claim(dir.path())?.is_none());
    let err = Control::parse("open token=fixture-secret").unwrap_err();
    assert!(!err.to_string().contains("fixture-secret"));
    let client = dir.path().to_owned();
    let worker = std::thread::spawn(move || send(&client, Control::Next));
    let mut hits = 0;
    while !worker.is_finished() {
        owner.poll(|c| {
            assert_eq!(c, Control::Next);
            hits += 1;
            "accepted"
        })?;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(worker.join().unwrap()?, "accepted");
    assert_eq!(hits, 1);
    atomic(dir.path(), &dir.path().join("active"), "v2-other")?;
    assert!(send(dir.path(), Control::Next).is_err());
    drop(owner);
    assert!(Owner::claim(dir.path())?.is_some());
    Ok(())
}
