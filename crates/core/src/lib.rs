#![forbid(unsafe_code)]

use std::sync::{Arc, RwLock};
mod queue;
mod session;
use echovault_domain::*;
use echovault_providers::{Clock, Event, Operation, Search, Transport};
pub use queue::{Queue, Repeat};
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
    pub queue: Arc<Queue>,
    pub volume: u16, // ten-thousandths of full scale
    pub entry: Option<Entry>,
    pub session: Option<Session>,
    pub phase: Phase,
    pub position: Position,
    pub quality: Quality,
    pub local_output: Output,
    pub control_error: Option<PlaybackError>,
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
    PlayQueue(Arc<Queue>),
    Select(QueueEntryId),
    SeekCurrent(Session, Duration),
    Enqueue(Entry),
    PlayNext(Entry),
    Previous,
    Remove(QueueEntryId),
    ClearQueue,
    Repeat(Repeat),
    Shuffle(Option<u64>),
    Pin(QueueEntryId, SourceId),
    UndoPin,
    Volume(u16),
    Configure(Output),
    Suspend,
    Recover,
    Next,
    Stop,
    Control(Operation),
    Account(Account),
    Report(Session, Event),
}

pub type Port = SyncSender<Command>;

/// Full and mini views read the same immutable revision, independent of render cadence.
#[derive(Clone)]
pub struct PlaybackView(Arc<RwLock<Arc<Snapshot>>>);
impl PlaybackView {
    pub fn latest(&self) -> Arc<Snapshot> {
        self.0.read().expect("snapshot lock").clone()
    }
}

/// The owner runs on one executor. GUI callers use try_send. Terminal event
/// producers use send from worker threads. Never block an audio callback.
pub struct Player<C, L, A> {
    inbox: Receiver<Command>,
    clock: C,
    local: L,
    apple: A,
    youtube: Option<Box<dyn Transport + Send>>,
    account: Account,
    search: Search,

    generation: u64,
    scrobbled: bool,
    pending_start: bool,
    output: Option<(Source, Session)>,
    paused: bool,
    state: Snapshot,
    view: PlaybackView,
}

impl<C: Clock, L: Transport, A: Transport> Player<C, L, A> {
    pub fn new(clock: C, local: L, apple: A) -> (Port, Self) {
        let (tx, inbox) = mpsc::sync_channel(32);
        let state = Snapshot {
            revision: 0,
            queue: Arc::default(),
            volume: 5000,
            entry: None,
            session: None,
            phase: Phase::Stopped,
            position: Position {
                elapsed: Duration::ZERO,
                confirmed_at: clock.now(),
            },
            quality: Quality::default(),
            local_output: Output::default(),
            control_error: None,
            capabilities: Capabilities::default(),
        };
        (
            tx,
            Self {
                clock,
                local,
                apple,
                youtube: None,
                inbox,
                view: PlaybackView(Arc::new(RwLock::new(Arc::new(state.clone())))),
                state,
                account: Account::SignedOut,
                search: Search::default(),

                generation: 0,
                scrobbled: false,
                pending_start: false,
                output: None,
                paused: false,
            },
        )
    }

