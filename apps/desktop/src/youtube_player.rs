//! The playback worker owns ordering. Only the GUI thread owns the embedded player.
use super::*;
use echovault_domain::{Capabilities, PlaybackError, Session, SourceId, Start};
use echovault_providers::{Event, Transport};
use std::{
    cell::Cell,
    rc::Rc,
    sync::mpsc::{self, Receiver, SyncSender},
    time::Instant,
};

pub enum Request {
    Open(Start, u16),
    Control(Session, Operation),
    Volume(u16),
    Close(SyncSender<()>),
}
pub struct Bridge {
    pub requests: Receiver<Request>,
    events: SyncSender<(Session, Event)>,
}
impl Bridge {
    pub fn disconnect(&mut self) {
        self.requests = mpsc::sync_channel(1).1;
    }
}
struct Renderer {
    send: SyncSender<Request>,
    receive: Receiver<(Session, Event)>,
    volume: u16,
    session: Option<Session>,
}
pub fn pair() -> (impl Transport + Send, Bridge) {
    let (send, requests) = mpsc::sync_channel(32);
    let (events, receive) = mpsc::sync_channel(64);
    (
        Renderer {
            send,
            receive,
            volume: 5000,
            session: None,
        },
        Bridge { requests, events },
    )
}
impl Renderer {
    fn send(&self, msg: Request) -> Result<(), PlaybackError> {
        self.send
            .try_send(msg)
            .map_err(|_| PlaybackError::Unavailable)
    }
}
impl Transport for Renderer {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    fn start(&mut self, req: Start) -> Result<(), PlaybackError> {
        if self.session.is_some() {
            return Err(PlaybackError::StopUnconfirmed);
        }
        if !matches!(req.source, SourceId::YouTube { .. }) {
            return Err(PlaybackError::Unsupported);
        }
        req.source.check_scope(&Default::default())?;
        let id = req.session;
        self.send(Request::Open(req, self.volume))?;
        self.session = Some(id);
        Ok(())
    }
    fn poll_event(&mut self) -> Option<(Session, Event)> {
        self.receive.try_recv().ok()
    }
    fn control(&mut self, id: Session, op: Operation) -> Result<(), PlaybackError> {
        if !self
            .session
            .is_some_and(|s| s.occurrence == id.occurrence && s.generation.0 < id.generation.0)
        {
            return Err(PlaybackError::Unavailable);
        }
        self.send(Request::Control(id, op))?;
        self.session = Some(id);
        Ok(())
    }
    fn volume(&mut self, value: u16) -> Result<(), PlaybackError> {
        self.volume = value.min(10000);
        if self.session.is_some() {
            self.send(Request::Volume(self.volume))?
        }
        Ok(())
    }
    fn stop(&mut self, id: Session) -> Result<(), PlaybackError> {
        if self.session != Some(id) {
            return Err(PlaybackError::StopUnconfirmed);
        }
        let (ack, release) = mpsc::sync_channel(1);
        self.send(Request::Close(ack))?;
        release
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| PlaybackError::StopUnconfirmed)?;
        self.session = None;
        Ok(())
    }
}

