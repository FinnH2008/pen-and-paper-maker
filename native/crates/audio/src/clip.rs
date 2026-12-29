//! Eigene Tondateien (wav, mp3, ogg/vorbis, flac, m4a/aac) vollständig entpacken.

use std::io::Cursor;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Höchstlänge einer Datei in Sekunden (schützt den Arbeitsspeicher).
const MAX_SECONDS: usize = 20 * 60;

/// Entpackte Tondatei.
pub struct Clip {
    rate: u32,
    frames: Vec<[i16; 2]>,
}

const UNREADABLE: &str = "Die Tondatei kann nicht gelesen werden.";

impl Clip {
    /// Entpackt den Inhalt einer Datei. Dauert bei Musik spürbar, also nicht im GUI-Thread rufen.
    pub fn decode(bytes: Vec<u8>) -> Result<Clip, String> {
        let stream = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let mut format = symphonia::default::get_probe()
            .probe(&Hint::new(), stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|_| UNREADABLE)?;
        let track = format.default_track(TrackType::Audio).ok_or(UNREADABLE)?;
        let id = track.id;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(UNREADABLE)?;
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|_| "Dieses Tonformat wird nicht unterstützt.")?;
        let (mut rate, mut frames, mut buf) = (0u32, Vec::new(), Vec::<f32>::new());
        while let Ok(Some(packet)) = format.next_packet() {
            if packet.track_id != id {
                continue;
            }
            let audio = match decoder.decode(&packet) {
                Ok(a) => a,
                Err(Error::DecodeError(_)) => continue,
                Err(_) => break,
            };
            rate = audio.spec().rate();
            let channels = audio.spec().channels().count().max(1);
            buf.resize(audio.samples_interleaved(), 0.0);
            audio.copy_to_slice_interleaved(&mut buf);
            let to = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
            frames.extend(buf.chunks_exact(channels).map(|c| [to(c[0]), to(c[1.min(channels - 1)])]));
            if frames.len() > MAX_SECONDS * rate as usize {
                return Err("Die Tondatei ist länger als 20 Minuten.".into());
            }
        }
        if rate == 0 || frames.is_empty() {
            return Err(UNREADABLE.into());
        }
        Ok(Clip { rate, frames })
    }

    pub fn seconds(&self) -> f64 {
        self.frames.len() as f64 / self.rate as f64
    }

    pub(crate) fn step(&self) -> f64 {
        self.rate as f64 / crate::RATE as f64
    }

    pub(crate) fn len(&self) -> usize {
        self.frames.len()
    }

    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }

    pub(crate) fn at(&self, pos: f64) -> [f32; 2] {
        let i = pos as usize;
        let f = (pos - i as f64) as f32;
        let a = self.frames.get(i).copied().unwrap_or_default();
        let b = self.frames.get(i + 1).copied().unwrap_or(a);
        std::array::from_fn(|c| (a[c] as f32 + (b[c] as f32 - a[c] as f32) * f) / 32768.0)
    }
}
