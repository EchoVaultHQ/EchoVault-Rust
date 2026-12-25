//! Blocking process boundary. Run on a worker, never on the audio or UI thread.
use crate::{Command, Error, MAX_LINE, Protocol, Route};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command as Spawn, Stdio},
    sync::mpsc::{self, Receiver, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[cfg(windows)]
use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};

const WINDOWS: (u64, &str) = (
    4427264,
    "27804217627409e559cc4063016a44799b149bc3cb0550cd11026e751be5f667",
);
const LINUX: (u64, &str) = (
    4110816,
    "77e583904eddb4d444470ac70107d37fe89085258910748455e102427bd945d5",
);

fn verified(path: &Path) -> Result<File, Error> {
    let (length, digest) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => WINDOWS,
        ("linux", "x86_64") => LINUX,
        _ => return Err(Error::Incompatible),
    };
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    options.share_mode(1); // Deny writes and deletion until the child has started.
    let file = options.open(path).map_err(|_| Error::MissingBinary)?;
    if file.metadata().map_err(|_| Error::Io)?.len() != length {
        return Err(Error::Integrity);
    }
    // Use the installed OS checksum utility. Never forward paths or its output to logs.
    #[cfg(windows)]
    let output = Spawn::new(
        Path::new(&std::env::var_os("SystemRoot").ok_or(Error::Io)?).join("System32/certutil.exe"),
    )
    .creation_flags(0x08000000)
    .arg("-hashfile")
    .arg(path)
    .arg("SHA256")
    .output();
    #[cfg(not(windows))]
    let output = Spawn::new("/usr/bin/sha256sum")
        .arg("--")
        .arg(path)
        .output();
    let output = output.map_err(|_| Error::Io)?;
    if !output.status.success()
        || !String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .any(|word| word.eq_ignore_ascii_case(digest))
    {
        return Err(Error::Integrity);
    }
    Ok(file)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Playback,
    NullOutput,
    LibraryScan,
}

#[derive(Default)]
pub struct RestartBudget {
    failures: usize,
}
impl RestartBudget {
    /// Caller schedules the next start on the worker and never replays commands.
    pub fn after_crash(&mut self, uptime: Duration) -> Option<Duration> {
        if uptime >= Duration::from_secs(30) {
            self.failures = 0;
        }
        let ms = *[500, 1000, 2000, 4000, 8000].get(self.failures)?;
        self.failures += 1;
        Some(Duration::from_millis(ms))
    }
}

fn read_frame(input: &mut impl BufRead) -> Result<Vec<u8>, Error> {
    use std::io::Read;
    let mut line = Vec::new();
    let n = input
        .take(MAX_LINE as u64 + 2)
        .read_until(b'\n', &mut line)
        .map_err(|_| Error::Io)?;
    if n == 0 {
        return Err(Error::Closed);
    }
    if line.pop() != Some(b'\n') {
        return Err(Error::Malformed);
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    if line.len() > MAX_LINE {
        return Err(Error::Malformed);
    }
    Ok(line)
}

struct Pipes {
    child: Child,
    tx: Option<SyncSender<String>>,
    rx: Option<Receiver<Result<Vec<u8>, Error>>>,
    workers: Vec<JoinHandle<()>>,
}

impl Pipes {
    fn spawn(binary: &Path, work: &Path, mode: Mode) -> Result<Self, Error> {
        let binary = binary.canonicalize().map_err(|_| Error::MissingBinary)?;
        let _guard = verified(&binary)?;
        let mut cmd = Spawn::new(binary);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        if mode == Mode::NullOutput {
            cmd.arg("--null-output");
        }
        // No raw child logs, account environment or application profile.
        cmd.env_clear().current_dir(work);
        for key in [
            "SystemRoot",
            "WINDIR",
            "LANG",
            "XDG_RUNTIME_DIR",
            "PULSE_SERVER",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        for key in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TMP",
            "TEMP",
        ] {
            cmd.env(key, work);
        }
        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Error::Io)?;
        let (tx, commands) = mpsc::sync_channel::<String>(8);
        let (events, rx) = mpsc::sync_channel(32);
        let mut pipes = Self {
            child,
            tx: Some(tx),
            rx: Some(rx),
            workers: vec![],
        };
        let mut stdin = pipes.child.stdin.take().ok_or(Error::Io)?;
        let mut stdout = BufReader::new(pipes.child.stdout.take().ok_or(Error::Io)?);
        pipes.workers.push(thread::spawn(move || {
            for command in commands {
                if stdin.write_all(command.as_bytes()).is_err() {
                    break;
                }
            }
        }));
        pipes.workers.push(thread::spawn(move || {
            loop {
                let frame = read_frame(&mut stdout);
                let failed = frame.is_err();
                if events.send(frame).is_err() || failed {
                    break;
                }
            }
        }));
        Ok(pipes)
    }

    fn write(&self, line: String) -> Result<(), Error> {
        if line.len() > MAX_LINE + 1 {
            return Err(Error::Malformed);
        }
        self.tx
            .as_ref()
            .ok_or(Error::Closed)?
            .try_send(line)
            .map_err(|e| match e {
                mpsc::TrySendError::Full(_) => Error::Busy,
                mpsc::TrySendError::Disconnected(_) => Error::Closed,
            })
    }

    fn read(&self, timeout: Duration) -> Result<Vec<u8>, Error> {
        self.rx
            .as_ref()
            .ok_or(Error::Closed)?
            .recv_timeout(timeout)
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => Error::Timeout,
                mpsc::RecvTimeoutError::Disconnected => Error::Closed,
            })?
    }

    fn shutdown(&mut self) -> Result<(), Error> {
        if self.tx.is_none() {
            return Ok(());
        }
        let _ = self.write("{\"cmd\":\"shutdown\"}\n".into());
        self.tx.take();
        self.rx.take();
        let deadline = Instant::now() + Duration::from_millis(750);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
        }
        let status = self.child.wait().map_err(|_| Error::Io)?;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        if status.success() {
            Ok(())
        } else {
            Err(Error::Closed)
        }
    }
}
impl Drop for Pipes {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

pub struct Engine {
    pipes: Pipes,
    protocol: Protocol,
    start: Instant,
    pub phase4: bool,
}

impl Engine {
    pub fn start(binary: &Path, work: &Path, mode: Mode) -> Result<Self, Error> {
        if mode == Mode::LibraryScan {
            return Err(Error::Incompatible);
        }
        let mut engine = Self {
            pipes: Pipes::spawn(binary, work, mode)?,
            protocol: Protocol::new(Duration::ZERO),
            start: Instant::now(),
            phase4: false,
        };
        loop {
            match engine.next()? {
                Route::Send(req) => engine.pipes.write(req.line)?,
                Route::Connected { phase4 } => {
                    engine.phase4 = phase4;
                    return Ok(engine);
                }
                _ => {}
            }
        }
    }

