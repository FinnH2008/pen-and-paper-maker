//! Spielerseite: verbindet sich mit dem Host und verbindet sich selbst neu.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::Duration;

use bytes::Bytes;
use iroh::endpoint::{Connection, RecvStream, VarInt};
use iroh::{Endpoint, EndpointAddr, SecretKey};
use iroh_tickets::endpoint::EndpointTicket;
use serde_json::Value;
use tokio::sync::{mpsc as amc, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

use crate::wire::*;
use crate::{runtime, Emitter, NetError, VoiceSink, VoiceSlot, Wake};

const BACKOFF: [u64; 6] = [1, 2, 3, 5, 8, 10];
const CONNECT: Duration = Duration::from_secs(20);
const ACTION: Duration = Duration::from_secs(20);
/// Höchstens so viele Datei-Anfragen gleichzeitig, sonst greift die Ratenbegrenzung des Hosts.
const ASSET_WINDOW: usize = 8;
const OFFLINE: &str = "Keine Verbindung zur Spielleitung.";

#[derive(Clone)]
pub struct ClientConfig {
    /// Die Einladung der Spielleitung.
    pub ticket: String,
    pub profile: Profile,
    pub password: String,
    /// Muss zum Modus des Hosts passen.
    pub mode: Mode,
    pub wake: Option<Wake>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Online {
        pid: String,
    },
    /// Verbindung weg; es wird weiter versucht.
    Reconnecting {
        reason: String,
    },
    /// Endgültig abgelehnt. `reason`: password, full, join, profile, version.
    Denied {
        reason: String,
        text: String,
    },
    Kicked,
    /// Dieselbe Person ist an anderer Stelle beigetreten.
    Replaced,
    Closed,
}

#[derive(Debug)]
pub enum ClientEvent {
    Status(Status),
    Message(Value),
    Asset {
        id: String,
        meta: Value,
        data: Vec<u8>,
    },
    AssetMissing {
        id: String,
    },
    Blob {
        meta: Value,
        data: Vec<u8>,
    },
    /// `from` ist leer bei der Spielleitung.
    Voice {
        from: String,
        data: Bytes,
    },
}

/// Noch ausstehende Antwort des Hosts.
#[derive(Debug)]
pub struct Pending<T>(mpsc::Receiver<Result<T, String>>);

impl<T> Pending<T> {
    /// `None`, solange nichts da ist. Die Antwort kommt nur einmal.
    pub fn try_take(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("Die Verbindung wurde unterbrochen.".into()))
            }
        }
    }

    pub fn wait(&self, wait: Duration) -> Option<Result<T, String>> {
        match self.0.recv_timeout(wait) {
            Ok(r) => Some(r),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Some(Err("Die Verbindung wurde unterbrochen.".into()))
            }
        }
    }
}

type Answer = Box<dyn FnOnce(Result<Value, String>) + Send>;

#[derive(Clone)]
struct Live {
    conn: Connection,
    out: amc::UnboundedSender<Bytes>,
}

#[derive(Default)]
struct Inner {
    live: Option<Live>,
    waiting: HashMap<u64, Answer>,
    /// Noch nicht erhaltene Dateien und davon die angefragten.
    wanted: Vec<String>,
    asked: HashSet<String>,
}

struct Shared {
    inner: Mutex<Inner>,
    seq: AtomicU64,
    status: Mutex<Status>,
    events: Emitter<ClientEvent>,
    voice: VoiceSlot,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn status(&self, s: Status) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = s.clone();
        self.events.emit(ClientEvent::Status(s));
    }

    fn answer(&self, n: u64, res: Result<Value, String>) {
        let waiting = self.lock().waiting.remove(&n);
        if let Some(f) = waiting {
            f(res);
            self.events.wake();
        }
    }

    fn pump(&self) {
        let mut guard = self.lock();
        let inner = &mut *guard;
        let Some(live) = &inner.live else { return };
        for id in &inner.wanted {
            if inner.asked.len() >= ASSET_WINDOW {
                return;
            }
            if inner.asked.contains(id) {
                continue;
            }
            if let Some(f) = encode(&Control::Asset { id: id.clone() }, MAX_UP) {
                inner.asked.insert(id.clone());
                let _ = live.out.send(f);
            }
        }
    }

    /// Erledigt eine Datei; `false`, wenn sie nicht erwartet war.
    fn settle(&self, id: &str) -> bool {
        let known = {
            let mut i = self.lock();
            let before = i.wanted.len();
            i.wanted.retain(|w| w != id);
            i.asked.remove(id);
            before != i.wanted.len()
        };
        self.pump();
        known
    }

    /// Verbindung weg: offene Anfragen scheitern.
    fn drop_live(&self) {
        let waiting = {
            let mut i = self.lock();
            i.live = None;
            i.asked.clear();
            std::mem::take(&mut i.waiting)
        };
        for f in waiting.into_values() {
            f(Err("Die Verbindung wurde unterbrochen.".into()));
        }
        self.events.wake();
    }
}

