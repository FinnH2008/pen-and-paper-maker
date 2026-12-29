//! Die zehn Stimmfilter (Vorlage js/audio/voicefx.js). Sie wirken beim Empfänger.

use crate::dsp::{Biquad, Delay, Kind, Limiter, Noise, NoiseKind, Osc, Reverb, Rng, Wave, SR};

pub struct VoiceEffect {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub desc: &'static str,
}

macro_rules! effects {
    ($($id:literal, $name:literal, $icon:literal, $desc:literal;)*) => {
        &[$(VoiceEffect { id: $id, name: $name, icon: $icon, desc: $desc }),*]
    };
}

pub const VOICE_FX: &[VoiceEffect] = effects![
    "hex", "Verhext", "gi:witch-face", "Die Stimme eiert, schrillt und brummt zugleich – ein Fluch liegt auf ihr.";
    "demon", "Dämon", "gi:daemon-skull", "Tief, doppelt und grollend aus der Unterwelt.";
    "fairy", "Fee", "gi:fairy", "Winzig und hell, mit funkelndem Feenstaub.";
    "ghost", "Geist", "gi:ghost", "Hauchig und schwebend, mit langem Nachhall aus dem Jenseits.";
    "robot", "Roboter", "gi:robot-golem", "Blechern und mechanisch.";
    "giant", "Riese", "gi:giant", "Groß, tief und dröhnend.";
    "water", "Unter Wasser", "gi:water-splash", "Dumpf, wabernd und voller Blasen.";
    "radio", "Funkgerät", "gi:radio-tower", "Schmal und verzerrt, mit Rauschen und Knacken.";
    "cave", "Höhle", "gi:cave-entrance", "Weiter Hall mit Echo.";
    "silence", "Stille", "gi:silenced", "Magisch verstummt: Niemand hört etwas.";
];

/// Verschiebt die Tonhöhe, ohne die Sprechdauer zu ändern (Vorlage pitch-worklet.js):
/// überlappende Körner, deren Anfang wie bei WSOLA an das laufende Korn angeglichen wird.
struct Pitch {
    buf: Vec<f32>,
    w: usize,
    win: Vec<f32>,
    grains: [(f64, usize); 2],
    turn: usize,
    since: usize,
}

const MASK: usize = (1 << 15) - 1;
const LEN: usize = (SR as usize / 25) & !1; // 40 ms
const HOP: usize = LEN / 2;
const SEARCH: usize = SR as usize / 100;

impl Pitch {
    fn new() -> Self {
        let win = (0..LEN).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / LEN as f32).cos()).collect();
        Pitch { buf: vec![0.0; MASK + 1], w: 0, win, grains: [(0.0, LEN); 2], turn: 0, since: HOP }
    }

    fn read(&self, p: f64) -> f32 {
        let q = p.min(self.w as f64 - 2.0).max(0.0);
        let i = q as usize;
        let a = self.buf[i & MASK];
        a + (self.buf[(i + 1) & MASK] - a) * (q - i as f64) as f32
    }

    fn start_grain(&mut self, ratio: f64) {
        let (prev_pos, prev_age) = self.grains[self.turn ^ 1];
        let turn = self.turn;
        self.turn ^= 1;
        let cmp = (LEN >> 2) as f64;
        // Abstand zum Schreibkopf, damit das Korn nie Ungeschriebenes liest
        let base = SEARCH as f64 + ((ratio - 1.0) * LEN as f64).max(cmp * ratio) + 8.0;
        let center = self.w as f64 - base;
        let mut best = center;
        if prev_age < LEN {
            let n = cmp.min(((self.w as f64 - 2.0 - prev_pos) / ratio).floor()).max(0.0) as usize;
            let mut top = f32::MIN;
            for off in (0..=2 * SEARCH).step_by(4) {
                let off = off as f64 - SEARCH as f64;
                let (mut xy, mut yy) = (0.0f32, 1e-9f32);
                for k in (0..n).step_by(6) {
                    let a = self.read(prev_pos + k as f64 * ratio);
                    let b = self.read(center + off + k as f64 * ratio);
                    xy += a * b;
                    yy += b * b;
                }
                let score = xy / yy.sqrt();
                if score > top {
                    top = score;
                    best = center + off;
                }
            }
        }
        self.grains[turn] = (best, 0);
    }

    fn tick(&mut self, x: f32, ratio: f32) -> f32 {
        let ratio = ratio.clamp(0.25, 3.0) as f64;
        self.buf[self.w & MASK] = x;
        self.w += 1;
        self.since += 1;
        if self.since >= HOP {
            self.since = 0;
            self.start_grain(ratio);
        }
        let mut y = 0.0;
        for i in 0..2 {
            let (pos, age) = self.grains[i];
            if age < LEN {
                y += self.win[age] * self.read(pos);
                self.grains[i] = (pos + ratio, age + 1);
            }
        }
        y
    }
}

