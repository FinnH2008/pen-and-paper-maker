//! Protokoll: ein Steuer-Stream je Spieler (u32-Länge + JSON), je Datei/Upload ein eigener Stream,
//! Sprache als Datagramme.

use std::time::{Duration, Instant};

use bytes::Bytes;
use iroh::endpoint::{
    presets, PortmapperConfig, QuicTransportConfig, RecvStream, SendStream, VarInt,
};
use iroh::{Endpoint, EndpointAddr, RelayMode, SecretKey, TransportAddr};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use crate::NetError;

pub const PROTOCOL: u32 = 1;
pub(crate) const ALPN: &[u8] = b"pnp-maker/net";
/// Bytes je Datei (Host → Spieler).
pub const MAX_ASSET: usize = 32 * 1024 * 1024;
/// Bytes je Nachricht Spieler → Host.
pub const MAX_UP: usize = 256 * 1024;
/// Bytes je Nachricht Host → Spieler.
pub const MAX_DOWN: usize = 32 * 1024 * 1024;
/// Bytes je Upload eines Spielers.
pub const MAX_BLOB_UP: usize = 1536 * 1024;
/// Bytes je Sprach-Paket.
pub const MAX_VOICE: usize = 1000;
pub(crate) const MAX_HEADER: usize = 64 * 1024;
pub(crate) const MAX_UP_HEADER: usize = 1000;
pub(crate) const HELLO: Duration = Duration::from_secs(20);
pub(crate) const TRANSFER: Duration = Duration::from_secs(120);

/// Wie die Verbindung zustande kommt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// Über das Internet: Vermittlung und notfalls Weiterleitung über die öffentlichen iroh-Relays.
    #[default]
    Internet,
    /// Nur direkt im Heimnetz, ohne fremde Server.
    Lan,
    /// Nur auf diesem Rechner (Tests).
    Loopback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// `#rrggbb`
    pub color: String,
    /// Geheimnis des Spielers, an dem der Host ihn wiedererkennt (6 bis 128 Zeichen).
    pub secret: String,
}