pub struct Client {
    shared: Arc<Shared>,
    events: mpsc::Receiver<ClientEvent>,
    stop: watch::Sender<bool>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl Client {
    /// Beginnt zu verbinden; alles Weitere kommt als Ereignis. Fehler nur bei unbrauchbarer Einladung.
    pub fn connect(cfg: ClientConfig) -> Result<Self, NetError> {
        let ticket: EndpointTicket = cfg
            .ticket
            .trim()
            .parse()
            .map_err(|_| NetError("Das ist keine gültige Einladung.".into()))?;
        let rt = runtime()?;
        let endpoint = rt.block_on(bind(cfg.mode, SecretKey::generate(), 0, false))?;
        let (tx, events) = mpsc::channel();
        let shared = Arc::new(Shared {
            inner: Mutex::default(),
            seq: AtomicU64::new(0),
            status: Mutex::new(Status::Connecting),
            events: Emitter {
                tx,
                wake: cfg.wake.clone(),
            },
            voice: VoiceSlot::default(),
        });
        let (stop, stop_rx) = watch::channel(false);
        let task = rt.spawn(run(shared.clone(), endpoint, ticket.into(), cfg, stop_rx));
        Ok(Self {
            shared,
            events,
            stop,
            task: Mutex::new(Some(task)),
        })
    }

    pub fn try_event(&self) -> Option<ClientEvent> {
        self.events.try_recv().ok()
    }

    pub fn wait_event(&self, wait: Duration) -> Option<ClientEvent> {
        self.events.recv_timeout(wait).ok()
    }

    pub fn status(&self) -> Status {
        self.shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn register<T: Send + 'static>(
        &self,
        n: u64,
        map: fn(Value) -> T,
        wait: Duration,
    ) -> (Pending<T>, Answer) {
        let (tx, rx) = mpsc::channel();
        let answer: Answer = Box::new(move |res| {
            let _ = tx.send(res.map(map));
        });
        if let Ok(rt) = runtime() {
            let shared = self.shared.clone();
            rt.spawn(async move {
                sleep(wait).await;
                shared.answer(n, Err("Keine Antwort von der Spielleitung.".into()));
            });
        }
        (Pending(rx), answer)
    }

    fn failed<T>(text: &str) -> Pending<T> {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Err(text.into()));
        Pending(rx)
    }

    /// Schickt eine Aktion; die Antwort kommt über [`Pending`].
    pub fn send(&self, action: Value) -> Pending<Value> {
        let n = self.shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let Some(frame) = encode(&Control::Action { n, action }, MAX_UP) else {
            return Self::failed("Diese Aktion ist zu groß.");
        };
        let (pending, answer) = self.register(n, |v| v, ACTION);
        let mut inner = self.shared.lock();
        let Some(live) = inner.live.clone() else {
            return Self::failed(OFFLINE);
        };
        inner.waiting.insert(n, answer);
        let _ = live.out.send(frame);
        pending
    }

    /// Schickt Daten (z. B. eine Sprachaufnahme) an den Host.
    pub fn send_blob(&self, meta: Value, data: impl Into<Bytes>) -> Pending<()> {
        let data: Bytes = data.into();
        if data.is_empty() {
            return Self::failed("Die Aufnahme ist leer.");
        }
        if data.len() > MAX_BLOB_UP {
            return Self::failed("Die Aufnahme ist zu groß.");
        }
        let n = self.shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let Some(head) = encode(
            &Header::Blob {
                n,
                meta,
                size: data.len(),
            },
            MAX_UP_HEADER,
        ) else {
            return Self::failed("Ungültige Aufnahme.");
        };
        let (pending, answer) = self.register(n, |_| (), TRANSFER);
        let mut inner = self.shared.lock();
        let (Some(live), Ok(rt)) = (inner.live.clone(), runtime()) else {
            return Self::failed(OFFLINE);
        };
        inner.waiting.insert(n, answer);
        // Lehnt der Host ab, bricht das Schreiben ab; der Grund kommt als Antwort.
        rt.spawn(async move {
            if let Ok(send) = live.conn.open_uni().await {
                write_transfer(send, head, data).await;
            }
        });
        pending
    }

