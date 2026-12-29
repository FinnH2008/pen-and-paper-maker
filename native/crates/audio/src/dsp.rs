//! Bausteine der Klangerzeugung, alle bei [`crate::RATE`].

use std::f32::consts::TAU;

pub(crate) const SR: f32 = crate::RATE as f32;

/// Kleiner schneller Zufall (xorshift), ohne Fremd-Crate.
#[derive(Clone)]
pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn fresh() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(1);
        Rng::new(N.fetch_add(0x1234_5677, Ordering::Relaxed))
    }

    /// 0..1
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + self.unit() * (b - a)
    }

    pub fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[(self.unit() * list.len() as f32) as usize % list.len()]
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum NoiseKind {
    White,
    Pink,
    Brown,
}

#[derive(Clone)]
pub(crate) struct Noise {
    kind: NoiseKind,
    rng: Rng,
    b: [f32; 3],
}

impl Noise {
    pub fn new(kind: NoiseKind) -> Self {
        Noise { kind, rng: Rng::fresh(), b: [0.0; 3] }
    }

    pub fn tick(&mut self) -> f32 {
        let w = self.rng.range(-1.0, 1.0);
        let b = &mut self.b;
        match self.kind {
            NoiseKind::White => w * 0.6,
            NoiseKind::Brown => {
                b[0] = (b[0] + 0.02 * w) / 1.02;
                b[0] * 3.2
            }
            NoiseKind::Pink => {
                b[0] = 0.99765 * b[0] + w * 0.099;
                b[1] = 0.963 * b[1] + w * 0.2965;
                b[2] = 0.57 * b[2] + w * 1.0527;
                (b[0] + b[1] + b[2] + w * 0.1848) * 0.16
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Wave {
    Sine,
    Triangle,
    Square,
    Saw,
}

#[derive(Clone, Copy)]
pub(crate) struct Osc {
    wave: Wave,
    phase: f32,
}

// Glättet die Sprungstellen, damit Sägezahn und Rechteck nicht zirpen (PolyBLEP).
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

impl Osc {
    pub fn new(wave: Wave) -> Self {
        Osc { wave, phase: 0.0 }
    }

    pub fn tick(&mut self, freq: f32) -> f32 {
        let dt = (freq / SR).clamp(0.0, 0.45);
        let p = self.phase;
        self.phase = (p + dt).fract();
        match self.wave {
            Wave::Sine => (TAU * p).sin(),
            Wave::Triangle => 1.0 - 4.0 * ((p + 0.25).fract() - 0.5).abs(),
            Wave::Square => (if p < 0.5 { 1.0 } else { -1.0 }) + blep(p, dt) - blep((p + 0.5).fract(), dt),
            Wave::Saw => {
                let q = (p + 0.5).fract();
                2.0 * q - 1.0 - blep(q, dt)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Low,
    High,
    Band,
    Peak,
    LowShelf,
    HighShelf,
}

/// Biquad wie bei Web Audio: Bei Tief-/Hochpass ist `q` in dB, sonst linear.
#[derive(Clone, Copy)]
pub(crate) struct Biquad {
    kind: Kind,
    q: f32,
    db: f32,
    c: [f32; 5],
    z: [f32; 2],
}

impl Biquad {
    pub fn new(kind: Kind, freq: f32, q: f32, db: f32) -> Self {
        let mut f = Biquad { kind, q, db, c: [0.0; 5], z: [0.0; 2] };
        f.set(freq);
        f
    }

    pub fn set(&mut self, freq: f32) {
        let w = TAU * freq.clamp(5.0, SR * 0.49) / SR;
        let (s, c) = w.sin_cos();
        let q = match self.kind {
            Kind::Low | Kind::High => 10f32.powf(self.q / 20.0),
            _ => self.q.max(0.001),
        };
        let al = s / (2.0 * q);
        let a = 10f32.powf(self.db / 40.0);
        let sh = 2.0 * a.sqrt() * s / 2.0 * std::f32::consts::SQRT_2;
        let (b0, b1, b2, a0, a1, a2) = match self.kind {
            Kind::Low => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            Kind::High => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + al, -2.0 * c, 1.0 - al),
            Kind::Band => (al, 0.0, -al, 1.0 + al, -2.0 * c, 1.0 - al),
            Kind::Peak => (1.0 + al * a, -2.0 * c, 1.0 - al * a, 1.0 + al / a, -2.0 * c, 1.0 - al / a),
            Kind::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * c + sh),
                2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                a * ((a + 1.0) - (a - 1.0) * c - sh),
                (a + 1.0) + (a - 1.0) * c + sh,
                -2.0 * ((a - 1.0) + (a + 1.0) * c),
                (a + 1.0) + (a - 1.0) * c - sh,
            ),
            Kind::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * c + sh),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                a * ((a + 1.0) + (a - 1.0) * c - sh),
                (a + 1.0) - (a - 1.0) * c + sh,
                2.0 * ((a - 1.0) - (a + 1.0) * c),
                (a + 1.0) - (a - 1.0) * c - sh,
            ),
        };
        self.c = [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0];
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let [b0, b1, b2, a1, a2] = self.c;
        let y = b0 * x + self.z[0];
        self.z[0] = b1 * x - a1 * y + self.z[1];
        self.z[1] = b2 * x - a2 * y;
        if self.z[0].abs() < 1e-20 {
            self.z[0] = 0.0;
        }
        y
    }
}

/// Verzögerungsleitung mit gebrochener Leseposition.
#[derive(Clone)]
pub(crate) struct Delay {
    buf: Vec<f32>,
    w: usize,
}

impl Delay {
    pub fn new(max_secs: f32) -> Self {
        Delay { buf: vec![0.0; (max_secs * SR) as usize + 4], w: 0 }
    }

    /// Wert von vor `samples` Abtastwerten (vor dem nächsten `write`).
    #[inline]
    pub fn read(&self, samples: f32) -> f32 {
        let n = self.buf.len();
        let d = samples.clamp(1.0, (n - 2) as f32);
        let (i, f) = (d as usize, d.fract());
        let a = self.buf[(self.w + n - i) % n];
        let b = self.buf[(self.w + n - i - 1) % n];
        a + (b - a) * f
    }

    #[inline]
    pub fn write(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) % self.buf.len();
    }
}

const LINES: [usize; 8] = [1433, 1601, 1867, 2053, 2251, 2399, 2617, 2797];

/// Nachhall aus acht rückgekoppelten Verzögerungen (statt Faltung wie im Browser).
/// Die Lautstärke ist so normiert, dass Rauschen etwa gleich laut herauskommt.
#[derive(Clone)]
pub(crate) struct Reverb {
    lines: [Vec<f32>; 8],
    pos: [usize; 8],
    gain: [f32; 8],
    low: [f32; 8],
    damp: f32,
    pre: Delay,
    predelay: f32,
    out: f32,
}

impl Reverb {
    /// `rt60` Sekunden bis -60 dB, `damp` 0..1 (Höhen), `predelay` Sekunden.
    pub fn new(rt60: f32, damp: f32, predelay: f32) -> Self {
        let lines: [Vec<f32>; 8] = std::array::from_fn(|i| vec![0.0; LINES[i]]);
        let gain: [f32; 8] = std::array::from_fn(|i| 10f32.powf(-3.0 * LINES[i] as f32 / (rt60 * SR)));
        let g = gain.iter().sum::<f32>() / 8.0;
        Reverb {
            lines,
            pos: [0; 8],
            gain,
            low: [0.0; 8],
            damp: damp.clamp(0.0, 0.9),
            pre: Delay::new(predelay + 0.01),
            predelay: (predelay * SR).max(1.0),
            out: (1.0 - g * g).sqrt() * (1.0 + damp),
        }
    }

