use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pnp_net::*;
use serde_json::{json, Value};

const WAIT: Duration = Duration::from_secs(20);

/// Kleine "App": beantwortet Anfragen in einem eigenen Thread und meldet, was passiert ist.
struct App {
    host: Arc<std::sync::Mutex<Host>>,
    log: Receiver<String>,
    ticket: String,
    done: Arc<std::sync::atomic::AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

fn app(cfg: HostConfig) -> App {
    let host = Host::start(cfg).unwrap();
    let ticket = loop {
        if let HostEvent::Ready { ticket, .. } = host.wait_event(WAIT).expect("Ready") {
            break ticket;
        }
    };
    let host = Arc::new(std::sync::Mutex::new(host));
    let (tx, log) = channel();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (h, d) = (host.clone(), done.clone());
    let thread = std::thread::spawn(move || {
        let mut pids = HashMap::new();
        while !d.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(2));
            let host = h.lock().unwrap();
            while let Some(event) = host.try_event() {
                let line = match event {
                    HostEvent::Join { profile, reply } => {
                        if profile.name == "Böse" {
                            reply.send(Err("Nein.".into()));
                        } else {
                            let next = format!("p{}", pids.len() + 1);
                            reply.send(Ok(pids.entry(profile.secret).or_insert(next).clone()));
                        }
                        continue;
                    }
                    HostEvent::Joined { pid } => {
                        host.send(To::Player(&pid), &json!({ "state": pid }));
                        format!("joined {pid}")
                    }
                    HostEvent::Leave { pid } => format!("leave {pid}"),
                    HostEvent::Action { pid, action, reply } => {
                        // Änderung an alle vor der Antwort.
                        host.send(To::All, &json!({ "by": pid }));
                        reply.send(match action["type"].as_str() {
                            Some("fail") => Err("geht nicht".into()),
                            _ => Ok(json!({ "pid": pid, "echo": action })),
                        });
                        continue;
                    }
                    HostEvent::Asset { id, reply, .. } => {
                        let data = Bytes::from(vec![7u8; 300_000]);
                        reply.send((id == "bild").then(|| Asset {
                            meta: json!({ "name": "b.png" }),
                            data,
                        }));
                        continue;
                    }
                    HostEvent::Blob {
                        pid,
                        meta,
                        data,
                        reply,
                    } => {
                        reply.send(Ok(()));
                        format!(
                            "blob {pid} {} {}",
                            meta["kind"].as_str().unwrap_or(""),
                            data.len()
                        )
                    }
                    HostEvent::Voice { pid, data } => format!("voice {pid} {}", data.len()),
                    HostEvent::Ready { .. } => continue,
                };
                let _ = tx.send(line);
            }
        }
    });
    App {
        host,
        log,
        ticket,
        done,
        thread,
    }
}

impl App {
    fn expect(&self, line: &str) {
        let end = Instant::now() + WAIT;
        loop {
            let got = self
                .log
                .recv_timeout(end.saturating_duration_since(Instant::now()));
            if got.unwrap_or_else(|_| panic!("fehlt: {line}")) == line {
                return;
            }
        }
    }

    fn close(self) {
        self.done.store(true, std::sync::atomic::Ordering::Relaxed);
        self.thread.join().unwrap();
        self.host.lock().unwrap().stop();
    }
}

fn client(ticket: &str, name: &str, password: &str) -> Client {
    let profile = Profile {
        name: name.into(),
        color: "#112233".into(),
        secret: format!("geheim-{name}"),
    };
    Client::connect(ClientConfig {
        ticket: ticket.into(),
        profile,
        password: password.into(),
        mode: Mode::Loopback,
        wake: None,
    })
    .unwrap()
}

fn until<T>(c: &Client, mut f: impl FnMut(ClientEvent) -> Option<T>) -> T {
    let end = Instant::now() + WAIT;
    loop {
        let e = c
            .wait_event(end.saturating_duration_since(Instant::now()))
            .expect("Ereignis fehlt");
        if let Some(t) = f(e) {
            return t;
        }
    }
}

fn status(c: &Client, want: impl Fn(&Status) -> bool) -> Status {
    until(c, |e| match e {
        ClientEvent::Status(s) if want(&s) => Some(s),
        _ => None,
    })
}

fn message(c: &Client) -> Value {
    until(c, |e| match e {
        ClientEvent::Message(v) => Some(v),
        _ => None,
    })
}

fn online(c: &Client) -> String {
    match status(c, |s| matches!(s, Status::Online { .. })) {
        Status::Online { pid } => pid,
        _ => unreachable!(),
    }
}

fn config(password: &str) -> HostConfig {
    HostConfig {
        password: password.into(),
        mode: Mode::Loopback,
        ..Default::default()
    }
}