    /// Bittet um eine Datei; sie kommt als [`ClientEvent::Asset`], auch nach neuem Verbinden.
    pub fn request_asset(&self, id: &str) {
        let valid = (3..=100).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        {
            let mut i = self.shared.lock();
            if !valid || i.wanted.iter().any(|w| w == id) {
                return;
            }
            i.wanted.push(id.into());
        }
        self.shared.pump();
    }

    /// Sprach-Paket; geht offline oder bei Stau verloren.
    pub fn send_voice(&self, data: &[u8]) {
        if data.len() > MAX_VOICE {
            return;
        }
        if let Some(live) = &self.shared.lock().live {
            let _ = live.conn.send_datagram(Bytes::copy_from_slice(data));
        }
    }

    /// Wie [`Client::send_voice`], aber von jedem Faden aus (etwa aus dem Mikrofon-Rückruf).
    pub fn voice_sender(&self) -> impl Fn(&[u8]) + Send + 'static {
        let shared = self.shared.clone();
        move |data| {
            if data.len() > MAX_VOICE {
                return;
            }
            if let Some(live) = &shared.lock().live {
                let _ = live.conn.send_datagram(Bytes::copy_from_slice(data));
            }
        }
    }

    /// Empfangene Sprache direkt abgeben statt als [`ClientEvent::Voice`]; `None` stellt das zurück.
    pub fn set_voice_sink(&self, sink: Option<VoiceSink>) {
        self.shared.voice.set(sink);
    }

    pub fn stop(&self) {
        let Some(task) = self.task.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let _ = self.stop.send(true);
        if let Ok(rt) = runtime() {
            let _ = rt.block_on(async { timeout(Duration::from_secs(3), task).await });
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.stop();
    }
}

enum Outcome {
    Retry {
        reason: String,
        wait: Option<Duration>,
        was_online: bool,
    },
    End(Status),
}

async fn run(
    shared: Arc<Shared>,
    endpoint: Endpoint,
    addr: EndpointAddr,
    cfg: ClientConfig,
    mut stop: watch::Receiver<bool>,
) {
    let mut tries = 0;
    shared.status(Status::Connecting);
    loop {
        let outcome = tokio::select! {
            o = session(&shared, &endpoint, addr.clone(), &cfg) => Some(o),
            _ = stop.changed() => None,
        };
        let live = shared.lock().live.clone();
        shared.drop_live();
        if let Some(l) = live {
            l.conn.close(VarInt::from_u32(0), b"ende");
        }
        match outcome {
            None => break,
            Some(Outcome::End(status)) => {
                shared.status(status);
                endpoint.close().await;
                return;
            }
            Some(Outcome::Retry {
                reason,
                wait,
                was_online,
            }) => {
                if was_online {
                    tries = 0;
                }
                let wait =
                    wait.unwrap_or(Duration::from_secs(BACKOFF[tries.min(BACKOFF.len() - 1)]));
                tries += 1;
                shared.status(Status::Reconnecting { reason });
                tokio::select! {
                    _ = sleep(wait) => {}
                    _ = stop.changed() => break,
                }
            }
        }
    }
    let _ = timeout(Duration::from_secs(2), endpoint.close()).await;
    shared.status(Status::Closed);
}

fn retry(reason: &str, was_online: bool) -> Outcome {
    Outcome::Retry {
        reason: reason.into(),
        wait: None,
        was_online,
    }
}

fn denied(reason: String, text: String) -> Outcome {
    Outcome::End(Status::Denied { reason, text })
}

