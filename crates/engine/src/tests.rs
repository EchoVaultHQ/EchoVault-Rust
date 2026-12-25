use super::*;
const ZERO: Duration = Duration::ZERO;

fn wire(req: &Request) -> Value {
    assert!(req.line.ends_with('\n'));
    assert_eq!(req.line.lines().count(), 1);
    serde_json::from_str(&req.line).unwrap()
}

fn receive(p: &mut Protocol, event: Value) -> Route {
    p.receive(event.to_string().as_bytes(), ZERO).unwrap()
}

fn connected(phase4: bool) -> Protocol {
    let mut p = Protocol::new(ZERO);
    assert_eq!(p.request(Command::Play, ZERO), Err(Error::NotReady));
    let Route::Send(hello) = receive(
        &mut p,
        json!({"event":"ready","protocol_version":1,"engine_version":"0.1.0-beta.2"}),
    ) else {
        panic!()
    };
    assert_eq!(
        wire(&hello),
        json!({"id":1,"cmd":"hello","protocol_version":1})
    );
    let Route::Send(probe) = receive(&mut p, json!({"event":"ack","id":1})) else {
        panic!()
    };
    assert_eq!(wire(&probe), json!({"id":2,"cmd":"set_spectrum","bands":0}));
    let reply = if phase4 { "ack" } else { "error" };
    assert_eq!(
        receive(&mut p, json!({"event":reply,"id":2})),
        Route::Connected { phase4 }
    );
    p
}

#[test]
fn handshake_is_versioned_and_features_are_probed() {
    let mut p = connected(false);
    assert_eq!(
        p.request(
            Command::Analyze {
                path: "fixture",
                points: 3
            },
            ZERO
        ),
        Err(Error::Rejected)
    );
    let mut p = Protocol::new(ZERO);
    assert_eq!(
        p.receive(br#"{"event":"ready","protocol_version":2}"#, ZERO),
        Err(Error::Incompatible)
    );
    assert_eq!(p.state(), State::Closed);
}

#[test]
fn out_of_order_ack_duplicate_and_escaped_paths() {
    let mut p = connected(true);
    let a = p.request(Command::Load("fixture\n夜.wav"), ZERO).unwrap();
    assert_eq!(wire(&a)["path"], "fixture\n夜.wav");
    let b = p
        .request(Command::Seek(Duration::from_millis(1234)), ZERO)
        .unwrap();
    assert_eq!(wire(&b)["position_ms"], 1234);
    for id in [b.id, a.id] {
        let data = json!({"event":"ack","id":id});
        assert_eq!(
            receive(&mut p, data.clone()),
            Route::Reply {
                id,
                data: data.clone()
            }
        );
        assert_eq!(receive(&mut p, data), Route::Ignored);
    }
}

#[test]
fn unnumbered_devices_and_pong_match_oldest_of_same_kind() {
    let mut p = connected(true);
    let a = p.request(Command::ListDevices, ZERO).unwrap();
    let b = p.request(Command::Ping, ZERO).unwrap();
    let c = p.request(Command::ListDevices, ZERO).unwrap();
    for (event, id) in [("pong", b.id), ("devices", a.id), ("devices", c.id)] {
        let data = json!({"event":event});
        assert_eq!(receive(&mut p, data.clone()), Route::Reply { id, data });
    }
}

#[test]
fn notifications_and_errors_do_not_complete_unrelated_requests() {
    let mut p = connected(true);
    let request = p.request(Command::Play, ZERO).unwrap();
    for event in [
        "position",
        "track_changed",
        "output_info",
        "ended",
        "future_event",
    ] {
        let data = json!({"event":event,"sample_rate":48000});
        assert_eq!(receive(&mut p, data.clone()), Route::Notification(data));
    }
    assert_eq!(
        receive(
            &mut p,
            json!({"event":"error","id":request.id,"code":"unsupported_format","message":"filtered detail"})
        ),
        Route::Rejected {
            id: request.id,
            code: "unsupported_format".into()
        }
    );
}

#[test]
fn scan_progress_extends_only_the_scan_deadline() {
    let mut p = connected(true);
    let id = p
        .request(Command::Scan(&["generated.wav"]), ZERO)
        .unwrap()
        .id;
    for (name, now) in [("scanned", 110), ("scan_done", 220)] {
        let data = json!({"event":name,"id":id});
        let route = p
            .receive(data.to_string().as_bytes(), Duration::from_secs(now))
            .unwrap();
        assert_eq!(
            route,
            if name == "scanned" {
                Route::Notification(data)
            } else {
                Route::Reply { id, data }
            }
        );
    }
}

#[test]
fn timeouts_bad_replies_and_malformed_input_retire_pipe() {
    let mut startup = Protocol::new(ZERO);
    assert_eq!(
        startup.check_deadlines(Duration::from_secs(5)),
        Err(Error::Timeout)
    );
    let mut p = connected(true);
    p.request(Command::Ping, ZERO).unwrap();
    assert_eq!(
        p.check_deadlines(Duration::from_secs(10)),
        Err(Error::Timeout)
    );
    assert_eq!(p.receive(br#"{"event":"pong"}"#, ZERO), Err(Error::Closed));
    let mut p = connected(true);
    p.request(Command::ListDevices, ZERO).unwrap();
    assert_eq!(
        p.receive(br#"{"event":"ack","id":3}"#, ZERO),
        Err(Error::UnexpectedReply)
    );
    for bad in [vec![0xff], vec![b' '; MAX_LINE + 1], b"{}".to_vec()] {
        let mut p = connected(true);
        assert_eq!(p.receive(&bad, ZERO), Err(Error::Malformed));
        assert_eq!(p.state(), State::Closed);
    }
}
