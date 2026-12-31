use super::*;
use Command::*;
use Operation::*;
use echovault_providers::{
    Page,
    fixtures::{FakeClock, FakeTransport},
};
type Fixture = Player<FakeClock, FakeTransport, FakeTransport>;

#[test]
fn youtube_handover_is_independent_of_apple_and_ignores_late_reports() {
    let (tx, p) = setup();
    let mut p = p.with_youtube(FakeTransport::new(Source::YouTube));
    let mut video = entry(3);
    video.source = SourceId::YouTube {
        video: "fixture-001".into(),
    };
    run(
        &tx,
        &mut p,
        [Play(entry(1)), Enqueue(video.clone()), Enqueue(entry(4))],
    );
    let local = playing(&tx, &mut p);
    run(&tx, &mut p, [Report(local, Event::Ended), login()]);
    assert!(p.local.active.is_none());
    assert_eq!(p.state.entry, Some(video));
    let remote = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [
            Control(Pause),
            Control(Resume),
            Report(remote, Event::Ended),
        ],
    );
    let resumed = playing(&tx, &mut p);
    run(&tx, &mut p, [Report(resumed, Event::Ended)]);
    assert_eq!(p.state.entry, Some(entry(4)));
    assert!(p.local.active.is_some());
}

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

#[test]
fn queue_edits_follow_occurrences_and_do_not_skip_the_successor() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [Next, Previous, Remove(QueueEntryId(4))]);
    assert_eq!(p.snapshot().phase, Phase::Stopped);
    run(
        &tx,
        &mut p,
        [
            Enqueue(entry(1)),
            Enqueue(entry(3)),
            PlayNext(entry(4)),
            Next,
        ],
    );
    assert_eq!(p.snapshot().entry, Some(entry(4)));
    run(&tx, &mut p, [Remove(QueueEntryId(4))]);
    assert_eq!(p.snapshot().entry, Some(entry(3)));
    run(&tx, &mut p, [Previous]);
    assert_eq!(p.snapshot().entry, Some(entry(1)));
    run(
        &tx,
        &mut p,
        [Remove(QueueEntryId(1)), Remove(QueueEntryId(3))],
    );
    assert!(p.snapshot().queue.entries().is_empty());
    assert!(p.local.active.is_none());
}

#[test]
fn deterministic_shuffle_preserves_selection_and_restores_order() {
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [
            Play(entry(1)),
            Enqueue(entry(3)),
            Enqueue(entry(4)),
            Next,
            Enqueue(entry(5)),
        ],
    );
    let original = p.snapshot().queue.clone();
    run(&tx, &mut p, [Shuffle(Some(17))]);
    let shuffled = p.snapshot().queue.clone();
    assert_eq!(shuffled.entries()[0], entry(3));
    run(&tx, &mut p, [Shuffle(None)]);
    assert_eq!(p.snapshot().queue, original);
    run(&tx, &mut p, [Shuffle(Some(17))]);
    assert_eq!(p.snapshot().queue, shuffled);
    run(
        &tx,
        &mut p,
        [Remove(QueueEntryId(4)), PlayNext(entry(5)), Shuffle(None)],
    );
    assert_eq!(p.snapshot().queue.entries(), [entry(1), entry(3), entry(5)]);
}

#[test]
fn repeat_applies_to_natural_end_only_and_old_end_is_ignored() {
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [
            Play(entry(1)),
            Enqueue(entry(3)),
            Command::Repeat(crate::Repeat::One),
        ],
    );
    let first = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [Report(first, Event::Ended), Report(first, Event::Ended)],
    );
    assert_eq!(p.snapshot().entry, Some(entry(1)));
    assert_ne!(p.snapshot().session, Some(first));
    run(&tx, &mut p, [Next, Command::Repeat(crate::Repeat::All)]);
    let second = playing(&tx, &mut p);
    run(&tx, &mut p, [Report(second, Event::Ended)]);
    assert_eq!(p.snapshot().entry, Some(entry(1)));
}

#[test]
fn explicit_pin_is_reversible_and_access_failure_never_falls_back() {
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [Play(entry(1)), Pin(QueueEntryId(1), entry(2).source)],
    );
    assert_eq!(
        p.snapshot().phase,
        Phase::Failed(PlaybackError::Unavailable)
    );
    assert!(p.local.active.is_none());
    run(&tx, &mut p, [UndoPin]);
    assert_eq!(p.snapshot().entry, Some(entry(1)));
    assert!(p.local.active.is_some());
}