async fn session(
    shared: &Arc<Shared>,
    endpoint: &Endpoint,
    addr: EndpointAddr,
    cfg: &ClientConfig,
) -> Outcome {
    let hello = Control::Hello {
        v: PROTOCOL,
        profile: cfg.profile.clone(),
        password: cfg.password.clone(),
    };
    let Some(hello) = encode(&hello, 4096) else {
        return denied("profile".into(), "Ungültiges Spielerprofil.".into());
    };
    let start = async {
        let conn = endpoint.connect(addr, ALPN).await.ok()?;
        let (mut send, mut recv) = conn.open_bi().await.ok()?;
        send.write_chunk(hello).await.ok()?;
        let (msg, _) = read_frame::<Control>(&mut recv, MAX_DOWN).await?;
        Some((conn, send, recv, msg))
    };
    let Ok(Some((conn, mut send, mut recv, first))) = timeout(CONNECT, start).await else {
        return retry(
            "Die Verbindung kommt nicht zustande. Läuft die Runde und stimmt die Einladung?",
            false,
        );
    };
    let pid = match first {
        Control::Welcome { pid } => pid,
        Control::Denied { reason, text } => {
            conn.close(VarInt::from_u32(0), b"ok");
            return denied(reason, text);
        }
        _ => return retry("Fehlerhafte Daten empfangen.", false),
    };

    let (out, mut out_rx) = amc::unbounded_channel::<Bytes>();
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            if send.write_chunk(frame).await.is_err() {
                break;
            }
        }
    });
    shared.lock().live = Some(Live {
        conn: conn.clone(),
        out,
    });
    shared.status(Status::Online { pid });
    shared.pump();
    tasks.spawn(downloads(shared.clone(), conn.clone()));
    tasks.spawn(voice(shared.clone(), conn.clone()));
    read_control(shared, &conn, &mut recv).await
}

async fn read_control(shared: &Shared, conn: &Connection, recv: &mut RecvStream) -> Outcome {
    let end = loop {
        let Some((msg, _)) = read_frame::<Control>(recv, MAX_DOWN).await else {
            break retry("Verbindung zur Spielleitung verloren.", true);
        };
        match msg {
            Control::Msg { v } => shared.events.emit(ClientEvent::Message(v)),
            Control::Res { n, result, error } => {
                shared.answer(
                    n,
                    match error {
                        Some(e) => Err(e),
                        None => Ok(result.unwrap_or(Value::Null)),
                    },
                );
            }
            Control::AssetMissing { id } => {
                if shared.settle(&id) {
                    shared.events.emit(ClientEvent::AssetMissing { id });
                }
            }
            Control::Kick => break Outcome::End(Status::Kicked),
            Control::Replaced => break Outcome::End(Status::Replaced),
            Control::Denied { reason, text } => break denied(reason, text),
            Control::Bye => {
                break Outcome::Retry {
                    reason: "Die Spielleitung hat die Runde beendet.".into(),
                    wait: Some(Duration::from_secs(5)),
                    was_online: true,
                }
            }
            _ => {}
        }
    };
    conn.close(VarInt::from_u32(0), b"ok");
    end
}

async fn downloads(shared: Arc<Shared>, conn: Connection) {
    let mut jobs = JoinSet::new();
    loop {
        tokio::select! {
            stream = conn.accept_uni() => {
                let Ok(stream) = stream else { break };
                jobs.spawn(download(shared.clone(), stream));
            }
            Some(_) = jobs.join_next() => {}
        }
    }
}

async fn download(shared: Arc<Shared>, mut recv: RecvStream) {
    let job = async {
        let (head, _) = read_frame::<Header>(&mut recv, MAX_HEADER).await?;
        let size = match &head {
            Header::Asset { size, .. } | Header::Blob { size, .. } => *size,
        };
        if size > MAX_ASSET {
            return None;
        }
        Some((head, read_exact_grow(&mut recv, size).await?))
    };
    match timeout(TRANSFER, job).await.ok().flatten() {
        Some((Header::Asset { id, meta, .. }, data)) => {
            if shared.settle(&id) {
                shared.events.emit(ClientEvent::Asset { id, meta, data });
            }
        }
        Some((Header::Blob { meta, .. }, data)) => {
            shared.events.emit(ClientEvent::Blob { meta, data })
        }
        None => {}
    }
}

async fn voice(shared: Arc<Shared>, conn: Connection) {
    while let Ok(mut packet) = conn.read_datagram().await {
        let Some(&len) = packet.first() else { continue };
        let len = len as usize;
        if packet.len() < 1 + len {
            continue;
        }
        let _ = packet.split_to(1);
        let Ok(from) = String::from_utf8(packet.split_to(len).to_vec()) else {
            continue;
        };
        match shared.voice.get() {
            Some(sink) => sink(&from, &packet),
            None => shared
                .events
                .emit(ClientEvent::Voice { from, data: packet }),
        }
    }
}
