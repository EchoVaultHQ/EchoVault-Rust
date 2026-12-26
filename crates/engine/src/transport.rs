use crate::{
    Command, Error,
    process::{Engine, Mode, RestartBudget},
};
use echovault_domain::*;
use echovault_providers::{Event, Operation, Transport};
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn classify(error: Error) -> PlaybackError {
    match error {
        Error::Timeout => PlaybackError::Timeout,
        Error::Rejected | Error::Incompatible => PlaybackError::Unsupported,
        Error::MissingBinary | Error::Integrity => PlaybackError::Unavailable,
        _ => PlaybackError::Crashed,
    }
}

#[derive(Default)]
struct Signals {
    quality: Quality,
    started: bool,
    dirty: bool,
    position: Option<Duration>,
    terminal: Option<Event>,
    seek: Option<Duration>,
}

impl Signals {
    fn receive(&mut self, data: Value) {
        match data["event"].as_str() {
            Some("output_info") => {
                self.quality.output_hz = data["sample_rate"]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|v| *v > 0);
                self.quality.output_bits = data["bit_depth"]
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok())
                    .filter(|v| *v > 0);
                self.quality.converting = data["converting"].as_bool();
                self.quality.engine_bit_perfect = data["bit_perfect"].as_bool();
                self.quality.exclusive = data["mode"].as_str().map(|mode| mode == "exclusive");
                self.quality.dop = data["dop"].as_bool();
                self.dirty = true;
            }
            Some("position") => {
                self.position = data["position_ms"].as_u64().map(Duration::from_millis)
            }
            Some("ended") => self.terminal = Some(Event::Ended),
            Some("error") => {
                self.terminal = Some(Event::Failed(match data["code"].as_str() {
                    Some("device_failed") => PlaybackError::DeviceLost,
                    Some("file_not_found") => PlaybackError::MissingFile,
                    Some("unsupported_format") => PlaybackError::Unsupported,
                    _ => PlaybackError::Crashed,
                }))
            }
            _ => {}
        }
    }

    fn take(&mut self) -> Option<Event> {
        if let Some(err @ Event::Failed(_)) = self.terminal {
            self.terminal = None;
            return Some(err);
        }
        if let Some(offset) = self.seek.take() {
            return Some(Event::Seeked(offset));
        }
        if self.position.is_some() && !self.started {
            self.started = true;
            self.dirty = false;
            return Some(Event::Playing(self.quality));
        }
        if let Some(event) = self.terminal.take() {
            return Some(event);
        }
        if self.dirty && self.started {
            self.dirty = false;
            return Some(Event::OutputChanged(self.quality));
        }
        self.position.take().map(Event::Position)
    }
}

fn apply(
    engine: &mut Engine,
    signals: &mut Signals,
    out: &Output,
    volume: u16,
    reconfigure: bool,
) -> Result<(), Error> {
    let bypass = out.bit_perfect || out.dop;
    if reconfigure || out.exclusive || out.native_device.is_some() {
        engine.request(Command::SetOutput(out), |v| signals.receive(v))?;
    }
    if !bypass {
        for cmd in [
            Command::Equalizer(out.eq_db),
            Command::ReplayGain(out.replay_gain),
            Command::SetVolume(volume),
        ] {
            engine.request(cmd, |v| signals.receive(v))?;
        }
    }
    signals.quality.processing_active =
        Some(!bypass && (out.eq_db != [0; 10] || out.replay_gain || volume != 10000));
    signals.dirty = true;
    Ok(())
}

/// Each native output lifetime has its own child and cannot emit into its successor.
pub struct NativeTransport<F> {
    binary: PathBuf,
    work: PathBuf,
    resolve: F,
    active: Option<(Engine, Session)>,
    settings: Output,
    volume: u16,
    signals: Signals,
    budget: RestartBudget,
    retry_at: Option<Instant>,
    began: Instant,
}

impl<F: Fn(u64) -> Option<PathBuf>> NativeTransport<F> {
    pub fn new(binary: PathBuf, work: PathBuf, resolve: F) -> Self {
        Self {
            binary,
            work,
            resolve,
            active: None,
            settings: Output::default(),
            volume: 5000,
            signals: Signals::default(),
            budget: RestartBudget::default(),
            retry_at: Some(Instant::now()),
            began: Instant::now(),
        }
    }

    fn backoff(&mut self) {
        self.retry_at = self
            .budget
            .after_crash(self.began.elapsed())
            .map(|delay| Instant::now() + delay);
    }
}