#[test]
fn media_and_ui_share_one_revision_and_respect_missing_files() {
    let (tx, mut p) = setup();
    let key = tx.clone();
    run(&tx, &mut p, [Play(entry(1)), Enqueue(entry(3))]);
    let stale = playing(&tx, &mut p);
    p.local.failure = Some(PlaybackError::MissingFile);
    std::thread::scope(|s| {
        s.spawn(|| key.send(Next).unwrap());
        s.spawn(|| tx.send(Volume(7800)).unwrap());
    });
    p.drain();
    assert_eq!(p.snapshot().volume, 7800);
    assert_eq!(
        p.snapshot().phase,
        Phase::Failed(PlaybackError::MissingFile)
    );
    let revision = p.snapshot().revision;
    run(&tx, &mut p, [Report(stale, Event::Ended)]);
    assert_eq!(p.snapshot().revision, revision);
}

fn session_path(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "echovault-test-{label}-{}.json",
        std::process::id()
    ))
}

#[test]
fn recovery_preserves_confirmed_position_order_and_once_only_reporting() {
    let path = session_path("local");
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [
            Play(entry(1)),
            Enqueue(entry(2)),
            Enqueue(entry(3)),
            Shuffle(Some(35)),
            Command::Repeat(crate::Repeat::All),
            Volume(3200),
        ],
    );
    let old = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [Report(old, Event::Position(Duration::from_secs(12)))],
    );
    p.save(&path).unwrap();
    assert!(p.claim_scrobble(old));
    assert!(!p.claim_scrobble(old));
    p.clock.0.set(Duration::from_secs(200));
    p.save(&path).unwrap();
    let (tx, mut recovered) = setup();
    recovered.restore(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let snapshot = recovered.snapshot();
    assert_eq!(snapshot.queue.entries(), p.snapshot().queue.entries());
    assert!(snapshot.queue.shuffled());
    assert_eq!(snapshot.queue.repeat(), crate::Repeat::All);
    assert_eq!(snapshot.volume, 3200);
    assert_eq!(snapshot.phase, Phase::Paused);
    assert_eq!(snapshot.session, None);
    assert!(recovered.local.starts.is_empty());
    run(
        &tx,
        &mut recovered,
        [Report(old, Event::Ended), Control(Resume)],
    );
    let new = playing(&tx, &mut recovered);
    assert_ne!(new, old);
    assert_eq!(recovered.local.starts[0].offset, Duration::from_secs(12));
    assert!(!recovered.claim_scrobble(new));
}

#[test]
fn restored_apple_pin_requires_fresh_authorization() {
    let path = session_path("apple");
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [
            login(),
            Play(entry(1)),
            Pin(QueueEntryId(1), entry(2).source),
        ],
    );
    p.save(&path).unwrap();
    let (tx, mut recovered) = setup();
    recovered.restore(&path).unwrap();
    assert!(recovered.apple.starts.is_empty());
    run(&tx, &mut recovered, [Control(Resume)]);
    assert_eq!(
        recovered.state.phase,
        Phase::Failed(PlaybackError::Unavailable)
    );
    assert!(recovered.local.starts.is_empty() && recovered.apple.starts.is_empty());
    let (tx, mut fresh) = setup();
    fresh.restore(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    run(&tx, &mut fresh, [login(), Control(Resume)]);
    assert_eq!(fresh.apple.starts.len(), 1);
    assert_eq!(fresh.apple.starts[0].source, entry(2).source);
}

