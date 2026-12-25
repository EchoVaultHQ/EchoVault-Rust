use super::*;
use Command::*;
use Operation::*;
use echovault_providers::{
    Page,
    fixtures::{FakeClock, FakeTransport},
};
type Fixture = Player<FakeClock, FakeTransport, FakeTransport>;

fn setup() -> (Port, Fixture) {
    Player::new(
        FakeClock::default(),
        FakeTransport::new(Source::Local),
        FakeTransport::new(Source::AppleMusic),
    )
}
fn entry(n: u64) -> Entry {
    Entry {
        occurrence: QueueEntryId(n),
        recording: RecordingId(1),
        edition: TrackId(2),
        source: if n == 2 {
            SourceId::Catalog {
                storefront: "jp".into(),
                song: "fixture".into(),
            }
        } else {
            SourceId::Local { content: 3 }
        },
    }
}
fn login() -> Command {
    Command::Account(echovault_domain::Account::Ready {
        id: AccountId(1),
        storefront: "jp".into(),
    })
}
fn run(tx: &Port, p: &mut Fixture, commands: impl IntoIterator<Item = Command>) {
    for cmd in commands {
        tx.try_send(cmd).unwrap();
    }
    p.drain();
    assert!(!(p.local.active.is_some() && p.apple.active.is_some()));
}
fn playing(tx: &Port, p: &mut Fixture) -> Session {
    let s = p.state.session.unwrap();
    run(
        tx,
        p,
        [
            Report(s, Event::Buffering),
            Report(s, Event::Playing(Quality::default())),
        ],
    );
    assert_eq!(p.state.phase, Phase::Playing);
    s
}

#[test]
fn mixed_queue_advances_once_per_occurrence() {
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [
            login(),
            Play(entry(1)),
            Enqueue(entry(2)),
            Enqueue(entry(3)),
        ],
    );
    assert_eq!(p.state.phase, Phase::Resolving);
    let first = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [Report(first, Event::Ended), Report(first, Event::Ended)],
    );
    let apple = playing(&tx, &mut p);
    assert_eq!(apple.occurrence, QueueEntryId(2));
    run(&tx, &mut p, [Report(apple, Event::Ended)]);
    let last = playing(&tx, &mut p);
    assert_eq!(last.occurrence, QueueEntryId(3));
    assert_eq!(p.local.starts.len(), 2);
    assert_eq!(p.local.starts[0].source, p.local.starts[1].source);
    let revision = p.snapshot().revision;
    run(
        &tx,
        &mut p,
        [
            Report(apple, Event::Failed(PlaybackError::Expired)),
            Report(first, Event::Ended),
        ],
    );
    assert_eq!(p.snapshot().revision, revision);
}

#[test]
fn rapid_next_and_stop_invalidate_preparation_and_progress() {
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [
            login(),
            Play(entry(1)),
            Enqueue(entry(2)),
            Enqueue(entry(3)),
            Next,
        ],
    );
    let apple = p.state.session.unwrap();
    run(
        &tx,
        &mut p,
        [Next, Report(apple, Event::Playing(Quality::default()))],
    );
    let local = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [
            Stop,
            Report(local, Event::Position(Duration::from_secs(9))),
            Report(local, Event::Ended),
        ],
    );
    assert_eq!(p.state.phase, Phase::Stopped);
    assert_eq!(p.state.position.elapsed, Duration::ZERO);
}

#[test]
fn seek_while_paused_does_not_resume_or_accept_prior_progress() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [Play(entry(1))]);
    let old = playing(&tx, &mut p);
    p.clock.0.set(Duration::from_secs(5));
    run(
        &tx,
        &mut p,
        [Control(Pause), Control(Seek(Duration::from_secs(7)))],
    );
    let first = p.state.session.unwrap();
    let target = Duration::from_secs(11);
    run(
        &tx,
        &mut p,
        [
            Control(Seek(target)),
            Report(first, Event::Seeked(Duration::from_secs(7))),
        ],
    );
    assert_eq!(p.state.position.elapsed, Duration::from_secs(5));
    let current = p.state.session.unwrap();
    run(
        &tx,
        &mut p,
        [
            Report(current, Event::Seeked(target)),
            Report(old, Event::Position(Duration::ZERO)),
            Report(current, Event::Playing(Quality::default())),
        ],
    );
    assert_eq!(p.state.phase, Phase::Paused);
    assert_eq!(p.state.position_at(Duration::from_secs(99)), target);
    run(&tx, &mut p, [Control(Resume)]);
    assert_eq!(p.state.phase, Phase::Buffering);
    let resumed = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [Report(resumed, Event::Failed(PlaybackError::DeviceLost))],
    );
    assert_eq!(p.state.phase, Phase::Failed(PlaybackError::DeviceLost));
    assert_eq!(p.state.position.elapsed, target);
}

#[test]
fn logout_cancels_queries_and_apple_but_keeps_local_available() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [login(), Play(entry(2))]);
    let old = playing(&tx, &mut p);
    let page = Page {
        request: p.begin_search(Source::AppleMusic),
        items: vec![entry(2).source],
        next: None,
    };
    assert!(p.accepts(&page));
    run(
        &tx,
        &mut p,
        [
            Command::Account(echovault_domain::Account::SignedOut),
            login(),
            Report(old, Event::Failed(PlaybackError::Expired)),
        ],
    );
    assert!(!p.accepts(&page));
    assert_eq!(p.state.phase, Phase::Stopped);
    run(
        &tx,
        &mut p,
        [
            Play(entry(1)),
            Command::Account(echovault_domain::Account::Expired),
        ],
    );
    playing(&tx, &mut p);
    run(&tx, &mut p, [Play(entry(2))]);
    assert_eq!(p.state.phase, Phase::Failed(PlaybackError::Expired));
}

#[test]
fn failed_stop_blocks_the_next_source_until_release() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [login(), Play(entry(1)), Enqueue(entry(2))]);
    p.local.refuse_stop = true;
    run(&tx, &mut p, [Next]);
    assert_eq!(p.state.phase, Phase::Failed(PlaybackError::StopUnconfirmed));
    assert!(p.apple.starts.is_empty());
    p.local.refuse_stop = false;
    run(&tx, &mut p, [Next]);
    assert_eq!(p.apple.starts.len(), 1);
}

#[test]
fn bounded_inbox_reports_pressure_and_offline_failure() {
    let (tx, mut p) = setup();
    for _ in 0..32 {
        tx.try_send(Stop).unwrap();
    }
    assert!(matches!(
        tx.try_send(Stop),
        Err(mpsc::TrySendError::Full(_))
    ));
    p.drain();
    p.apple.failure = Some(PlaybackError::Offline);
    run(&tx, &mut p, [login(), Play(entry(2))]);
    assert_eq!(p.state.phase, Phase::Failed(PlaybackError::Offline));
    assert_eq!(p.state.entry, Some(entry(2)));
    assert!(p.state.session.is_none());
}
