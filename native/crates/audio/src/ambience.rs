//! Die 13 Atmosphären (Vorlage js/audio/audio.js).

use crate::dsp::{Kind, NoiseKind, Wave};
use crate::sfx::{bell, clash, creak, drum, heartbeat, howl, owl, thunder};
use crate::synth::{Burst, Call, Layer, Scene, Sink, Tone};

pub struct Sound {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
}

macro_rules! sounds {
    ($($id:literal, $name:literal, $icon:literal;)*) => {
        &[$(crate::ambience::Sound { id: $id, name: $name, icon: $icon }),*]
    };
}
pub(crate) use sounds;

pub const AMBIENCES: &[Sound] = sounds![
    "rain", "Regen", "gi:raining";
    "storm", "Sturm", "gi:lightning-storm";
    "wind", "Wind", "gi:whirlwind";
    "forest", "Wald", "gi:forest";
    "night", "Nacht", "gi:night-sky";
    "fire", "Feuer", "gi:campfire";
    "tavern", "Taverne", "gi:beer-stein";
    "cave", "Höhle", "gi:stalactites";
    "sea", "Meer", "gi:big-wave";
    "city", "Stadt", "gi:village";
    "battle", "Kampf", "gi:crossed-swords";
    "horror", "Grusel", "gi:haunting";
    "spaceship", "Raumschiff", "gi:spaceship";
];

// Pegelabgleich je Atmosphäre
pub(crate) fn trim(id: &str) -> f32 {
    match id {
        "rain" => 0.65,
        "storm" => 0.6,
        "wind" => 0.7,
        "forest" => 1.7,
        "night" => 0.8,
        "fire" => 0.55,
        "tavern" => 1.1,
        "cave" => 0.55,
        "sea" => 0.8,
        "city" => 1.1,
        "battle" => 0.55,
        "horror" => 0.45,
        "spaceship" => 0.4,
        _ => 1.0,
    }
}

fn rain_bed(s: &mut Scene, level: f32) {
    use NoiseKind::{Brown, Pink};
    s.layer(Layer::noise(Pink, 0.75 * level).filter(Kind::High, 900.0, 0.6).filter(Kind::Low, 7500.0, 0.6));
    s.layer(Layer::noise(Brown, 0.3 * level).filter(Kind::Low, 500.0, 0.6));
    s.every(0.015, 0.09, move |k, t| {
        let (f, g, pan) = (k.rnd(2000.0, 6500.0), k.rnd(0.05, 0.35) * level, k.rnd(-1.0, 1.0));
        k.burst(t, Burst { f, q: 9.0, filter: Some(Kind::Band), g, dur: 0.03, pan, ..Default::default() });
    });
}

fn bird(k: &mut Sink, t: f32) {
    let (f, pan, g) = (k.rnd(2200.0, 4600.0), k.rnd(-0.8, 0.8), k.rnd(0.03, 0.1));
    let tone = Tone { f, g, pan, ..Default::default() };
    match (k.rnd(0.0, 3.0)) as u32 {
        0 => {
            let n = k.rnd(2.0, 6.0);
            for i in 0..n.ceil() as u32 {
                k.tone(t + i as f32 * 0.13, Tone { to: Some(f * 1.35), dur: 0.09, ..tone });
            }
        }
        1 => {
            let (dur, rate) = (k.rnd(0.4, 0.8), k.rnd(18.0, 34.0));
            k.tone(t, Tone { to: Some(f * 0.85), dur, a: 0.03, vib: Some((rate, f * 0.08)), ..tone });
        }
        _ => {
            for (i, m) in [1.0, 0.8, 1.15].into_iter().enumerate() {
                let o = Tone { f: f * m, to: Some(f * m * 0.9), dur: 0.15, a: 0.02, ..tone };
                k.tone(t + i as f32 * 0.18, o);
            }
        }
    }
}

fn syllable(k: &mut Sink, t: f32, g: f32) {
    let f = k.rnd(95.0, 240.0);
    let (a, b) = k.rng.pick(&[(700.0, 1150.0), (450.0, 1900.0), (320.0, 800.0), (550.0, 950.0), (400.0, 1600.0)]);
    let to = f * k.rnd(0.85, 1.15);
    let (dur, g, pan) = (k.rnd(0.12, 0.3), k.rnd(0.4, 1.0) * g, k.rnd(-0.8, 0.8));
    k.call(t, Call { f, to, dur, g, pan, formants: &[(a, 6.0, 1.0), (b, 9.0, 0.6)], ..Default::default() });
}