fn lfo(freq: f32) -> impl FnMut() -> f32 + Send {
    let mut o = Osc::new(Wave::Sine);
    move || o.tick(freq)
}

// Echo mit Rückkopplung; liefert nur das Echo.
fn echo(time: f32, feedback: f32, damp: f32) -> impl FnMut(f32) -> f32 + Send {
    let (mut d, mut f) = (Delay::new(time + 0.01), Biquad::new(Kind::Low, damp, 0.707, 0.0));
    move |x| {
        let y = f.tick(d.read(time * SR));
        d.write(x + y * feedback);
        y
    }
}

fn reverb(rt60: f32, damp: f32, predelay: f32) -> impl FnMut(f32) -> f32 + Send {
    let mut r = Reverb::new(rt60, damp, predelay);
    move |x| {
        let [a, b] = r.tick(x);
        (a + b) * 0.7
    }
}

// Die Hüllkurve der Stimme steuert die Lautstärke eines Zusatzgeräuschs (nur hörbar, während jemand spricht).
fn gate(amount: f32) -> impl FnMut(f32, f32) -> f32 + Send {
    let mut env = Biquad::new(Kind::Low, 12.0, 0.707, 0.0);
    move |voice, sound| sound * env.tick(voice.abs()) * amount
}

// Schleife aus kurzen Tönen an zufälligen Stellen (Blasen, Feenstaub).
fn blips(secs: f32, count: usize, mut make: impl FnMut(&mut Rng) -> (f32, f32, f32, f32)) -> impl FnMut() -> f32 {
    let mut rng = Rng::fresh();
    let mut buf = vec![0.0f32; (secs * SR) as usize];
    for _ in 0..count {
        let (f0, f1, dur, amp) = make(&mut rng);
        let len = (dur * SR) as usize;
        let at = (rng.unit() * (buf.len() - len) as f32) as usize;
        let mut phase = 0.0f32;
        for i in 0..len {
            let x = i as f32 / len as f32;
            phase += std::f32::consts::TAU * (f0 + (f1 - f0) * x) / SR;
            buf[at + i] += phase.sin() * amp * (x * 12.0).min(1.0) * (1.0 - x).powi(2);
        }
    }
    looped(buf, &mut rng)
}

fn looped(buf: Vec<f32>, rng: &mut Rng) -> impl FnMut() -> f32 {
    let mut i = (rng.unit() * buf.len() as f32) as usize % buf.len();
    move || {
        i = (i + 1) % buf.len();
        buf[i]
    }
}

type Fx = Box<dyn FnMut(f32) -> f32 + Send>;

fn hex() -> Fx {
    let (mut high, mut low) = (Pitch::new(), Pitch::new());
    let (mut a, mut b, mut c, mut fl) = (lfo(6.5), lfo(0.7), lfo(4.3), lfo(0.9));
    let mut d = Delay::new(0.05);
    let mut verb = reverb(1.1, 0.2, 0.005);
    Box::new(move |x| {
        let mix = high.tick(x, 1.3 + 0.17 * a() + 0.16 * b()) * 0.9 + low.tick(x, 0.74 + 0.1 * c()) * 0.55;
        // Flanger mit starker Rückkopplung
        let fed = d.read((0.0045 + 0.0032 * fl()) * SR);
        d.write(mix + fed * 0.72);
        mix * 0.6 + fed * 0.45 + verb(mix) * 0.25
    })
}

