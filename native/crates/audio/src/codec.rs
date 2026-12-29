//! Sprach-Chat-Kodierung: Opus (48 kHz mono, 20 ms) in kleinen Paketen.
//! Aufbau: `[Version, Folgenummer lo, hi, Opus-Daten]`. Die Folgenummer zählt Rahmen, auch die verschwiegenen.

use std::ptr;

#[allow(clippy::unsafe_removed_from_name)]
use unsafe_libopus as libopus;

/// Abtastwerte je Paket (20 ms).
pub const FRAME: usize = 960;
/// Höchstgröße eines Pakets (bleibt unter der Grenze von pnp-net).
pub const MAX_PACKET: usize = 900;
const VERSION: u8 = 1;
const HEADER: usize = 3;

pub struct Encoder {
    raw: *mut libopus::OpusEncoder,
    seq: u16,
}

// SAFETY: Der Zustand gehört allein dieser Struktur und hat keinen Thread-Bezug.
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new() -> Self {
        let mut err = 0;
        // SAFETY: gültige Parameter; das Ergebnis wird geprüft und in Drop freigegeben.
        let raw = unsafe { libopus::opus_encoder_create(48_000, 1, libopus::OPUS_APPLICATION_VOIP, &mut err) };
        assert!(!raw.is_null() && err == libopus::OPUS_OK, "Opus-Kodierer: {err}");
        let set = [
            (libopus::OPUS_SET_BITRATE_REQUEST, 32_000),
            (libopus::OPUS_SET_INBAND_FEC_REQUEST, 1),
            (libopus::OPUS_SET_PACKET_LOSS_PERC_REQUEST, 10),
            (libopus::OPUS_SET_COMPLEXITY_REQUEST, 7),
            (libopus::OPUS_SET_SIGNAL_REQUEST, libopus::OPUS_SIGNAL_VOICE),
        ];
        for (request, value) in set {
            // SAFETY: jede dieser Anfragen erwartet genau einen i32.
            unsafe { libopus::opus_encoder_ctl_impl(raw, request, unsafe_libopus::varargs!(value)) };
        }
        Encoder { raw, seq: 0 }
    }

    /// Kodiert genau [`FRAME`] Werte zu einem Paket.
    pub fn encode(&mut self, frame: &[f32]) -> Option<Vec<u8>> {
        assert_eq!(frame.len(), FRAME);
        let mut out = vec![0u8; MAX_PACKET];
        out[0] = VERSION;
        out[1..HEADER].copy_from_slice(&self.seq.to_le_bytes());
        self.seq = self.seq.wrapping_add(1);
        let room = (MAX_PACKET - HEADER) as i32;
        // SAFETY: frame hat FRAME Werte, hinter dem Kopf sind `room` Bytes frei.
        let n = unsafe {
            libopus::opus_encode_float(self.raw, frame.as_ptr(), FRAME as i32, out[HEADER..].as_mut_ptr(), room)
        };
        (n > 0).then(|| {
            out.truncate(HEADER + n as usize);
            out
        })
    }

    /// Ein Rahmen wurde nicht gesendet (Sprechpause).
    pub fn skip(&mut self) {
        self.seq = self.seq.wrapping_add(1);
    }
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: raw stammt aus opus_encoder_create und wird nur hier freigegeben.
        unsafe { libopus::opus_encoder_destroy(self.raw) }
    }
}

/// Zerlegt ein Paket in Folgenummer und Opus-Daten.
pub fn parse(packet: &[u8]) -> Option<(u16, &[u8])> {
    let ok = packet.len() > HEADER && packet.len() <= 1000 && packet[0] == VERSION;
    ok.then(|| (u16::from_le_bytes([packet[1], packet[2]]), &packet[HEADER..]))
}

pub struct Decoder {
    raw: *mut libopus::OpusDecoder,
}

// SAFETY: wie beim Kodierer.
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Self {
        let mut err = 0;
        // SAFETY: gültige Parameter; Ergebnis geprüft.
        let raw = unsafe { libopus::opus_decoder_create(48_000, 1, &mut err) };
        assert!(!raw.is_null() && err == libopus::OPUS_OK, "Opus-Dekodierer: {err}");
        Decoder { raw }
    }

    fn run(&mut self, data: Option<&[u8]>, out: &mut [f32; FRAME], fec: bool) -> bool {
        let (p, len) = data.map_or((ptr::null(), 0), |d| (d.as_ptr(), d.len() as i32));
        // SAFETY: out fasst FRAME Werte; p/len beschreiben einen gültigen Bereich oder sind leer.
        let n = unsafe { libopus::opus_decode_float(self.raw, p, len, out.as_mut_ptr(), FRAME as i32, fec as i32) };
        if n < FRAME as i32 {
            out[n.max(0) as usize..].fill(0.0);
        }
        n > 0
    }

    /// Ein empfangenes Paket. Kaputte Daten ergeben Stille.
    pub fn decode(&mut self, payload: &[u8], out: &mut [f32; FRAME]) {
        // Andere Rahmenlängen (nur von fremden Sendern) passen nicht in out und werden verworfen.
        if !self.run(Some(payload), out, false) {
            out.fill(0.0);
        }
    }

    /// Stellt das verlorene Paket vor `next` aus dessen Fehlerschutz wieder her.
    pub fn recover(&mut self, next: &[u8], out: &mut [f32; FRAME]) {
        if !self.run(Some(next), out, true) {
            self.conceal(out);
        }
    }

    /// Verlust überbrücken.
    pub fn conceal(&mut self, out: &mut [f32; FRAME]) {
        if !self.run(None, out, false) {
            out.fill(0.0);
        }
    }
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: raw stammt aus opus_decoder_create und wird nur hier freigegeben.
        unsafe { libopus::opus_decoder_destroy(self.raw) }
    }
}
