use super::*;
const NOW: Duration = Duration::ZERO;
fn login(c: &mut Catalog) {
    let attempt = c.authorize();
    c.complete(attempt, Ok((AccountId(7), "jp".into())))
        .unwrap();
}
fn page(market: &str, next: Option<Cursor>) -> Result<Results, Problem> {
    Ok(Results {
        items: vec![SourceId::Catalog {
            storefront: market.into(),
            song: "fixture".into(),
        }],
        next,
    })
}

#[test]
fn denial_and_late_auth_cannot_resurrect_logout() {
    let mut c = Catalog::default();
    assert_eq!(c.begin(NOW), Err(Problem::SignedOut));
    let a = c.authorize();
    assert_eq!(c.complete(a, Err(Problem::Denied)), Err(Problem::Denied));
    let b = c.authorize();
    c.logout();
    assert_eq!(
        c.complete(b, Ok((AccountId(1), "jp".into()))),
        Err(Problem::Stale)
    );
    assert_eq!(c.account(), &Account::SignedOut);
}

#[test]
fn expiry_refresh_and_identity_change() {
    let mut c = Catalog::default();
    login(&mut c);
    for id in [7, 8] {
        let request = c.begin(NOW).unwrap();
        assert_eq!(
            c.receive(request, Err(Problem::Expired)),
            Err(Problem::Expired)
        );
        assert_eq!(c.begin(NOW), Err(Problem::Expired));
        let attempt = c.refresh().unwrap();
        assert_eq!(
            c.complete(attempt, Ok((AccountId(id), "jp".into())))
                .is_ok(),
            id == 7
        );
        assert_eq!(c.receive(request, page("jp", None)), Err(Problem::Stale));
    }
    assert_eq!(c.account(), &Account::SignedOut);
}

#[test]
fn pagination_backoff_and_cancellation() {
    let mut c = Catalog::default();
    login(&mut c);
    let req = c.begin(NOW).unwrap();
    c.receive(req, page("jp", Some(Cursor(1)))).unwrap();
    let second = c.next(NOW).unwrap();
    let later = Duration::from_secs(2);
    let limit = Problem::RateLimited { retry_at: later };
    assert_eq!(c.receive(second, Err(limit)), Err(limit));
    assert_eq!(c.next(NOW), Err(limit));
    let retry = c.next(later).unwrap();
    assert_eq!(retry.cursor, Some(Cursor(1)));
    assert_eq!(
        c.receive(second, Err(Problem::Expired)),
        Err(Problem::Stale)
    );
    c.receive(retry, page("jp", None)).unwrap();
    assert_eq!(c.next(later), Err(Problem::Finished));
    let old = c.begin(later).unwrap();
    c.cancel();
    assert_eq!(c.receive(old, page("jp", None)), Err(Problem::Stale));
}

#[test]
fn region_offline_and_logout_invalidate_pages() {
    let mut c = Catalog::default();
    login(&mut c);
    let req = c.begin(NOW).unwrap();
    assert_eq!(c.receive(req, page("us", None)), Err(Problem::Region));
    let req = c.begin(NOW).unwrap();
    assert_eq!(c.receive(req, Err(Problem::Offline)), Err(Problem::Offline));
    let req = c.begin(NOW).unwrap();
    c.logout();
    login(&mut c);
    assert_eq!(c.receive(req, page("jp", None)), Err(Problem::Stale));
}

#[test]
fn production_transport_explicitly_unavailable() {
    let mut transport = UnsupportedTransport;
    let session = Session {
        occurrence: QueueEntryId(1),
        generation: Generation(1),
    };
    assert_eq!(
        transport.capabilities().playback,
        Capability::Unavailable(Reason::UnsupportedPlatform)
    );
    assert_eq!(
        transport.start(Start {
            session,
            source: SourceId::Catalog {
                storefront: "jp".into(),
                song: "fixture".into()
            },
            offset: NOW
        }),
        Err(PlaybackError::Unsupported)
    );
    assert_eq!(
        transport.control(session, Operation::Resume),
        Err(PlaybackError::Unsupported)
    );
}
