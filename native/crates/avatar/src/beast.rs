//! Köpfe und Gliedmaßen der Tier- und Kunstvölker: Krähe, Fuchs, Uhrwerk, Moor.

use crate::appearance::*;
use crate::canvas::*;
use crate::head::w;
use crate::rig::Arm;
use crate::wear::{feather_shape, Ctx};

pub const BRASS: C = C(0.74, 0.52, 0.24);
const INK: C = C(0.03, 0.025, 0.035);

/// Zahnrad um `k`; `r` = Außenradius.
fn gear(cv: &mut Cv, k: P, r: f32, teeth: usize, c: C) {
    let v: Vec<P> = (0..teeth * 4)
        .map(|i| {
            let a = (i as f32 + 0.5) / (teeth * 4) as f32 * std::f32::consts::TAU;
            let q = if i % 4 < 2 { r } else { r * 0.8 };
            (k.0 + a.cos() * q, k.1 + a.sin() * q)
        })
        .collect();
    cv.part(&poly(&v), c, Mat::metal(r * 0.3), |l| {
        for i in 0..5 {
            let a = i as f32 / 5.0 * std::f32::consts::TAU + 0.3;
            l.fill(&oval(k.0 + a.cos() * r * 0.45, k.1 + a.sin() * r * 0.45, r * 0.15, r * 0.15), INK, 0.85);
        }
        l.fill(&oval(k.0, k.1, r * 0.16, r * 0.16), c.light(0.5), 0.9);
    });
}

