//! Die 32 Geräusche (Vorlage js/audio/audio.js).

use crate::ambience::{sounds, Sound};
use crate::dsp::{Kind, NoiseKind, Wave};
use crate::synth::{Burst, Call, Scene, Sink, Tone};

pub const SFX: &[Sound] = sounds![
    "dice", "Würfel", "gi:dice-twenty-faces-twenty";
    "door", "Tür", "gi:wooden-door";
    "knock", "Klopfen", "gi:door-ring-handle";
    "lock", "Schloss", "gi:padlock-open";
    "chest", "Truhe", "gi:open-treasure-chest";
    "coins", "Münzen", "gi:two-coins";
    "page", "Umblättern", "gi:open-book";
    "footsteps", "Schritte", "gi:footsteps";
    "sword", "Schwerter", "gi:crossed-swords";
    "hit", "Treffer", "gi:punch-blast";
    "arrow", "Pfeil", "gi:arrow-flights";
    "glass", "Glasbruch", "gi:shattered-glass";
    "splash", "Platschen", "gi:splash";
    "explosion", "Explosion", "gi:bright-explosion";
    "thunder", "Donner", "gi:lightning-storm";
    "magic", "Zauber", "gi:magic-swirl";
    "fireball", "Feuerball", "gi:fire-ray";
    "heal", "Heilung", "gi:healing";
    "teleport", "Teleport", "gi:teleport";
    "laser", "Laser", "gi:laser-blast";
    "alarm", "Alarm", "gi:siren";
    "bell", "Glocke", "gi:ringing-bell";
    "horn", "Kriegshorn", "gi:hunting-horn";
    "drums", "Trommelwirbel", "gi:drum";
    "roar", "Monstergebrüll", "gi:dragon-head";
    "wolf", "Wolfsheulen", "gi:wolf-howl";
    "owl", "Eule", "gi:owl";
    "scream", "Schrei", "gi:screaming";
    "heartbeat", "Herzschlag", "gi:bleeding-heart";
    "success", "Erfolg", "gi:check-mark";
    "fail", "Fehlschlag", "gi:broken-shield";
    "levelup", "Stufenaufstieg", "gi:laurel-crown";
];

// Pegelabgleich je Geräusch
pub(crate) fn trim(id: &str) -> f32 {
    match id {
        "dice" => 3.0,
        "door" | "page" | "footsteps" | "magic" => 2.0,
        "lock" => 2.5,
        "coins" => 1.6,
        "laser" => 1.8,
        "owl" => 0.6,
        "explosion" | "fireball" | "bell" => 0.85,
        _ => 1.0,
    }
}

const BELL: [f32; 7] = [0.5, 1.0, 1.19, 1.5, 2.0, 2.67, 3.01];
const RING: [f32; 4] = [1.0, 2.76, 5.4, 8.9];

fn d() -> Tone {
    Tone::default()
}

fn noise(filter: Kind, f: f32, g: f32, dur: f32) -> Burst {
    Burst { filter: Some(filter), f, g, dur, ..Default::default() }
}

pub(crate) fn thunder(k: &mut Sink, t: f32, g: f32) {
    let brown = NoiseKind::Brown;
    k.burst(t, noise(Kind::High, 1500.0, 0.35 * g, 0.25));
    let dur = k.rnd(2.5, 4.0);
    let o = noise(Kind::Low, 900.0, 1.1 * g, dur);
    k.burst(t + 0.03, Burst { kind: brown, to: Some(90.0), a: 0.05, ..o });
    let mut at = t + 0.2;
    for _ in 0..4 {
        let (f, gain, dur, pan) = (k.rnd(150.0, 450.0), k.rnd(0.4, 0.9) * g, k.rnd(0.5, 1.2), k.rnd(-0.6, 0.6));
        k.burst(at, Burst { kind: brown, a: 0.04, pan, ..noise(Kind::Low, f, gain, dur) });
        at += k.rnd(0.15, 0.5);
    }
}

pub(crate) fn drum(k: &mut Sink, t: f32, g: f32, f: f32) {
    k.tone(t, Tone { f: f * 1.8, to: Some(f * 0.6), g, a: 0.002, dur: 0.35, ..d() });
    k.burst(t, noise(Kind::Low, 1200.0, g * 0.35, 0.07));
}