#[test]
fn corrupt_or_inconsistent_restore_leaves_player_empty() {
    let path = session_path("broken");
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [Play(entry(1)), Enqueue(entry(3)), Shuffle(Some(4))],
    );
    p.save(&path).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    json["queue"]["original"] = serde_json::json!([1, 1]);
    let (_, mut fresh) = setup();
    for bytes in [serde_json::to_vec(&json).unwrap(), b"{".to_vec()] {
        std::fs::write(&path, bytes).unwrap();
        assert!(fresh.restore(&path).is_err());
        assert_eq!(fresh.snapshot().revision, 0);
        assert!(fresh.snapshot().entry.is_none());
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn paused_edits_are_silent_and_shared_views_coalesce_revisions() {
    let (tx, mut p) = setup();
    let full = p.view();
    let mini = p.view();
    run(&tx, &mut p, [login(), Play(entry(1)), Enqueue(entry(3))]);
    let first = playing(&tx, &mut p);
    assert!(p.claim_scrobble(first));
    run(
        &tx,
        &mut p,
        [Control(Pause), Pin(QueueEntryId(1), entry(2).source)],
    );
    let old = full.latest();
    assert_eq!(old.phase, Phase::Paused);
    assert!(p.apple.starts.is_empty() && p.local.active.is_none());
    run(&tx, &mut p, [UndoPin, Control(Resume)]);
    let resumed = playing(&tx, &mut p);
    assert!(!p.claim_scrobble(resumed));
    run(&tx, &mut p, [Control(Pause), Remove(QueueEntryId(1))]);
    let new = mini.latest();
    assert!(Arc::ptr_eq(&new, &full.latest()));
    assert!(new.revision > old.revision);
    assert_eq!(old.queue.entries().len(), 2);
    assert_eq!(new.queue.entries(), [entry(3)]);
    assert_eq!(new.phase, Phase::Paused);
    assert_eq!(new.session, None);
    assert!(p.local.active.is_none());
}

#[test]
fn suspend_unplug_and_crash_require_new_confirmation() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [Play(entry(1))]);
    let initial = playing(&tx, &mut p);
    let offset = Duration::from_secs(12);
    run(
        &tx,
        &mut p,
        [Report(initial, Event::Position(offset)), Suspend],
    );
    assert_eq!(p.state.phase, Phase::Paused);
    assert!(p.local.active.is_none());
    run(
        &tx,
        &mut p,
        [Control(Resume), Report(initial, Event::Ended)],
    );
    assert_eq!(p.state.phase, Phase::Resolving);
    for error in [PlaybackError::DeviceLost, PlaybackError::Crashed] {
        let current = playing(&tx, &mut p);
        run(&tx, &mut p, [Report(current, Event::Failed(error))]);
        assert_eq!(p.state.phase, Phase::Failed(error));
        assert!(p.local.active.is_none());
        run(
            &tx,
            &mut p,
            [Recover, Report(current, Event::Playing(Quality::default()))],
        );
        assert_eq!(p.state.phase, Phase::Resolving);
        assert_eq!(p.local.starts.last().unwrap().offset, offset);
    }
}

#[test]
fn apple_rejects_local_dsp_and_ignores_late_device_reports() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [login(), Play(entry(1)), Enqueue(entry(2))]);
    let local = playing(&tx, &mut p);
    run(&tx, &mut p, [Next]);
    let apple = playing(&tx, &mut p);
    run(
        &tx,
        &mut p,
        [
            Configure(Output {
                exclusive: true,
                ..Default::default()
            }),
            Report(
                local,
                Event::OutputChanged(Quality {
                    output_hz: Some(96000),
                    ..Default::default()
                }),
            ),
        ],
    );
    assert_eq!(p.state.control_error, Some(PlaybackError::Unsupported));
    assert_eq!(p.state.quality.output_hz, None);
    assert_eq!(p.state.session, Some(apple));
    assert_eq!(p.state.phase, Phase::Playing);
}

#[test]
fn opt_in_listen_per_occurrence() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [login(), Play(entry(1)), Enqueue(entry(2))]);
    for _ in 0..2 {
        let s = playing(&tx, &mut p);
        let duration = Duration::from_secs(680);
        assert!(!p.claim_listen(s, true, true, "A", "B", duration));
        run(
            &tx,
            &mut p,
            [Report(s, Event::Position(Duration::from_secs(240)))],
        );
        assert!(!p.claim_listen(s, false, true, "A", "B", duration));
        assert!(!p.claim_listen(s, true, false, "A", "B", duration));
        assert!(p.claim_listen(s, true, true, "A", "B", duration));
        assert!(!p.claim_listen(s, true, true, "A", "B", duration));
        run(&tx, &mut p, [Next]);
    }
}