#[test]
fn zwei_spieler() {
    let app = app(config("pw"));
    let a = client(&app.ticket, "Anna", "pw");
    assert_eq!(online(&a), "p1");
    assert_eq!(message(&a), json!({ "state": "p1" }));
    let b = client(&app.ticket, "Ben", "pw");
    assert_eq!(online(&b), "p2");
    assert_eq!(message(&b), json!({ "state": "p2" }));

    // Aktion: der Host bestimmt, wer handelt.
    let res = a
        .send(json!({ "type": "roll", "pid": "p2" }))
        .wait(WAIT)
        .unwrap()
        .unwrap();
    assert_eq!(res["pid"], "p1");
    assert_eq!(message(&a), json!({ "by": "p1" }));
    assert_eq!(message(&b), json!({ "by": "p1" }));
    assert_eq!(
        b.send(json!({ "type": "fail" })).wait(WAIT),
        Some(Err("geht nicht".into()))
    );
    let deep = (0..14).fold(json!(1), |v, _| json!([v]));
    assert_eq!(
        b.send(deep).wait(WAIT),
        Some(Err("Ungültige Aktion.".into()))
    );
    assert!(b
        .send(json!("x".repeat(MAX_UP)))
        .wait(WAIT)
        .unwrap()
        .is_err());

    a.request_asset("bild");
    until(&a, |e| match e {
        ClientEvent::Asset { id, meta, data } => {
            assert_eq!(
                (id.as_str(), &meta["name"], data.len()),
                ("bild", &json!("b.png"), 300_000)
            );
            Some(())
        }
        _ => None,
    });
    a.request_asset("fehlt");
    until(&a, |e| {
        matches!(e, ClientEvent::AssetMissing { .. }).then_some(())
    });

    assert_eq!(
        a.send_blob(json!({ "kind": "stt" }), vec![1u8; 200_000])
            .wait(WAIT),
        Some(Ok(()))
    );
    app.expect("blob p1 stt 200000");
    assert!(a
        .send_blob(json!({}), vec![0u8; MAX_BLOB_UP + 1])
        .wait(WAIT)
        .unwrap()
        .is_err());

    let results: Vec<_> = (0..6)
        .map(|_| a.send_blob(json!({}), vec![1u8; 10]).wait(WAIT).unwrap())
        .collect();
    assert!(results[..5].iter().all(Result::is_ok));
    assert_eq!(
        results[5],
        Err("Zu viele Aufnahmen, bitte kurz warten.".into())
    );

    assert!(app.host.lock().unwrap().send_blob(
        To::Player("p2"),
        &json!({ "kind": "tts" }),
        vec![2u8; 100_000]
    ));
    until(&b, |e| match e {
        ClientEvent::Blob { meta, data } => {
            assert_eq!((&meta["kind"], data.len()), (&json!("tts"), 100_000));
            Some(())
        }
        _ => None,
    });

    // Sprache: vom Host an die anderen weitergereicht.
    a.send_voice(&[5; 80]);
    let (from, data) = until(&b, |e| match e {
        ClientEvent::Voice { from, data } => Some((from, data)),
        _ => None,
    });
    assert_eq!((from.as_str(), data.len()), ("p1", 80));
    app.expect("voice p1 80");

    // Gleiche Person noch einmal: die alte Verbindung fliegt, kein Leave.
    let a2 = client(&app.ticket, "Anna", "pw");
    assert_eq!(online(&a2), "p1");
    status(&a, |s| *s == Status::Replaced);
    assert_eq!(
        a.send(json!({})).wait(WAIT),
        Some(Err("Keine Verbindung zur Spielleitung.".into()))
    );

    app.host.lock().unwrap().kick("p2");
    status(&b, |s| *s == Status::Kicked);
    app.expect("leave p2");

    a2.stop();
    assert_eq!(a2.status(), Status::Closed);
    app.expect("leave p1");
    assert!(app.host.lock().unwrap().players().is_empty());
    app.close();
}

#[test]
fn ablehnung() {
    let app = app(HostConfig {
        max_players: 1,
        ..config("pw")
    });
    let denied = |c: &Client| match status(c, |s| matches!(s, Status::Denied { .. })) {
        Status::Denied { reason, .. } => reason,
        _ => unreachable!(),
    };
    assert_eq!(denied(&client(&app.ticket, "Anna", "falsch")), "password");
    assert_eq!(denied(&client(&app.ticket, "Böse", "pw")), "join");
    let a = client(&app.ticket, "Anna", "pw");
    online(&a);
    assert_eq!(denied(&client(&app.ticket, "Ben", "pw")), "full");
    let bad = ClientConfig {
        ticket: "quatsch".into(),
        profile: Profile {
            name: String::new(),
            color: String::new(),
            secret: String::new(),
        },
        password: String::new(),
        mode: Mode::Loopback,
        wake: None,
    };
    assert!(Client::connect(bad).is_err());
    app.close();
}

#[test]
fn neu_verbinden() {
    // Fester Schlüssel und Port: dieselbe Einladung gilt nach einem Neustart.
    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let cfg = HostConfig {
        secret_key: Some([9; 32]),
        port,
        ..config("")
    };
    let first = app(cfg.clone());
    let a = client(&first.ticket, "Anna", "");
    online(&a);
    first.close();
    status(&a, |s| matches!(s, Status::Reconnecting { .. }));
    let second = app(cfg);
    online(&a);
    assert!(a.send(json!({ "type": "x" })).wait(WAIT).unwrap().is_ok());
    second.close();
}