impl Ctx<'_> {
    /// Farbe von Händen und Füßen.
    pub fn paw_col(&self) -> C {
        match self.a.race {
            Race::Fuchsvolk => self.q.skin.mul(0.26),
            Race::Kraehenvolk => self.q.skin.mix(C(0.36, 0.34, 0.33), 0.6),
            Race::Uhrwerk => BRASS,
            _ => self.q.skin,
        }
    }

    /// Schwungfedern an der Außenseite des Arms (liegen hinter dem Arm).
    pub fn arm_feathers(&self, cv: &mut Cv, g: &Arm, c: &[P; 5]) {
        let u = self.r.u;
        let col = self.q.skin;
        for i in 0..8 {
            let t = 0.30 + i as f32 * 0.082;
            let (b, n) = (along(c, t), along(c, t + 0.05));
            let (dx, dy) = (n.0 - b.0, n.1 - b.1);
            let d = (dx * dx + dy * dy).sqrt().max(0.1);
            // hängen nach unten und außen vom Arm weg
            let ln = (0.62 - (t - 0.55).abs() * 0.5) * u;
            let dir = (g.s * 0.55 + dx / d * 0.25, 0.75 + dy / d * 0.2);
            let e = (b.0 + dir.0 * ln, b.1 + dir.1 * ln);
            feather_shape(cv, &[b, lp(b, e, 0.45), (lp(b, e, 0.8).0 + g.s * 0.02 * u, lp(b, e, 0.8).1), e], 0.085 * u, col.mix(C(0.22, 0.28, 0.48), 0.12 + 0.05 * (i % 3) as f32));
        }
    }

    /// Holzglieder mit Messinggelenken.
    pub fn clock_limb(&self, cv: &mut Cv, c: &[P], w: &[f32]) {
        let u = self.r.u;
        let sk = self.q.skin;
        let ww: Vec<P> = w.iter().map(|v| (*v, 0.0)).collect();
        let wd = |t: f32| along(&ww, t).0;
        for (a, b) in [(0.05, 0.43), (0.57, 0.97)] {
            let v: Vec<P> = (0..4).map(|i| along(c, lerp(a, b, i as f32 / 3.0))).collect();
            let k = [wd(a) * 0.72, wd(lerp(a, b, 0.33)), wd(lerp(a, b, 0.66)) * 0.95, wd(b) * 0.8];
            cv.part(&limb(&v, &k), sk, Mat::wood(0.09 * u), |l| {
                for o in [-0.45f32, 0.05, 0.5] {
                    let g: Vec<P> = v.iter().map(|p| (p.0 + o * k[1], p.1)).collect();
                    l.stroke(&line(&g), 1.4, sk.dark(0.7), 0.4);
                }
            });
            for t in [a + 0.03, b - 0.03] {
                let (p, q) = (along(c, t), along(c, (t + 0.03).min(1.0)));
                cv.plain(&taper(&[p, lp(p, q, 0.5), q], &[wd(t) * 1.02]), BRASS, Mat::metal(0.03 * u));
            }
        }
        let e = along(c, 0.5);
        gear(cv, e, wd(0.5) * 1.12, 10, BRASS);
    }

    // ------------------------------------------------------------ Krähe

    pub fn crow_head(&self, cv: &mut Cv) {
        let c = self.q.skin;
        let sheen = c.mix(C(0.26, 0.34, 0.58), 0.4).mul(1.25);
        let mut g = Rng::new(61);
        let tuft = |cv: &mut Cv, b: P, e: P, wd: f32, k: f32| {
            let m = lp(b, e, 0.55);
            cv.part(&taper(&[b, m, e], &[wd * 0.7, wd, 0.0]), c.mix(sheen, k), Mat::hair(wd * 0.7).ao(0.4), |l| {
                l.stroke(&line(&[b, m, e]), 1.3, c.light(0.35), 0.45);
            });
        };
        // Schopf und zottige Kehlfedern
        if self.a.hair == Hair::Glatze {
            for (i, x) in [-46.0f32, 44., -26., 26., 0.].into_iter().enumerate() {
                tuft(cv, (x, -78.), (x * 1.5 + 14., -126. - (46. - x.abs()) * 0.55 + g.s() * 6.), 15., 0.2 + 0.1 * i as f32);
            }
        }
        for row in 0..3 {
            for i in 0..9 {
                let t = i as f32 / 4.0 - 1.0;
                let y = 44. + row as f32 * 16.;
                tuft(cv, (t * (66. - row as f32 * 8.), y - 12. - t * t * 26.), (t * (80. - row as f32 * 7.) + g.s() * 5., y + 40. - t * t * 26. + g.s() * 6.), 11., g.f() * 0.6);
            }
        }
        let path = blob(&sym(0.0, &[(0., -106.), (34., -99.), (60., -72.), (73., -30.), (72., 10.), (58., 44.), (34., 66.), (0., 76.)]));
        cv.part(&path, c, Mat::hair(34.).ao(0.6), |l| {
            // Gefieder: kurze Federn vom Schnabel weg nach hinten
            for i in 0..150 {
                let (a, r) = (g.f() * std::f32::consts::TAU, g.f().sqrt());
                let (x, y) = (a.cos() * r * 72., -18. + a.sin() * r * 88.);
                let (dx, dy) = (x + 8., y - 16.);
                let d = (dx * dx + dy * dy).sqrt().max(8.0);
                let ln = g.r(12., 22.);
                let e = (x + dx / d * ln, y + dy / d * ln + 4.);
                l.fill(&taper(&[(x, y), lp((x, y), e, 0.6), e], &[1.5, 3.6, 0.2]), if i % 3 == 0 { sheen } else { c.mul(g.r(0.6, 1.25)) }, 0.55);
            }
            l.soft(-26., -62., 34., 22., sheen.light(0.35), 0.45);
            l.soft(74., 0., 30., 80., INK, 0.55);
            for s in [-1.0f32, 1.0] {
                l.soft(s * 38. - 4., -14., 25., 19., INK, 0.75);
            }
            self.paint_marks(l, false);
            self.paint_marks(l, true);
        });
        // Augen: rund, glänzend, vorn vom Brauenwulst angeschnitten
        let ic = C::from(self.a.eye_color);
        for (s, x) in [(-1.0f32, -43.0f32), (1.0, 35.0)] {
            let r = if s < 0.0 { 13.0 } else { 14.0 };
            let blind = self.a.eye_style == EyeStyle::Blind;
            let shut = self.a.eye_style == EyeStyle::Geschlossen;
            cv.plain(&oval(x, -14., r + 4., r + 3.), C(0.30, 0.29, 0.31), Mat::leather(4.));
            let col = if shut { c.mul(1.3) } else if self.a.eye_style == EyeStyle::Schwarz { INK } else if blind { C(0.75, 0.8, 0.8) } else { ic };
            cv.part(&oval(x, -14., r, r), col, Mat::bone(6.).line(1.6), |l| {
                if shut {
                    l.stroke(&line(&[(x - r, -14.), (x, -9.), (x + r, -14.)]), 2.6, INK, 0.9);
                } else if !blind {
                    let k = if self.a.eye_style == EyeStyle::Schlitz { 0.2 } else { 1.0 };
                    l.fill(&oval(x - 1.5, -14., r * 0.56 * k, r * 0.56), INK, 1.0);
                    l.soft(x + 3., -7., r * 0.7, r * 0.45, ic.light(0.6), 0.6);
                }
            });
            if !shut {
                cv.flat(&oval(x - 5., -19., 3.2, 2.8), C(1., 1., 1.), 0.95);
            }
            let inn = match (self.a.brows, self.a.mouth) {
                (Brows::Zornig, _) | (_, Mouth::Schrei) => -14.,
                (Brows::Besorgt, _) => -34.,
                (_, Mouth::Laecheln | Mouth::Grinsen) => -30.,
                _ => -18.,
            };
            let brow = [(x - s * 21., inn), (x - s * 4., -31.), (x + s * 18., -26.), (x + s * 34., -14.)];
            cv.plain(&taper(&brow, &[3., 7., 6., 0.0]), c.mix(sheen, 0.35), Mat::hair(5.).ao(0.7));
        }
        // Schnabel, leicht zur Seite gedreht
        let open = matches!(self.a.mouth, Mouth::Schrei | Mouth::Grinsen);
        let dy = if open { 15. } else { 0. };
        let horn = C(0.17, 0.165, 0.185);
        if open {
            cv.flat(&edges(&[&[(-52., 62.), (-20., 50.), (14., 40.)], &[(14., 46. + dy), (-18., 62. + dy), (-46., 76. + dy)]]), C(0.32, 0.07, 0.08), 1.0);
        }
        cv.plain(&edges(&[&[(20., 34. + dy * 0.4), (-14., 50. + dy), (-54., 74. + dy)], &[(-54., 74. + dy), (-30., 78. + dy), (-4., 68. + dy), (24., 48. + dy * 0.4)]]), horn.mul(0.8), Mat::bone(8.));
        let up = edges(&[&[(-30., 2.), (-48., 20.), (-64., 48.), (-68., 88.)], &[(-68., 88.), (-54., 70.), (-20., 56.), (22., 44.)], &[(22., 44.), (24., 18.), (8., -6.), (-12., -12.), (-30., 2.)]]);
        cv.part(&up, horn, Mat::bone(15.).ao(0.7), |l| {
            l.stroke(&line(&[(-16., 0.), (-36., 20.), (-52., 46.), (-60., 70.)]), 6., C(0.55, 0.58, 0.66), 0.55);
            l.soft(4., 34., 24., 14., INK, 0.6);
            l.fill(&taper(&[(-6., 26.), (-16., 30.), (-26., 38.)], &[0.8, 3.2, 0.6]), INK, 0.95);
        });
        cv.stroke(&line(&[(-66., 86.), (-52., 70.), (-20., 56.), (20., 45.)]), 1.8, INK, 0.9);
        // Borsten über der Schnabelwurzel
        for i in 0..9 {
            let t = i as f32 / 8.0;
            let b = (lerp(-30., 24., t), lerp(-6., 0., t) - 10. * (t * 3.1).sin());
            tuft(cv, b, (b.0 - 9. + t * 8. + g.s() * 3., b.1 + g.r(20., 30.)), 4.6, 0.2 + g.f() * 0.4);
        }
    }

    // ------------------------------------------------------------ Fuchs

    pub fn fox_head(&self, cv: &mut Cv) {
        let c = self.q.skin;
        let wh = C(1.0, 0.95, 0.87);
        let fur = |r: f32| Mat::hair(r).tex(Tex::Fur);
        let face = |r: f32| Mat::skin(r).tex(Tex::Fur).line(0.0);
        let mut g = Rng::new(71);
        let off = -8.0;
        // abstehendes Backenfell
        for s in [-1.0f32, 1.0] {
            for i in 0..7 {
                let t = i as f32 / 6.0;
                let b = (s * lerp(60., 34., t), lerp(-6., 56., t));
                let e = (s * lerp(102., 58., t) + g.s() * 3., lerp(26., 98., t) + g.s() * 4.);
                cv.plain(&taper(&[b, lp(b, e, 0.5), e], &[13., 11., 0.0]), if i < 3 { c.mix(wh, i as f32 * 0.2) } else { wh.mul(0.95) }, fur(8.));
            }
        }
        let path = blob(&sym(0.0, &[(0., -96.), (36., -92.), (62., -66.), (77., -28.), (80., 8.), (66., 40.), (40., 64.), (0., 78.)]));
        cv.part(&path, c, face(32.).ao(0.6), |l| {
            for s in [-1.0f32, 1.0] {
                // helle Wangen, dunkle Zügel vom Auge zur Schnauze
                l.fill(&blob(&[(s * 20., 26.), (s * 44., 16.), (s * 84., 14.), (s * 78., 50.), (s * 40., 80.), (s * 6., 84.)]), wh, 0.9);
                l.soft(s * 46., 16., 26., 9., c, 0.6);
                l.fill(&taper(&[w(s * 24., 4.), w(s * 20., 22.), w(s * 16., 42.)], &[4., 5., 0.5]), INK, 0.7);
                let e = w(s * 31., -5.);
                l.soft(e.0, e.1, 27., 17., c.dark(0.8), 0.6);
                l.soft(w(s * 26., -32.).0, -32., 12., 7., wh, 0.5);
                for i in 0..16 {
                    let (x, y) = (s * g.r(30., 74.), g.r(-70., 46.));
                    l.fill(&taper(&[(x, y), (x + s * 5., y + 8.), (x + s * 9., y + 17.)], &[0.5, 1.6, 0.0]), if i % 2 == 0 { c.dark(0.55) } else { c.light(0.4) }, 0.45);
                }
            }
            l.soft(-14., -62., 32., 20., c.light(0.5), 0.4);
            l.soft(80., 0., 26., 74., c.dark(0.8), 0.5);
            self.skin_marks(l, false);
            for s in [-1.0f32, 1.0] {
                self.eye(l, s);
                self.brow(l, s);
            }
            self.skin_marks(l, true);
        });
        // Unterkiefer und spitze Schnauze
        let (open, smile) = (matches!(self.a.mouth, Mouth::Schrei | Mouth::Grinsen), matches!(self.a.mouth, Mouth::Laecheln | Mouth::Grinsen | Mouth::Schief));
        let dy = if open { 10. } else { 0. };
        cv.part(&blob(&sym(off, &[(0., 56.), (22., 56.), (24., 74. + dy), (13., 92. + dy), (0., 96. + dy)])), wh.mul(0.9), face(10.), |l| {
            if open {
                l.fill(&oval(off, 77., 17., 10.), C(0.30, 0.05, 0.06), 1.0);
                l.soft(off, 84., 10., 6., C(0.78, 0.32, 0.32), 0.9);
            }
        });
        let sn = blob(&sym(off, &[(0., -14.), (13., -8.), (18., 14.), (27., 38.), (30., 58.), (21., 73.), (0., 76.)]));
        cv.part(&sn, c, face(17.).ao(0.6), |l| {
            for s in [-1.0f32, 1.0] {
                l.fill(&blob(&[(off + s * 12., 34.), (off + s * 24., 26.), (off + s * 36., 54.), (off + s * 20., 80.), (off + s * 1., 78.), (off + s * 2., 62.)]), wh, 0.95);
                for i in 0..4 {
                    l.fill(&oval(off + s * (14. + (i % 2) as f32 * 6.), 60. + (i / 2) as f32 * 5., 1.1, 1.1), INK, 0.7);
                }
            }
            l.soft(off - 3., 16., 6., 28., c.light(0.6), 0.55);
            l.stroke(&line(&[(off, 62.), (off, 71.)]), 1.8, INK, 0.85);
            let up = if smile { -9. } else if self.a.mouth == Mouth::Ernst { 3. } else { -3. };
            l.stroke(&line(&[(off - 29., 70. + up), (off - 14., 74.), (off, 70.), (off + 14., 74.), (off + 29., 70. + up)]), 2.3, INK, 0.9);
        });
        for s in [-1.0f32, 1.0] {
            if self.a.teeth != Teeth::Keine || open {
                cv.plain(&taper(&[(off + s * 13., 71.), (off + s * 13., 81.)], &[2.8, 0.0]), C(0.92, 0.88, 0.76), Mat::bone(2.).line(0.5).ao(0.3));
            }
        }
        let nose = blob(&sym(off, &[(0., 43.), (11., 44.), (14., 51.), (7., 60.), (0., 63.)]));
        cv.part(&nose, C(0.09, 0.075, 0.085), Mat::leather(7.).ao(0.6), |l| {
            l.soft(off - 4., 47., 6., 2.8, C(0.9, 0.92, 1.), 0.8);
            for s in [-1.0f32, 1.0] {
                l.fill(&oval(off + s * 7., 54., 2.4, 1.9), C(0., 0., 0.), 1.0);
            }
        });
        for s in [-1.0f32, 1.0] {
            for i in 0..3 {
                let b = (off + s * 22., 58. + i as f32 * 5.);
                cv.stroke(&line(&[b, (b.0 + s * 32., b.1 - 6. + i as f32 * 5.), (b.0 + s * 62., b.1 - 2. + i as f32 * 11.)]), 1.1, C(0.1, 0.08, 0.08), 0.6);
            }
        }
        if self.a.hair == Hair::Glatze {
            // Stirnschopf
            let gd = vec![vec![(-34., -84.), (-30., -104.), (-44., -118.)], vec![(0., -90.), (8., -116.), (-8., -134.)], vec![(32., -84.), (40., -104.), (30., -120.)]];
            cv.strands(&Strands { guides: &gd, n: 13, w: 7., jitter: 7., seed: 72 }, None, c.mul(1.05), Mat::hair(7.));
        }
    }

    // ------------------------------------------------------------ Uhrwerk

    pub fn clock_head(&self, cv: &mut Cv) {
        let c = self.q.skin;
        let ic = C::from(self.a.eye_color);
        let mouth = self.a.mouth;
        let open = matches!(mouth, Mouth::Schrei | Mouth::Grinsen);
        let dy = if open { 9. } else { 0. };
        // Ohrscharniere
        for s in [-1.0f32, 1.0] {
            cv.plain(&oval(s * 74., 14., 11., 17.), BRASS.mul(0.75), Mat::metal(7.));
        }
        gear(cv, (72., -34.), 24., 11, BRASS.mul(0.9));
        gear(cv, (60., -68.), 15., 8, C(0.55, 0.36, 0.24));
        // Kiefer
        let jaw = blob(&sym(-3.0, &[(0., 44. + dy), (50., 34. + dy * 0.5), (60., 40. + dy * 0.6), (50., 72. + dy), (30., 97. + dy), (0., 102. + dy)]));
        cv.part(&jaw, c.mul(0.8), Mat::wood(16.), |l| {
            l.stroke(&line(&[(-44., 84. + dy), (-24., 95. + dy), (0., 98. + dy), (22., 95. + dy), (40., 84. + dy)]), 5., BRASS, 0.9);
        });
        let path = blob(&sym(0.0, &[(0., -104.), (36., -98.), (62., -72.), (73., -30.), (71., 14.), (62., 42.), (40., 58.), (0., 62.)]));
        cv.part(&path, c, Mat::wood(30.).ao(0.65), |l| {
            let mut g = Rng::new(81);
            for i in 0..15 {
                let x = -70. + i as f32 * 10. + g.s() * 3.;
                l.stroke(&line(&[(x, -100.), (x + g.s() * 7., -40.), (x + g.s() * 7., 10.), (x, 62.)]), g.r(0.8, 2.2), if i % 3 == 0 { c.light(0.3) } else { c.dark(0.75) }, 0.42);
            }
            for s in [-1.0f32, 1.0] {
                let e = w(s * 31., -4.);
                l.soft(e.0, e.1, 34., 28., c.dark(0.85), 0.7);
                // Plattenfuge über der Wange
                l.seam(&[w(s * 70., 26.), w(s * 44., 34.), w(s * 24., 58.)], 2.2);
            }
            l.soft(78., 0., 28., 86., INK, 0.45);
            self.skin_marks(l, false);
            self.skin_marks(l, true);
        });
        // Messingkappe mit Mittelsteg bis zur Nase
        let cap = edges(&[
            &[(-72., -44.), (-60., -80.), (-34., -104.), (0., -111.), (34., -104.), (60., -80.), (72., -44.)],
            &[(72., -44.), (44., -48.), (14., -44.)],
            &[(14., -44.), (6., -20.), (5., 22.), (-7., 34.), (-18., 22.), (-15., -20.), (-20., -44.)],
            &[(-20., -44.), (-48., -48.), (-72., -44.)],
        ]);
        cv.part(&cap, BRASS, Mat::metal(20.).ao(0.7), |l| {
            l.seam(&[(-4., -110.), (-4., -76.), (-4., -46.)], 2.4);
            for i in 0..9 {
                let t = i as f32 / 4.0 - 1.0;
                l.stud(t * 64., -54. - 2. * (1. - t * t), 3.0, BRASS.light(0.3));
            }
            for y in [-24.0f32, 2.] {
                l.stud(-5., y, 2.4, BRASS.light(0.3));
            }
        });
        // Glasaugen in Messingfassungen
        for s in [-1.0f32, 1.0] {
            let e = w(s * 33., -4.);
            let mut b = Pb::new();
            b.oval(e.0, e.1, 22., 22.).oval(e.0, e.1, 14.5, 14.5);
            cv.plain(&oval(e.0, e.1, 16., 16.), C(0.03, 0.04, 0.05), Mat::metal(6.));
            let lit = !matches!(self.a.eye_style, EyeStyle::Schwarz | EyeStyle::Geschlossen);
            if lit {
                cv.flat(&oval(e.0, e.1, 11., 11.), ic.mul(0.55), 1.0);
                for i in 0..6 {
                    let a = i as f32 / 6.0 * std::f32::consts::TAU;
                    cv.stroke(&line(&[(e.0 + a.cos() * 4., e.1 + a.sin() * 4.), (e.0 + (a + 0.7).cos() * 11., e.1 + (a + 0.7).sin() * 11.)]), 1.2, INK, 0.8);
                }
                cv.flat(&oval(e.0, e.1, 4.6, 4.6), ic.light(0.55), 1.0);
            }
            cv.plain(&b.done(), BRASS.mul(0.95), Mat::metal(4.5).hole());
            cv.flat(&taper(&[(e.0 - 9., e.1 - 3.), (e.0 - 5., e.1 - 9.), (e.0 + 2., e.1 - 11.)], &[0.4, 2.0, 0.3]), C(1., 1., 1.), 0.7);
            // Lidklappe als Braue: macht die Mimik
            let (i, o) = match (self.a.brows, mouth) {
                (Brows::Zornig, _) | (_, Mouth::Schrei) => (-10., -28.),
                (Brows::Besorgt, _) => (-32., -14.),
                (_, Mouth::Laecheln | Mouth::Grinsen) => (-25., -24.),
                _ => (-19., -23.),
            };
            let q = |x: f32, y: f32| w(s * x, y);
            cv.plain(&taper(&[q(11., i), q(33., (i + o) * 0.5 - 7.), q(58., o + 8.)], &[4., 8., 3.]), BRASS.mul(0.8), Mat::metal(4.));
        }
        // Mundgitter
        let up = match mouth { Mouth::Laecheln | Mouth::Grinsen => -8., Mouth::Ernst | Mouth::Schrei => 5., _ => -1. };
        let top = [(-34., 64. + up), (-18., 67.), (-3., 68.), (12., 67.), (28., 64. + up)];
        let bot: Vec<P> = top.iter().rev().map(|p| (p.0, p.1 + 9. + dy)).collect();
        let slot = edges(&[&top, &bot]);
        cv.stroke(&slot, 5.0, BRASS.mul(0.7), 1.0);
        cv.flat(&slot, INK, 1.0);
        cv.glow(-3., 73. + dy * 0.5, 34., 12., ic, 0.35);
        for i in 0..7 {
            let k = along(&top, (i as f32 + 0.5) / 7.0);
            cv.stroke(&line(&[k, (k.0, k.1 + 9. + dy)]), 2.4, BRASS, 1.0);
        }
    }

    fn skin_marks(&self, l: &mut Layer, over: bool) {
        self.paint_marks(l, over);
        if over {
            self.scars(l);
        }
    }

    /// Moos und Pilze auf dem Haupt der Moorwesen.
    pub fn growth(&self, cv: &mut Cv) {
        if self.a.race != Race::Moorwesen || !matches!(self.a.headgear, Headgear::Keine | Headgear::Stirnband | Headgear::Reif | Headgear::Kranz) {
            return;
        }
        for (x, y, r, a) in [(52.0f32, -96.0f32, 17.0f32, 12.0f32), (74., -72., 12., 24.), (34., -112., 11., 2.), (-58., -92., 13., -16.)] {
            cv.at((x, y), a, r, r, |cv| {
                cv.plain(&taper(&[(0., 0.6), (0.05, -0.2), (0., -1.0)], &[0.36, 0.26, 0.24]), C(0.80, 0.74, 0.58), Mat::skin(0.3).line(0.06));
                cv.part(&edges(&[&[(-1.1, -0.8), (-0.7, -1.7), (0., -2.0), (0.7, -1.7), (1.1, -0.8)], &[(1.1, -0.8), (0., -0.55), (-1.1, -0.8)]]), C(0.55, 0.24, 0.13), Mat::leather(0.6).line(0.07), |l| {
                    for (px, py, q) in [(-0.45, -1.35, 0.17), (0.2, -1.65, 0.14), (0.55, -1.1, 0.15), (0., -1.05, 0.11)] {
                        l.fill(&oval(px, py, q, q * 0.8), C(0.88, 0.80, 0.62), 0.9);
                    }
                });
            });
        }
    }
}