    pub fn tick(&mut self, x: f32) -> [f32; 2] {
        let x_in = self.pre.read(self.predelay) * 0.354;
        self.pre.write(x);
        let mut v = [0.0f32; 8];
        for i in 0..8 {
            let s = self.lines[i][self.pos[i]];
            self.low[i] = s + (self.low[i] - s) * self.damp;
            v[i] = self.low[i] * self.gain[i];
        }
        let out = [(v[0] - v[2] + v[4] - v[6]) * self.out, (v[1] - v[3] + v[5] - v[7]) * self.out];
        // Hadamard-Mischung
        for step in [1, 2, 4] {
            for i in 0..8 {
                if i & step == 0 {
                    let (a, b) = (v[i], v[i + step]);
                    v[i] = a + b;
                    v[i + step] = a - b;
                }
            }
        }
        for i in 0..8 {
            let y = v[i] * 0.353_553_4 + x_in;
            self.lines[i][self.pos[i]] = if y.abs() < 1e-18 { 0.0 } else { y };
            self.pos[i] = (self.pos[i] + 1) % LINES[i];
        }
        out
    }
}

/// Begrenzer wie der DynamicsCompressor im Browser (ohne Aufholverstärkung).
#[derive(Clone)]
pub(crate) struct Limiter {
    threshold: f32,
    knee: f32,
    ratio: f32,
    reduction: f32,
    attack: f32,
    release: f32,
}

impl Limiter {
    pub fn new(threshold: f32, knee: f32, ratio: f32, release: f32) -> Self {
        let coef = |s: f32| (-1.0 / (s * SR)).exp();
        Limiter { threshold, knee, ratio, reduction: 0.0, attack: coef(0.003), release: coef(release) }
    }