#[test]
fn shelf_selection_and_undo_preserve_occurrences_and_shuffle() {
    let (tx, mut p) = setup();
    assert!(Queue::collection(vec![entry(1), entry(1)], 1, crate::Repeat::Off).is_none());
    assert!(Queue::collection(vec![entry(1)], 1, crate::Repeat::Off).is_none());
    let queue = Arc::new(
        Queue::collection(vec![entry(1), entry(3), entry(4)], 1, crate::Repeat::All).unwrap(),
    );
    run(&tx, &mut p, [PlayQueue(queue)]);
    assert_eq!(p.state.entry, Some(entry(3)));
    run(&tx, &mut p, [Select(QueueEntryId(4)), Shuffle(Some(7))]);
    let restore = p.state.queue.clone();
    assert_eq!(restore.selected(), Some(&entry(4)));
    run(&tx, &mut p, [Play(entry(5)), Select(QueueEntryId(1))]);
    assert_eq!(p.state.entry, Some(entry(5)));
    run(&tx, &mut p, [PlayQueue(restore.clone())]);
    assert_eq!(restore, p.state.queue);
    assert_eq!(p.state.entry, Some(entry(4)));
    run(&tx, &mut p, [Shuffle(None), Previous]);
    assert_eq!(p.state.entry, Some(entry(3)));
}

#[test]
fn history_requires_confirmation_and_ignores_control_generations() {
    let (tx, mut p) = setup();
    run(
        &tx,
        &mut p,
        [Play(entry(1)), Command::Repeat(crate::Repeat::One)],
    );
    assert!(p.take_started().is_none());
    playing(&tx, &mut p);
    assert_eq!(p.take_started(), Some(&entry(1)));
    assert!(p.take_started().is_none());
    run(&tx, &mut p, [Control(Pause), Control(Resume)]);
    let resumed = playing(&tx, &mut p);
    assert!(p.take_started().is_none());
    run(&tx, &mut p, [Report(resumed, Event::Ended)]);
    playing(&tx, &mut p);
    assert_eq!(p.take_started(), Some(&entry(1)));
}

#[test]
fn delayed_seek_is_ignored_after_queue_change() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [Play(entry(1)), Enqueue(entry(3))]);
    let prior = playing(&tx, &mut p);
    run(&tx, &mut p, [Next]);
    let current = playing(&tx, &mut p);
    run(&tx, &mut p, [SeekCurrent(prior, Duration::from_secs(5))]);
    assert_eq!(p.state.session, Some(current));
    assert_eq!(p.state.phase, Phase::Playing);
    assert_eq!(p.state.position.elapsed, Duration::ZERO);
}

#[test]
fn visible_queue_starts_at_selection_and_clear_retains_output() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [Enqueue(entry(1)), Enqueue(entry(3)), Next]);
    let queue = &p.snapshot().queue;
    assert_eq!(queue.displayed(0), Some(&entry(3)));
    assert_eq!(queue.displayed(1), Some(&entry(1)));
    assert_eq!(queue.displayed(2), None);
    let session = p.snapshot().session;
    run(&tx, &mut p, [ClearQueue]);
    assert_eq!(p.snapshot().session, session);
    assert_eq!(p.snapshot().entry, Some(entry(3)));
    assert_eq!(p.snapshot().queue.displayed(0), None);
    run(&tx, &mut p, [Enqueue(entry(4)), Next]);
    assert_eq!(p.snapshot().entry, Some(entry(4)));
}

#[test]
fn signed_out_catalog_queue_never_starts_an_unrelated_local_song() {
    let (tx, mut p) = setup();
    run(&tx, &mut p, [Enqueue(entry(2)), Enqueue(entry(3))]);
    assert!(p.snapshot().entry.is_none());
    assert_eq!(p.snapshot().queue.entries().len(), 2);
    run(&tx, &mut p, [Next]);
    assert_eq!(p.snapshot().entry, Some(entry(2)));
    assert_eq!(
        p.snapshot().phase,
        Phase::Failed(PlaybackError::Unavailable)
    );
    assert!(p.local.active.is_none() && p.apple.active.is_none());
    run(&tx, &mut p, [Next]);
    assert_eq!(p.snapshot().entry, Some(entry(3)));
    playing(&tx, &mut p);
    run(&tx, &mut p, [PlayNext(entry(2))]);
    assert_eq!(p.snapshot().phase, Phase::Playing);
    assert_eq!(p.snapshot().queue.entries().len(), 2);
}