#[derive(Default)]
pub struct Screen {
    view: Option<embed::View>,
    session: Option<Session>,
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    ready: bool,
    started: Option<Instant>,
    sequence: u32,
    pending: Option<Operation>,
    level: u16,
    pub duration: f64,
    last: Option<i32>,
    probe: bool,
}
impl Screen {
    pub fn active(&self) -> bool {
        self.view.is_some()
    }
    pub fn surface(&self) -> Div {
        let area = self.area.clone();
        row()
            .w_full()
            .flex_none()
            .justify_center()
            .h(px(204.))
            .child(
                canvas(|_, _, _| (), move |bounds, _, _, _| area.set(Some(bounds)))
                    .w(px(362.))
                    .max_w_full()
                    .h_full(),
            )
    }
    fn command(&self, code: u8, value: f64) -> bool {
        self.view
            .as_ref()
            .is_some_and(|v| v.control(self.sequence, code, value))
    }
    fn send_op(&mut self, op: Operation) -> bool {
        self.sequence = self.sequence.wrapping_add(1);
        self.last = None;
        self.pending = Some(op);
        match op {
            Operation::Pause => self.command(1, 0.),
            Operation::Resume => self.command(2, 0.),
            Operation::Seek(at) => self.command(3, at.as_secs_f64()),
        }
    }
    fn sample(&mut self, msg: &str) -> Option<Event> {
        let mut fields = msg.split(':');
        let seq = fields.next()?.parse::<u32>().ok()?;
        if seq != self.sequence {
            return None;
        }
        let state = fields.next()?.parse::<i32>().ok()?;
        let position = Duration::from_millis(fields.next()?.parse::<u64>().ok()?);
        let total = fields.next()?.parse::<u64>().ok()?;
        if fields.next().is_some() || total > 604800000 || position.as_secs() > 604800 {
            return None;
        }
        if total > 0 {
            self.duration = total as f64 / 1000.;
        }
        match self.pending {
            Some(Operation::Pause) if state != 2 => return None,
            Some(Operation::Resume) if state != 1 && state != 0 => return None,
            Some(Operation::Seek(_)) if matches!(state, 1 | 2) => {
                self.pending = None;
                return Some(Event::Seeked(position));
            }
            _ => {}
        }
        if matches!(state, 1 | 2) {
            self.pending = None
        }
        if self.last == Some(state) {
            return (state == 1).then_some(Event::Position(position));
        }
        self.last = Some(state);
        match state {
            0 => Some(Event::Ended),
            1 => Some(Event::Playing(Default::default())),
            2 => Some(Event::Paused),
            3 => Some(Event::Buffering),
            _ => None,
        }
    }
}
impl Shell {
    pub fn probe_youtube(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.yt_screen.probe = true;
        self.yt_screen.started = Some(Instant::now());
        self.yt_screen.view = embed::open(w, &self.player.index_path(), None, 0);
        cx.notify();
    }
    pub fn youtube_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        while let Ok(req) = self.player.youtube.requests.try_recv() {
            match req {
                Request::Close(ack) => {
                    self.yt_screen = Screen::default();
                    let _ = ack.send(());
                    cx.notify();
                }
                Request::Open(start, level) => {
                    if self.mini {
                        self.toggle_mini(w);
                    }
                    if self.page == Page::Immersive {
                        self.act(Intent::Back, w);
                    }
                    let view = embed::open(w, &self.player.index_path(), Some(&start), level);
                    self.yt_screen = Screen {
                        session: Some(start.session),
                        level,
                        view,
                        started: Some(Instant::now()),
                        ..Default::default()
                    };
                    cx.notify();
                }
                Request::Control(id, op) => {
                    let screen = &mut self.yt_screen;
                    screen.session = Some(id);
                    if !screen.ready {
                        screen.pending = Some(op)
                    } else if !screen.send_op(op) {
                        screen.view = None
                    }
                }
                Request::Volume(level) => {
                    let screen = &mut self.yt_screen;
                    screen.level = level;
                    if screen.ready && !screen.command(4, f64::from(level) / 100.) {
                        screen.view = None;
                    }
                }
            }
        }
        let screen = &mut self.yt_screen;
        let Some(started) = screen.started else {
            return;
        };
        let mut failed =
            screen.view.is_none() || (!screen.ready && started.elapsed() > Duration::from_secs(25));
        if let Some(bounds) = screen.area.get()
            && let Some(view) = &screen.view
            && !view.place(bounds)
        {
            failed = true
        }
        while let Some(msg) = screen.view.as_ref().and_then(|v| v.message()) {
            let event = match msg.as_str() {
                "ready" if screen.probe => {
                    screen.sequence = 97;
                    if !screen.command(4, 0.) {
                        failed = true;
                    }
                    None
                }
                msg if screen.probe && msg.starts_with("97:") => {
                    SIGN_IN_CHECK_PASSED.store(true, std::sync::atomic::Ordering::Relaxed);
                    println!(
                        "PASS YouTube IFrame API ready and Rust control round trip in WebView2 without a video"
                    );
                    cx.quit();
                    return;
                }
                "error" => {
                    failed = true;
                    break;
                }
                "blocked" => {
                    screen.pending = None;
                    Some(Event::Paused)
                }
                "ready" if !screen.ready => {
                    screen.ready = true;
                    let op = screen.pending.take().unwrap_or(Operation::Resume);
                    if !screen.command(4, f64::from(screen.level) / 100.) || !screen.send_op(op) {
                        failed = true;
                    }
                    Some(Event::Buffering)
                }
                _ => screen.sample(&msg),
            };
            if let (Some(id), Some(event)) = (screen.session, event) {
                let _ = self.player.youtube.events.try_send((id, event));
            }
        }
        if failed {
            if screen.probe {
                eprintln!("YouTube player startup failed");
                cx.quit();
                return;
            }
            if let Some(id) = screen.session
                && self
                    .player
                    .youtube
                    .events
                    .try_send((id, Event::Failed(PlaybackError::Unavailable)))
                    .is_ok()
            {
                screen.started = None;
            }
        }
    }
}