    fn next(&mut self) -> Result<Route, Error> {
        loop {
            self.protocol.check_deadlines(self.start.elapsed())?;
            match self.pipes.read(Duration::from_millis(50)) {
                Ok(line) => return self.protocol.receive(&line, self.start.elapsed()),
                Err(Error::Timeout) => continue,
                Err(err) => return Err(err),
            }
        }
    }

    pub fn request(
        &mut self,
        cmd: Command<'_>,
        mut event: impl FnMut(Value),
    ) -> Result<Value, Error> {
        let result = (|| {
            let req = self.protocol.request(cmd, self.start.elapsed())?;
            self.pipes.write(req.line)?;
            loop {
                match self.next()? {
                    Route::Reply { id, data } if id == req.id => return Ok(data),
                    Route::Rejected { .. } => return Err(Error::Rejected),
                    Route::Notification(data) => event(data),
                    Route::Ignored => {}
                    _ => return Err(Error::UnexpectedReply),
                }
            }
        })();
        if matches!(result,Err(e) if e!=Error::Rejected) {
            self.protocol.close();
            let _ = self.pipes.shutdown();
        }
        result
    }

    pub fn poll(&mut self) -> Result<Option<Value>, Error> {
        self.protocol.check_deadlines(self.start.elapsed())?;
        match self.pipes.read(Duration::ZERO) {
            Err(Error::Timeout) => Ok(None),
            Err(error) => Err(error),
            Ok(line) => match self.protocol.receive(&line, self.start.elapsed())? {
                Route::Notification(data) => Ok(Some(data)),
                Route::Ignored => Ok(None),
                _ => Err(Error::UnexpectedReply),
            },
        }
    }

    pub fn shutdown(mut self) -> Result<(), Error> {
        self.pipes.shutdown()
    }
}

/// A dedicated process owns the library walk. Returning an error from the
/// callback aborts the walk and cannot turn partial results into a completed scan.
pub fn library_scan(
    binary: &Path,
    work: &Path,
    roots: &[&str],
    extensions: &[&str],
    cover_dir: &str,
    mut event: impl FnMut(Value) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut pipes = Pipes::spawn(binary, work, Mode::LibraryScan)?;
    let request = json!({"cmd":"library_scan","id":1,"roots":roots,"extensions":extensions,
        "known":[],"cover_dir":cover_dir});
    pipes.write(format!("{request}\n"))?;
    loop {
        let line = pipes.read(Duration::from_secs(120))?;
        let data: Value = serde_json::from_slice(&line).map_err(|_| Error::Malformed)?;
        if data["event"] == "ready" && data["protocol_version"] == 1 {
            continue;
        }
        if data["id"] != 1 {
            return Err(Error::UnexpectedReply);
        }
        match data["event"].as_str() {
            Some("library_done") => return pipes.shutdown(),
            Some("error") => return Err(Error::Rejected),
            Some("library_total" | "library_file" | "library_dir") => event(data)?,
            _ => return Err(Error::UnexpectedReply),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_limits_and_eof() {
        assert_eq!(read_frame(&mut &b""[..]), Err(Error::Closed));
        assert_eq!(read_frame(&mut &b"partial"[..]), Err(Error::Malformed));
        assert_eq!(read_frame(&mut &b"{}\r\n"[..]).unwrap(), b"{}");
        assert_eq!(
            read_frame(&mut vec![0; MAX_LINE + 3].as_slice()),
            Err(Error::Malformed)
        );
    }
    #[test]
    fn crash_loop_has_a_hard_limit_and_stable_reset() {
        let mut budget = RestartBudget::default();
        for ms in [500, 1000, 2000, 4000, 8000] {
            assert_eq!(
                budget.after_crash(Duration::ZERO),
                Some(Duration::from_millis(ms))
            );
        }
        assert_eq!(budget.after_crash(Duration::ZERO), None);
        assert_eq!(
            budget.after_crash(Duration::from_secs(30)),
            Some(Duration::from_millis(500))
        );
    }
    #[test]
    fn missing_and_unverified_files_do_not_spawn() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(matches!(
            Engine::start(&root.join("missing-engine-fixture"), root, Mode::Playback),
            Err(Error::MissingBinary)
        ));
        assert!(matches!(
            Engine::start(&root.join("Cargo.toml"), root, Mode::Playback),
            Err(Error::Integrity)
        ));
    }
}