fn demon() -> Fx {
    let (mut main, mut sub, mut growl) = (Pitch::new(), Pitch::new(), lfo(31.0));
    let mut shelf = Biquad::new(Kind::LowShelf, 220.0, 0.7, 6.0);
    let mut low = Biquad::new(Kind::Low, 3600.0, 0.707, 0.0);
    let mut verb = reverb(2.0, 0.8, 0.01);
    Box::new(move |x| {
        let mix = main.tick(x, 0.68) + sub.tick(x, 0.5) * 0.7;
        let driven = (3.2 * (mix * (0.75 + 0.3 * growl())).clamp(-1.0, 1.0)).tanh() / 3.2f32.tanh();
        let body = low.tick(shelf.tick(driven)) * 0.36;
        body + verb(body) * 0.55
    })
}

fn fairy() -> Fx {
    let (mut up, mut vib) = (Pitch::new(), lfo(6.5));
    let mut high = Biquad::new(Kind::High, 380.0, 0.707, 0.0);
    let mut shelf = Biquad::new(Kind::HighShelf, 3500.0, 0.7, 5.0);
    let mut ech = echo(0.085, 0.4, 7000.0);
    let mut verb = reverb(1.1, 0.1, 0.005);
    let mut dust = blips(4.0, 45, |r| {
        let f = r.range(3000.0, 7000.0);
        (f, f * 1.01, r.range(0.12, 0.32), 0.3)
    });
    let mut gated = gate(2.5);
    let mut dust = move || dust();
    Box::new(move |x| {
        let body = shelf.tick(high.tick(up.tick(x, 1.6 + 0.035 * vib()))) * 0.9;
        body + ech(body) * 0.3 + verb(body) * 0.28 + gated(x, dust())
    })
}

fn ghost() -> Fx {
    let (mut a, mut b) = (Pitch::new(), Pitch::new());
    let (mut la, mut lb, mut tr) = (lfo(0.6), lfo(0.43), lfo(4.5));
    let mut high = Biquad::new(Kind::High, 380.0, 0.707, 0.0);
    // langer, erst spät einsetzender Hall
    let mut verb = reverb(3.4, 0.2, 0.18);
    let mut ech = echo(0.36, 0.45, 2500.0);
    let mut breath = Noise::new(NoiseKind::White);
    let mut band = Biquad::new(Kind::Band, 2600.0, 1.2, 0.0);
    let mut gated = gate(0.9);
    Box::new(move |x| {
        let mix = (a.tick(x, 1.09 + 0.04 * la()) + b.tick(x, 0.9 + 0.04 * lb())) * 0.65;
        let body = high.tick(mix) * (0.75 + 0.25 * tr());
        body * 0.75 + verb(body) * 0.85 + ech(body) * 0.3 + gated(x, band.tick(breath.tick() / 0.6))
    })
}

fn robot() -> Fx {
    let mut ring = lfo(58.0);
    let mut comb = Delay::new(0.05);
    let mut high = Biquad::new(Kind::High, 160.0, 0.707, 0.0);
    let mut peak = Biquad::new(Kind::Peak, 1800.0, 1.4, 7.0);
    Box::new(move |x| {
        let mix = x * ring() * 1.1 + x * 0.35;
        let c = comb.read(0.0072 * SR);
        comb.write(mix + c * 0.68);
        let crushed = (peak.tick(high.tick(c)).clamp(-1.0, 1.0) * 24.0).round() / 24.0;
        crushed * 0.5 + mix * 0.45
    })
}

fn giant() -> Fx {
    let mut down = Pitch::new();
    let mut shelf = Biquad::new(Kind::LowShelf, 200.0, 0.7, 9.0);
    let mut low = Biquad::new(Kind::Low, 3200.0, 0.707, 0.0);
    let mut ech = echo(0.14, 0.28, 1500.0);
    let mut verb = reverb(1.5, 0.7, 0.008);
    Box::new(move |x| {
        let body = low.tick(shelf.tick(down.tick(x, 0.73))) * 0.48;
        body + ech(body) * 0.45 + verb(body) * 0.4
    })
}