#[cfg(not(all(windows, musickit_login)))]
mod embed {
    use super::*;
    pub struct View;
    pub fn open(_: &Window, _: &std::path::Path, _: Option<&Start>, _: u16) -> Option<View> {
        None
    }
    impl View {
        pub fn control(&self, _: u32, _: u8, _: f64) -> bool {
            false
        }
        pub fn message(&self) -> Option<String> {
            None
        }
        pub fn place(&self, _: Bounds<Pixels>) -> bool {
            false
        }
    }
}

#[cfg(all(windows, musickit_login))]
mod embed;

#[cfg(test)]
mod tests {
    use super::{Duration, Event, Operation, Request, Screen, Session, SourceId, Start, pair};
    use echovault_domain::{Generation, QueueEntryId};
    use echovault_providers::Transport;
    #[test]
    fn reports_reject_stale_controls_and_deduplicate_terminal_events() {
        let mut s = Screen {
            sequence: 5,
            pending: Some(Operation::Resume),
            ..Default::default()
        };
        assert_eq!(s.sample("4:1:10:120000"), None);
        assert_eq!(s.sample("5:2:10:120000"), None);
        assert_eq!(
            s.sample("5:1:10:120000"),
            Some(Event::Playing(Default::default()))
        );
        assert_eq!(s.duration, 120.);
        assert_eq!(
            s.sample("5:1:2000:120000"),
            Some(Event::Position(Duration::from_secs(2)))
        );
        s.pending = Some(Operation::Seek(Duration::from_secs(10)));
        assert_eq!(
            s.sample("5:1:10000:120000"),
            Some(Event::Seeked(Duration::from_secs(10)))
        );
        assert_eq!(s.sample("5:2:10000:120000"), Some(Event::Paused));
        assert_eq!(s.sample("5:0:120000:120000"), Some(Event::Ended));
        assert_eq!(s.sample("5:0:120000:120000"), None);
    }
    #[test]
    fn stop_requires_release_and_invalid_sources_never_reach_webview() {
        let (mut transport, bridge) = pair();
        let session = Session {
            occurrence: QueueEntryId(10),
            generation: Generation(1),
        };
        let start = |id: &str| Start {
            session,
            source: SourceId::YouTube { video: id.into() },
            offset: Duration::ZERO,
        };
        assert!(transport.start(start("not-a-url/&")).is_err());
        assert!(bridge.requests.try_recv().is_err());
        transport.start(start("fixture-001")).unwrap();
        assert!(matches!(
            bridge.requests.try_recv(),
            Ok(Request::Open(_, 5000))
        ));
        let task = std::thread::spawn(move || transport.stop(session));
        let Request::Close(ack) = bridge
            .requests
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
        else {
            panic!()
        };
        assert!(!task.is_finished());
        ack.send(()).unwrap();
        assert_eq!(task.join().unwrap(), Ok(()));
    }
}
