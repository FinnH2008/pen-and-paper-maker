//! Einzelklänge und Dauerklänge für Atmosphären und Geräusche (Ersatz für die Web-Audio-Knoten).

use crate::dsp::{Biquad, Kind, Noise, NoiseKind, Osc, Reverb, Rng, Wave, SR};

#[derive(Clone, Copy)]
pub(crate) struct Tone {
    pub wave: Wave,
    pub f: f32,
    pub to: Option<f32>,
    /// (Hz, Tiefe in Hz)
    pub vib: Option<(f32, f32)>,
    pub g: f32,
    pub a: f32,
    pub hold: f32,
    pub dur: f32,
    pub pan: f32,
    pub low: Option<f32>,
}

impl Default for Tone {
    fn default() -> Self {
        let (g, a, dur) = (0.3, 0.005, 0.3);
        Tone { wave: Wave::Sine, f: 440.0, to: None, vib: None, g, a, hold: 0.0, dur, pan: 0.0, low: None }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Burst {
    pub kind: NoiseKind,
    pub filter: Option<Kind>,
    pub f: f32,
    pub to: Option<f32>,
    pub q: f32,
    pub g: f32,
    pub a: f32,
    pub dur: f32,
    pub pan: f32,
}

impl Default for Burst {
    fn default() -> Self {
        let (g, a, dur) = (0.3, 0.005, 0.3);
        Burst { kind: NoiseKind::White, filter: None, f: 1000.0, to: None, q: 1.0, g, a, dur, pan: 0.0 }
    }
}

/// Stimmähnlicher Laut: Sägezahn durch Formantfilter.
#[derive(Clone, Copy)]
pub(crate) struct Call<'a> {
    pub f: f32,
    pub mid: Option<f32>,
    pub to: f32,
    pub dur: f32,
    pub g: f32,
    pub a: f32,
    pub vib: Option<(f32, f32)>,
    pub pan: f32,
    /// (Hz, Güte, Pegel)
    pub formants: &'a [(f32, f32, f32)],
}

impl Default for Call<'_> {
    fn default() -> Self {
        Call { f: 200.0, mid: None, to: 200.0, dur: 0.3, g: 0.3, a: 0.04, vib: None, pan: 0.0, formants: &[] }
    }
}

enum Src {
    Tone { osc: Osc, f: f32, to: f32, dur: f32, vib: Option<(Osc, f32, f32)> },
    Noise(Noise),
    Call { osc: Osc, f: [f32; 3], dur: f32, vib: Option<(Osc, f32, f32)>, formants: Vec<(Biquad, f32)> },
}

struct Note {
    start: u64,
    len: u32,
    age: u32,
    src: Src,
    filter: Option<(Biquad, f32, f32, f32)>,
    g: f32,
    a: f32,
    hold_end: f32,
    end: f32,
    decay: f32,
    env: f32,
    pan: [f32; 2],
    room: bool,
}

fn pan_gains(pan: f32) -> [f32; 2] {
    // Mitte = volle Lautstärke auf beiden Seiten
    [(1.0 - pan).clamp(0.0, 1.0), (1.0 + pan).clamp(0.0, 1.0)]
}

impl Note {
    // Ein Abtastwert inklusive Hüllkurve.
    fn tick(&mut self) -> f32 {
        let t = self.age as f32 / SR;
        let raw = match &mut self.src {
            Src::Tone { osc, f, to, dur, vib } => {
                let mut freq = if f == to { *f } else { *f * (*to / *f).powf((t / *dur).min(1.0)) };
                if let Some((o, hz, depth)) = vib {
                    freq += o.tick(*hz) * *depth;
                }
                osc.tick(freq)
            }
            Src::Noise(n) => n.tick(),
            Src::Call { osc, f, dur, vib, formants } => {
                let x = (t / *dur).min(1.0);
                let mut freq =
                    if x < 0.35 { f[0] + (f[1] - f[0]) * x / 0.35 } else { f[1] + (f[2] - f[1]) * (x - 0.35) / 0.65 };
                if let Some((o, hz, depth)) = vib {
                    freq += o.tick(*hz) * *depth;
                }
                let s = osc.tick(freq);
                formants.iter_mut().map(|(b, amp)| b.tick(s) * *amp).sum()
            }
        };
        let v = match &mut self.filter {
            Some((b, f, to, dur)) => {
                if f != to && self.age.is_multiple_of(16) {
                    b.set(*f * (*to / *f).powf((t / *dur).min(1.0)));
                }
                b.tick(raw)
            }
            None => raw,
        };
        self.env = if t < self.a {
            self.g * t / self.a
        } else if t <= self.hold_end {
            self.g
        } else if t < self.end {
            self.env * self.decay
        } else {
            0.0
        };
        self.age += 1;
        v * self.env
    }