pub(crate) fn clash(k: &mut Sink, t: f32, g: f32, pan: f32) {
    k.burst(t, Burst { pan, ..noise(Kind::High, 3000.0, g * 1.4, 0.09) });
    let (f, dur) = (k.rnd(900.0, 1500.0), k.rnd(0.35, 0.8));
    k.ring(t, f, g, dur, &[1.0, 1.48, 2.63, 3.9], pan);
}

pub(crate) fn owl(k: &mut Sink, t: f32, g: f32) {
    for (dt, dur) in [(0.0, 0.35), (0.55, 0.14), (0.75, 0.6)] {
        k.tone(
            t + dt,
            Tone { f: 390.0, to: Some(350.0), g, a: 0.05, hold: dur * 0.4, dur, vib: Some((7.0, 6.0)), ..d() },
        );
    }
}

pub(crate) fn howl(k: &mut Sink, t: f32, g: f32, pan: f32) {
    let (mid, dur) = (k.rnd(560.0, 640.0), k.rnd(2.2, 3.0));
    let formants = &[(600.0, 3.0, 1.0), (1100.0, 6.0, 0.4)];
    k.call(t, Call { f: 280.0, mid: Some(mid), to: 330.0, dur, g, a: 0.3, vib: Some((5.0, 9.0)), pan, formants });
}

pub(crate) fn heartbeat(k: &mut Sink, t: f32, g: f32) {
    k.tone(t, Tone { f: 75.0, to: Some(40.0), g, dur: 0.18, ..d() });
    k.tone(t + 0.26, Tone { f: 65.0, to: Some(35.0), g: g * 0.7, dur: 0.18, ..d() });
}

pub(crate) fn creak(k: &mut Sink, t: f32, g: f32, dur: Option<f32>) {
    let dur = dur.unwrap_or_else(|| k.rnd(0.5, 1.4));
    let f = k.rnd(70.0, 160.0);
    let (mid, to) = (f * k.rnd(1.3, 2.2), f * k.rnd(0.8, 1.5));
    let vib = Some((k.rnd(25.0, 45.0), f * 0.25));
    let formants = &[(k.rnd(600.0, 900.0), 14.0, 1.0), (k.rnd(1500.0, 2400.0), 18.0, 0.6)];
    k.call(t, Call { f, mid: Some(mid), to, dur, g, a: 0.08, vib, pan: 0.0, formants });
}

pub(crate) fn bell(k: &mut Sink, t: f32, f: f32, g: f32) {
    k.ring(t, f, g, 3.5, &BELL, 0.0);
}

fn explosion(k: &mut Sink, t: f32) {
    k.burst(t, noise(Kind::High, 800.0, 0.8, 0.18));
    let o = noise(Kind::Low, 2500.0, 1.6, 2.4);
    k.burst(t, Burst { kind: NoiseKind::Brown, to: Some(60.0), a: 0.01, ..o });
    k.tone(t, Tone { f: 90.0, to: Some(28.0), g: 0.9, dur: 1.2, ..d() });
    for _ in 0..14 {
        let (at, f, g, pan) = (k.rnd(0.3, 1.6), k.rnd(400.0, 2500.0), k.rnd(0.08, 0.3), k.rnd(-1.0, 1.0));
        k.burst(t + at, Burst { q: 3.0, pan, ..noise(Kind::Band, f, g, 0.06) });
    }
}

// Raumhall für dieses Geräusch.
fn room(s: &mut Scene, seconds: f32, wet: f32) {
    s.reverb(seconds, wet);
    s.sink.room = true;
}

