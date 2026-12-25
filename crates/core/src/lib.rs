#![forbid(unsafe_code)]

use echovault_domain::*;
use echovault_providers::{Clock, Event, Operation, Search, Transport};
use std::{
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Phase {
    Stopped,
    Resolving,
    Buffering,
    Playing,
    Paused,
    Seeking,
    Failed(PlaybackError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub revision: u64,
    pub entry: Option<Entry>,
    pub session: Option<Session>,
    pub phase: Phase,
    pub position: Position,
    pub quality: Quality,
    pub capabilities: Capabilities,
}

impl Snapshot {
    pub fn position_at(&self, now: Duration) -> Duration {
        self.position.at(now, self.phase == Phase::Playing)
    }
}

#[derive(Debug, Clone)]
pub enum Command {
    Play(Entry),
    Enqueue(Entry),
    Next,
    Stop,
    Control(Operation),
    Account(Account),
    Report(Session, Event),
}

pub type Port = SyncSender<Command>;

/// The owner runs on one executor. GUI callers use try_send. Terminal event
/// producers use send from worker threads. Never block an audio callback.
pub struct Player<C, L, A> {
    inbox: Receiver<Command>,
    clock: C,
    local: L,
    apple: A,
    account: Account,
    search: Search,
    upcoming: std::collections::VecDeque<Entry>,
    generation: u64,
    output: Option<(Source, Session)>,
    paused: bool,
    state: Snapshot,
}

impl<C: Clock, L: Transport, A: Transport> Player<C, L, A> {
    pub fn new(clock: C, local: L, apple: A) -> (Port, Self) {
        let (tx, inbox) = mpsc::sync_channel(32);
        let state = Snapshot {
            revision: 0,
            entry: None,
            session: None,
            phase: Phase::Stopped,
            position: Position {
                elapsed: Duration::ZERO,
                confirmed_at: clock.now(),
            },
            quality: Quality::default(),
            capabilities: Capabilities::default(),
        };
        (
            tx,
            Self {
                clock,
                local,
                apple,
                inbox,
                state,
                account: Account::SignedOut,
                search: Search::default(),
                upcoming: Default::default(),
                generation: 0,
                output: None,
                paused: false,
            },
        )
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.state
    }

    pub fn begin_search(&mut self, source: Source) -> Generation {
        self.search.begin(source, self.account.clone())
    }

    pub fn accepts(&self, page: &echovault_providers::Page) -> bool {
        self.search.accepts(page, &self.account)
    }

    pub fn drain(&mut self) {
        // Bound one executor turn even if producers continuously refill the inbox.
        for _ in 0..32 {
            let Ok(command) = self.inbox.try_recv() else {
                break;
            };
            self.process(command);
        }
        for _ in 0..32 {
            let Some((source, _)) = self.output else {
                break;
            };
            let Some((session, event)) = self.renderer(source).poll_event() else {
                break;
            };
            self.process(Command::Report(session, event));
        }
    }

    fn process(&mut self, command: Command) {
        match command {
            Command::Play(entry) => {
                if self.switch(Some(entry)) {
                    self.upcoming.clear();
                }
            }
            Command::Enqueue(entry) => self.upcoming.push_back(entry),
            Command::Next => self.advance(),
            Command::Stop => {
                self.switch(None);
            }
            Command::Control(op) => self.control(op),
            Command::Account(account) => {
                self.search.cancel();
                self.account = account;
                if self
                    .state
                    .entry
                    .as_ref()
                    .is_some_and(|e| e.source.provider() == Source::AppleMusic)
                {
                    self.switch(None);
                    self.state.capabilities.invalidate_session();
                }
            }
            Command::Report(session, event) => {
                if self.state.session != Some(session) {
                    return;
                }
                self.report(event);
            }
        }
        self.state.revision += 1;
    }

    fn renderer(&mut self, source: Source) -> &mut dyn Transport {
        match source {
            Source::Local => &mut self.local,
            Source::AppleMusic => &mut self.apple,
        }
    }

    fn session(&mut self, occurrence: QueueEntryId) -> Session {
        self.generation += 1;
        Session {
            occurrence,
            generation: Generation(self.generation),
        }
    }

    fn anchor(&mut self, elapsed: Duration) {
        self.state.position = Position {
            elapsed,
            confirmed_at: self.clock.now(),
        };
    }

    fn release(&mut self) -> bool {
        self.state.session = None;
        if let Some((provider, session)) = self.output {
            if self.renderer(provider).stop(session).is_err() {
                self.state.phase = Phase::Failed(PlaybackError::StopUnconfirmed);
                return false;
            }
            self.output = None;
        }
        true
    }

    fn fail(&mut self, error: PlaybackError) {
        if self.release() {
            self.state.phase = Phase::Failed(error);
        }
    }

    fn advance(&mut self) {
        if self.switch(self.upcoming.front().cloned()) {
            self.upcoming.pop_front();
        }
    }

    fn switch(&mut self, entry: Option<Entry>) -> bool {
        self.search.cancel();
        if !self.release() {
            return false;
        }
        self.paused = false;
        self.state.quality = Quality::default();
        self.state.capabilities = Capabilities::default();
        self.state.entry = entry.clone();
        self.anchor(Duration::ZERO);
        let Some(entry) = entry else {
            self.state.phase = Phase::Stopped;
            return true;
        };
        let provider = entry.source.provider();
        self.state.capabilities = self.renderer(provider).capabilities();
        if let Err(error) = entry.source.check_scope(&self.account) {
            self.fail(error);
            return true;
        }
        let session = self.session(entry.occurrence);
        let request = Start {
            session,
            source: entry.source,
            offset: Duration::ZERO,
        };
        match self.renderer(provider).start(request) {
            Ok(()) => {
                self.state.capabilities = self.renderer(provider).capabilities();
                self.output = Some((provider, session));
                self.state.session = Some(session);
                self.state.phase = Phase::Resolving;
            }
            Err(error) => self.fail(error),
        }
        true
    }

    fn control(&mut self, op: Operation) {
        let Some((source, active)) = self.output else {
            return;
        };
        if self.state.session.is_none() {
            return;
        }
        match (op, self.state.phase) {
            (Operation::Pause, Phase::Playing | Phase::Buffering)
            | (Operation::Resume, Phase::Paused)
            | (Operation::Seek(_), Phase::Playing | Phase::Paused | Phase::Seeking) => {}
            _ => return,
        }
        let session = self.session(active.occurrence);
        let position = self.state.position_at(self.clock.now());
        if let Err(error) = self.renderer(source).control(session, op) {
            self.fail(error);
            return;
        }
        self.output = Some((source, session));
        self.state.session = Some(session);
        self.anchor(position);
        self.state.phase = match op {
            Operation::Pause => {
                self.paused = true;
                Phase::Paused
            }
            Operation::Resume => {
                self.paused = false;
                Phase::Buffering
            }
            Operation::Seek(_) => Phase::Seeking,
        };
    }

    fn report(&mut self, event: Event) {
        match event {
            Event::Failed(error) => self.fail(error),
            Event::Ended if self.state.phase == Phase::Playing => self.advance(),
            Event::Buffering if !self.paused && self.state.phase != Phase::Seeking => {
                self.anchor(self.state.position_at(self.clock.now()));
                self.state.phase = Phase::Buffering;
            }
            Event::Playing(quality)
                if matches!(self.state.phase, Phase::Resolving | Phase::Buffering) =>
            {
                self.anchor(self.state.position.elapsed);
                self.state.phase = Phase::Playing;
                self.state.quality = quality;
            }
            Event::Position(pos) if self.state.phase == Phase::Playing => self.anchor(pos),
            Event::Seeked(pos) if self.state.phase == Phase::Seeking => {
                self.anchor(pos);
                self.state.phase = if self.paused {
                    Phase::Paused
                } else {
                    Phase::Playing
                };
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