impl<F: Fn(u64) -> Option<PathBuf>> Transport for NativeTransport<F> {
    fn capabilities(&self) -> Capabilities {
        if !self.binary.is_file() {
            return Source::Local.initial();
        }
        if self.active.is_none() {
            return Capabilities::default();
        }
        Capabilities {
            playback: Capability::Verified,
            pause: Capability::Verified,
            seek: Capability::Verified,
            stop: Capability::Verified,
            queue_hint: Capability::Verified,
            device_selection: Capability::Verified,
            equalizer: Capability::Verified,
            normalization: Capability::Verified,
            exclusive: Capability::Verified,
            bit_perfect: Capability::Verified,
            dop: if self
                .active
                .as_ref()
                .is_some_and(|(engine, _)| engine.phase4)
            {
                Capability::Verified
            } else {
                Capability::Unknown
            },
            ..Default::default()
        }
    }

    fn volume(&mut self, level: u16) -> Result<(), PlaybackError> {
        if let Some((engine, _)) = &mut self.active {
            if self.settings.bit_perfect || self.settings.dop {
                return Err(PlaybackError::Unsupported);
            }
            engine
                .request(Command::SetVolume(level), |v| self.signals.receive(v))
                .map_err(classify)?;
        }
        self.signals.quality.processing_active =
            Some(self.settings.eq_db != [0; 10] || self.settings.replay_gain || level != 10000);
        self.signals.dirty = true;
        self.volume = level;
        Ok(())
    }

    fn configure(&mut self, out: &Output) -> Result<(), PlaybackError> {
        out.validate(Source::Local, self.capabilities())?;
        let (engine, _) = self.active.as_mut().ok_or(PlaybackError::Unavailable)?;
        // After a partial update the previous output can no longer be trusted.
        apply(engine, &mut self.signals, out, self.volume, true).map_err(|err| match err {
            Error::Rejected => PlaybackError::DeviceLost,
            other => classify(other),
        })?;
        self.settings = out.clone();
        Ok(())
    }

    fn start(&mut self, request: Start) -> Result<(), PlaybackError> {
        if self.active.is_some() {
            return Err(PlaybackError::StopUnconfirmed);
        }
        if self.retry_at.is_none_or(|at| Instant::now() < at) {
            return Err(PlaybackError::Unavailable);
        }
        let SourceId::Local { content } = request.source else {
            return Err(PlaybackError::Unsupported);
        };
        let path = (self.resolve)(content).ok_or(PlaybackError::MissingFile)?;
        if !path.is_file() {
            return Err(PlaybackError::MissingFile);
        }
        let path = path.to_str().ok_or(PlaybackError::Unsupported)?;
        self.began = Instant::now();
        self.signals = Signals::default();
        let result = (|| {
            let mut engine = Engine::start(&self.binary, &self.work, Mode::Playback)?;
            apply(
                &mut engine,
                &mut self.signals,
                &self.settings,
                self.volume,
                false,
            )?;
            engine.request(Command::Load(path), |v| self.signals.receive(v))?;
            if !request.offset.is_zero() {
                engine.request(Command::Seek(request.offset), |v| self.signals.receive(v))?;
            }
            engine.request(Command::Play, |v| self.signals.receive(v))?;
            self.active = Some((engine, request.session));
            Ok(())
        })();
        if matches!(
            result,
            Err(Error::Timeout | Error::Closed | Error::Io | Error::Malformed)
        ) {
            self.backoff();
        }
        result.map_err(classify)
    }

    fn poll_event(&mut self) -> Option<(Session, Event)> {
        let (engine, session) = self.active.as_mut()?;
        let session = *session;
        if let Some(event) = self.signals.take() {
            return Some((session, event));
        }
        match engine.poll() {
            Ok(Some(data)) => {
                self.signals.receive(data);
                self.signals.take().map(|event| (session, event))
            }
            Ok(None) => None,
            Err(error) => {
                self.active.take();
                self.backoff();
                Some((session, Event::Failed(classify(error))))
            }
        }
    }

    fn control(&mut self, session: Session, op: Operation) -> Result<(), PlaybackError> {
        let (engine, current) = self.active.as_mut().ok_or(PlaybackError::Unavailable)?;
        if current.occurrence != session.occurrence || current.generation.0 >= session.generation.0
        {
            return Err(PlaybackError::Unavailable);
        }
        let cmd = match op {
            Operation::Pause => Command::Pause,
            Operation::Resume => Command::Play,
            Operation::Seek(d) => Command::Seek(d),
        };
        engine
            .request(cmd, |v| self.signals.receive(v))
            .map_err(classify)?;
        self.signals.position = None;
        if op == Operation::Resume {
            self.signals.started = false;
        }
        if let Operation::Seek(d) = op {
            self.signals.seek = Some(d);
        }
        *current = session;
        Ok(())
    }

    fn stop(&mut self, session: Session) -> Result<(), PlaybackError> {
        if self.active.as_ref().is_some_and(|(_, s)| *s != session) {
            return Err(PlaybackError::StopUnconfirmed);
        }
        if let Some((mut engine, _)) = self.active.take() {
            // Wait for process exit even when the engine did not acknowledge stop.
            let _ = engine.request(Command::Stop, |_| {});
            engine
                .shutdown()
                .map_err(|_| PlaybackError::StopUnconfirmed)?;
        }
        Ok(())
    }
}
