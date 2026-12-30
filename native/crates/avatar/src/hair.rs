//! Frisuren, Bärte und Kopfbedeckungen (im Kopfraum, siehe `head.rs`).

use crate::appearance::*;
use crate::canvas::*;
use crate::wear::{feather_shape, gem, Ctx};

fn m(s: f32, v: &[P]) -> Vec<P> {
    v.iter().map(|p| (s * p.0, p.1)).collect()
}

impl Ctx<'_> {
    /// Kapuze/Helm verdecken das Haar oben ganz, Hüte drücken es flach.
    fn covered(&self) -> (bool, bool) {
        use Headgear::*;
        let h = self.a.headgear;
        (matches!(h, Kapuze | Helm | Vollhelm | Fluegelhelm | Hoernerhelm | Kopftuch), matches!(h, Zauberhut | Schlapphut | Federhut))
    }
    fn hair_mat(&self) -> Mat {
        Mat::hair(13.0).ao(0.5)
    }
    fn length(&self) -> f32 {
        match self.a.hair {
            Hair::Schulterlang => 128.0,
            Hair::LangGlatt | Hair::LangWellig => 250.0,
            Hair::Pony => 78.0,
            Hair::Maehne => 190.0,
            Hair::Locken => 112.0,
            Hair::Rastalocken => 190.0,
            Hair::Halblang => 70.0,
            Hair::Flechtkrone => 0.0,
            _ => 0.0,
        }
    }

    /// Haare hinter Kopf und Schultern.
    pub fn hair_back(&self, cv: &mut Cv) {
        if self.a.headgear == Headgear::Vollhelm {
            return;
        }
        let c = C::from(self.a.hair_color).mul(0.72);
        let (hood, _) = self.covered();
        let ln = self.length();
        if hood && self.a.headgear == Headgear::Kapuze {
            return;
        }
        if ln > 60.0 {
            let v = match self.a.hair { Hair::Maehne => 34., Hair::Locken => 30., Hair::LangWellig => 18., Hair::Rastalocken => 16., _ => 6. };
            let wavy = matches!(self.a.hair, Hair::LangWellig | Hair::Locken | Hair::Maehne);
            let gd: Vec<Vec<P>> = (0..5)
                .map(|i| {
                    let t = i as f32 / 2.0 - 1.0;
                    let k = if wavy { 9.0 * if i % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 };
                    vec![(t * 58., -88. + t * t * 24.), (t * (84. + v * 0.7), -20.), (t * (88. + v) + k, ln * 0.35), (t * (86. + v) - k, ln * 0.7), (t * (74. + v), ln * (1.04 - 0.12 * t.abs()))]
                })
                .collect();
            if self.a.hair == Hair::Rastalocken {
                self.dreads(cv, &gd, 13, c, 21);
            } else {
                let under = blob(&sym(0., &[(0., -90.), (70., -70.), (88. + v * 0.6, 0.), (80. + v * 0.8, ln * 0.6), (0., ln * 0.72)]));
                cv.strands(&Strands { guides: &gd, n: 34, w: 9.0, jitter: if wavy { 16. } else { 7. }, seed: 31 }, Some(&under), c, self.hair_mat());
            }
        }
        match self.a.hair {
            Hair::Pferdeschwanz if !hood => {
                let gd = vec![vec![(20., -96.), (76., -118.), (112., -60.), (104., 30.), (118., 120.)], vec![(30., -70.), (70., -80.), (84., -40.), (80., 30.), (88., 130.)]];
                cv.strands(&Strands { guides: &gd, n: 15, w: 9., jitter: 9., seed: 32 }, None, c, self.hair_mat());
            }
            Hair::Dutt if !hood && !self.covered().1 => {
                    cv.part(&oval(6., -124., 34., 31.), c.mul(1.25), self.hair_mat(), |l| {
                        for i in 0..7 {
                            let a = i as f32 * 0.9;
                            l.fold(&[(6. + a.cos() * 33., -124. + a.sin() * 30.), (6. + (a + 0.7).cos() * 20., -124. + (a + 0.7).sin() * 18.), (8., -122.)], 4.5, 1.1);
                        }
                    });
            }
            _ => {}
        }
    }

    fn dreads(&self, cv: &mut Cv, gd: &[Vec<P>], n: usize, c: C, seed: u64) {
        let s = Strands { guides: gd, n, w: 7.5, jitter: 8., seed };
        // jede Locke einzeln, damit sie Volumen bekommt
        let mut g = Rng::new(seed);
        for i in 0..n {
            let t = ((i * 7) % n) as f32 / (n - 1).max(1) as f32 * (gd.len() - 1) as f32;
            let j = (t as usize).min(gd.len() - 2);
            let v: Vec<P> = (0..gd[0].len()).map(|k| { let p = lp(gd[j][k], gd[j + 1][k], t - j as f32); (p.0 + g.s() * 5., p.1 + g.s() * 6.) }).collect();
            cv.part(&limb(&v, &[s.w * 0.9, s.w, s.w * 0.95, s.w * 0.7]), c.mix(c.light(0.3), g.f() * 0.35), Mat::hair(5.), |l| {
                for k in 1..16 {
                    let p = along(&v, k as f32 / 16.);
                    l.stroke(&line(&[(p.0 - 8., p.1 - 2.), (p.0 + 8., p.1 + 3.)]), 1.5, c.dark(0.8), 0.5);
                }
            });
            if g.chance(0.4) {
                let p = along(&v, 0.86);
                cv.plain(&taper(&[(p.0, p.1 - 6.), (p.0, p.1 + 6.)], &[8.5]), self.q.trim, Mat::metal(3.));
            }
        }
    }

    /// Haaransatz-Kappe: außen Volumen `v`, innen die Haarlinie auf Höhe `line_y`.
    fn cap(&self, v: f32, line_y: f32, side_y: f32) -> tiny_skia::Path {
        let mut inner = vec![(-72., side_y), (-67., -10.), (-60., line_y + 24.), (-34., line_y + 3.), (0., line_y - 1.), (34., line_y + 3.), (60., line_y + 24.), (67., -10.), (72., side_y)];
        inner.reverse();
        edges(&[&[(-72., side_y), (-79. - v * 0.7, -14.), (-76. - v * 0.9, -58.), (-41. - v * 0.5, -98. - v * 0.7), (0., -112. - v), (41. + v * 0.5, -98. - v * 0.7), (76. + v * 0.9, -58.), (79. + v * 0.7, -14.), (72., side_y)], &inner])
    }

    pub fn hair_front(&self, cv: &mut Cv) {
        let h = self.a.hair;
        if matches!(h, Hair::Glatze) || self.a.headgear == Headgear::Vollhelm {
            return;
        }
        let c = C::from(self.a.hair_color);
        let (hood, hat) = self.covered();
        let mat = self.hair_mat();
        let ln = self.length();
        if hood {
            // nur Strähnen, die unter Kapuze oder Helm hervorschauen
            if ln > 60.0 || matches!(h, Hair::Zoepfe | Hair::Kriegerzopf | Hair::Wuschelig | Hair::Kurz | Hair::Scheitel) {
                let e = if ln > 60.0 { ln.min(170.) } else { 20. };
                for s in [-1.0f32, 1.0] {
                    let gd = vec![m(s, &[(34., -76.), (56., -40.), (62., 0.), (60. + ln * 0.03, e * 0.6), (58., e)]), m(s, &[(50., -76.), (74., -40.), (80., 0.), (80., e * 0.6), (76., e * 0.94)])];
                    cv.strands(&Strands { guides: &gd, n: 7, w: 6., jitter: 5., seed: 41 }, None, c, mat);
                }
            }
            if h == Hair::Zoepfe || h == Hair::Kriegerzopf {
                self.braids(cv, c);
            }
            return;
        }
        let sweep = |cv: &mut Cv, part: f32, vol: f32, l: f32, wave: f32, n: usize| {
            // Vorhang zu beiden Seiten des Scheitels
            for s in [1.0f32, -1.0] {
                let px = part * s; // Scheitel in Seitenkoordinaten
                let k = |a: f32| if l > 60. { a } else { a * 0.4 };
                let gd = vec![
                    m(s, &[(px + 1., -101. - vol * 0.4), (30. + px * 0.4, -78.), (61., -44.), (68. + wave, 0.), (68. - k(wave), l * 0.5), (72. + k(wave), l * 0.95)]),
                    m(s, &[(px, -106. - vol * 0.7), (44. + px * 0.3, -96. - vol * 0.3), (74. + vol * 0.4, -54.), (78. + vol * 0.6 - wave, 0.), (82. + vol * 0.5 + k(wave), l * 0.5), (84. + vol * 0.4 - k(wave), l)]),
                    m(s, &[(px - 2., -109. - vol), (52. + px * 0.2, -108. - vol), (86. + vol, -62.), (90. + vol + wave, -2.), (95. + vol - k(wave), l * 0.5), (92. + vol + k(wave), l * 0.94)]),
                ];
                cv.strands(&Strands { guides: &gd, n, w: 8., jitter: 5. + wave, seed: 42 + (s > 0.) as u64 }, None, c, mat);
            }
        };
        let vol = if hat { -4. } else { 0. };
        match h {
            Hair::Glatze => {}
            Hair::Stoppeln | Hair::Undercut | Hair::Irokese | Hair::Tonsur => {
                // geschorene Fläche: gemalt, nicht modelliert
                let p = self.cap(-5., -58., 4.);
                if h != Hair::Tonsur {
                    cv.part(&p, c.mix(self.q.skin, 0.38), Mat::skin(30.).tex(Tex::Fur).ao(0.0).line(0.0), |_| {});
                }
                match h {
                    Hair::Irokese if !hat => {
                        let gd: Vec<Vec<P>> = (0..5)
                            .map(|i| {
                                let t = i as f32 / 2. - 1.;
                                vec![(t * 15., -62. - (1. - t.abs()) * 6.), (t * 20., -106.), (t * 27. + 3., -140.), (t * 40. + 8., -172. + t.abs() * 22.)]
                            })
                            .collect();
                        cv.strands(&Strands { guides: &gd, n: 26, w: 7., jitter: 8., seed: 43 }, None, c, mat);
                    }
                    Hair::Undercut => {
                        let gd = vec![
                            vec![(34., -96.), (0., -92.), (-38., -66.), (-66., -22.), (-72., 30.)],
                            vec![(36., -104.), (-6., -112. - vol), (-58., -90.), (-84., -34.), (-86., 34.)],
                            vec![(38., -100.), (0., -126. - vol), (-64., -108.), (-96., -40.), (-92., 18.)],
                        ];
                        cv.strands(&Strands { guides: &gd, n: 22, w: 9., jitter: 6., seed: 44 }, None, c, mat);
                    }
                    Hair::Tonsur => {
                        for s in [-1.0f32, 1.0] {
                            let gd = vec![m(s, &[(48., -70.), (66., -38.), (70., -4.)]), m(s, &[(56., -84.), (84., -44.), (82., 14.)])];
                            cv.strands(&Strands { guides: &gd, n: 14, w: 7., jitter: 4., seed: 45 }, None, c, mat);
                        }
                        let gd: Vec<Vec<P>> = (0..5).map(|i| { let t = i as f32 / 2. - 1.; vec![(t * 50., -86. + t * t * 18.), (t * 60., -76. + t * t * 26.), (t * 65., -56. + t * t * 36.)] }).collect();
                        cv.strands(&Strands { guides: &gd, n: 34, w: 7., jitter: 8., seed: 46 }, None, c, mat);
                    }
                    _ => {}
                }
            }
            Hair::Kurz => {
                for s in [-1.0f32, 1.0] {
                    let gd = vec![m(s, &[(48., -88.), (66., -52.), (70., -22.), (69., -2.)]), m(s, &[(50., -100.), (78., -64.), (79., -26.), (73., 8.)])];
                    cv.strands(&Strands { guides: &gd, n: 13, w: 6.5, jitter: 2.5, seed: 47 }, None, c, mat);
                }
                // Oberkopf vom Scheitel zur Seite gelegt, leicht hochstehend
                let v = 6. + vol;
                let gd = vec![vec![(40., -84.), (54., -72.), (64., -54.), (69., -32.)], vec![(36., -100.), (62., -104. - v * 0.4), (80., -74.), (80., -34.)]];
                cv.strands(&Strands { guides: &gd, n: 11, w: 7., jitter: 4., seed: 48 }, None, c, mat);
                let gd = vec![
                    vec![(42., -82.), (14., -76.), (-22., -66.), (-52., -44.)],
                    vec![(42., -94.), (4., -98. - v), (-42., -88.), (-70., -48.)],
                    vec![(38., -100.), (-2., -118. - v), (-56., -104.), (-82., -50.)],
                ];
                cv.strands(&Strands { guides: &gd, n: 26, w: 7.5, jitter: 7., seed: 57 }, None, c, mat);
            }
            Hair::Wuschelig => {
                let v = 11. + vol;
                for s in [-1.0f32, 1.0] {
                    let gd = vec![m(s, &[(44., -92.), (66., -48.), (70., -16.), (72., 6.)]), m(s, &[(48., -104. - v), (84. + v, -66.), (87. + v, -24.), (84. + v, 14.)])];
                    cv.strands(&Strands { guides: &gd, n: 14, w: 7., jitter: 12., seed: 47 }, None, c, mat);
                }
                // Büschel in verschiedene Richtungen
                let gd: Vec<Vec<P>> = (0..6)
                    .map(|i| {
                        let t = i as f32 / 2.5 - 1.;
                        let z = if i % 2 == 0 { 12. } else { -8. };
                        vec![(8. + t * 34., -98. - v * (1. - t * t * 0.4)), (t * 56. - 4. + z * 0.4, -106. - v * (1. - t * t)), (t * 74. - 6. + z * 0.7, -84. + t * t * 14.), (t * 72. - 10. + z, -46. + t * t * 20. - z * 0.7)]
                    })
                    .collect();
                cv.strands(&Strands { guides: &gd, n: 32, w: 7.5, jitter: 18., seed: 48 }, Some(&self.cap(v - 4., -66., -6.)), c, mat);
                let gd = vec![vec![(-46., -104.), (-62., -122.), (-84., -128.)], vec![(10., -116.), (4., -136.), (-14., -148.)], vec![(48., -104.), (62., -124.), (84., -130.)]];
                cv.strands(&Strands { guides: &gd, n: 9, w: 6., jitter: 14., seed: 59 }, None, c, mat);
            }
            Hair::Zurueck | Hair::Pferdeschwanz | Hair::Dutt | Hair::Kriegerzopf | Hair::Flechtkrone | Hair::Zoepfe => {
                // vom Ansatz nach hinten gezogen
                let v = if h == Hair::Zurueck { 5. } else { 1. } + vol;
                let gd: Vec<Vec<P>> = (0..7)
                    .map(|i| {
                        let t = i as f32 / 3. - 1.;
                        let a = t * 1.45;
                        vec![(a.sin() * 67., -70. + (1. - a.cos()) * 58.), (a.sin() * 72., -84. - v * 0.6 + (1. - a.cos()) * 56.), (a.sin() * 62. + 4., -109. - v + (1. - a.cos()) * 53.)]
                    })
                    .collect();
                cv.strands(&Strands { guides: &gd, n: 30, w: 8., jitter: 3., seed: 49 }, Some(&self.cap(v, -60., 0.)), c, mat);
                if h != Hair::Zurueck {
                    for s in [-1.0f32, 1.0] {
                        let gd = vec![m(s, &[(48., -58.), (62., -30.), (64., 6.), (58., 34.)]), m(s, &[(54., -58.), (70., -28.), (71., 4.), (66., 30.)])];
                        cv.strands(&Strands { guides: &gd, n: 3, w: 3.4, jitter: 5., seed: 50 }, None, c, mat);
                    }
                }
                if h == Hair::Flechtkrone && !hat {
                    let v: Vec<P> = (0..13).map(|i| { let a = (i as f32 / 12. * 2. - 1.) * 1.35; (a.sin() * 77., -64. - a.cos() * 38. + (1. - a.cos()) * 12.) }).collect();
                    self.braid(cv, &v, 11., c.mul(1.1));
                }
                if h == Hair::Zoepfe || h == Hair::Kriegerzopf {
                    self.braids(cv, c);
                }
            }
            Hair::Scheitel => {
                sweep(cv, 30., 7. + vol, 14., 0., 22);
                // Tolle über der Stirn
                let gd = vec![vec![(30., -100.), (6., -86.), (-30., -66.), (-60., -36.)], vec![(30., -108. - vol), (0., -114. - vol), (-52., -96.), (-80., -44.)]];
                cv.strands(&Strands { guides: &gd, n: 16, w: 8., jitter: 5., seed: 51 }, None, c, mat);
            }
            Hair::Halblang => {
                sweep(cv, 14., 7. + vol, 60., 4., 20);
                let gd = vec![vec![(14., -104.), (-8., -84.), (-34., -50.), (-44., 4.)], vec![(12., -108.), (-24., -100.), (-60., -62.), (-62., 24.)]];
                cv.strands(&Strands { guides: &gd, n: 9, w: 7., jitter: 9., seed: 52 }, None, c, mat);
            }
            Hair::Pony => {
                sweep(cv, 0., 8. + vol, 76., 0., 24);
                let gd: Vec<Vec<P>> = (0..5).map(|i| { let t = i as f32 / 2. - 1.; vec![(t * 26., -108. - vol), (t * 48., -92.), (t * 58., -60.), (t * 58., -26. + t * t * 3.)] }).collect();
                cv.strands(&Strands { guides: &gd, n: 24, w: 7., jitter: 2.5, seed: 53 }, None, c, mat);
            }
            Hair::Schulterlang => sweep(cv, -12., 8. + vol, 122., 3., 24),
            Hair::LangGlatt => sweep(cv, 0., 4. + vol, 215., 0., 22),
            Hair::LangWellig => sweep(cv, 14., 11. + vol, 210., 9., 26),
            Hair::Maehne => {
                sweep(cv, 12., 18. + vol, 150., 12., 30);
                // wirre Strähnen quer über den Scheitel und in die Stirn
                for (k, s) in [(0u64, -1.0f32), (1, 1.0)] {
                    let gd = vec![m(s, &[(-16., -104.), (20., -112.), (56., -84.), (62., -34.)]), m(s, &[(-8., -122. - vol), (44., -138.), (98., -96.), (112., -30.)])];
                    cv.strands(&Strands { guides: &gd, n: 9, w: 7.5, jitter: 18., seed: 54 + k * 9 }, None, c, mat);
                }
            }
            Hair::Locken | Hair::Krause => {
                let afro = h == Hair::Krause;
                let mut g = Rng::new(55);
                let v = if afro { 22. } else { 10. } + vol;
                cv.plain(&self.cap(v - 4., -58., if afro { 12. } else { 40. }), c.mul(0.8), mat);
                // Kringel
                let mut pts: Vec<(P, f32)> = Vec::new();
                for i in 0..if afro { 74 } else { 46 } {
                    let a = if afro { -1.95 + 3.9 * g.f() } else { -1.75 + 3.5 * (i as f32 + g.f()) / 46. };
                    let r = g.r(0.62, 1.0);
                    let (mut x, mut y) = (a.sin() * (74. + v) * r.max(0.8), -30. - a.cos() * (76. + v) * r);
                    // Gesicht freihalten
                    if x.abs() < 56. && y > -62. {
                        y = -64. - g.f() * 20.;
                    }
                    if x.abs() < 66. && y > -30. {
                        x = x.signum() * g.r(70., 84.);
                    }
                    pts.push(((x, y), g.r(9., if afro { 13. } else { 16. })));
                }
                if !afro {
                    // Korkenzieherlocken an den Seiten
                    for i in 0..8 {
                        let s = if i % 2 == 0 { -1.0f32 } else { 1. };
                        let k = (i / 2) as f32;
                        let (x0, y0) = (s * (92. - k * 7.), -46. + k * 9. + g.s() * 6.);
                        let (n, len) = (13, g.r(118., 150.) - k * 7.);
                        let v: Vec<P> = (0..n).map(|j| { let t = j as f32 / (n - 1) as f32; (x0 + s * (t * 3.0).sin() * 7. + (t * 17. + k).sin() * 3.5, y0 + len * t) }).collect();
                        let ww: Vec<f32> = (0..n).map(|j| { let t = j as f32 / (n - 1) as f32; (11.5 - t * 4.5) * (0.86 + 0.14 * (j as f32 * 2.6).cos()) * if j == n - 1 { 0.3 } else { 1. } }).collect();
                        let cc = c.mix(c.light(0.3), g.f() * 0.3);
                        cv.part(&taper(&v, &ww), cc, Mat::hair(8.).ao(0.5), |l| {
                            for j in 0..(len / 13.) as i32 {
                                let q = along(&v, (j as f32 + 0.5) * 13. / len);
                                l.stroke(&line(&[(q.0 - 13., q.1 - 9.), (q.0 - 2., q.1 + 1.), (q.0 + 13., q.1 + 5.)]), 3., c.dark(0.7), 0.55);
                                l.stroke(&line(&[(q.0 - 11., q.1 - 3.), (q.0 - 1., q.1 + 6.5), (q.0 + 9., q.1 + 10.)]), 2., c.light(0.5), 0.45);
                            }
                        });
                    }
                }
                pts.sort_by(|a, b| a.0 .1.total_cmp(&b.0 .1));
                for (k, r) in pts {
                    let cc = c.mix(c.light(0.35), g.f() * 0.3);
                    cv.part(&oval(k.0, k.1, r, r * 0.92), cc, Mat::hair(r * 0.6).ao(0.4).line(0.8), |l| {
                        let sp: Vec<P> = (0..9).map(|i| { let a = i as f32 * 0.95; let q = r * (0.85 - i as f32 * 0.09); (k.0 + a.cos() * q, k.1 + a.sin() * q) }).collect();
                        l.stroke(&line(&sp), r * 0.14, c.dark(0.8), 0.65);
                        l.stroke(&line(&sp.iter().map(|p| (p.0 - r * 0.12, p.1 - r * 0.1)).collect::<Vec<_>>()), r * 0.08, c.light(0.5), 0.5);
                    });
                }
            }
            Hair::Rastalocken => {
                cv.plain(&self.cap(3. + vol, -62., 0.), c.mul(0.85), mat);
                for s in [-1.0f32, 1.0] {
                    let gd = vec![m(s, &[(2., -106. - vol), (40., -88.), (68., -44.), (76., 20.), (74., 100.), (70., 160.)]), m(s, &[(6., -108. - vol), (62., -104.), (92., -46.), (98., 20.), (98., 90.), (94., 150.)])];
                    self.dreads(cv, &gd, 7, c, 56 + (s > 0.) as u64);
                }
            }
        }
    }

    fn braid(&self, cv: &mut Cv, v: &[P], w0: f32, c: C) {
        let n = 5 * (v.len() - 1) / 2;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let (k, e) = (along(v, t), along(v, (t + 0.06).min(1.0)));
            let (dx, dy) = if t > 0.95 { let b = along(v, 0.9); (k.0 - b.0, k.1 - b.1) } else { (e.0 - k.0, e.1 - k.1) };
            let d = (dx * dx + dy * dy).sqrt().max(0.01);
            let (ax, ay) = (dx / d, dy / d);
            let s = if i % 2 == 0 { 1.0 } else { -1.0 };
            let w1 = w0 * (1.0 - 0.3 * t);
            let q = |a: f32, b: f32| (k.0 + ax * a * w1 - ay * b * w1 * s, k.1 + ay * a * w1 + ax * b * w1 * s);
            cv.part(&blob(&[q(-1.6, 0.8), q(-0.2, 1.05), q(1.3, 0.35), q(1.8, -0.75), q(0.3, -0.65), q(-1.4, -0.1)]), c, Mat::hair(w1 * 0.5).ao(0.5), |l| {
                for j in 0..3 {
                    let b = -0.1 + j as f32 * 0.3;
                    l.stroke(&line(&[q(-0.9, b + 0.4), q(0.2, b), q(1.1, b - 0.5)]), 1.2, if j == 1 { c.light(0.4) } else { c.dark(0.75) }, 0.55);
                }
            });
        }
    }
    fn braids(&self, cv: &mut Cv, c: C) {
        let one = self.a.hair == Hair::Kriegerzopf;
        for s in if one { &[1.0f32][..] } else { &[-1.0f32, 1.0][..] } {
            let v = m(*s, &[(66., -14.), (76., 30.), (74., 70.), (62., 110.), (56., 150.), (54., 190.), (52., 224.)]);
            self.braid(cv, &v, 14.5, c);
            let e = v[v.len() - 1];
            let gd = vec![vec![(e.0 - 5., e.1 + 6.), (e.0 - 8., e.1 + 20.), (e.0 - 4., e.1 + 36.)], vec![(e.0 + 5., e.1 + 6.), (e.0 + 9., e.1 + 20.), (e.0 + 4., e.1 + 34.)]];
            cv.strands(&Strands { guides: &gd, n: 5, w: 4., jitter: 3., seed: 58 }, None, c, Mat::hair(5.));
            cv.plain(&taper(&[(e.0, e.1 + 2.), (e.0, e.1 + 12.)], &[9.]), self.q.trim, Mat::metal(4.));
        }
    }

    // ------------------------------------------------------------ Bart

    pub fn beard(&self, cv: &mut Cv) {
        let b = self.a.beard;
        if matches!(b, Beard::Keiner) || !self.human_face() || self.a.headgear == Headgear::Vollhelm {
            return;
        }
        let c = C::from(self.a.beard_color);
        let mat = Mat::hair(11.).ao(0.5);
        // -13 % Drehung wie das Gesicht
        let w = crate::head::w;
        let fan = |cv: &mut Cv, ln: f32, spread: f32, jaw: f32, n: usize, jit: f32, seed: u64| {
            // Wurzeln entlang des Kiefers, Spitzen nach unten
            let root = [(-68., 0.), (-60., 32.), (-42., 56.), (-20., 73.), (0., 76.), (20., 73.), (42., 56.), (60., 32.), (68., 0.)];
            let gd: Vec<Vec<P>> = root
                .iter()
                .map(|r: &(f32, f32)| {
                    let t = r.0 / 68.;
                    let base = 102. - 40. * t.abs().powf(2.2);
                    let e = base + ln * (1. - t.abs().powf(1.6)) + jaw;
                    let a = w(r.0, r.1);
                    let x = r.0 * spread - 4.;
                    vec![a, (lerp(a.0, x * 1.06, 0.6), lerp(a.1, e, 0.35)), (x * 1.02, lerp(a.1, e, 0.7)), (x * 0.86, e)]
                })
                .collect();
            let under = edges(&[
                &[w(-70., -4.), w(-62., 30.), w(-44., 54.), w(-26., 66.), w(-12., 76.), w(0., 77.), w(12., 76.), w(26., 66.), w(44., 54.), w(62., 30.), w(70., -4.)],
                &[(70. * spread.max(1.0) - 4., 14.), (62. * spread - 4., 58.), (36. * spread - 4., 96. + jaw), (-4., 104. + jaw + ln * 0.4), (-36. * spread - 4., 96. + jaw), (-62. * spread - 4., 58.), (-70. * spread.max(1.0) - 2., 14.)],
            ]);
            cv.strands(&Strands { guides: &gd, n, w: 7., jitter: jit, seed }, Some(&under), c, mat);
        };
        let stache = |cv: &mut Cv, ln: f32, th: f32, curl: f32| {
            for s in [-1.0f32, 1.0] {
                let p = |x: f32, y: f32| w(s * x, y);
                let gd = vec![vec![p(1., 49.), p(14., 53.), p(ln * 0.75, 62. - curl * 0.1), p(ln, 72. - curl)], vec![p(1., 57.), p(14., 60. + th * 0.3), p(ln * 0.7, 66. + th * 0.6 - curl * 0.1), p(ln * 1.02, 76. - curl)]];
                cv.strands(&Strands { guides: &gd, n: 8, w: th * 0.55, jitter: 3., seed: 61 }, None, c, Mat::hair(6.).ao(0.45));
            }
        };
        let goatee = |cv: &mut Cv, ln: f32, wd: f32| {
            let gd: Vec<Vec<P>> = (0..4).map(|i| { let t = i as f32 / 1.5 - 1.; let a = w(t * wd, 80. - t.abs() * 3.); vec![a, (a.0 + t * 3., 94.), (a.0 * 0.8 - 1., lerp(94., 100. + ln, 0.6)), (a.0 * 0.3 - 3., 100. + ln)] }).collect();
            cv.strands(&Strands { guides: &gd, n: 14, w: 5.5, jitter: 4., seed: 62 }, None, c, mat);
        };
        match b {
            Beard::Keiner => {}
            Beard::Stoppeln => {
                // kleine Punkte statt Masse
                let mut g = Rng::new(63);
                let mut p = Pb::new();
                for _ in 0..240 {
                    let a = g.s() * 1.5;
                    let r = g.r(0.0, 1.0);
                    let (x, y) = (a.sin() * lerp(26., 60., r), 58. + a.cos() * lerp(16., 38., r));
                    let q = w(x, y);
                    p.taper(&[q, (q.0 + x * 0.02, q.1 + 3.4)], &[0.8, 0.3]);
                }
                cv.flat(&p.done(), c.mul(0.6), 0.55);
            }
            Beard::Schnurrbart => stache(cv, 32., 11., 0.),
            Beard::Zwirbel => {
                stache(cv, 34., 8., 14.);
                goatee(cv, 14., 9.);
            }
            Beard::Kinnbart => {
                stache(cv, 26., 7.5, 0.);
                goatee(cv, 16., 22.);
                for s in [-1.0f32, 1.0] {
                    let gd = vec![vec![w(s * 23., 64.), w(s * 25., 76.), w(s * 19., 92.)], vec![w(s * 29., 64.), w(s * 32., 78.), w(s * 23., 98.)]];
                    cv.strands(&Strands { guides: &gd, n: 6, w: 4., jitter: 2., seed: 64 }, None, c, mat);
                }
            }
            Beard::Ziegenbart => goatee(cv, 46., 15.),
            Beard::Backen => {
                for s in [-1.0f32, 1.0] {
                    let gd = vec![vec![(s * 66., -34.), w(s * 60., 4.), w(s * 42., 40.), w(s * 36., 60.)], vec![(s * 71., -34.), (s * 75., 10.), (s * 71., 50.), w(s * 52., 78.)]];
                    cv.strands(&Strands { guides: &gd, n: 16, w: 7., jitter: 6., seed: 65 }, None, c, mat);
                }
                stache(cv, 32., 9., 0.);
            }
            Beard::Kurz => {
                fan(cv, 8., 0.96, 0., 40, 3., 66);
                stache(cv, 29., 8.5, 0.);
            }
            Beard::Voll => {
                fan(cv, 40., 1.06, 2., 44, 6., 67);
                stache(cv, 32., 11., 0.);
            }
            Beard::Lang => {
                fan(cv, 100., 1.08, 4., 46, 9., 68);
                stache(cv, 36., 12., -8.);
            }
            Beard::Zauberer => {
                fan(cv, 190., 0.98, 4., 48, 11., 69);
                stache(cv, 40., 12., -34.);
            }
            Beard::Gabel => {
                fan(cv, 22., 1.05, 2., 40, 5., 70);
                for s in [-1.0f32, 1.0] {
                    let gd = vec![vec![(s * 4. - 4., 96.), (s * 12. - 4., 130.), (s * 24. - 4., 182.)], vec![(s * 36. - 4., 86.), (s * 42. - 4., 124.), (s * 30. - 4., 176.)]];
                    cv.strands(&Strands { guides: &gd, n: 10, w: 6., jitter: 5., seed: 71 }, None, c, mat);
                }
                stache(cv, 36., 12., 0.);
            }
            Beard::Geflochten => {
                fan(cv, 58., 1.10, 4., 46, 7., 72);
                for x in [-26.0f32, 20.] {
                    self.braid(cv, &[(x, 100.), (x * 0.94, 126.), (x * 0.86, 152.), (x * 0.8, 178.)], 10., c.mul(1.1));
                    cv.plain(&taper(&[(x * 0.8, 180.), (x * 0.78, 194.)], &[10.]), self.q.trim, Mat::metal(4.));
                    let gd = vec![vec![(x * 0.78 - 5., 194.), (x * 0.76 - 6., 204.), (x * 0.76, 216.)], vec![(x * 0.78 + 5., 194.), (x * 0.76 + 6., 204.), (x * 0.76, 214.)]];
                    cv.strands(&Strands { guides: &gd, n: 4, w: 4., jitter: 2., seed: 73 }, None, c, Mat::hair(4.));
                }
                stache(cv, 40., 13., -4.);
            }
        }
    }

    // ------------------------------------------------------------ Kopfbedeckung

    pub fn hat_back(&self, cv: &mut Cv) {
        let c = self.hat_col();
        match self.a.headgear {
            Headgear::Kapuze => {
                // Innenseite der Kapuze, läuft in den Schultern aus
                let p = blob(&sym(0., &[(0., -132.), (56., -118.), (94., -66.), (102., 0.), (106., 70.), (122., 126.), (60., 158.), (0., 160.)]));
                cv.part(&p, c.mul(0.45), Mat::cloth(24.).shade(0.25), |l| {
                    l.soft(0., 0., 95., 130., C(0.01, 0.01, 0.02), 0.8);
                });
            }
            Headgear::Schlapphut | Headgear::Federhut | Headgear::Zauberhut => {
                cv.plain(&oval(0., -66., 128., 26.), c.mul(0.5), Mat::cloth(10.).shade(0.3));
            }
            Headgear::Heiligenschein => {
                let k = C::from(self.a.magic_color).mix(C(1., 0.85, 0.45), 0.5);
                cv.glow(0., -30., 190., 190., k, 0.45);
                let mut b = Pb::new();
                b.oval(0., -30., 126., 126.).oval(0., -30., 114., 114.);
                cv.part(&b.done(), k, Mat::metal(5.).hole().line(0.6), |_| {});
                for i in 0..24 {
                    let a = i as f32 / 24. * std::f32::consts::TAU;
                    let q = |r: f32| (a.sin() * r, -30. - a.cos() * r);
                    cv.flat(&taper(&[q(132.), q(if i % 2 == 0 { 162. } else { 148. })], &[2.6, 0.2]), k, 0.8);
                }
            }
            Headgear::Kopftuch => {
                for (x, e) in [(76.0f32, 108.0f32), (84., 90.)] {
                    cv.part(&taper(&[(62., -40.), (x + 16., -4.), (x + 8., 40.), (e + 14., 84.)], &[7., 11., 11., 13.]), c.mul(0.75), Mat::cloth(7.), |l| {
                        l.fold(&[(66., -30.), (x + 14., 10.), (e + 6., 70.)], 6., 1.);
                    });
                }
            }
            _ => {}
        }
    }
    fn hat_col(&self) -> C {
        let c = C::from(self.a.headgear_color);
        C(c.0.max(0.09), c.1.max(0.085), c.2.max(0.10))
    }

    pub fn hat(&self, cv: &mut Cv) {
        let c = self.hat_col();
        let q = self.q;
        match self.a.headgear {
            Headgear::Keine | Headgear::Heiligenschein => {}
            Headgear::Kapuze => {
                // Stoffring um das Gesicht, vorn über der Brust zusammengeführt
                let outer = sym(0., &[(0., -142.), (30., -138.), (66., -118.), (96., -72.), (103., -10.), (106., 50.), (124., 104.), (140., 146.), (80., 170.), (0., 186.)]);
                let inner = sym(-3., &[(0., -84.), (40., -76.), (66., -44.), (73., 0.), (70., 46.), (56., 88.), (30., 122.), (0., 134.)]);
                let mut b = Pb::new();
                b.blob(&outer).blob(&inner);
                let path = b.done();
                cv.part(&path, c, Mat::cloth(17.).hole().ao(0.95), |l| {
                    l.stroke(&blob(&inner), 9., c.mul(0.6), 0.75);
                    l.stroke(&blob(&inner), 2.4, c.light(0.35), 0.5);
                    for s in [-1.0f32, 1.0] {
                        l.fold(&m(s, &[(14., -134.), (56., -104.), (82., -50.), (86., 10.)]), 9., 0.9);
                        l.fold(&m(s, &[(96., -30.), (92., 30.), (84., 76.), (50., 126.)]), 10., 1.1);
                        l.fold(&m(s, &[(116., 100.), (88., 124.), (40., 150.), (0., 158.)]), 10., 1.1);
                        l.fold(&m(s, &[(100., 60.), (84., 104.), (46., 138.)]), 8., 1.0);
                    }
                    l.fold(&[(4., -140.), (6., -112.), (0., -88.)], 6., 0.8);
                });
            }
            Headgear::Zauberhut => {
                let cone = edges(&[&[(-70., -72.), (-56., -118.), (-30., -170.), (2., -212.), (46., -238.)], &[(46., -238.), (40., -214.), (52., -196.)], &[(52., -196.), (44., -160.), (60., -110.), (68., -72.)], &[(68., -72.), (0., -54.), (-70., -72.)]]);
                cv.part(&cone, c, Mat::cloth(24.), |l| {
                    l.fold(&[(-50., -120.), (-10., -112.), (30., -126.)], 10., 1.1);
                    l.fold(&[(56., -130.), (16., -146.), (-28., -150.)], 9., 1.0);
                    l.fold(&[(50., -190.), (22., -184.), (-10., -188.)], 8., 1.1);
                    l.fold(&[(20., -100.), (28., -150.), (14., -190.)], 8., 0.8);
                });
                self.brim(cv, c, 130., 30., -64.);
                self.band(cv, q.c2, -84., 71., 9.);
                let k = (-6., -76.);
                cv.plain(&oval(k.0, k.1, 13., 14.), q.trim, Mat::metal(5.));
                gem(cv, k, 8.5, q.magic);
            }
            Headgear::Schlapphut | Headgear::Federhut => {
                let f = self.a.headgear == Headgear::Federhut;
                let h = if f { -128. } else { -142. };
                let crown = blob(&[(-72., -66.), (-70., -104.), (-54., h), (-16., h + 8.), (12., h - 2.), (52., h + 6.), (68., -104.), (72., -66.), (0., -52.)]);
                if f {
                    // Feder hinter der Krempe
                    feather_shape(cv, &[(56., -78.), (104., -132.), (142., -158.), (188., -148.)], 19., C(0.86, 0.82, 0.74).mix(q.c2, 0.25));
                    feather_shape(cv, &[(56., -78.), (92., -112.), (126., -124.), (162., -106.)], 14., q.c2);
                }
                cv.part(&crown, c, Mat::cloth(22.), |l| {
                    l.fold(&[(-40., h + 6.), (-12., h + 26.), (20., h + 6.)], 12., 1.1);
                    l.fold(&[(-60., -100.), (-30., -92.), (10., -104.)], 8., 0.8);
                });
                self.brim(cv, c, if f { 122. } else { 132. }, if f { 25. } else { 34. }, -62.);
                self.band(cv, if f { q.c2 } else { c.mul(0.5) }, -80., 73., 8.);
            }
            Headgear::Stirnband => {
                self.band(cv, c, -52., 75., 8.);
                let gd = [(70., -50.), (92., -30.), (96., 6.), (110., 34.)];
                cv.plain(&taper(&gd, &[5., 7., 7., 8.]), c.mul(0.8), Mat::cloth(5.));
            }
            Headgear::Reif => {
                self.band(cv, q.trim, -52., 76., 4.);
                let k = (-7., -46.);
                cv.plain(&edges(&[&[(-30., -46.), (-7., -66.), (16., -46.)], &[(16., -46.), (-7., -30.), (-30., -46.)]]), q.trim, Mat::metal(4.));
                gem(cv, k, 8., q.magic);
            }
            Headgear::Krone => {
                let mut v: Vec<P> = Vec::new();
                for i in 0..=10 {
                    let t = i as f32 / 10. * 2. - 1.;
                    let y = -84. + 20. * (1. - t * t);
                    v.push((t * 80., if i % 2 == 0 { y - 52. + t.abs() * 12. } else { y - 20. }));
                }
                let mut b = v.clone();
                for i in 0..=8 {
                    let t = 1. - i as f32 / 4.;
                    b.push((t * 74., -66. + 20. * (1. - t * t)));
                }
                let gold = q.trim.mix(C(0.82, 0.62, 0.25), 0.6);
                let path = poly(&b);
                cv.part(&path, gold, Mat::metal(7.), |l| {
                    let e: Vec<P> = (0..9).map(|i| { let t = i as f32 / 4. - 1.; (t * 74., -78. + 20. * (1. - t * t)) }).collect();
                    l.stroke(&line(&e), 2.4, C(0.1, 0.05, 0.), 0.6);
                });
                for (i, p) in v.iter().enumerate() {
                    if i % 2 == 0 {
                        cv.plain(&oval(p.0, p.1, 5.5, 5.5), gold.mul(1.15), Mat::metal(3.));
                        let t = i as f32 / 5. - 1.;
                        gem(cv, (t * 70., -78. + 20. * (1. - t * t)), 6., if i % 4 == 0 { q.magic } else { C(0.75, 0.12, 0.15) });
                    }
                }
            }
            Headgear::Kranz => {
                let mut g = Rng::new(80);
                for i in 0..34 {
                    let t = (((i * 13) % 34) as f32 / 33. * 2. - 1.) * 0.98;
                    let k = (t * 78., -70. + 20. * (1. - t * t));
                    let a = t * 1.1 + g.s() * 0.8;
                    let ln = g.r(20., 34.);
                    let e = (k.0 + a.sin() * ln, k.1 - a.cos() * ln * 0.8);
                    let lc = C(0.30, 0.42, 0.18).mix(C(0.55, 0.45, 0.15), g.f() * 0.6);
                    cv.part(&taper(&[k, lp(k, e, 0.5), e], &[2., 7.5, 0.0]), lc, Mat::cloth(5.).line(0.8), |l| l.stroke(&line(&[k, e]), 0.9, lc.light(0.35), 0.7));
                }
                for (x, col) in [(-52.0f32, c), (-14., C(0.85, 0.8, 0.7)), (30., c), (60., C(0.85, 0.8, 0.7))] {
                    let k = (x, -66. + 20. * (1. - (x / 78.) * (x / 78.)));
                    let mut b = Pb::new();
                    for i in 0..5 {
                        let a = i as f32 / 5. * std::f32::consts::TAU;
                        b.oval(k.0 + a.sin() * 6., k.1 - a.cos() * 6., 5., 5.);
                    }
                    cv.plain(&b.done(), col.mul(1.15), Mat::cloth(3.).line(0.7));
                    cv.plain(&oval(k.0, k.1, 3.6, 3.6), C(0.8, 0.6, 0.2), Mat::cloth(2.));
                }
            }
            Headgear::Kopftuch => {
                let p = edges(&[&[(-80., -30.), (-80., -70.), (-50., -108.), (0., -120.), (50., -108.), (80., -70.), (80., -30.)], &[(80., -30.), (50., -48.), (0., -54.), (-50., -48.), (-80., -30.)]]);
                cv.part(&p, c, Mat::cloth(20.), |l| {
                    for x in [-50.0f32, -16., 22., 52.] {
                        l.fold(&[(x * 0.3 + 16., -118.), (x * 0.9, -84.), (x * 1.2, -48.)], 7., 0.9);
                    }
                    for (x, y) in [(-52., -78.), (-20., -96.), (14., -80.), (46., -92.), (-34., -62.), (36., -62.)] {
                        l.fill(&oval(x, y, 3.6, 3.6), c.light(0.65), 0.8);
                    }
                });
                self.band(cv, c.mul(0.8), -46., 81., 7.);
            }
            Headgear::Helm | Headgear::Fluegelhelm | Headgear::Hoernerhelm => self.helm(cv),
            Headgear::Vollhelm => {
                let p = edges(&[&[(-80., -58.), (-66., -106.), (0., -122.), (66., -106.), (80., -58.)], &[(80., -58.), (82., 20.), (74., 86.), (36., 122.)], &[(36., 122.), (0., 130.), (-36., 122.)], &[(-36., 122.), (-74., 86.), (-82., 20.), (-80., -58.)]]);
                let ec = self.s_trim();
                cv.part(&p, q.metal, Mat::metal(26.).ao(0.8), |l| {
                    l.soft(-30., -40., 34., 60., C(1., 1., 1.), 0.3);
                    // Sehschlitz und Kreuzband
                    l.stroke(&line(&[(-5., -122.), (-7., -10.), (-6., 132.)]), 17., ec, 1.0);
                    l.stroke(&line(&[(-86., -8.), (-6., 2.), (86., -8.)]), 26., ec, 1.0);
                    l.stroke(&line(&[(-72., -6.), (-20., 1.)]), 9., C(0.01, 0.01, 0.02), 1.0);
                    l.stroke(&line(&[(8., 1.), (72., -6.)]), 9., C(0.01, 0.01, 0.02), 1.0);
                    for s in [-1.0f32, 1.0] {
                        for i in 0..4 {
                            for j in 0..3 {
                                l.fill(&oval(s * (24. + j as f32 * 13.) - 6., 38. + i as f32 * 14., 3.0, 3.6), C(0.02, 0.02, 0.03), 0.95);
                            }
                        }
                        for i in 0..5 {
                            l.stud(s * (22. + i as f32 * 14.) - 4., -19. - i as f32, 2.6, ec.mul(1.2));
                        }
                    }
                    l.seam(&[(-82., -62.), (0., -50.), (82., -62.)], 2.4);
                });
                if self.a.eye_style == EyeStyle::Leuchtend {
                    for x in [-42., 34.] {
                        cv.glow(x, -2., 26., 14., C::from(self.a.eye_color), 0.9);
                        cv.glow(x, -2., 9., 5., C(1., 1., 1.), 0.8);
                    }
                }
            }
            Headgear::Maske => {
                let w = crate::head::w;
                let (l0, r0) = (w(-31., 0.), w(31., 0.));
                let mut b = Pb::new();
                b.edges(&[&[w(-82., -26.), w(-40., -32.), w(-4., -20.), w(40., -32.), w(82., -26.)], &[w(82., -4.), w(52., 24.), w(18., 26.), w(0., 14.), w(-18., 26.), w(-52., 24.), w(-82., -4.)]]);
                b.oval(l0.0, l0.1, 19., 11.5).oval(r0.0, r0.1, 19., 11.5);
                cv.plain(&b.done(), c, Mat::leather(7.).hole().ao(0.8));
            }
        }
    }
    fn s_trim(&self) -> C {
        if self.a.outfit == Outfit::Prunk { self.q.trim } else { self.q.metal.mul(1.22) }
    }
    fn band(&self, cv: &mut Cv, c: C, y: f32, w: f32, h: f32) {
        let v = [(-w, y), (-w * 0.6, y + 13.), (0., y + 19.), (w * 0.6, y + 13.), (w, y)];
        cv.plain(&taper(&v, &[h]), c, if h < 6. { Mat::metal(3.) } else { Mat::cloth(6.) });
    }
    fn brim(&self, cv: &mut Cv, c: C, w: f32, h: f32, y: f32) {
        // vordere Krempe: oben an der Stirn, seitlich leicht hochgebogen
        let p = edges(&[&[(-70., y - 8.), (0., y + 8.), (70., y - 8.)], &[(70., y - 8.), (w * 0.86, y - 16.), (w, y - 6.)], &[(w, y - 6.), (w * 0.7, y + h * 0.75), (0., y + h), (-w * 0.7, y + h * 0.75), (-w, y - 6.)], &[(-w, y - 6.), (-w * 0.86, y - 16.), (-70., y - 8.)]]);
        cv.part(&p, c.mul(1.06), Mat::cloth(9.).ao(0.95), |l| {
            l.fold(&[(-w * 0.8, y - 2.), (-w * 0.4, y + h * 0.55), (0., y + h * 0.7)], 6., 0.8);
            l.fold(&[(w * 0.85, y - 4.), (w * 0.5, y + h * 0.4), (w * 0.15, y + h * 0.8)], 6., 0.8);
            l.stroke(&line(&[(-w, y - 6.), (-w * 0.7, y + h * 0.75 - 3.), (0., y + h - 3.), (w * 0.7, y + h * 0.75 - 3.), (w, y - 6.)]), 1.6, c.light(0.4), 0.5);
        });
    }
    fn helm(&self, cv: &mut Cv) {
        let q = self.q;
        let ec = self.s_trim();
        let kind = self.a.headgear;
        if kind == Headgear::Fluegelhelm {
            for s in [-1.0f32, 1.0] {
                for i in (0..5).rev() {
                    let t = i as f32 / 4.;
                    feather_shape(cv, &m(s, &[(72., -50. + t * 10.), (92. + t * 14., -84. + t * 14.), (104. + t * 18., -124. + t * 34.), (112. + t * 16., -168. + t * 62.)]), 12., C(0.86, 0.84, 0.78).mix(q.trim, t * 0.3));
                }
            }
        }
        if kind == Headgear::Hoernerhelm {
            for s in [-1.0f32, 1.0] {
                let v = m(s, &[(66., -72.), (104., -84.), (130., -114.), (130., -156.)]);
                cv.part(&taper(&v, &[17., 15., 10., 0.4]), q.horn, Mat::bone(11.), |l| {
                    for i in 1..10 {
                        let k = along(&v, i as f32 / 11.);
                        l.stroke(&line(&[(k.0 - 8. * s, k.1 - 14.), (k.0 + 8. * s, k.1 + 14.)]), 1.6, q.horn.dark(0.8), 0.45);
                    }
                });
            }
        }
        // Glocke mit Wangenklappen
        let p = edges(&[
            &[(-82., -34.), (-80., -72.), (-52., -112.), (0., -126.), (52., -112.), (80., -72.), (82., -34.)],
            &[(82., -34.), (82., 20.), (66., 66.), (46., 78.)],
            &[(46., 78.), (48., 40.), (62., 8.), (62., -24.)],
            &[(62., -24.), (30., -36.), (4., -34.)],
            &[(4., -34.), (0., 8.), (-6., 32.), (-13., 8.), (-16., -34.)],
            &[(-16., -34.), (-40., -36.), (-64., -24.)],
            &[(-64., -24.), (-66., 8.), (-54., 40.), (-52., 78.)],
            &[(-52., 78.), (-70., 66.), (-84., 20.), (-82., -34.)],
        ]);
        cv.part(&p, q.metal, Mat::metal(16.).ao(0.95), |l| {
            l.soft(-30., -84., 34., 26., C(1., 1., 1.), 0.35);
            l.stroke(&line(&[(-4., -126.), (-6., -80.), (-6., -36.)]), 11., ec, 0.95);
            l.stroke(&line(&[(-82., -40.), (-40., -50.), (-6., -48.), (30., -50.), (82., -40.)]), 12., ec, 0.95);
            l.seam(&[(-82., -32.), (-40., -42.), (-6., -40.), (30., -42.), (82., -32.)], 1.8);
            for x in [-66., -36., 26., 56.] {
                l.stud(x, -47., 2.8, ec.mul(1.2));
            }
            l.stroke(&p, 5., ec.mul(0.9), 0.8);
        });
        if kind == Headgear::Hoernerhelm {
            for s in [-1.0f32, 1.0] {
                cv.plain(&oval(s * 68., -72., 12., 19.), ec, Mat::metal(6.));
            }
        }
        if kind == Headgear::Fluegelhelm {
            for s in [-1.0f32, 1.0] {
                cv.plain(&oval(s * 73., -44., 11., 11.), self.q.trim, Mat::metal(6.));
            }
        }
    }
}