fn water() -> Fx {
    let mut wobble = Delay::new(0.05);
    let mut low = Biquad::new(Kind::Low, 850.0, 7.0, 0.0);
    let mut low2 = Biquad::new(Kind::Low, 1800.0, 0.707, 0.0);
    let (mut a, mut b, mut c, mut d) = (lfo(7.5), lfo(2.9), lfo(8.7), lfo(5.3));
    let mut bubbles = blips(3.0, 70, |r| {
        let f = r.range(250.0, 950.0);
        (f, f * r.range(1.6, 2.6), r.range(0.03, 0.1), 0.5)
    });
    let mut bubbles = move || bubbles();
    let mut gated = gate(3.0);
    let mut n = 0u32;
    Box::new(move |x| {
        let w = wobble.read((0.009 + 0.0022 * a() + 0.0016 * b()) * SR);
        wobble.write(x);
        let f = 850.0 + 420.0 * c() + 260.0 * d();
        if n.is_multiple_of(32) {
            low.set(f);
        }
        n = n.wrapping_add(1);
        low.tick(w) * 0.65 + low2.tick(w) * 0.4 + gated(x, bubbles())
    })
}

fn radio() -> Fx {
    let mut chain = [
        Biquad::new(Kind::High, 500.0, 0.9, 0.0),
        Biquad::new(Kind::High, 500.0, 0.9, 0.0),
        Biquad::new(Kind::Low, 2700.0, 0.9, 0.0),
        Biquad::new(Kind::Low, 2700.0, 0.9, 0.0),
        Biquad::new(Kind::Peak, 1500.0, 1.0, 8.0),
    ];
    let mut last = Biquad::new(Kind::Low, 3400.0, 0.707, 0.0);
    let mut hiss = Noise::new(NoiseKind::White);
    let mut band = Biquad::new(Kind::Band, 2400.0, 0.6, 0.0);
    let mut rng = Rng::fresh();
    let mut crackle = vec![0.0f32; 3 * SR as usize];
    for _ in 0..60 {
        let at = (rng.unit() * (crackle.len() - 200) as f32) as usize;
        let a = rng.unit();
        for i in 0..120 {
            crackle[at + i] = rng.range(-1.0, 1.0) * a * (1.0 - i as f32 / 120.0);
        }
    }
    let mut crackle = looped(crackle, &mut rng);
    let mut crackle = move || crackle();
    let (mut g1, mut g2) = (gate(0.55), gate(2.5));
    Box::new(move |x| {
        let v = chain.iter_mut().fold(x, |v, f| f.tick(v));
        let driven = (7.0 * v.clamp(-1.0, 1.0)).tanh() / 7.0f32.tanh();
        let h = band.tick(hiss.tick() / 0.6);
        last.tick(driven) * 0.22 + h * 0.008 + g1(x, h) + g2(x, crackle())
    })
}

fn cave() -> Fx {
    let mut ech = echo(0.27, 0.45, 2200.0);
    let mut verb = reverb(3.0, 0.45, 0.019);
    Box::new(move |x| {
        let e = ech(x);
        x * 0.75 + e * 0.45 + verb(x + e) * 0.6
    })
}

/// Ein Stimmfilter für einen Sprecher. Leere oder unbekannte Kennung = unverändert.
pub struct VoiceChain {
    id: String,
    fx: Option<(Fx, Limiter)>,
    silent: bool,
}

impl VoiceChain {
    pub fn new(effect: &str) -> Self {
        let make: Option<fn() -> Fx> = match effect {
            "hex" => Some(hex),
            "demon" => Some(demon),
            "fairy" => Some(fairy),
            "ghost" => Some(ghost),
            "robot" => Some(robot),
            "giant" => Some(giant),
            "water" => Some(water),
            "radio" => Some(radio),
            "cave" => Some(cave),
            _ => None,
        };
        let silent = effect == "silence";
        let fx = make.map(|f| (f(), Limiter::new(-8.0, 6.0, 12.0, 0.2)));
        VoiceChain { id: effect.to_string(), fx, silent }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn is_silent(&self) -> bool {
        self.silent
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        match &mut self.fx {
            _ if self.silent => 0.0,
            Some((fx, limit)) => {
                let y = fx(x);
                y * limit.gain(y.abs())
            }
            None => x,
        }
    }

    /// Filtert 48-kHz-Mono an Ort und Stelle.
    pub fn process(&mut self, samples: &mut [f32]) {
        for s in samples {
            *s = self.tick(*s);
        }
    }
}
