use super::*;
use std::cell::Cell;

#[derive(Default)]
pub struct FakeClock(pub Cell<Duration>);
impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.0.get()
    }
}

pub struct FakeTransport {
    pub provider: Source,
    pub failure: Option<PlaybackError>,
    pub refuse_stop: bool,
    pub active: Option<Session>,
    pub starts: Vec<Start>,
    pub controls: Vec<Operation>,
}

impl FakeTransport {
    pub fn new(provider: Source) -> Self {
        Self {
            provider,
            failure: None,
            refuse_stop: false,
            active: None,
            starts: Vec::new(),
            controls: Vec::new(),
        }
    }
    pub fn emit(&self, event: Event) -> (Session, Event) {
        (self.active.expect("fixture needs active session"), event)
    }
}

impl Transport for FakeTransport {
    fn volume(&mut self, _: u16) -> Result<(), PlaybackError> {
        Ok(())
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            playback: Capability::Simulated,
            seek: Capability::Simulated,
            pause: Capability::Simulated,
            stop: Capability::Simulated,
            ..Default::default()
        }
    }
    fn start(&mut self, request: Start) -> Result<(), PlaybackError> {
        if request.source.provider() != self.provider {
            return Err(PlaybackError::Unsupported);
        }
        if self.active.is_some() {
            return Err(PlaybackError::StopUnconfirmed);
        }
        if let Some(error) = self.failure {
            return Err(error);
        }
        self.active = Some(request.session);
        self.starts.push(request);
        Ok(())
    }
    fn control(&mut self, session: Session, op: Operation) -> Result<(), PlaybackError> {
        let active = self.active.ok_or(PlaybackError::Unavailable)?;
        if active.occurrence != session.occurrence || active.generation.0 >= session.generation.0 {
            return Err(PlaybackError::Unavailable);
        }
        self.active = Some(session);
        self.controls.push(op);
        Ok(())
    }
    fn stop(&mut self, session: Session) -> Result<(), PlaybackError> {
        if self.refuse_stop || self.active != Some(session) {
            return Err(PlaybackError::StopUnconfirmed);
        }
        self.active = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deterministic_transports_never_claim_real_audio() {
        let clock = FakeClock::default();
        clock.0.set(Duration::from_secs(3));
        for source in [
            SourceId::Local { content: 1 },
            SourceId::Catalog {
                storefront: "jp".into(),
                song: "x".into(),
            },
        ] {
            let mut fake = FakeTransport::new(source.provider());
            let session = Session {
                occurrence: QueueEntryId(3),
                generation: Generation(1),
            };
            let request = Start {
                session,
                source,
                offset: clock.now(),
            };
            for err in [
                PlaybackError::Unavailable,
                PlaybackError::Offline,
                PlaybackError::Expired,
                PlaybackError::Unsupported,
            ] {
                fake.failure = Some(err);
                assert_eq!(fake.start(request.clone()), Err(err));
                assert!(fake.active.is_none());
            }
            fake.failure = None;
            fake.start(request).unwrap();
            assert_eq!(fake.emit(Event::Buffering), (session, Event::Buffering));
            assert_eq!(fake.emit(Event::Failed(PlaybackError::Crashed)).0, session);
            assert_eq!(fake.capabilities().playback, Capability::Simulated);
            fake.stop(session).unwrap();
        }
    }
}
