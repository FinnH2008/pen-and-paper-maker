//! Die Spielleitung: nimmt Spieler an, prüft und begrenzt ihre Nachrichten und meldet sie der App.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bytes::Bytes;
use iroh::endpoint::{Connection, Incoming, RecvStream, SendStream, VarInt};
use iroh::{Endpoint, SecretKey};
use iroh_tickets::endpoint::EndpointTicket;
use serde_json::Value;
use tokio::sync::{mpsc as amc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use crate::wire::*;
use crate::{runtime, Emitter, NetError, VoiceSink, VoiceSlot, Wake};

const MAX_PENDING: usize = 16;
const MAX_BLOB_BUSY: usize = 2;
const MAX_QUEUED: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct HostConfig {
    /// Leer = kein Passwort.
    pub password: String,
    /// Gespeichert (siehe [`Host::secret_key`]) bleibt die Einladung über Neustarts gültig.
    pub secret_key: Option<[u8; 32]>,
    pub max_players: usize,
    pub mode: Mode,
    /// Fester UDP-Port, 0 = beliebig (Portfreigabe ist nicht nötig).
    pub port: u16,
    pub wake: Option<Wake>,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            password: String::new(),
            secret_key: None,
            max_players: 16,
            mode: Mode::Internet,
            port: 0,
            wake: None,
        }
    }
}

/// Antwortkanal zu einem Ereignis. Wird er verworfen, gilt die Anfrage als gescheitert.
#[derive(Debug)]
pub struct Reply<T>(oneshot::Sender<T>);

impl<T> Reply<T> {
    /// `false`, wenn niemand mehr auf die Antwort wartet.
    pub fn send(self, value: T) -> bool {
        self.0.send(value).is_ok()
    }

    fn pair() -> (Self, oneshot::Receiver<T>) {
        let (tx, rx) = oneshot::channel();
        (Self(tx), rx)
    }
}

#[derive(Debug, Clone)]
pub struct Asset {
    pub meta: Value,
    pub data: Bytes,
}

#[derive(Debug)]
pub enum HostEvent {
    /// Einladung zum Kopieren ist bereit. `relay` = über das Internet erreichbar.
    Ready {
        ticket: String,
        relay: bool,
    },
    /// Jemand will beitreten: mit `Ok(pid)` annehmen oder mit `Err(Grund)` ablehnen.
    Join {
        profile: Profile,
        reply: Reply<Result<String, String>>,
    },
    /// Verbunden: ab jetzt erreicht `send` diese Person (z. B. den Spielstand schicken).
    Joined {
        pid: String,
    },
    Leave {
        pid: String,
    },
    Action {
        pid: String,
        action: Value,
        reply: Reply<Result<Value, String>>,
    },
    Asset {
        pid: String,
        id: String,
        reply: Reply<Option<Asset>>,
    },
    /// `meta` stammt ungeprüft vom Spieler.
    Blob {
        pid: String,
        meta: Value,
        data: Vec<u8>,
        reply: Reply<Result<(), String>>,
    },
    Voice {
        pid: String,
        data: Bytes,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum To<'a> {
    All,
    Player(&'a str),
}

impl To<'_> {
    fn matches(self, pid: &str) -> bool {
        match self {
            To::All => true,
            To::Player(p) => p == pid,
        }
    }
}

enum Out {
    Frame(Bytes),
    /// Letzte Nachricht, danach wird getrennt.
    Last(Bytes),
}

struct Peer {
    pid: String,
    conn: Connection,
    out: amc::UnboundedSender<Out>,
    blobs: amc::UnboundedSender<(Bytes, Bytes)>,
    queued: Arc<AtomicUsize>,
    /// Entfernt: bekommt nichts mehr, Aktionen zählen nicht.
    gone: Arc<AtomicBool>,
}

impl Peer {
    fn reserve(&self, n: usize) -> bool {
        if self.queued.fetch_add(n, Ordering::Relaxed) + n > MAX_QUEUED {
            // Die Gegenseite nimmt nichts mehr ab.
            self.conn.close(VarInt::from_u32(1), b"zu langsam");
            return false;
        }
        true
    }

    fn frame(&self, frame: Bytes) -> bool {
        !self.gone.load(Ordering::Relaxed)
            && self.reserve(frame.len())
            && self.out.send(Out::Frame(frame)).is_ok()
    }