    /// Verstärkung für den Spitzenwert `peak`.
    #[inline]
    pub fn gain(&mut self, peak: f32) -> f32 {
        let over = 20.0 * peak.max(1e-6).log10() - self.threshold;
        let slope = 1.0 - 1.0 / self.ratio;
        let want = if over <= -self.knee / 2.0 {
            0.0
        } else if over < self.knee / 2.0 {
            slope * (over + self.knee / 2.0).powi(2) / (2.0 * self.knee)
        } else {
            slope * over
        };
        let c = if want > self.reduction { self.attack } else { self.release };
        self.reduction = want + (self.reduction - want) * c;
        if self.reduction < 1e-4 {
            1.0
        } else {
            10f32.powf(-self.reduction / 20.0)
        }
    }
}

/// Glättet einen Regler exponentiell (Zeitkonstante wie `setTargetAtTime`).
#[derive(Clone, Copy)]
pub(crate) struct Smooth {
    pub value: f32,
    pub target: f32,
    coef: f32,
}

impl Smooth {
    pub fn new(value: f32, tau: f32) -> Self {
        Smooth { value, target: value, coef: 1.0 - (-1.0 / (tau * SR)).exp() }
    }

    pub fn set_tau(&mut self, tau: f32) {
        self.coef = 1.0 - (-1.0 / (tau * SR)).exp();
    }

    #[inline]
    pub fn tick(&mut self) -> f32 {
        self.value += (self.target - self.value) * self.coef;
        self.value
    }
}

/// Fortlaufende Umrechnung der Abtastrate (mono), lineare Interpolation mit Tiefpass beim Verkleinern.
#[derive(Clone)]
pub struct Resampler {
    step: f64,
    pos: f64,
    prev: f32,
    low: Option<[Biquad; 2]>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let low = (to < from).then(|| {
            // Grenzfrequenz bezogen auf die Eingangsrate
            let f = 0.44 * to as f32 * SR / from as f32;
            // Butterworth vierter Ordnung (Güte in dB)
            [Biquad::new(Kind::Low, f, -5.33, 0.0), Biquad::new(Kind::Low, f, 2.32, 0.0)]
        });
        Resampler { step: from as f64 / to as f64, pos: 0.0, prev: 0.0, low }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for &raw in input {
            let x = match &mut self.low {
                Some([a, b]) => b.tick(a.tick(raw)),
                None => raw,
            };
            // pos liegt zwischen dem vorigen (0) und dem aktuellen (1) Wert
            while self.pos < 1.0 {
                out.push(self.prev + (x - self.prev) * self.pos as f32);
                self.pos += self.step;
            }
            self.pos -= 1.0;
            self.prev = x;
        }
    }
}

pub(crate) fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|v| v * v).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Sprech-Erkennung: ab `LOUD` an, erst `HOLD` nach dem letzten Ton über `QUIET` wieder aus.
#[derive(Clone, Copy, Default)]
pub(crate) struct Speaking {
    hold: u32,
}

impl Speaking {
    const LOUD: f32 = 0.02;
    const QUIET: f32 = 0.01;
    const HOLD: u32 = crate::RATE * 35 / 100;

    pub fn feed(&mut self, level: f32, samples: usize) {
        if level > Self::LOUD || (level > Self::QUIET && self.hold > 0) {
            self.hold = Self::HOLD;
        } else {
            self.hold = self.hold.saturating_sub(samples as u32);
        }
    }

    pub fn active(&self) -> bool {
        self.hold > 0
    }

    pub fn reset(&mut self) {
        self.hold = 0;
    }
}