fn croak(k: &mut Sink, t: f32, pan: f32) {
    for i in 0..5 {
        let o = Tone { wave: Wave::Square, f: 420.0, to: Some(320.0), g: 0.035, dur: 0.03, pan, ..Default::default() };
        k.tone(t + i as f32 * 0.035, Tone { low: Some(900.0), ..o });
    }
}

pub(crate) fn build(id: &str) -> Option<Scene> {
    use Kind::{Band, High, Low};
    use NoiseKind::{Brown, Pink};
    let mut s = Scene::new();
    match id {
        "rain" => rain_bed(&mut s, 1.0),

        "storm" => {
            rain_bed(&mut s, 1.1);
            let band = Layer::noise(Pink, 0.8).filter(Band, 380.0, 1.4).sweep(0.09, 170.0).sweep(0.23, 90.0);
            s.layer(band.swell(0.13, 0.4));
            s.every(7.0, 18.0, |k, t| {
                let g = k.rnd(0.5, 0.9);
                thunder(k, t, g);
            });
        }

        "wind" => {
            for (f, q, level, speed) in [(450.0, 4.0, 1.3, 0.07), (900.0, 9.0, 0.6, 0.11), (1500.0, 14.0, 0.25, 0.17)] {
                let l = Layer::noise(Pink, level).filter(Band, f, q);
                s.layer(l.sweep(speed, f * 0.4).sweep(speed * 2.3, f * 0.12).swell(speed * 1.6, level * 0.6));
            }
            s.layer(Layer::noise(Brown, 0.45).filter(Low, 180.0, 0.7));
        }

        "forest" => {
            s.layer(Layer::noise(Pink, 0.12).filter(Band, 3200.0, 0.7).swell(0.11, 0.06));
            s.layer(Layer::noise(Brown, 0.18).filter(Low, 300.0, 0.7));
            s.every(0.4, 2.4, bird);
            // Specht
            s.every(8.0, 18.0, |k, t| {
                for i in 0..k.rnd(8.0, 16.0) as u32 {
                    let o = Burst {
                        filter: Some(Band),
                        f: 1400.0,
                        q: 6.0,
                        g: 0.25,
                        dur: 0.035,
                        pan: 0.6,
                        ..Default::default()
                    };
                    k.burst(t + i as f32 * 0.055, o);
                }
            });
            // Kuckuck
            s.every(12.0, 26.0, |k, t| {
                for i in 0..2 {
                    let at = t + i as f32 * 0.9;
                    let o = Tone { f: 740.0, g: 0.06, a: 0.03, dur: 0.22, pan: -0.6, ..Default::default() };
                    k.tone(at, o);
                    k.tone(at + 0.3, Tone { f: 590.0, dur: 0.35, ..o });
                }
            });
        }

        "night" => {
            s.layer(Layer::noise(Brown, 0.3).filter(Low, 250.0, 0.7));
            for (f, pan, min, max) in [(4400.0, -0.6, 0.45, 0.7), (5100.0, 0.55, 0.8, 1.5), (3900.0, 0.1, 1.6, 3.5)] {
                s.every(min, max, move |k, t| {
                    for i in 0..4 {
                        let o = Tone { f, g: 0.035, a: 0.004, dur: 0.022, pan, ..Default::default() };
                        k.tone(t + i as f32 * 0.032, o);
                    }
                });
            }
            s.every(9.0, 20.0, |k, t| owl(k, t, 0.16));
            s.every(3.0, 9.0, |k, t| {
                let pan = k.rnd(-0.9, 0.9);
                croak(k, t, pan);
                croak(k, t + 0.3, pan);
            });
            s.every(25.0, 55.0, |k, t| {
                let pan = k.rnd(-0.8, 0.8);
                howl(k, t, 0.08, pan);
            });
        }

        "fire" => {
            s.layer(Layer::noise(Brown, 0.7).filter(Low, 420.0, 0.7).swell(6.3, 0.12).swell(0.37, 0.2));
            s.layer(Layer::noise(Pink, 0.05).filter(High, 2500.0, 0.7));
            s.every(0.02, 0.18, |k, t| {
                let (f, g, dur, pan) =
                    (k.rnd(1200.0, 5000.0), k.rnd(0.05, 0.8).powi(2), k.rnd(0.006, 0.03), k.rnd(-0.5, 0.5));
                k.burst(t, Burst { filter: Some(High), f, g, a: 0.001, dur, pan, ..Default::default() });
            });
            s.every(0.8, 3.5, |k, t| {
                let f = k.rnd(600.0, 1400.0);
                let o = Burst { filter: Some(Band), f, q: 3.0, g: 0.7, a: 0.001, dur: 0.07, ..Default::default() };
                k.burst(t, o);
            });
        }

        "tavern" => {
            s.reverb(0.9, 0.35);
            s.sink.room = true;
            s.layer(Layer::noise(Brown, 0.2).filter(Low, 420.0, 0.7));
            for _ in 0..2 {
                s.every(0.06, 0.24, |k, t| syllable(k, t, 0.16));
            }
            // Gläser
            s.every(1.5, 5.0, |k, t| {
                let (f, pan) = (k.rnd(1800.0, 2600.0), k.rnd(-0.7, 0.7));
                k.ring(t, f, 0.08, 0.4, &[1.0, 2.76, 5.4, 8.9], pan);
                k.ring(t + 0.07, f * 1.12, 0.06, 0.3, &[1.0, 2.76, 5.4, 8.9], pan);
            });
            // Gelächter
            s.every(6.0, 16.0, |k, t| {
                let (f, pan) = (k.rnd(150.0, 300.0), k.rnd(-0.8, 0.8));
                for i in 0..6 {
                    let i = i as f32;
                    let (f0, to) = (f * (1.0 - i * 0.05), f * (0.85 - i * 0.05));
                    let formants = &[(800.0, 5.0, 1.0), (1250.0, 8.0, 0.6)];
                    k.call(t + i * 0.17, Call { f: f0, to, dur: 0.12, g: 0.18, pan, formants, ..Default::default() });
                }
            });
            s.every(3.0, 9.0, |k, t| drum(k, t, 0.18, 110.0));
            // Laute: kurze Melodien
            s.every(3.6, 4.4, |k, t| {
                let scale = [220.0, 246.9, 261.6, 293.7, 329.6, 370.0, 392.0, 440.0, 523.3];
                let mut n = k.rnd(2.0, 6.0) as i32;
                for i in 0..10usize {
                    n = (n + k.rng.pick(&[-2, -1, 1, 1, 2])).clamp(0, 8);
                    let o = Tone {
                        wave: Wave::Triangle,
                        f: scale[n as usize],
                        g: 0.12,
                        a: 0.004,
                        pan: 0.35,
                        ..Default::default()
                    };
                    k.tone(t + i as f32 * 0.3, Tone { dur: 0.6, ..o });
                    if i % 4 == 0 {
                        k.tone(t + i as f32 * 0.3, Tone { f: scale[n as usize % 3] / 2.0, dur: 1.0, ..o });
                    }
                }
            });
        }

        "cave" => {
            s.reverb(3.0, 0.9);
            s.layer(Layer::noise(Brown, 0.8).filter(Low, 130.0, 0.7));
            s.layer(Layer::noise(Pink, 0.12).filter(Band, 550.0, 1.2).swell(0.08, 0.08));
            s.sink.room = true;
            // Tropfen
            s.every(0.4, 2.6, |k, t| {
                let (f, g, pan) = (k.rnd(700.0, 1900.0), k.rnd(0.05, 0.2), k.rnd(-0.9, 0.9));
                k.tone(t, Tone { f, to: Some(f * 1.9), g, a: 0.002, dur: 0.09, pan, ..Default::default() });
            });
            // Steinschlag
            s.every(10.0, 24.0, |k, t| {
                for i in 0..6 {
                    let at = t + i as f32 * k.rnd(0.08, 0.2);
                    let f = k.rnd(300.0, 900.0);
                    let g = 0.5 / (1.0 + i as f32 * 0.4);
                    let o = Burst { kind: Brown, filter: Some(Low), f, g, dur: 0.2, pan: 0.5, ..Default::default() };
                    k.burst(at, o);
                }
            });
        }

        "sea" => {
            s.layer(Layer::noise(Brown, 0.35).filter(Low, 500.0, 0.6));
            s.every(4.5, 7.5, |k, t| {
                let pan = k.rnd(-0.4, 0.4);
                let rise = k.rnd(1.8, 2.6);
                let peak = t + rise;
                let o = Burst { kind: Pink, filter: Some(Low), pan, ..Default::default() };
                k.burst(t, Burst { f: 300.0, to: Some(1600.0), g: 0.8, a: rise, dur: rise + 1.5, ..o });
                k.burst(peak - 0.2, Burst { f: 5000.0, to: Some(500.0), g: 0.9, a: 0.35, dur: 3.5, ..o });
                let foam = Burst { filter: Some(High), f: 3500.0, g: 0.1, a: 0.8, dur: 3.0, pan, ..Default::default() };
                k.burst(peak + 0.6, foam);
            });
            // Möwen
            s.every(8.0, 20.0, |k, t| {
                let pan = k.rnd(-0.8, 0.8);
                for i in 0..3 {
                    let formants = &[(1600.0, 3.0, 1.0), (3200.0, 6.0, 0.5)];
                    let o = Call {
                        f: 900.0,
                        mid: Some(1350.0),
                        to: 850.0,
                        dur: 0.34,
                        g: 0.09,
                        pan,
                        formants,
                        ..Default::default()
                    };
                    k.call(t + i as f32 * 0.42, o);
                }
            });
        }

        "city" => {
            s.reverb(1.2, 0.4);
            s.sink.room = true;
            s.layer(Layer::noise(Brown, 0.35).filter(Low, 350.0, 0.7));
            s.every(0.1, 0.35, |k, t| syllable(k, t, 0.1));
            // Hufe
            s.every(5.0, 11.0, |k, t| {
                let pan = k.rnd(-0.8, 0.8);
                for i in 0..12 {
                    let at = t + i as f32 * 0.24 + (i % 2) as f32 * 0.05;
                    let f = if i % 2 == 1 { 900.0 } else { 1200.0 };
                    k.burst(at, Burst { filter: Some(Band), f, q: 5.0, g: 0.45, dur: 0.05, pan, ..Default::default() });
                }
            });
            s.every(14.0, 30.0, |k, t| {
                for i in 0..3 {
                    bell(k, t + i as f32 * 1.6, 392.0, 0.08);
                }
            });
            // Hund
            s.every(7.0, 18.0, |k, t| {
                for i in 0..2 {
                    let formants = &[(800.0, 4.0, 1.0), (1700.0, 6.0, 0.6)];
                    let o = Call {
                        f: 420.0,
                        mid: Some(520.0),
                        to: 250.0,
                        dur: 0.16,
                        g: 0.2,
                        a: 0.008,
                        pan: -0.7,
                        formants,
                        ..Default::default()
                    };
                    k.call(t + i as f32 * 0.28, o);
                }
            });
            // Schmied
            s.every(6.0, 14.0, |k, t| {
                for i in 0..3 {
                    k.ring(t + i as f32 * 0.55, 1050.0, 0.07, 0.35, &[1.0, 2.76, 5.4, 8.9], 0.7);
                }
            });
        }

        "battle" => {
            s.layer(Layer::noise(Brown, 0.6).filter(Low, 300.0, 0.7));
            s.every(2.0, 2.0, |k, t| {
                for (i, dt) in [0.0, 0.5, 0.75, 1.0, 1.5].into_iter().enumerate() {
                    drum(k, t + dt, if i % 3 != 0 { 0.3 } else { 0.55 }, 75.0);
                }
            });
            s.every(0.25, 1.1, |k, t| {
                let (g, pan) = (k.rnd(0.04, 0.15), k.rnd(-0.7, 0.7));
                clash(k, t, g, pan);
            });
            s.every(0.5, 2.0, |k, t| {
                let f = k.rnd(130.0, 260.0);
                let (dur, g, pan) = (k.rnd(0.35, 0.8), k.rnd(0.08, 0.25), k.rnd(-0.9, 0.9));
                let formants = &[(750.0, 4.0, 1.0), (1200.0, 6.0, 0.7), (2500.0, 9.0, 0.3)];
                let o = Call { f, mid: Some(f * 1.5), to: f * 0.8, dur, g, pan, formants, ..Default::default() };
                k.call(t, o);
            });
            s.every(2.0, 6.0, |k, t| {
                let pan = k.rnd(-1.0, 1.0);
                let o = Burst {
                    filter: Some(Band),
                    f: 700.0,
                    to: Some(3000.0),
                    q: 4.0,
                    g: 0.35,
                    a: 0.2,
                    dur: 0.4,
                    pan,
                    ..Default::default()
                };
                k.burst(t, o);
            });
            s.every(0.6, 2.4, |k, t| {
                let (g, pan) = (k.rnd(0.3, 0.7), k.rnd(-0.7, 0.7));
                k.burst(t, Burst { kind: Brown, filter: Some(Low), f: 600.0, g, dur: 0.18, pan, ..Default::default() });
            });
        }

        "horror" => {
            s.reverb(3.0, 0.8);
            for f in [55.0, 58.3] {
                s.layer(Layer::osc(Wave::Saw, f, 0.22).filter(Low, 260.0, 4.0).sweep(0.06, 120.0));
            }
            for (f, speed) in [(880.0, 0.07), (932.0, 0.05), (1397.0, 0.033)] {
                s.layer(Layer::osc(Wave::Sine, f, 0.012).swell(speed, 0.012));
            }
            s.every(1.15, 1.15, |k, t| {
                k.room = false;
                heartbeat(k, t, 0.3);
            });
            s.every(5.0, 12.0, |k, t| {
                k.room = true;
                creak(k, t, 0.18, None);
            });
            // Kratzen
            s.every(5.0, 13.0, |k, t| {
                k.room = true;
                let pan = k.rnd(-1.0, 1.0);
                for i in 0..6 {
                    let at = t + i as f32 * k.rnd(0.16, 0.24);
                    let (f, g) = (k.rnd(1500.0, 4000.0), k.rnd(0.08, 0.22));
                    let o = Burst { filter: Some(Band), f, q: 4.0, g, a: 0.05, dur: 0.18, pan, ..Default::default() };
                    k.burst(at, o);
                }
            });
            s.every(12.0, 26.0, |k, t| {
                k.room = true;
                let pan = k.rnd(-0.8, 0.8);
                let formants = &[(500.0, 6.0, 1.0), (900.0, 8.0, 0.6)];
                let o = Call {
                    f: 220.0,
                    mid: Some(300.0),
                    to: 150.0,
                    dur: 2.4,
                    g: 0.1,
                    a: 0.6,
                    vib: Some((4.0, 8.0)),
                    pan,
                    formants,
                };
                k.call(t, o);
            });
        }

        "spaceship" => {
            s.layer(Layer::osc(Wave::Sine, 55.0, 0.3).swell(0.4, 0.05));
            s.layer(Layer::osc(Wave::Sine, 110.6, 0.3).swell(0.4, 0.05).scaled(0.45));
            s.layer(Layer::osc(Wave::Saw, 82.4, 0.3).swell(0.4, 0.05).filter(Low, 320.0, 1.0).scaled(0.3));
            s.layer(Layer::noise(Pink, 0.11).filter(Band, 1100.0, 0.5));
            s.every(1.5, 5.0, |k, t| {
                let pan = k.rnd(-0.8, 0.8);
                for i in 0..k.rnd(1.0, 6.0) as u32 {
                    let f = k.rng.pick(&[880.0, 1175.0, 1319.0, 1760.0, 2093.0]);
                    k.tone(t + i as f32 * 0.09, Tone { f, g: 0.045, dur: 0.07, pan, ..Default::default() });
                }
            });
            // Sonar
            s.every(7.0, 13.0, |k, t| {
                for i in 0..4 {
                    let pan = if i % 2 == 1 { 0.6 } else { -0.6 };
                    let g = 0.07 / (1.0 + i as f32 * 1.5);
                    k.tone(t + i as f32 * 0.42, Tone { f: 1480.0, g, a: 0.002, dur: 0.4, pan, ..Default::default() });
                }
            });
            s.every(12.0, 28.0, |k, t| {
                let pan = k.rnd(-0.7, 0.7);
                let o = Burst {
                    filter: Some(Band),
                    f: 4500.0,
                    to: Some(700.0),
                    q: 1.5,
                    g: 0.2,
                    a: 0.1,
                    dur: 1.1,
                    pan,
                    ..Default::default()
                };
                k.burst(t, o);
            });
        }

        _ => return None,
    }
    Some(s)
}