    fn last(&self, msg: &Control) {
        if !self.gone.swap(true, Ordering::Relaxed) {
            if let Some(f) = encode(msg, MAX_DOWN) {
                let _ = self.out.send(Out::Last(f));
            }
        }
    }
}

struct Upload {
    count: Bucket,
    bytes: Bucket,
}

#[derive(Default)]
struct State {
    /// Angenommene Verbindungen.
    peers: HashMap<u64, Peer>,
    next: u64,
    fails: Vec<Instant>,
    /// Ratenbegrenzung der Uploads je Spieler; gilt auch nach neuem Verbinden.
    uploads: HashMap<String, Upload>,
}

struct Shared {
    state: Mutex<State>,
    pending: AtomicUsize,
    stopped: AtomicBool,
    password: String,
    max_players: usize,
    events: Emitter<HostEvent>,
    voice: VoiceSlot,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn present(&self, pid: &str) -> bool {
        self.lock().peers.values().any(|p| p.pid == pid)
    }
}

pub struct Host {
    shared: Arc<Shared>,
    endpoint: Endpoint,
    mode: Mode,
    events: mpsc::Receiver<HostEvent>,
}

impl Host {
    /// Öffnet die Runde. Die Einladung folgt als [`HostEvent::Ready`].
    pub fn start(cfg: HostConfig) -> Result<Self, NetError> {
        let rt = runtime()?;
        let key = cfg
            .secret_key
            .map(|k| SecretKey::from_bytes(&k))
            .unwrap_or_else(SecretKey::generate);
        let endpoint = rt.block_on(bind(cfg.mode, key, cfg.port, true))?;
        let (tx, events) = mpsc::channel();
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            pending: AtomicUsize::new(0),
            stopped: AtomicBool::new(false),
            password: cfg.password.chars().take(100).collect(),
            max_players: cfg.max_players,
            events: Emitter { tx, wake: cfg.wake },
            voice: VoiceSlot::default(),
        });
        let (s, ep, mode) = (shared.clone(), endpoint.clone(), cfg.mode);
        rt.spawn(async move {
            let relay = mode == Mode::Internet
                && timeout(Duration::from_secs(15), ep.online()).await.is_ok();
            let ticket = EndpointTicket::new(invite_addr(&ep, mode)).to_string();
            s.events.emit(HostEvent::Ready { ticket, relay });
        });
        let (s, ep) = (shared.clone(), endpoint.clone());
        rt.spawn(async move {
            while let Some(incoming) = ep.accept().await {
                if s.stopped.load(Ordering::Relaxed)
                    || s.pending.load(Ordering::Relaxed) >= MAX_PENDING
                {
                    incoming.refuse();
                    continue;
                }
                s.pending.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(serve(s.clone(), incoming));
            }
        });
        Ok(Self {
            shared,
            endpoint,
            mode: cfg.mode,
            events,
        })
    }

    pub fn try_event(&self) -> Option<HostEvent> {
        self.events.try_recv().ok()
    }

    pub fn wait_event(&self, wait: Duration) -> Option<HostEvent> {
        self.events.recv_timeout(wait).ok()
    }

    /// Die Einladung mit den aktuellen Adressen.
    pub fn ticket(&self) -> String {
        EndpointTicket::new(invite_addr(&self.endpoint, self.mode)).to_string()
    }

    pub fn secret_key(&self) -> [u8; 32] {
        self.endpoint.secret_key().to_bytes()
    }

    pub fn players(&self) -> Vec<String> {
        self.shared
            .lock()
            .peers
            .values()
            .filter(|p| !p.gone.load(Ordering::Relaxed))
            .map(|p| p.pid.clone())
            .collect()
    }

    /// `false`, wenn die Nachricht zu groß ist.
    pub fn send(&self, to: To, value: &Value) -> bool {
        #[derive(serde::Serialize)]
        struct Msg<'a> {
            t: &'static str,
            v: &'a Value,
        }
        let Some(frame) = encode(&Msg { t: "msg", v: value }, MAX_DOWN) else {
            return false;
        };
        for p in self
            .shared
            .lock()
            .peers
            .values()
            .filter(|p| to.matches(&p.pid))
        {
            p.frame(frame.clone());
        }
        true
    }

    /// Schickt Daten (z. B. eine erzeugte Stimme). Eigener Stream: die Reihenfolge zu `send` ist nicht fest.
    pub fn send_blob(&self, to: To, meta: &Value, data: impl Into<Bytes>) -> bool {
        let data: Bytes = data.into();
        if data.is_empty() || data.len() > MAX_ASSET {
            return false;
        }
        let Some(head) = encode(
            &Header::Blob {
                n: 0,
                meta: meta.clone(),
                size: data.len(),
            },
            MAX_HEADER,
        ) else {
            return false;
        };
        for p in self
            .shared
            .lock()
            .peers
            .values()
            .filter(|p| to.matches(&p.pid))
        {
            if !p.gone.load(Ordering::Relaxed) && p.reserve(data.len()) {
                let _ = p.blobs.send((head.clone(), data.clone()));
            }
        }
        true
    }

    /// Sprach-Paket der Spielleitung (Absender beim Client ist leer).
    pub fn send_voice(&self, to: To, data: &[u8]) {
        if data.len() <= MAX_VOICE {
            voice_out(&self.shared, "", data, |pid| to.matches(pid));
        }
    }

    /// Eigene Sprach-Pakete an alle, von jedem Faden aus (etwa aus dem Mikrofon-Rückruf).
    pub fn voice_sender(&self) -> impl Fn(&[u8]) + Send + 'static {
        let shared = self.shared.clone();
        move |data| {
            if data.len() <= MAX_VOICE {
                voice_out(&shared, "", data, |_| true);
            }
        }
    }

    /// Empfangene Sprache direkt abgeben statt als [`HostEvent::Voice`]; `None` stellt das zurück.
    pub fn set_voice_sink(&self, sink: Option<VoiceSink>) {
        self.shared.voice.set(sink);
    }

    pub fn kick(&self, pid: &str) {
        for p in self.shared.lock().peers.values().filter(|p| p.pid == pid) {
            p.last(&Control::Kick);
        }
    }

    pub fn stop(&self) {
        if self.shared.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        for p in self.shared.lock().peers.values() {
            p.last(&Control::Bye);
        }
        if let Ok(rt) = runtime() {
            rt.block_on(async {
                for _ in 0..50 {
                    if self.shared.lock().peers.is_empty() {
                        break;
                    }
                    sleep(Duration::from_millis(20)).await;
                }
                let _ = timeout(Duration::from_secs(2), self.endpoint.close()).await;
            });
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

fn voice_out(shared: &Shared, from: &str, data: &[u8], to: impl Fn(&str) -> bool) {
    let Ok(len) = u8::try_from(from.len()) else {
        return;
    };
    let packet: Bytes = [&[len], from.as_bytes(), data].concat().into();
    for p in shared.lock().peers.values() {
        if !p.gone.load(Ordering::Relaxed) && to(&p.pid) {
            // Verlorene Pakete sind bei Sprache egal.
            let _ = p.conn.send_datagram(packet.clone());
        }
    }
}

async fn write_loop(
    mut send: SendStream,
    conn: Connection,
    mut rx: amc::UnboundedReceiver<Out>,
    queued: Arc<AtomicUsize>,
) {
    while let Some(out) = rx.recv().await {
        let (frame, last) = match out {
            Out::Frame(f) => (f, false),
            Out::Last(f) => (f, true),
        };
        let len = frame.len();
        if send.write_chunk(frame).await.is_err() {
            break;
        }
        if last {
            let _ = send.finish();
            // Der Client trennt selbst, sobald er das gelesen hat.
            let _ = timeout(Duration::from_millis(500), conn.closed()).await;
            conn.close(VarInt::from_u32(0), b"ende");
            break;
        }
        queued.fetch_sub(len, Ordering::Relaxed);
    }
}

/// Ablehnung vor der Aufnahme.
async fn deny(conn: &Connection, send: &mut SendStream, reason: &str, text: &str) {
    let msg = Control::Denied {
        reason: reason.into(),
        text: text.chars().take(200).collect(),
    };
    if let Some(f) = encode(&msg, MAX_DOWN) {
        let _ = send.write_chunk(f).await;
        let _ = send.finish();
        let _ = timeout(Duration::from_secs(1), conn.closed()).await;
    }
    conn.close(VarInt::from_u32(0), b"abgelehnt");
}

/// Begrüßung: Verbindung, Steuer-Stream und Kennung, die die App vergeben hat.
async fn hello(
    shared: &Arc<Shared>,
    incoming: Incoming,
) -> Option<(Connection, SendStream, RecvStream, String)> {
    let start = async {
        let conn = incoming.accept().ok()?.await.ok()?;
        let (send, mut recv) = conn.accept_bi().await.ok()?;
        let (msg, _) = read_frame::<Control>(&mut recv, 4096).await?;
        Some((conn, send, recv, msg))
    };
    let (conn, mut send, recv, msg) = timeout(HELLO, start).await.ok()??;
    let Control::Hello {
        v,
        profile,
        password,
    } = msg
    else {
        return None;
    };
    if v != PROTOCOL {
        deny(
            &conn,
            &mut send,
            "version",
            "Die Versionen passen nicht zusammen. Bitte aktualisiert die App.",
        )
        .await;
        return None;
    }
    let Some(profile) = profile.clean() else {
        deny(&conn, &mut send, "profile", "Ungültiges Spielerprofil.").await;
        return None;
    };
    if !shared.password.is_empty() {
        let error = {
            let mut st = shared.lock();
            st.fails.retain(|t| t.elapsed() < Duration::from_secs(60));
            if st.fails.len() >= 20 {
                Some("Zu viele Fehlversuche. Bitte eine Minute warten.")
            } else if password != shared.password {
                st.fails.push(Instant::now());
                Some("Falsches Passwort.")
            } else {
                None
            }
        };
        if let Some(text) = error {
            deny(&conn, &mut send, "password", text).await;
            return None;
        }
    }
    let (reply, answer) = Reply::pair();
    shared.events.emit(HostEvent::Join { profile, reply });
    match answer.await {
        Ok(Ok(pid)) if !pid.is_empty() && pid.len() <= 64 => Some((conn, send, recv, pid)),
        other => {
            let text = match other {
                Ok(Err(e)) => e,
                _ => "Beitritt nicht möglich.".into(),
            };
            deny(&conn, &mut send, "join", &text).await;
            None
        }
    }
}

async fn serve(shared: Arc<Shared>, incoming: Incoming) {
    let greeted = hello(&shared, incoming).await;
    shared.pending.fetch_sub(1, Ordering::Relaxed);
    let Some((conn, mut send, recv, pid)) = greeted else {
        return;
    };

    let (out, out_rx) = amc::unbounded_channel();
    let (blobs, blob_rx) = amc::unbounded_channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let gone = Arc::new(AtomicBool::new(false));
    let peer = Peer {
        pid: pid.clone(),
        conn: conn.clone(),
        out: out.clone(),
        blobs,
        queued: queued.clone(),
        gone: gone.clone(),
    };

    // Inzwischen getrennt: nicht als anwesend stehen lassen.
    let dead = conn.close_reason().is_some() || shared.stopped.load(Ordering::Relaxed);
    let id = {
        let mut st = shared.lock();
        let others = st.peers.values().filter(|p| p.pid != pid).count();
        let same: Vec<u64> = st
            .peers
            .iter()
            .filter(|(_, p)| p.pid == pid)
            .map(|(id, _)| *id)
            .collect();
        if dead || (same.is_empty() && others >= shared.max_players) {
            None
        } else {
            // Alte Verbindungen zuerst austragen, damit sie kein Leave melden.
            for id in same {
                if let Some(old) = st.peers.remove(&id) {
                    old.last(&Control::Replaced);
                }
            }
            if let Some(f) = encode(&Control::Welcome { pid: pid.clone() }, MAX_DOWN) {
                peer.frame(f);
            }
            st.next += 1;
            let id = st.next;
            st.peers.insert(id, peer);
            shared.events.emit(HostEvent::Joined { pid: pid.clone() });
            Some(id)
        }
    };
    let Some(id) = id else {
        if !shared.present(&pid) {
            shared.events.emit(HostEvent::Leave { pid });
        }
        deny(&conn, &mut send, "full", "Die Runde ist voll.").await;
        return;
    };

    let writer = tokio::spawn(write_loop(send, conn.clone(), out_rx, queued.clone()));
    let session = Session {
        shared: shared.clone(),
        conn: conn.clone(),
        pid: pid.clone(),
        out,
        queued: queued.clone(),
        gone,
    };
    let mut tasks = JoinSet::new();
    let (asset_tx, asset_rx) = amc::unbounded_channel();
    let wanted = Arc::new(Mutex::new(HashSet::new()));
    tasks.spawn(session.clone().assets(asset_rx, wanted.clone()));
    tasks.spawn(session.clone().blobs_down(blob_rx, queued));
    tasks.spawn(session.clone().uploads());
    tasks.spawn(session.clone().voice());
    session.control(recv, asset_tx, wanted).await;

    conn.close(VarInt::from_u32(0), b"ende");
    drop(tasks);
    writer.abort();
    let was_listed = shared.lock().peers.remove(&id).is_some();
    if was_listed && !shared.present(&pid) {
        shared.events.emit(HostEvent::Leave { pid });
    }
}

#[derive(Clone)]
struct Session {
    shared: Arc<Shared>,
    conn: Connection,
    pid: String,
    out: amc::UnboundedSender<Out>,
    queued: Arc<AtomicUsize>,
    gone: Arc<AtomicBool>,
}

type Wanted = Arc<Mutex<HashSet<String>>>;

impl Session {
    fn gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }

    fn reply(&self, msg: &Control) {
        if !self.gone() {
            let frame = encode(msg, MAX_DOWN).or_else(|| {
                let n = if let Control::Res { n, .. } = msg {
                    *n
                } else {
                    0
                };
                encode(
                    &Control::Res {
                        n,
                        result: None,
                        error: Some("Antwort zu groß.".into()),
                    },
                    MAX_DOWN,
                )
            });
            if let Some(f) = frame {
                // Die Warteschlangen-Grenze gilt nur fürs Senden der App; Antworten begrenzen die Raten.
                self.queued.fetch_add(f.len(), Ordering::Relaxed);
                let _ = self.out.send(Out::Frame(f));
            }
        }
    }

    fn fail(&self, n: u64, error: &str) {
        self.reply(&Control::Res {
            n,
            result: None,
            error: Some(error.into()),
        });
    }

    /// Steuer-Stream: Aktionen nacheinander, Bitten um Dateien.
    async fn control(
        &self,
        mut recv: RecvStream,
        assets: amc::UnboundedSender<String>,
        wanted: Wanted,
    ) {
        let mut msgs = Bucket::new(80.0, 30.0);
        let mut files = Bucket::new(300.0, 100.0);
        let mut bytes = Bucket::new(2e6, 200_000.0);
        let mut strikes = 0;
        while strikes <= 500 {
            let Some((msg, len)) = read_frame::<Control>(&mut recv, MAX_UP).await else {
                break;
            };
            if !bytes.take(len) {
                break;
            }
            match msg {
                _ if self.gone() => {}
                // Eigenes Kontingent, damit viele Bilder keine Aktionen verdrängen.
                Control::Asset { id } => {
                    let valid = (3..=100).contains(&id.len())
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                    if !files.take(1) {
                        strikes += 1;
                        if valid {
                            self.reply(&Control::AssetMissing { id });
                        }
                    } else if valid {
                        let mut set = wanted.lock().unwrap_or_else(|e| e.into_inner());
                        if set.len() < 500 && set.insert(id.clone()) {
                            let _ = assets.send(id);
                        }
                    }
                }
                Control::Action { n, action } => {
                    if !msgs.take(1) {
                        strikes += 1;
                        self.fail(n, "Zu viele Aktionen, bitte kurz warten.");
                    } else if !sane(&action) {
                        strikes += 10;
                        self.fail(n, "Ungültige Aktion.");
                    } else {
                        let (reply, answer) = Reply::pair();
                        // Wer handelt, bestimmt allein die Verbindung.
                        self.shared.events.emit(HostEvent::Action {
                            pid: self.pid.clone(),
                            action,
                            reply,
                        });
                        match answer.await {
                            Ok(Ok(v)) => self.reply(&Control::Res {
                                n,
                                result: Some(v),
                                error: None,
                            }),
                            Ok(Err(e)) => self.fail(n, &e),
                            Err(_) => self.fail(n, "Die Aktion konnte nicht ausgeführt werden."),
                        }
                    }
                }
                _ => strikes += 10,
            }
        }
    }

    async fn assets(self, mut rx: amc::UnboundedReceiver<String>, wanted: Wanted) {
        let mut served: HashMap<String, u32> = HashMap::new();
        while let Some(id) = rx.recv().await {
            let mut sent = false;
            // Dieselbe Datei höchstens dreimal je Verbindung.
            if served.get(&id).copied().unwrap_or(0) < 3 {
                let (reply, answer) = Reply::pair();
                self.shared.events.emit(HostEvent::Asset {
                    pid: self.pid.clone(),
                    id: id.clone(),
                    reply,
                });
                if let Ok(Some(a)) = answer.await {
                    let head = Header::Asset {
                        id: id.clone(),
                        meta: a.meta,
                        size: a.data.len(),
                    };
                    if let (true, Some(head)) =
                        (a.data.len() <= MAX_ASSET, encode(&head, MAX_HEADER))
                    {
                        *served.entry(id.clone()).or_default() += 1;
                        let Ok(send) = self.conn.open_uni().await else {
                            return;
                        };
                        write_transfer(send, head, a.data).await;
                        sent = true;
                    }
                }
            }
            wanted.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            if !sent {
                self.reply(&Control::AssetMissing { id });
            }
        }
    }

    async fn blobs_down(
        self,
        mut rx: amc::UnboundedReceiver<(Bytes, Bytes)>,
        queued: Arc<AtomicUsize>,
    ) {
        while let Some((head, data)) = rx.recv().await {
            let len = data.len();
            let Ok(send) = self.conn.open_uni().await else {
                return;
            };
            write_transfer(send, head, data).await;
            queued.fetch_sub(len, Ordering::Relaxed);
        }
    }

    async fn uploads(self) {
        let busy = Arc::new(AtomicUsize::new(0));
        let mut jobs = JoinSet::new();
        loop {
            tokio::select! {
                stream = self.conn.accept_uni() => {
                    let Ok(stream) = stream else { break };
                    jobs.spawn(self.clone().upload(stream, busy.clone()));
                }
                Some(_) = jobs.join_next() => {}
            }
        }
    }

    fn allow_upload(&self, size: usize) -> bool {
        let mut st = self.shared.lock();
        let u = st
            .uploads
            .entry(self.pid.clone())
            .or_insert_with(|| Upload {
                count: Bucket::new(6.0, 0.3),
                bytes: Bucket::new(5e6, 100_000.0),
            });
        u.count.take(1) && u.bytes.take(size)
    }

    async fn upload(self, mut recv: RecvStream, busy: Arc<AtomicUsize>) {
        let head = timeout(HELLO, read_frame::<Header>(&mut recv, MAX_UP_HEADER)).await;
        let Ok(Some((Header::Blob { n, meta, size }, _))) = head else {
            // Zu groß oder unverständlich schickt kein echter Client.
            self.conn.close(VarInt::from_u32(1), b"Upload");
            return;
        };
        if size == 0 || size > MAX_BLOB_UP {
            self.conn.close(VarInt::from_u32(1), b"Upload");
            return;
        }
        if self.gone() {
            return;
        }
        let error = if !sane(&meta) {
            Some("Ungültige Aufnahme.")
        } else if busy.load(Ordering::Relaxed) >= MAX_BLOB_BUSY || !self.allow_upload(size) {
            Some("Zu viele Aufnahmen, bitte kurz warten.")
        } else {
            None
        };
        if let Some(error) = error {
            self.fail(n, error);
            let _ = recv.stop(VarInt::from_u32(1));
            return;
        }
        busy.fetch_add(1, Ordering::Relaxed);
        let data = timeout(TRANSFER, read_exact_grow(&mut recv, size))
            .await
            .ok()
            .flatten();
        let result = match data {
            Some(data) => {
                let (reply, answer) = Reply::pair();
                self.shared.events.emit(HostEvent::Blob {
                    pid: self.pid.clone(),
                    meta,
                    data,
                    reply,
                });
                answer
                    .await
                    .unwrap_or_else(|_| Err("Die Aufnahme konnte nicht verarbeitet werden.".into()))
            }
            None => Err("Die Aufnahme ist unvollständig.".into()),
        };
        busy.fetch_sub(1, Ordering::Relaxed);
        self.reply(&Control::Res {
            n,
            result: None,
            error: result.err(),
        });
    }

    async fn voice(self) {
        // 20-ms-Pakete sind 50 je Sekunde.
        let mut packets = Bucket::new(150.0, 75.0);
        let mut bytes = Bucket::new(64_000.0, 32_000.0);
        while let Ok(data) = self.conn.read_datagram().await {
            if self.gone() || data.len() > MAX_VOICE || !packets.take(1) || !bytes.take(data.len())
            {
                continue;
            }
            voice_out(&self.shared, &self.pid, &data, |pid| pid != self.pid);
            match self.shared.voice.get() {
                Some(sink) => sink(&self.pid, &data),
                None => self.shared.events.emit(HostEvent::Voice {
                    pid: self.pid.clone(),
                    data,
                }),
            }
        }
    }
}