pub(crate) fn build(id: &str) -> Option<Scene> {
    use Kind::{Band, High, Low};
    use NoiseKind::{Brown, Pink};
    use Wave::{Saw, Square, Triangle};
    let mut s = Scene::new();
    match id {
        "magic" => room(&mut s, 1.8, 0.6),
        "heal" => room(&mut s, 2.0, 0.7),
        "teleport" => room(&mut s, 1.5, 0.5),
        "bell" => room(&mut s, 2.0, 0.4),
        "horn" => room(&mut s, 2.2, 0.55),
        "roar" => room(&mut s, 1.5, 0.4),
        "wolf" => room(&mut s, 2.5, 0.6),
        "owl" => room(&mut s, 1.5, 0.4),
        "scream" => room(&mut s, 1.8, 0.45),
        "levelup" => room(&mut s, 1.6, 0.4),
        _ => {}
    }
    let k = &mut s.sink;
    let t = 0.03;
    let i_ = |i: usize| i as f32;
    match id {
        "dice" => {
            let mut at = t;
            for i in 0..8 {
                let (pan, f, f2) = (k.rnd(-0.3, 0.3), k.rnd(1800.0, 3800.0), k.rnd(600.0, 900.0));
                k.burst(at, Burst { q: 5.0, a: 0.001, pan, ..noise(Band, f, 0.9 - i_(i) * 0.07, 0.035) });
                k.tone(at, Tone { f: f2, g: 0.14, a: 0.001, dur: 0.03, pan, ..d() });
                at += 0.035 + i_(i) * 0.008 + k.rnd(0.0, 0.02);
            }
        }
        "door" => {
            k.burst(t, Burst { q: 6.0, ..noise(Band, 2200.0, 0.5, 0.05) });
            creak(k, t + 0.1, 0.8, Some(1.0));
            drum(k, t + 1.15, 0.5, 80.0);
        }
        "knock" => {
            for i in 0..3 {
                let at = t + i_(i) * 0.24;
                k.tone(at, Tone { f: 190.0, to: Some(110.0), g: 0.6, a: 0.001, dur: 0.12, ..d() });
                k.burst(at, Burst { q: 3.0, ..noise(Band, 800.0, 0.7, 0.05) });
            }
        }
        "lock" => {
            for (dt, f) in [(0.0, 3200.0), (0.12, 2400.0), (0.34, 1500.0)] {
                k.burst(t + dt, Burst { q: 7.0, a: 0.001, ..noise(Band, f, 1.2, 0.04) });
                k.ring(t + dt, f * 0.7, 0.07, 0.15, &RING, 0.0);
            }
        }
        "chest" => {
            creak(k, t, 0.6, Some(0.8));
            drum(k, t + 0.8, 0.45, 100.0);
            for (i, f) in [1568.0, 2093.0, 2637.0, 3136.0].into_iter().enumerate() {
                k.tone(t + 0.85 + i_(i) * 0.09, Tone { f, g: 0.09, dur: 0.7, ..d() });
            }
        }
        "coins" => {
            for i in 0..9 {
                let (at, f, pan) = (t + i_(i) * k.rnd(0.04, 0.07), k.rnd(2400.0, 4200.0), k.rnd(-0.4, 0.4));
                k.ring(at, f, 0.13, 0.35, &[1.0, 1.51, 2.2], pan);
            }
        }
        "page" => {
            k.burst(t, Burst { to: Some(5500.0), q: 0.8, a: 0.09, ..noise(Band, 1800.0, 0.45, 0.28) });
            k.burst(t + 0.26, noise(High, 2500.0, 0.3, 0.09));
        }
        "footsteps" => {
            for i in 0..6 {
                let (at, pan) = (t + i_(i) * 0.36, if i % 2 == 1 { 0.25 } else { -0.25 });
                k.burst(at, Burst { kind: Brown, pan, ..noise(Low, 900.0, 1.0, 0.12) });
                k.burst(at + 0.03, Burst { pan, ..noise(Band, 2500.0, 0.14, 0.07) });
            }
        }
        "sword" => {
            k.burst(t, Burst { to: Some(4000.0), q: 3.0, a: 0.09, ..noise(Band, 800.0, 0.3, 0.13) });
            clash(k, t + 0.11, 0.4, -0.2);
            clash(k, t + 0.45, 0.3, 0.25);
        }
        "hit" => {
            k.tone(t, Tone { f: 160.0, to: Some(45.0), g: 0.9, a: 0.001, dur: 0.22, ..d() });
            k.burst(t, Burst { to: Some(300.0), ..noise(Low, 2500.0, 0.8, 0.14) });
        }
        "arrow" => {
            k.burst(t, Burst { to: Some(4500.0), q: 5.0, a: 0.22, ..noise(Band, 900.0, 0.9, 0.3) });
            let vib = Some((42.0, 25.0));
            k.tone(t + 0.3, Tone { f: 190.0, to: Some(130.0), g: 0.7, a: 0.001, dur: 0.25, vib, ..d() });
            k.burst(t + 0.3, noise(Low, 1800.0, 0.7, 0.06));
        }
        "glass" => {
            k.burst(t, noise(High, 2500.0, 0.9, 0.22));
            for _ in 0..16 {
                let (at, f) = (k.rnd(0.0, 0.5), k.rnd(2000.0, 6000.0));
                let (g, dur, pan) = (k.rnd(0.03, 0.12), k.rnd(0.1, 0.45), k.rnd(-0.8, 0.8));
                k.ring(t + at, f, g, dur, &[1.0, 1.63], pan);
            }
        }
        "splash" => {
            k.burst(t, Burst { to: Some(500.0), a: 0.02, ..noise(Low, 6000.0, 0.9, 0.7) });
            k.burst(t, Burst { kind: Brown, ..noise(Low, 500.0, 0.8, 0.3) });
            for _ in 0..12 {
                let (f, at, g, pan) = (k.rnd(500.0, 1600.0), k.rnd(0.2, 0.9), k.rnd(0.03, 0.12), k.rnd(-0.6, 0.6));
                k.tone(t + at, Tone { f, to: Some(f * 2.0), g, dur: 0.06, pan, ..d() });
            }
        }
        "explosion" => explosion(k, t),
        "thunder" => thunder(k, t, 1.0),
        "magic" => {
            for (i, f) in [523.0, 659.0, 784.0, 1047.0, 1319.0, 1568.0, 2093.0].into_iter().enumerate() {
                let (vib, pan) = (Some((9.0, f * 0.015)), i_(i) / 4.0 - 0.75);
                k.tone(t + i_(i) * 0.07, Tone { wave: Triangle, f, g: 0.18, dur: 0.6, vib, pan, ..d() });
            }
            k.burst(t, Burst { to: Some(8000.0), q: 6.0, a: 0.5, ..noise(Band, 1000.0, 0.3, 1.0) });
        }
        "fireball" => {
            let o = Burst { kind: Pink, to: Some(2500.0), q: 1.5, a: 0.45, ..noise(Band, 250.0, 1.1, 0.65) };
            k.burst(t, o);
            let o = Tone { wave: Saw, f: 70.0, to: Some(200.0), g: 0.2, a: 0.3, dur: 0.6, low: Some(600.0), ..d() };
            k.tone(t, o);
            explosion(k, t + 0.55);
        }
        "heal" => {
            for (i, f) in [392.0, 494.0, 587.0, 784.0, 988.0].into_iter().enumerate() {
                k.tone(t + i_(i) * 0.14, Tone { f, g: 0.14, a: 0.12, dur: 1.4, vib: Some((5.0, 3.0)), ..d() });
            }
            for (i, f) in [1976.0, 2349.0, 2794.0].into_iter().enumerate() {
                k.tone(t + 0.5 + i_(i) * 0.12, Tone { f, g: 0.05, dur: 0.8, ..d() });
            }
        }
        "teleport" => {
            k.tone(t, Tone { f: 150.0, to: Some(2400.0), g: 0.25, a: 0.1, dur: 0.6, vib: Some((30.0, 90.0)), ..d() });
            k.tone(t + 0.55, Tone { f: 2400.0, to: Some(120.0), g: 0.25, dur: 0.6, vib: Some((24.0, 70.0)), ..d() });
            k.burst(t + 0.5, noise(High, 3000.0, 0.4, 0.2));
        }
        "laser" => {
            for i in 0..3 {
                let o = Tone { a: 0.001, dur: 0.16, ..d() };
                k.tone(t + i_(i) * 0.18, Tone { wave: Saw, f: 2400.0, to: Some(180.0), g: 0.2, ..o });
                k.tone(t + i_(i) * 0.18, Tone { wave: Square, f: 1200.0, to: Some(90.0), g: 0.1, ..o });
            }
        }
        "alarm" => {
            for i in 0..4 {
                let o = Tone { wave: Square, f: 600.0, to: Some(950.0), g: 0.22, hold: 0.35, dur: 0.46, ..d() };
                k.tone(t + i_(i) * 0.5, Tone { low: Some(2500.0), ..o });
            }
        }
        "bell" => bell(k, t, 440.0, 0.35),
        "horn" => {
            for (dt, f, dur) in [(0.0, 147.0, 0.6), (0.65, 220.0, 1.7)] {
                for m in [1.0, 1.006, 2.003] {
                    let o = Tone { wave: Saw, f: f * m * 0.96, to: Some(f * m), g: 0.18, a: 0.12, ..d() };
                    k.tone(t + dt, Tone { hold: dur * 0.6, dur, low: Some(1100.0), ..o });
                }
            }
        }
        "drums" => {
            for i in 0..24 {
                drum(k, t + i_(i) * 0.055, 0.12 + i_(i) * 0.014, 110.0);
            }
            drum(k, t + 1.4, 1.0, 70.0);
            k.burst(t + 1.4, noise(High, 5000.0, 0.3, 1.2));
        }
        "roar" => {
            for m in [1.0, 1.03, 0.5] {
                let formants = &[(420.0, 3.0, 1.0), (900.0, 4.0, 0.8), (2200.0, 5.0, 0.25)];
                let o = Call {
                    f: 90.0 * m,
                    mid: Some(150.0 * m),
                    to: 60.0 * m,
                    dur: 1.8,
                    g: 0.55,
                    a: 0.15,
                    ..Default::default()
                };
                k.call(t, Call { vib: Some((27.0, 14.0 * m)), formants, ..o });
            }
            let o = Burst { kind: Pink, to: Some(250.0), q: 1.2, a: 0.2, ..noise(Band, 500.0, 0.7, 1.8) };
            k.burst(t, o);
        }
        "wolf" => {
            howl(k, t, 0.45, 0.0);
            howl(k, t + 1.3, 0.15, 0.7);
        }
        "owl" => owl(k, t, 0.45),
        "scream" => {
            let formants = &[(1000.0, 4.0, 1.0), (1700.0, 6.0, 0.8), (3000.0, 8.0, 0.4)];
            let o = Call { f: 600.0, mid: Some(1050.0), to: 700.0, dur: 1.3, g: 0.45, a: 0.05, ..Default::default() };
            k.call(t, Call { vib: Some((8.0, 35.0)), formants, ..o });
        }
        "heartbeat" => {
            for i in 0..4 {
                heartbeat(k, t + i_(i) * 0.85, 0.9);
            }
        }
        "success" => {
            for (i, f) in [523.0, 659.0, 784.0].into_iter().enumerate() {
                k.tone(t + i_(i) * 0.1, Tone { wave: Triangle, f, g: 0.25, dur: 0.3, ..d() });
            }
            for f in [1047.0, 784.0, 659.0] {
                k.tone(t + 0.32, Tone { wave: Triangle, f, g: 0.15, hold: 0.2, dur: 0.8, ..d() });
            }
        }
        "fail" => {
            for (i, f) in [311.0, 294.0, 277.0].into_iter().enumerate() {
                let o = Tone { wave: Saw, f, g: 0.2, hold: 0.12, dur: 0.26, low: Some(1200.0), ..d() };
                k.tone(t + i_(i) * 0.28, o);
            }
            let o = Tone { wave: Saw, f: 262.0, to: Some(225.0), g: 0.22, hold: 0.5, dur: 1.0, ..d() };
            k.tone(t + 0.84, Tone { vib: Some((6.0, 7.0)), low: Some(1000.0), ..o });
        }
        "levelup" => {
            for (i, f) in [392.0, 523.0, 659.0, 784.0, 1047.0].into_iter().enumerate() {
                let o = Tone { wave: Square, f, g: 0.11, hold: 0.05, dur: 0.22, low: Some(3000.0), ..d() };
                k.tone(t + i_(i) * 0.11, o);
            }
            for f in [523.0, 659.0, 784.0, 1047.0] {
                let o = Tone { wave: Triangle, f, g: 0.15, a: 0.02, hold: 0.45, dur: 1.4, ..d() };
                k.tone(t + 0.6, Tone { vib: Some((5.0, 3.0)), ..o });
            }
        }
        _ => return None,
    }
    Some(s)
}