    fn envelope(&mut self, g: f32, a: f32, hold_end: f32, end: f32, stop: f32) {
        self.g = g;
        self.a = a.max(0.0005);
        self.hold_end = hold_end.max(self.a);
        self.end = end.max(self.hold_end + 0.001);
        let n = (self.end - self.hold_end) * SR;
        self.decay = (0.0001 / g.max(0.0002)).powf(1.0 / n.max(1.0));
        self.env = g;
        self.len = (stop * SR) as u32;
    }
}

/// Sammelt neue Einzelklänge eines Geräuschs oder einer Atmosphäre.
pub(crate) struct Sink {
    notes: Vec<Note>,
    clock: u64,
    pub rng: Rng,
    /// Neue Klänge laufen durch den Raumhall.
    pub room: bool,
}

impl Sink {
    pub fn new() -> Self {
        Sink { notes: Vec::new(), clock: 0, rng: Rng::fresh(), room: false }
    }

    pub fn rnd(&mut self, a: f32, b: f32) -> f32 {
        self.rng.range(a, b)
    }

    fn note(&mut self, t: f32, src: Src, pan: f32) -> &mut Note {
        self.notes.push(Note {
            start: self.clock + (t.max(0.0) * SR) as u64,
            len: 0,
            age: 0,
            src,
            filter: None,
            g: 0.0,
            a: 0.0,
            hold_end: 0.0,
            end: 0.0,
            decay: 1.0,
            env: 0.0,
            pan: pan_gains(pan),
            room: self.room,
        });
        self.notes.last_mut().expect("gerade eingefügt")
    }

    pub fn tone(&mut self, t: f32, o: Tone) {
        let vib = o.vib.map(|(hz, depth)| (Osc::new(Wave::Sine), hz, depth));
        let src = Src::Tone { osc: Osc::new(o.wave), f: o.f, to: o.to.unwrap_or(o.f), dur: o.dur, vib };
        let n = self.note(t, src, o.pan);
        n.filter = o.low.map(|f| (Biquad::new(Kind::Low, f, 1.0, 0.0), f, f, o.dur));
        let plateau = if o.hold > 0.0 { o.a + o.hold } else { o.a };
        let end = o.dur.max(o.a + o.hold + 0.01);
        n.envelope(o.g, o.a, plateau, end, o.dur.max(o.a + o.hold) + 0.05);
    }

    pub fn burst(&mut self, t: f32, o: Burst) {
        let n = self.note(t, Src::Noise(Noise::new(o.kind)), o.pan);
        n.filter = o.filter.map(|k| (Biquad::new(k, o.f, o.q, 0.0), o.f, o.to.unwrap_or(o.f), o.dur));
        n.envelope(o.g, o.a, o.a, o.dur.max(o.a + 0.01), o.dur.max(o.a) + 0.05);
    }

    pub fn call(&mut self, t: f32, o: Call) {
        let mid = o.mid.unwrap_or(o.f + (o.to - o.f) * 0.35);
        let src = Src::Call {
            osc: Osc::new(Wave::Saw),
            f: [o.f, mid, o.to],
            dur: o.dur,
            vib: o.vib.map(|(hz, depth)| (Osc::new(Wave::Sine), hz, depth)),
            formants: o.formants.iter().map(|&(f, q, amp)| (Biquad::new(Kind::Band, f, q, 0.0), amp)).collect(),
        };
        let n = self.note(t, src, o.pan);
        n.envelope(o.g, o.a, o.dur * 0.6, o.dur, o.dur + 0.05);
    }

    /// Metallisches Klingen aus unharmonischen Teiltönen.
    pub fn ring(&mut self, t: f32, f: f32, g: f32, dur: f32, partials: &[f32], pan: f32) {
        for (i, m) in partials.iter().enumerate() {
            let i = i as f32;
            let dur = dur / (1.0 + i * 0.6);
            self.tone(t, Tone { f: f * m, g: g / (i + 1.0), a: 0.002, dur, pan, ..Default::default() });
        }
    }
}

/// (Hz, Tiefe) eines langsamen Schwingers
type Lfo = (Osc, f32, f32);
/// Filter, Grundfrequenz, Schwinger
type Filter = (Biquad, f32, Vec<Lfo>);
type Fire = Box<dyn FnMut(&mut Sink, f32) + Send>;

/// Dauerklang: Quelle → Filter → Lautstärke, beide per LFO beweglich.
pub(crate) struct Layer {
    src: LayerSrc,
    filters: Vec<Filter>,
    gain: f32,
    gain_lfos: Vec<Lfo>,
    scale: f32,
}

enum LayerSrc {
    Noise(Noise),
    Osc(Osc, f32),
}

impl Layer {
    pub fn noise(kind: NoiseKind, gain: f32) -> Self {
        Layer { src: LayerSrc::Noise(Noise::new(kind)), filters: vec![], gain, gain_lfos: vec![], scale: 1.0 }
    }

    pub fn osc(wave: Wave, freq: f32, gain: f32) -> Self {
        Layer { src: LayerSrc::Osc(Osc::new(wave), freq), filters: vec![], gain, gain_lfos: vec![], scale: 1.0 }
    }