    /// Play history counts actual starts and repeat-one, never seek or resume generations.
    pub fn take_started(&mut self) -> Option<&Entry> {
        if self.pending_start && self.state.phase == Phase::Playing {
            self.pending_start = false;
            self.state.entry.as_ref()
        } else {
            None
        }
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

    pub fn view(&self) -> PlaybackView {
        self.view.clone()
    }

    fn publish(&self) {
        let latest = Arc::new(self.state.clone());
        *self.view.0.write().expect("snapshot lock") = latest;
    }

    pub fn drain(&mut self) {
        let before = self.state.revision;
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
        if self.state.revision != before {
            self.publish();
        }
    }

    fn process(&mut self, command: Command) {
        match command {
            Command::Play(entry) => self.replace(entry),
            Command::PlayQueue(queue) => {
                if let Some(entry) = queue.selected()
                    && self.switch(Some(entry.clone()))
                {
                    self.state.queue = queue;
                }
            }
            Command::Select(id) => {
                if let Some(index) = self.state.queue.index(id) {
                    self.select(index);
                }
            }
            Command::Enqueue(entry) => self.insert(entry, false),
            Command::PlayNext(entry) => self.insert(entry, true),
            Command::Next => self.advance(false),
            Command::Previous => {
                if let Some(i) = self.state.queue.cursor.and_then(|i| i.checked_sub(1)) {
                    self.select(i);
                }
            }
            Command::Repeat(mode) => Arc::make_mut(&mut self.state.queue).repeat = mode,
            Command::Shuffle(seed) => Arc::make_mut(&mut self.state.queue).shuffle(seed),
            Command::Volume(value) => {
                let value = value.min(10000);
                let result = match self.output {
                    Some((provider, _)) => self.renderer(provider).volume(value),
                    None => Ok(()),
                };
                self.state.control_error = result.err();
                if result.is_ok() {
                    self.state.volume = value;
                }
            }
            Command::Configure(settings) => {
                let result = match self.output {
                    Some((Source::Local, _)) => settings
                        .validate(Source::Local, self.state.capabilities)
                        .and_then(|_| self.local.configure(&settings)),
                    _ => Err(PlaybackError::Unsupported),
                };
                self.state.control_error = result.err();
                match result {
                    Ok(()) => self.state.local_output = settings,
                    Err(err) if err != PlaybackError::Unsupported => self.fail(err),
                    _ => {}
                }
            }
            Command::Suspend => {
                if self.output.is_some() && self.release() {
                    self.paused = true;
                    self.state.phase = Phase::Paused;
                }
            }
            Command::Recover => {
                if matches!(self.state.phase, Phase::Failed(_)) {
                    self.start_at(self.state.entry.clone(), self.state.position.elapsed, true);
                }
            }
            Command::Remove(id) => self.remove(id),
            // Keep the active output playing independently until the next selection.
            Command::ClearQueue => {
                let mut empty = Queue::default();
                empty.repeat = self.state.queue.repeat;
                self.state.queue = Arc::new(empty);
            }
            Command::Pin(id, source) => {
                let mut queue = (*self.state.queue).clone();
                queue.pin(id, source);
                self.update_pin(queue);
            }
            Command::UndoPin => {
                let mut queue = (*self.state.queue).clone();
                if queue.undo().is_some() {
                    self.update_pin(queue);
                }
            }
            Command::Stop => {
                self.switch(None);
            }
            Command::SeekCurrent(session, offset) => {
                if Some(session) == self.state.session {
                    self.control(Operation::Seek(offset));
                }
            }
            Command::Control(op) => self.control(op),
            Command::Account(account) => {
                self.search.cancel();
                self.account = account;
                if self.output.is_some()
                    && self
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

    pub fn with_youtube(mut self, transport: impl Transport + Send + 'static) -> Self {
        self.youtube = Some(Box::new(transport));
        self
    }

    fn renderer(&mut self, source: Source) -> &mut dyn Transport {
        match source {
            Source::Local => &mut self.local,
            Source::YouTube => self.youtube.as_deref_mut().expect("checked at start"),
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
            self.state.quality = Quality::default();
            self.state.capabilities = Capabilities::default();
        }
        true
    }

    fn fail(&mut self, error: PlaybackError) {
        if self.release() {
            self.state.phase = Phase::Failed(error);
        }
    }

    fn replace(&mut self, entry: Entry) {
        if self.switch(Some(entry.clone())) {
            let repeat = self.state.queue.repeat;
            let mut queue = Queue::default();
            queue.repeat = repeat;
            queue.insert(entry, false);
            queue.cursor = Some(0);
            self.state.queue = Arc::new(queue);
        }
    }
    fn insert(&mut self, entry: Entry, next: bool) {
        if self.state.entry.is_none()
            && self.state.queue.items.is_empty()
            && entry.source.provider() == Source::Local
        {
            self.replace(entry);
        } else {
            Arc::make_mut(&mut self.state.queue).insert(entry, next);
        }
    }
    fn select(&mut self, i: usize) {
        let entry = self.state.queue.items[i].clone();
        if self.switch(Some(entry)) {
            Arc::make_mut(&mut self.state.queue).cursor = Some(i);
        }
    }
    fn remove(&mut self, id: QueueEntryId) {
        let Some(i) = self.state.queue.index(id) else {
            return;
        };
        if self.state.queue.cursor == Some(i) && self.state.entry.is_some() {
            let replacement = self.state.queue.items.get(i + 1).cloned();
            if !self.edit_selection(replacement, false) {
                return;
            }
            Arc::make_mut(&mut self.state.queue).remove(i);
            if self.state.entry.is_some() {
                Arc::make_mut(&mut self.state.queue).cursor = Some(i);
            }
        } else {
            Arc::make_mut(&mut self.state.queue).remove(i);
        }
    }
    fn edit_selection(&mut self, entry: Option<Entry>, same_occurrence: bool) -> bool {
        let offset = if same_occurrence {
            self.state.position.elapsed
        } else {
            Duration::ZERO
        };
        if self.state.phase != Phase::Paused || entry.is_none() {
            return self.start_at(entry, offset, same_occurrence);
        }
        self.search.cancel();
        if !self.release() {
            return false;
        }
        self.state.entry = entry;
        self.state.quality = Quality::default();
        self.state.capabilities = Capabilities::default();
        self.anchor(offset);
        if !same_occurrence {
            self.scrobbled = false;
        }
        true
    }

    fn update_pin(&mut self, queue: Queue) {
        if self.state.entry.is_some()
            && queue.selected().is_some()
            && self.state.entry.as_ref() != queue.selected()
            && !self.edit_selection(queue.selected().cloned(), true)
        {
            return;
        }
        self.state.queue = Arc::new(queue);
    }
    fn advance(&mut self, natural: bool) {
        if self.state.queue.cursor.is_none() && !self.state.queue.items.is_empty() {
            self.select(0);
        } else if let Some(i) = self.state.queue.next(natural) {
            self.select(i);
        } else if natural {
            self.switch(None);
        }
    }

    fn switch(&mut self, entry: Option<Entry>) -> bool {
        self.start_at(entry, Duration::ZERO, false)
    }

    fn start_at(&mut self, entry: Option<Entry>, offset: Duration, resuming: bool) -> bool {
        self.search.cancel();
        if !self.release() {
            return false;
        }
        if !resuming {
            self.pending_start = entry.is_some();
            self.scrobbled = false;
        }
        self.paused = false;
        self.state.control_error = None;
        self.state.quality = Quality::default();
        self.state.capabilities = Capabilities::default();
        self.state.entry = entry.clone();
        self.anchor(offset);
        let Some(entry) = entry else {
            self.state.phase = Phase::Stopped;
            return true;
        };
        let provider = entry.source.provider();
        if provider == Source::YouTube && self.youtube.is_none() {
            self.fail(PlaybackError::Unsupported);
            return true;
        }
        self.state.capabilities = self.renderer(provider).capabilities();
        if let Err(error) = entry.source.check_scope(&self.account) {
            self.fail(error);
            return true;
        }
        if provider != Source::AppleMusic {
            let volume = self.state.volume;
            let _ = self.renderer(provider).volume(volume);
        }
        let session = self.session(entry.occurrence);
        let request = Start {
            session,
            source: entry.source,
            offset,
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
        if self.output.is_none() && self.state.phase == Phase::Paused && op == Operation::Resume {
            self.start_at(self.state.entry.clone(), self.state.position.elapsed, true);
            return;
        }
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
            Event::Paused
                if self
                    .output
                    .is_some_and(|(source, _)| source == Source::YouTube) =>
            {
                self.anchor(self.state.position_at(self.clock.now()));
                self.paused = true;
                self.state.phase = Phase::Paused;
            }
            Event::OutputChanged(quality) => self.state.quality = quality,
            Event::Ended if self.state.phase == Phase::Playing => self.advance(true),
            Event::Buffering if !self.paused && self.state.phase != Phase::Seeking => {
                self.anchor(self.state.position_at(self.clock.now()));
                self.state.phase = Phase::Buffering;
            }
            Event::Playing(quality)
                if matches!(self.state.phase, Phase::Resolving | Phase::Buffering)
                    || (self.state.phase == Phase::Paused
                        && self
                            .output
                            .is_some_and(|(source, _)| source == Source::YouTube)) =>
            {
                self.paused = false;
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
