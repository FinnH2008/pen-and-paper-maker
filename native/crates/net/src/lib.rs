//! Netz der Pen-&-Paper-App: Host (Spielleitung) und Client (Spieler) direkt über iroh (QUIC),
//! ohne Portfreigabe. Die Schnittstelle ist synchron (für die GUI); Ereignisse kommen über Kanäle.
//! Wer ein Spieler ist, bestimmt immer der Host aus der Verbindung.

mod client;
mod host;
mod wire;

pub use bytes::Bytes;
pub use client::{Client, ClientConfig, ClientEvent, Pending, Status};
pub use host::{Asset, Host, HostConfig, HostEvent, Reply, To};
pub use wire::{Mode, Profile, MAX_ASSET, MAX_BLOB_UP, MAX_DOWN, MAX_UP, MAX_VOICE, PROTOCOL};

use std::sync::{mpsc, Arc, OnceLock};

/// Wird nach jedem neuen Ereignis aufgerufen, z. B. `egui::Context::request_repaint`.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetError(pub String);

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NetError {}

fn runtime() -> Result<&'static tokio::runtime::Runtime, NetError> {
    static RT: OnceLock<Option<tokio::runtime::Runtime>> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("pnp-net")
            .enable_all()
            .build()
            .ok()
    })
    .as_ref()
    .ok_or_else(|| NetError("Netzwerk-Laufzeit konnte nicht starten.".into()))
}

/// Nimmt Sprach-Pakete sofort an (Absender, Daten) – auf dem Netz-Faden, ohne auf die Oberfläche zu warten.
/// Beim Mitspieler ist ein leerer Absender die Spielleitung.
pub type VoiceSink = std::sync::Arc<dyn Fn(&str, &[u8]) + Send + Sync>;

#[derive(Default)]
struct VoiceSlot(std::sync::Mutex<Option<VoiceSink>>);

impl VoiceSlot {
    fn set(&self, sink: Option<VoiceSink>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = sink;
    }
    /// Den Griff erst holen, dann ohne Sperre rufen.
    fn get(&self) -> Option<VoiceSink> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

struct Emitter<E> {
    tx: mpsc::Sender<E>,
    wake: Option<Wake>,
}

impl<E> Clone for Emitter<E> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            wake: self.wake.clone(),
        }
    }
}

impl<E> Emitter<E> {
    fn emit(&self, event: E) {
        if self.tx.send(event).is_ok() {
            self.wake();
        }
    }

    fn wake(&self) {
        if let Some(w) = &self.wake {
            w();
        }
    }
}