    pub fn filter(mut self, kind: Kind, f: f32, q: f32) -> Self {
        self.filters.push((Biquad::new(kind, f, q, 0.0), f, vec![]));
        self
    }

    /// Schwankt die Frequenz des zuletzt angefügten Filters.
    pub fn sweep(mut self, hz: f32, depth: f32) -> Self {
        if let Some(f) = self.filters.last_mut() {
            f.2.push((Osc::new(Wave::Sine), hz, depth));
        }
        self
    }

    pub fn swell(mut self, hz: f32, depth: f32) -> Self {
        self.gain_lfos.push((Osc::new(Wave::Sine), hz, depth));
        self
    }

    pub fn scaled(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    // Die LFOs sind langsam genug, um sie nur alle 32 Werte nachzuführen.
    fn tick(&mut self, control: Option<f32>, gain: &mut f32) -> f32 {
        if let Some(step) = control {
            *gain = self.gain + self.gain_lfos.iter_mut().map(|(o, hz, d)| o.tick(*hz * step) * *d).sum::<f32>();
            for (b, base, lfos) in &mut self.filters {
                if !lfos.is_empty() {
                    b.set(*base + lfos.iter_mut().map(|(o, hz, d)| o.tick(*hz * step) * *d).sum::<f32>());
                }
            }
        }
        let raw = match &mut self.src {
            LayerSrc::Noise(n) => n.tick(),
            LayerSrc::Osc(o, f) => o.tick(*f),
        };
        self.filters.iter_mut().fold(raw, |v, f| f.0.tick(v)) * *gain * self.scale
    }
}

struct Event {
    min: f32,
    max: f32,
    next: u64,
    fire: Fire,
}

/// Ein Geräusch oder eine Atmosphäre: Dauerklänge, geplante Ereignisse, laufende Einzelklänge, Raumhall.
pub(crate) struct Scene {
    pub sink: Sink,
    layers: Vec<(Layer, f32)>,
    events: Vec<Event>,
    active: Vec<Note>,
    room: Option<(Reverb, f32, u32)>,
    /// Abtastwerte, seit der letzte Klang verstummt ist
    quiet: u32,
}

impl Scene {
    pub fn new() -> Self {
        Scene { sink: Sink::new(), layers: vec![], events: vec![], active: vec![], room: None, quiet: 0 }
    }

    pub fn reverb(&mut self, seconds: f32, wet: f32) {
        self.room = Some((Reverb::new(seconds, 0.2, 0.002), wet, (seconds * SR) as u32));
    }

    pub fn layer(&mut self, layer: Layer) {
        self.layers.push((layer, 0.0));
    }

    /// Alle `min`..`max` Sekunden.
    pub fn every(&mut self, min: f32, max: f32, fire: impl FnMut(&mut Sink, f32) + Send + 'static) {
        let first = 0.05 + self.sink.rnd(0.0, (max - min).max(0.0));
        self.events.push(Event { min, max, next: (first * SR) as u64, fire: Box::new(fire) });
    }

    /// Mischt in `out` (Stereo) dazu.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        let end = self.sink.clock + out.len() as u64;
        for ev in &mut self.events {
            while ev.next < end {
                let t = ev.next.saturating_sub(self.sink.clock) as f32 / SR;
                (ev.fire)(&mut self.sink, t);
                let gap = self.sink.rnd(ev.min, ev.max);
                ev.next += (gap * SR).max(1.0) as u64;
            }
        }
        self.active.append(&mut self.sink.notes);
        let start = self.sink.clock;
        for (i, frame) in out.iter_mut().enumerate() {
            let now = start + i as u64;
            let control = now.is_multiple_of(32).then_some(32.0);
            let mut dry = [0.0f32; 2];
            let mut send = 0.0f32;
            for (layer, gain) in &mut self.layers {
                let v = layer.tick(control, gain);
                dry[0] += v;
                dry[1] += v;
            }
            for n in &mut self.active {
                if n.start > now || n.age >= n.len {
                    continue;
                }
                let v = n.tick();
                let (l, r) = (v * n.pan[0], v * n.pan[1]);
                dry[0] += l;
                dry[1] += r;
                if n.room {
                    send += (l + r) * 0.5;
                }
            }
            if let Some((verb, wet, _)) = &mut self.room {
                let [l, r] = verb.tick(send);
                dry[0] += l * *wet * 1.4;
                dry[1] += r * *wet * 1.4;
            }
            frame[0] += dry[0];
            frame[1] += dry[1];
        }
        self.sink.clock = end;
        self.active.retain(|n| n.age < n.len);
        let busy = !self.active.is_empty() || !self.events.is_empty() || !self.layers.is_empty();
        self.quiet = if busy { 0 } else { self.quiet.saturating_add(out.len() as u32) };
    }

    /// Alles ausgeklungen (nur für Geräusche).
    pub fn done(&self) -> bool {
        let tail = self.room.as_ref().map_or(0, |r| r.2);
        self.sink.notes.is_empty() && self.quiet > tail
    }
}
