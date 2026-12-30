//! Verarbeitung des Mikrofons: Rauschunterdrückung, Sprechpausen, Pegelausgleich, Sprach-Chat-Pakete, Aufnahme.

use std::collections::VecDeque;

use nnnoiseless::DenoiseState;

use crate::codec::{Encoder, FRAME};
use crate::dsp::{rms, Resampler, Speaking};

/// Abtastrate der Aufnahme für die Spracherkennung.
pub const RECORD_RATE: u32 = 16_000;
/// Höchstlänge einer Aufnahme.
pub const MAX_RECORD_SECONDS: usize = 30;

const GATE: f32 = 0.008;
const HANGOVER: u32 = 18; // Rahmen ≈ 360 ms
const DENOISE: usize = DenoiseState::FRAME_SIZE;

pub type PacketSink = Box<dyn FnMut(Vec<u8>) + Send>;

pub(crate) struct Mic {
    pub joined: bool,
    pub muted: bool,
    pub denoise: bool,
    /// leiser als das gilt als Sprechpause (Effektivwert 0..1)
    pub gate: f32,
    denoiser: Box<DenoiseState<'static>>,
    pending: Vec<f32>,
    frame: Vec<f32>,
    previous: Vec<f32>,
    open: u32,
    gain: f32,
    encoder: Encoder,
    pub sink: Option<PacketSink>,
    pub queue: VecDeque<Vec<u8>>,
    pub level: f32,
    pub speaking: Speaking,
    recording: Option<(Resampler, Vec<f32>)>,
}

impl Mic {
    pub fn new() -> Self {
        Mic {
            joined: false,
            muted: false,
            denoise: true,
            gate: GATE,
            denoiser: DenoiseState::new(),
            pending: Vec::new(),
            frame: Vec::new(),
            previous: vec![0.0; FRAME],
            open: 0,
            gain: 1.0,
            encoder: Encoder::new(),
            sink: None,
            queue: VecDeque::new(),
            level: 0.0,
            speaking: Speaking::default(),
            recording: None,
        }
    }

    pub fn wanted(&self) -> bool {
        self.joined || self.recording.is_some()
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        self.frame.clear();
        self.previous.fill(0.0);
        self.open = 0;
        self.level = 0.0;
        self.speaking.reset();
    }

    pub fn start_recording(&mut self) {
        self.recording = Some((Resampler::new(crate::RATE, RECORD_RATE), Vec::new()));
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn take_recording(&mut self) -> Vec<f32> {
        self.recording.take().map_or_else(Vec::new, |r| r.1)
    }

    /// Mikrofonsignal, mono bei 48 kHz.
    pub fn feed(&mut self, samples: &[f32]) {
        self.pending.extend_from_slice(samples);
        let mut used = 0;
        while self.pending.len() - used >= DENOISE {
            let chunk = &self.pending[used..used + DENOISE];
            used += DENOISE;
            let mut clean = [0.0f32; DENOISE];
            if self.denoise {
                // RNNoise rechnet im Wertebereich von i16.
                let scaled: [f32; DENOISE] = std::array::from_fn(|i| chunk[i] * 32768.0);
                self.denoiser.process_frame(&mut clean, &scaled);
                clean.iter_mut().for_each(|v| *v /= 32768.0);
            } else {
                clean.copy_from_slice(chunk);
            }
            self.frame.extend_from_slice(&clean);
            if self.frame.len() >= FRAME {
                self.finish_frame();
            }
        }
        self.pending.drain(..used);
    }

    fn finish_frame(&mut self) {
        let mut frame = std::mem::take(&mut self.frame);
        if let Some((resampler, data)) = &mut self.recording {
            resampler.process(&frame, data);
            data.truncate(RECORD_RATE as usize * MAX_RECORD_SECONDS);
        }
        let raw = rms(&frame);
        self.level = raw;
        let was_open = self.open > 0;
        if raw > self.gate {
            self.open = HANGOVER;
            // Langsam auf angenehme Lautstärke ziehen, ohne zu übersteuern.
            let peak = frame.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let want = (0.1 / raw).min(0.95 / peak.max(1e-3)).clamp(0.5, 6.0);
            self.gain += (want - self.gain) * 0.05;
        } else {
            self.open = self.open.saturating_sub(1);
        }
        for v in &mut frame {
            *v = (*v * self.gain).clamp(-1.0, 1.0);
        }
        if self.muted || !self.joined {
            self.speaking.reset();
        } else {
            self.speaking.feed(rms(&frame), FRAME);
        }
        if self.joined && !self.muted && self.open > 0 {
            if !was_open {
                // Den Rahmen davor mitschicken, damit der erste Laut nicht fehlt.
                // Seine Folgenummer wurde als Pause ausgelassen, die Reihenfolge bleibt stimmig.
                let previous = self.previous.clone();
                self.send(&previous);
            }
            self.send(&frame);
        } else {
            self.encoder.skip();
        }
        self.previous.copy_from_slice(&frame);
        frame.clear();
        self.frame = frame;
    }

    fn send(&mut self, frame: &[f32]) {
        let Some(packet) = self.encoder.encode(frame) else { return };
        match &mut self.sink {
            Some(f) => f(packet),
            None => {
                self.queue.push_back(packet);
                while self.queue.len() > 50 {
                    self.queue.pop_front();
                }
            }
        }
    }
}