impl Profile {
    /// Prüft und säubert das Profil eines Spielers.
    pub(crate) fn clean(mut self) -> Option<Self> {
        if !(6..=128).contains(&self.secret.chars().count()) {
            return None;
        }
        let name: String = self
            .name
            .chars()
            .filter(|c| {
                !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            .collect();
        self.name = name.trim().chars().take(40).collect();
        if self.name.is_empty() {
            self.name = "Spieler".into();
        }
        let hex = self
            .color
            .strip_prefix('#')
            .is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if !hex {
            self.color = "#5b9bd5".into();
        }
        Some(self)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub(crate) enum Control {
    // Spieler → Host
    Hello {
        v: u32,
        profile: Profile,
        password: String,
    },
    Action {
        n: u64,
        action: Value,
    },
    Asset {
        id: String,
    },
    // Host → Spieler
    Welcome {
        pid: String,
    },
    Denied {
        reason: String,
        text: String,
    },
    Msg {
        v: Value,
    },
    Res {
        n: u64,
        result: Option<Value>,
        error: Option<String>,
    },
    AssetMissing {
        id: String,
    },
    Kick,
    Replaced,
    Bye,
}

/// Kopf eines Datei-Streams.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub(crate) enum Header {
    Asset {
        id: String,
        meta: Value,
        size: usize,
    },
    Blob {
        n: u64,
        meta: Value,
        size: usize,
    },
}

/// JSON mit vorangestellter Länge. `None`, wenn zu groß.
pub(crate) fn encode<T: Serialize>(msg: &T, max: usize) -> Option<Bytes> {
    let mut buf = vec![0u8; 4];
    serde_json::to_writer(&mut buf, msg).ok()?;
    let len = buf.len() - 4;
    if len > max {
        return None;
    }
    buf[..4].copy_from_slice(&(len as u32).to_le_bytes());
    Some(buf.into())
}

/// Liest eine Nachricht; `None` bei Ende, Unsinn oder Überlänge. Zweiter Wert: Länge.
pub(crate) async fn read_frame<T: DeserializeOwned>(
    recv: &mut RecvStream,
    max: usize,
) -> Option<(T, usize)> {
    let mut len = [0u8; 4];
    recv.read_exact(&mut len).await.ok()?;
    let len = u32::from_le_bytes(len) as usize;
    if len > max {
        return None;
    }
    // Wächst mit den Daten: eine große angekündigte Länge allein belegt keinen Speicher.
    let buf = read_exact_grow(recv, len).await?;
    Some((serde_json::from_slice(&buf).ok()?, len))
}

pub(crate) async fn read_exact_grow(recv: &mut RecvStream, len: usize) -> Option<Vec<u8>> {
    let mut buf = Vec::with_capacity(len.min(64 * 1024));
    while buf.len() < len {
        let chunk = recv.read_chunk(len - buf.len()).await.ok()??;
        buf.extend_from_slice(&chunk);
    }
    Some(buf)
}

/// Schreibt Kopf und Daten in einen eigenen Stream und wartet, bis die Gegenseite alles hat.
pub(crate) async fn write_transfer(mut send: SendStream, head: Bytes, data: Bytes) -> bool {
    let job = async {
        send.write_chunk(head).await.ok()?;
        send.write_chunk(data).await.ok()?;
        send.finish().ok()?;
        send.stopped().await.ok()
    };
    tokio::time::timeout(TRANSFER, job)
        .await
        .ok()
        .flatten()
        .is_some()
}

/// Begrenzt Tiefe und Menge der Daten eines Spielers.
pub(crate) fn sane(v: &Value) -> bool {
    fn walk(v: &Value, depth: usize, count: &mut usize) -> bool {
        *count += 1;
        if *count > 40_000 || depth > 12 {
            return false;
        }
        match v {
            Value::String(s) => s.len() <= 100_000,
            Value::Array(a) => a.iter().all(|x| walk(x, depth + 1, count)),
            Value::Object(o) => o.values().all(|x| walk(x, depth + 1, count)),
            _ => true,
        }
    }
    walk(v, 0, &mut 0)
}

/// Vorratsbehälter zur Ratenbegrenzung.
pub(crate) struct Bucket {
    size: f64,
    per_sec: f64,
    left: f64,
    at: Instant,
}

impl Bucket {
    pub fn new(size: f64, per_sec: f64) -> Self {
        Self {
            size,
            per_sec,
            left: size,
            at: Instant::now(),
        }
    }

    pub fn take(&mut self, n: usize) -> bool {
        let now = Instant::now();
        self.left = self
            .size
            .min(self.left + now.duration_since(self.at).as_secs_f64() * self.per_sec);
        self.at = now;
        if self.left < n as f64 {
            return false;
        }
        self.left -= n as f64;
        true
    }
}

pub(crate) async fn bind(
    mode: Mode,
    key: SecretKey,
    port: u16,
    host: bool,
) -> Result<Endpoint, NetError> {
    let fail = |e: &dyn std::fmt::Display| NetError(format!("Netzwerk nicht verfügbar: {e}"));
    // Was die Gegenseite öffnen darf: Spieler nur den Steuer-Stream und wenige Uploads.
    let (bi, uni) = if host { (1u32, 4u32) } else { (0, 16) };
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(bi))
        .max_concurrent_uni_streams(VarInt::from_u32(uni))
        .max_idle_timeout(Some(
            Duration::from_secs(20).try_into().map_err(|e| fail(&e))?,
        ))
        .keep_alive_interval(Duration::from_secs(5))
        .datagram_receive_buffer_size(Some(64 * 1024))
        .datagram_send_buffer_size(32 * 1024)
        .build();
    let mut b = match mode {
        Mode::Internet => Endpoint::builder(presets::N0),
        _ => Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .portmapper_config(PortmapperConfig::Disabled),
    };
    b = b.secret_key(key).transport_config(transport);
    if host {
        b = b.alpns(vec![ALPN.to_vec()]);
    }
    if mode == Mode::Loopback {
        b = b
            .clear_ip_transports()
            .bind_addr(("127.0.0.1", port))
            .map_err(|e| fail(&e))?;
    } else if port != 0 {
        b = b.bind_addr(("0.0.0.0", port)).map_err(|e| fail(&e))?;
    }
    b.bind().await.map_err(|e| fail(&e))
}

/// Die Adresse, die in die Einladung kommt.
pub(crate) fn invite_addr(endpoint: &Endpoint, mode: Mode) -> EndpointAddr {
    if mode == Mode::Loopback {
        EndpointAddr::from_parts(
            endpoint.id(),
            endpoint.bound_sockets().into_iter().map(TransportAddr::Ip),
        )
    } else {
        endpoint.addr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_and_limits() {
        let p = Profile {
            name: " a\u{202e}\nb ".into(),
            color: "red".into(),
            secret: "123456".into(),
        };
        let p = p.clean().unwrap();
        assert_eq!((p.name.as_str(), p.color.as_str()), ("ab", "#5b9bd5"));
        assert!(Profile {
            secret: "1".into(),
            ..p
        }
        .clean()
        .is_none());
        let mut deep = Value::Null;
        for _ in 0..13 {
            deep = Value::Array(vec![deep]);
        }
        assert!(!sane(&deep));
        let mut b = Bucket::new(2.0, 0.0);
        assert!(b.take(2) && !b.take(1));
        assert!(encode(&"x".repeat(10), 5).is_none());
    }
}
