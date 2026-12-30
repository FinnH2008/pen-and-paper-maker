//! Kopf, Gesicht, Ohren, Hörner. Eigener Raum: Mitte (0,0), Scheitel -100, Kinn +100.

use crate::appearance::*;
use crate::canvas::*;
use crate::wear::{rune, Ctx};

/// Leichte Kopfdrehung: Gesichtszüge wandern auf einer gedachten Kugel.
const TURN: f32 = -0.13;
pub fn w(x: f32, y: f32) -> P {
    let r = 96.0;
    let a = (x / r).clamp(-0.98, 0.98).asin() + TURN;
    (r * a.sin(), y)
}
fn wv(p: &[P]) -> Vec<P> {
    p.iter().map(|q| w(q.0, q.1)).collect()
}

struct Shape {
    temple: f32,
    cheek: f32,
    jaw: f32,
    jaw_y: f32,
    chin: f32,
    len: f32,
}
fn shape(a: &Appearance) -> Shape {
    let (t, c, j, y, k, l) = match a.face {
        FaceShape::Oval => (72., 71., 57., 56., 26., 100.),
        FaceShape::Rund => (74., 76., 63., 56., 31., 98.),
        FaceShape::Kantig => (71., 70., 63., 62., 33., 101.),
        FaceShape::Herz => (75., 70., 47., 52., 17., 101.),
        FaceShape::Schmal => (66., 62., 47., 58., 21., 107.),
        FaceShape::Breit => (77., 77., 68., 60., 38., 99.),
        FaceShape::Hager => (69., 66., 51., 60., 23., 105.),
    };
    let fem = match a.figure { Figure::Feminin => 1.0, Figure::Neutral => 0.4, _ => 0.0 };
    let big = matches!(a.race, Race::Ork | Race::Halbork) as i32 as f32;
    Shape {
        temple: t - big * 3.0,
        cheek: c + big * 2.0,
        jaw: j - fem * 5.0 + big * 9.0,
        jaw_y: y,
        chin: k - fem * 5.0 + big * 9.0,
        len: l - fem * 2.0,
    }
}

impl Ctx<'_> {
    pub fn in_head(&self, cv: &mut Cv, f: impl FnOnce(&mut Cv)) {
        let (r, k) = (self.r, self.r.u / 200.0);
        cv.at((r.head.0, r.head.1 + 90.0 * k), r.tilt, k, k, |cv| cv.at((0.0, -90.0), 0.0, 1.0, 1.0, f));
    }
    pub fn human_face(&self) -> bool {
        !matches!(self.a.race, Race::Skelett | Race::Echse | Race::Drachenblut | Race::Kraehenvolk | Race::Fuchsvolk | Race::Uhrwerk)
    }

    pub fn ears(&self, cv: &mut Cv) {
        let sk = self.q.skin;
        let m = self.skin_mat(8.0);
        for s in [-1.0f32, 1.0] {
            let x = s * (shape(self.a).cheek - 3.0);
            let (pts, inner): (Vec<P>, Vec<P>) = match self.a.ears {
                Ears::Keine | Ears::Katze => continue,
                Ears::Rund => (
                    vec![(0., -20.), (9., -26.), (17., -20.), (17., -2.), (11., 14.), (3., 24.), (-4., 16.)],
                    vec![(3., -14.), (10., -18.), (12., -8.), (7., 6.), (3., 10.)],
                ),
                Ears::Spitz => (
                    vec![(0., -18.), (12., -30.), (30., -48.), (25., -22.), (17., -2.), (9., 14.), (2., 22.), (-4., 14.)],
                    vec![(4., -12.), (14., -26.), (23., -36.), (18., -16.), (8., 5.), (4., 9.)],
                ),
                Ears::Lang => (
                    vec![(0., -14.), (18., -28.), (44., -48.), (72., -64.), (54., -32.), (30., -8.), (13., 12.), (3., 21.), (-4., 14.)],
                    vec![(5., -8.), (22., -22.), (50., -44.), (38., -24.), (18., -4.), (7., 8.)],
                ),
                Ears::Goblin => (
                    vec![(0., -20.), (30., -36.), (66., -40.), (104., -30.), (78., -8.), (54., 4.), (34., 18.), (12., 20.), (-4., 14.)],
                    vec![(8., -10.), (34., -25.), (66., -28.), (86., -24.), (60., -6.), (32., 8.), (14., 11.)],
                ),
                Ears::Flossen => (
                    vec![(-2., -34.), (34., -56.), (28., -34.), (48., -26.), (32., -12.), (44., 6.), (24., 6.), (22., 26.), (-2., 20.)],
                    vec![(4., -22.), (22., -36.), (20., -18.), (28., -4.), (14., 8.), (4., 10.)],
                ),
            };
            let map = |v: &[P]| -> Vec<P> { v.iter().map(|p| (x + s * p.0, p.1 + 2.0)).collect() };
            let fin = self.a.ears == Ears::Flossen;
            let path = if fin { poly(&map(&pts)) } else { blob(&map(&pts)) };
            let col = if fin { sk.mix(self.q.c2, 0.25) } else { sk };
            cv.part(&path, col, m, |l| {
                l.fill(&blob(&map(&inner)), C(0.42, 0.14, 0.11).mix(sk.mul(0.5), 0.45), 0.62);
                if fin {
                    for e in [(32., -52.), (45., -26.), (41., 5.), (21., 24.)] {
                        l.stroke(&line(&map(&[(-2., -4.), e])), 2.4, sk.mul(0.5), 0.8);
                    }
                }
            });
            if self.a.jewelry == Jewelry::Ohrringe {
                let k = (x + s * 6.0, 28.0);
                let mut b = Pb::new();
                b.oval(k.0, k.1 + 8.0, 8.5, 10.0).oval(k.0, k.1 + 8.0, 5.5, 7.0);
                cv.plain(&b.done(), C(0.85, 0.65, 0.28), Mat::metal(2.0).hole().line(0.6));
            }
        }
    }

    pub fn cat_ears(&self, cv: &mut Cv) {
        if self.a.ears != Ears::Katze {
            return;
        }
        // auf Menschenköpfen in Haarfarbe
        let fox = self.a.race == Race::Fuchsvolk;
        let c = if fox || self.a.race == Race::Katzenwesen { self.q.skin } else { C::from(self.a.hair_color) };
        for s in [-1.0f32, 1.0] {
            let v = |x: f32, y: f32| (s * x, y);
            let tip = if fox { v(62., -170.) } else { v(64., -152.) };
            let p = edges(&[&[v(20., -90.), v(40., -128.), tip], &[tip, v(80., -112.), v(76., -58.)], &[v(76., -58.), v(46., -76.), v(20., -90.)]]);
            cv.part(&p, c, Mat::hair(10.0).tex(Tex::Fur), |l| {
                l.fill(&edges(&[&[v(36., -88.), v(48., -116.), v(61., -134.)], &[v(61., -134.), v(70., -104.), v(68., -70.)], &[v(68., -70.), v(36., -88.)]]), C(0.5, 0.27, 0.24), 0.75);
                for i in 0..5 {
                    let x = 38. + i as f32 * 6.;
                    l.fill(&taper(&[v(x, -76.), v(x + 2., -92.), v(x + 6., -108. + (i as f32 - 2.).abs() * 5.)], &[2.4, 1.6, 0.0]), c.light(0.55), 0.8);
                }
                if fox {
                    l.soft(tip.0, tip.1, 20., 34., C(0.03, 0.02, 0.03), 1.0);
                }
            });
        }
    }

    pub fn head(&self, cv: &mut Cv) {
        match self.a.race {
            Race::Skelett => self.skull_head(cv),
            Race::Echse | Race::Drachenblut => self.reptile_head(cv),
            Race::Kraehenvolk => self.crow_head(cv),
            Race::Fuchsvolk => self.fox_head(cv),
            Race::Uhrwerk => self.clock_head(cv),
            _ => self.face(cv),
        }
        self.eye_glow(cv);
        self.eyepatch(cv);
    }

    fn eye_geo(&self) -> (f32, f32, f32, f32, f32, f32, f32) {
        // Abstand, Höhe, halbe Breite, Öffnung oben/unten, Neigung, Iris
        let fem = self.r.fem;
        let (a, up, lo, tl, ir) = match self.a.eyes {
            EyeShape::Mandel => (17.0, 7.8, 5.8, -1.8, 8.7),
            EyeShape::Rund => (16.0, 9.6, 7.4, 0.0, 9.2),
            EyeShape::Schmal => (17.5, 5.6, 3.8, -1.5, 7.2),
            EyeShape::Muede => (16.5, 6.0, 6.0, 2.0, 7.6),
            EyeShape::Stechend => (17.0, 6.2, 5.2, -3.2, 7.6),
            EyeShape::Gross => (19.5, 11.8, 8.6, -1.0, 11.4),
            EyeShape::Schraeg => (17.8, 7.0, 5.0, -4.6, 8.4),
        };
        let f = if matches!(self.a.race, Race::Katzenwesen | Race::Fuchsvolk) { 1.16 } else { 1.0 } * lerp(0.93, 1.08, fem);
        // Lachen schiebt das Unterlid hoch, ein Schrei reißt die Augen auf
        let (ku, kl) = match self.a.mouth {
            Mouth::Grinsen => (0.88, 0.55),
            Mouth::Laecheln => (0.92, 0.78),
            Mouth::Schrei => (1.0, 0.9),
            Mouth::Ernst => (0.84, 0.86),
            _ => (0.90, 0.92),
        };
        (31.0, 1.0, a * f, up * f * ku, lo * f * kl, tl, ir * f * 0.98)
    }

    pub fn eye(&self, l: &mut Layer, s: f32) {
        let (d, ey, a, up, lo, tl, ir) = self.eye_geo();
        let ex = s * d;
        let sk = self.q.skin;
        let closed = self.a.eye_style == EyeStyle::Geschlossen;
        let (up, lo) = if closed { (-lo * 0.6, lo) } else { (up, lo) };
        // Lidverlauf; t = -1 innen .. 1 außen
        let upper = |t: f32| ey - up * (1.0 - t.abs().powf(2.3)) + tl * t;
        let lower = |t: f32| ey + lo * (1.0 - t * t) + tl * t;
        let at = |t: f32, y: f32| w(ex + s * t * a, y);
        let ts = |n: usize| (0..=n).map(move |i| i as f32 / n as f32 * 2.0 - 1.0);
        let u: Vec<P> = ts(8).map(|t| at(t, upper(t))).collect();
        let mut lw: Vec<P> = ts(8).map(|t| at(t, lower(t))).collect();
        let lwf = lw.clone();
        lw.reverse();
        let style = self.a.eye_style;
        if !closed {
            let white = match style {
                EyeStyle::Schwarz => C(0.03, 0.03, 0.04),
                EyeStyle::Blind => C(0.80, 0.82, 0.80),
                EyeStyle::Schlitz if !self.human_face() || self.a.race == Race::Katzenwesen => C::from(self.a.eye_color).mul(0.9),
                _ => C(0.80, 0.755, 0.71),
            };
            let shape = edges(&[&u, &lw]);
            l.fill(&shape, white, 1.0);
            for t in [-1.0f32, 1.0] {
                let k = at(t, ey + tl * t);
                l.fill(&taper(&[k, at(t * 0.72, ey + tl * t), at(t * 0.45, ey + tl * t)], &[lo, lo * 0.7, 0.0]), C(0.45, 0.24, 0.22), 0.32);
            }
            // Iris, von den Lidern beschnitten
            let clampy = |x: f32, y: f32| {
                let t = (x / a).clamp(-1.0, 1.0);
                y.clamp(upper(t), lower(t))
            };
            let disc = |r: f32, sx: f32, oy: f32| -> tiny_skia::Path {
                let v: Vec<P> = (0..20)
                    .map(|i| {
                        let q = i as f32 / 20.0 * std::f32::consts::TAU;
                        let (x, y) = (q.cos() * r * sx - s * 0.8, ey - 0.8 + oy + q.sin() * r);
                        w(ex + x, clampy(x * s, y))
                    })
                    .collect();
                poly(&v)
            };
            let ic = C::from(self.a.eye_color);
            match style {
                EyeStyle::Schwarz => {}
                EyeStyle::Blind => {
                    l.fill(&disc(ir, 1.0, 0.0), C(0.62, 0.68, 0.70), 0.8);
                    l.fill(&disc(ir * 0.45, 1.0, 0.0), C(0.75, 0.80, 0.82), 0.8);
                }
                _ => {
                    l.fill(&disc(ir * 1.08, 1.0, 0.0), ic.mul(0.28), 1.0);
                    l.fill(&disc(ir * 0.9, 1.0, 0.0), ic.mul(0.85), 1.0);
                    l.fill(&disc(ir * 0.62, 1.0, ir * 0.24), ic.light(0.35), 0.75);
                    let slit = style == EyeStyle::Schlitz;
                    l.fill(&disc(ir * if slit { 0.95 } else { 0.46 }, if slit { 0.22 } else { 1.0 }, 0.0), C(0.02, 0.015, 0.02), 1.0);
                }
            }
            // Lidschatten auf dem Augapfel
            let sh: Vec<P> = ts(8).map(|t| at(t, upper(t) + 1.6 * (1.0 - t * t))).collect();
            l.stroke(&line(&sh), 4.6, C(0.1, 0.05, 0.08), 0.5);
            let hl = w(ex - 3.2, ey - 4.2);
            l.fill(&oval(hl.0, hl.1, 1.8, 1.7), C(1., 1., 1.), 0.92);
            let h2 = w(ex + 3.0, ey + 2.6);
            l.fill(&oval(h2.0, h2.1, 1.2, 0.9), C(1., 1., 1.), 0.4);
        }
        if !closed {
            // Oberlid als eigene, gewölbte Fläche bis zur Lidfalte
            let mut fold: Vec<P> = ts(8).map(|t| at(t * 1.02, ey - (up + 5.2) * (1.0 - 0.5 * t * t) + tl * t)).collect();
            fold.reverse();
            l.fill(&edges(&[&u, &fold]), sk.mix(C(0.55, 0.22, 0.18), 0.22).mul(0.92), 0.75);
            l.stroke(&line(&ts(6).map(|t| at(t * 0.7 - 0.1, ey - (up + 2.6) * (1.0 - 0.3 * t * t) + tl * t)).collect::<Vec<_>>()), 1.8, sk.light(0.6), 0.45);
        }
        let dark = C(0.09, 0.045, 0.04).mix(C::from(self.a.hair_color).mul(0.3), 0.3);
        let f = self.r.fem;
        // Lider
        let lid = if closed { &lwf } else { &u };
        l.fill(&taper(lid, &[0.7, 1.7 + f * 0.4, 2.2 + f * 0.6, 1.9 + f * 0.9, 0.9]), dark, 0.96);
        if !closed {
            l.fill(&taper(&lwf, &[0.2, 0.6, 0.9, 1.1, 0.6]), dark.mix(sk, 0.25), 0.7);
        }
        // Wimpern
        if f > 0.6 {
            for (i, t) in [0.55f32, 0.8, 1.0].into_iter().enumerate() {
                let y = if closed { lower(t) } else { upper(t) };
                let b = at(t, y);
                let e = at(t + 0.24, y - if closed { -3.5 } else { 3.6 + i as f32 * 0.4 } * f);
                l.fill(&taper(&[b, lp(b, e, 0.5), e], &[1.3 * f, 0.9 * f, 0.0]), dark, 0.95);
            }
        }
        // Lidfalte und Tränensack
        let cr: Vec<P> = ts(6).map(|t| at(t * 1.02, ey - (up.max(3.0) + 5.0) * (1.0 - 0.45 * t * t) + tl * t)).collect();
        l.fill(&taper(&cr, &[0.0, 0.9, 1.1, 0.9, 0.0]), sk.dark(0.7), 0.6);
        let bag = 0.18 + self.a.age * 0.6 + if self.a.eyes == EyeShape::Muede { 0.3 } else { 0.0 };
        let bg: Vec<P> = ts(6).map(|t| at(t * 0.9, ey + (lo + 6.5) * (1.0 - 0.4 * t * t) + tl * t)).collect();
        l.fill(&taper(&bg, &[0.0, 1.2, 1.4, 1.0, 0.0]), sk.dark(0.6), bag.min(0.75));
    }

    pub fn brow(&self, l: &mut Layer, s: f32) {
        let k = self.a.brows;
        if k == Brows::Keine {
            return;
        }
        let (w0, inn, arch, out) = match k {
            Brows::Gerade => (3.6, -18.5, -21.5, -18.),
            Brows::Geschwungen => (3.2, -17., -27., -19.),
            Brows::Duenn => (1.9, -19., -24.5, -19.),
            Brows::Buschig => (5.6, -17., -21.5, -17.),
            Brows::Zornig => (4.4, -11.5, -21., -22.),
            Brows::Besorgt => (3.3, -25., -22., -14.),
            _ => (3.9, -18., -23., -18.),
        };
        let w0 = w0 * lerp(1.0, 0.82, self.r.fem);
        let (d, _, a, up, ..) = self.eye_geo();
        // Mimik: die Brauen folgen dem Mund
        let (di, da) = match self.a.mouth {
            Mouth::Ernst => (3.0, 0.5),
            Mouth::Schrei => (6.0, -2.0),
            Mouth::Laecheln => (-0.5, -2.0),
            Mouth::Grinsen => (-1.0, -4.0),
            Mouth::Schief if s > 0.0 => (-3.0, -7.0),
            Mouth::Schief => (3.0, 1.0),
            _ => (0.0, 0.0),
        };
        let (inn, arch, w0) = (inn + di, arch + da, w0 * 1.18);
        let lift = 2.6 - (up - 8.0).max(0.0) * 0.8;
        let p = |x: f32, y: f32| w(s * x, y + lift);
        let c = [p(d - a * 0.95, inn), p(d - a * 0.3, lerp(inn, arch, 0.65)), p(d + a * 0.45, arch), p(d + a * 1.35, out)];
        let col = C::from(self.a.hair_color).mul(0.75);
        l.fill(&taper(&c, &[w0 * 0.45, w0, w0 * 0.8, 0.3]), col, 0.74);
        // einzelne Härchen
        let mut g = Rng::new(5);
        let mut b = Pb::new();
        for i in 0..20 {
            let t = i as f32 / 20.0;
            let q = along(&c, t);
            let q = (q.0 + g.s(), q.1 + w0 * 0.7);
            let e = (q.0 + s * lerp(5.0, 10.0, t), q.1 - w0 * lerp(1.7, 0.7, t));
            b.taper(&[q, lp(q, e, 0.5), e], &[0.0, 0.8, 0.0]);
        }
        l.fill(&b.done(), col.mul(0.6), 0.9);
        if k == Brows::Geteilt && s < 0.0 {
            l.fill(&taper(&[p(d + 5., -32.), p(d + 7., -20.), p(d + 8., -10.)], &[0.8, 2.0, 0.8]), self.q.skin.light(0.15), 0.95);
        }
    }

    fn nose(&self, l: &mut Layer) {
        let sk = self.q.skin;
        let dk = sk.dark(0.72);
        let (nw, ny, tip, bridge, bend) = match self.a.nose {
            Nose::Gerade => (13.0, 40.0, 8.0, 5.0, 0.0),
            Nose::Stups => (12.5, 35.0, 8.0, 4.5, 0.0),
            Nose::Haken => (13.5, 46.0, 8.5, 6.5, 0.0),
            Nose::Breit => (19.0, 40.0, 11.5, 8.0, 0.0),
            Nose::Schmal => (10.0, 42.0, 6.5, 4.0, 0.0),
            Nose::Knollig => (17.0, 41.0, 13.0, 6.5, 0.0),
            Nose::Gebrochen => (14.0, 41.0, 8.5, 6.0, 4.5),
        };
        let (nw, tip) = (nw * lerp(1.0, 0.86, self.r.fem), tip * lerp(1.0, 0.88, self.r.fem));
        // Nase ragt vor: zusätzlicher Versatz in Drehrichtung
        let p = |x: f32, y: f32, z: f32| { let q = w(x, y); (q.0 - z * 5.0, q.1) };
        // Schattenseite
        let side = [p(bridge + 3.0, -10., 0.2), p(bridge + 1.0 + bend, 8., 0.5), p(bridge + bend * 0.4 + 2.0, 22., 0.9), p(tip + 2.0, ny - 6., 1.0)];
        l.tone(&side, &[2.0, 3.6, 4.6, 4.2], 0.62);
        l.tone(&[p(-bridge - 4.0, -10., 0.2), p(-bridge - 2.0, 4., 0.5), p(-bridge - 3., 14., 0.7)], &[2.2, 1.8, 0.0], 0.45);
        // Rücken und Spitze hell
        l.tone(&[p(-1.0, -8., 0.4), p(bend - 1.5, 10., 0.7), p(-1.5, ny - 10., 1.2)], &[1.6, 2.8, 2.2], -0.5);
        let t = p(0.0, ny - 4.0, 1.3);
        l.soft(t.0 + 3., t.1 + 2., tip * 1.5, tip * 1.3, C(0.62, 0.22, 0.16), 0.30);
        l.soft(t.0 - tip * 0.25, t.1 - tip * 0.35, tip * 0.8, tip * 0.7, sk.light(0.75), 0.55);
        // Flügel
        for s in [-1.0f32, 1.0] {
            let c = [p(s * nw * 0.75, ny - 9., 0.9), p(s * nw, ny - 3., 0.7), p(s * nw * 0.92, ny + 3., 0.7), p(s * nw * 0.55, ny + 4., 0.9)];
            l.fill(&taper(&c, &[0.2, 1.1, 1.2, 0.3]), sk.dark(0.6), 0.6);
            l.tone(&c, &[0.5, 2.4, 2.4, 0.6], 0.5);
            let n = [p(s * nw * 0.72, ny + 1.5, 0.9), p(s * nw * 0.45, ny + 0.5, 1.0), p(s * nw * 0.2, ny + 3.0, 1.1)];
            l.fill(&taper(&n, &[0.6, 2.2, 0.4]), C(0.16, 0.05, 0.05), 0.72);
        }
        l.fill(&taper(&[p(-nw * 0.4, ny + 4.5, 1.0), p(0.0, ny + 6.0, 1.2), p(nw * 0.4, ny + 4.5, 1.0)], &[0.4, 1.6, 0.4]), dk, 0.6);
        // Schlagschatten unter der Nase
        let u = p(4.0, ny + 11.0, 0.8);
        l.soft(u.0, u.1, nw * 1.25, 8.0, dk, 0.5);
        if self.a.nose == Nose::Haken || self.a.nose == Nose::Gebrochen {
            let h = p(1.0, 9.0, 0.8);
            l.soft(h.0 - 1.0, h.1, 7.0, 6.0, sk.light(0.6), 0.5);
            l.soft(h.0 + 4.0, h.1 + 8.0, 6.0, 5.0, dk, 0.4);
        }
        if self.a.jewelry == Jewelry::Nasenring {
            let c = p(0.0, ny + 8.0, 1.1);
            l.stroke(&line(&[(c.0 - 6., c.1 - 5.), (c.0 - 6., c.1 + 2.), (c.0, c.1 + 6.), (c.0 + 6., c.1 + 2.), (c.0 + 6., c.1 - 5.)]), 2.6, C(0.88, 0.7, 0.3), 1.0);
        }
    }

    fn mouth(&self, l: &mut Layer) {
        let sk = self.q.skin;
        let fem = self.r.fem;
        let y = 64.0;
        // halbe Breite, Mundwinkel (negativ = hoch), Ober-/Unterlippe, Öffnung
        let (mw, cn, ul, ll, open) = match self.a.mouth {
            Mouth::Neutral => (23., 0., 5.0, 6.5, 0.),
            Mouth::Laecheln => (27., -5., 4.4, 6.0, 0.),
            Mouth::Grinsen => (30., -9., 3.6, 5.5, 11.),
            Mouth::Ernst => (23., 3.5, 4.2, 5.5, 0.),
            Mouth::Voll => (23., -1., 7.6, 9.8, 0.),
            Mouth::Schmal => (24., 1., 2.4, 3.4, 0.),
            Mouth::Schief => (25., -2., 4.4, 6.0, 0.),
            Mouth::Schrei => (24., 4., 4.0, 5.5, 25.),
        };
        let (ul, ll) = (ul * lerp(0.85, 1.25, fem), ll * lerp(0.85, 1.2, fem));
        let skew = |s: f32| if self.a.mouth == Mouth::Schief { if s < 0.0 { -6.0 } else { 3.0 } } else { 0.0 };
        let c = |s: f32| w(s * mw, y + cn + skew(s));
        let lipc = sk.mix(C(0.58, 0.16, 0.16), if self.a.paint == FacePaint::Schminke { 0.75 } else { lerp(0.36, 0.55, fem) });
        let lipc = if sk.luma() < 0.3 { lipc.mul(1.15) } else { lipc };
        let m = |x: f32, dy: f32| w(x, y + dy);
        let mid_top = -if open > 0.0 { 3.0 } else { 0.0 };
        // Mundlinie oben
        let top = [c(-1.), m(-mw * 0.5, mid_top + cn * 0.35 + 0.6 + skew(-1.) * 0.4), m(0., mid_top + 1.2), m(mw * 0.5, mid_top + cn * 0.35 + 0.6 + skew(1.) * 0.4), c(1.)];
        let bot = [c(-1.), m(-mw * 0.55, open * 0.75 + cn * 0.4), m(0., open + mid_top + 1.4), m(mw * 0.55, open * 0.75 + cn * 0.4), c(1.)];
        let mut botr = bot.to_vec();
        botr.reverse();
        if open > 0.0 {
            l.fill(&edges(&[&top, &botr]), C(0.16, 0.03, 0.04), 1.0);
            // Zähne
            let th = if open > 15.0 { 0.24 } else { 0.62 };
            let mut tb: Vec<P> = top.iter().zip(&bot).map(|(a, b)| lp(*a, *b, th)).collect();
            tb.reverse();
            l.fill(&edges(&[&top, &tb]), C(0.86, 0.82, 0.70), 1.0);
            for i in -4..5 {
                let x = i as f32 * mw * 0.19;
                l.stroke(&line(&[m(x, mid_top + cn * 0.2 * (x / mw).abs()), m(x, mid_top + open * th)]), 0.9, C(0.35, 0.25, 0.18), 0.6);
            }
            if open > 15.0 {
                let t = m(0., open * 0.78);
                l.soft(t.0, t.1, mw * 0.55, 8., C(0.7, 0.25, 0.24), 0.9);
                let tb = [m(-mw * 0.5, open * 0.82), m(0., open * 0.95), m(mw * 0.5, open * 0.82)];
                l.stroke(&line(&tb), 3.4, C(0.8, 0.75, 0.62), 0.9);
            }
        }
        // Oberlippe mit Amorbogen
        let ut = [c(1.), m(mw * 0.42, -ul + cn * 0.25 + mid_top + skew(1.) * 0.4), m(3.5, -ul - 1.4 + mid_top), m(0., -ul + 0.8 + mid_top), m(-3.5, -ul - 1.4 + mid_top), m(-mw * 0.42, -ul + cn * 0.25 + mid_top + skew(-1.) * 0.4), c(-1.)];
        l.fill(&edges(&[&top, &ut]), lipc.mul(0.72), 0.85);
        // Unterlippe
        let lb = [c(1.), m(mw * 0.55, open * 0.75 + ll * 0.75 + cn * 0.4), m(0., open + mid_top + ll + 1.5), m(-mw * 0.55, open * 0.75 + ll * 0.75 + cn * 0.4), c(-1.)];
        l.fill(&edges(&[&bot, &lb]), lipc, 0.85);
        let h = m(-3., open + ll * 0.5 + mid_top + 1.);
        l.soft(h.0, h.1, mw * 0.4, ll * 0.42, sk.light(0.75), 0.5);
        if open == 0.0 {
            l.fill(&taper(&top, &[0.7, 1.4, 1.1, 1.4, 0.7]), C(0.16, 0.045, 0.045), 0.92);
        } else {
            l.stroke(&line(&top), 1.4, C(0.14, 0.04, 0.04), 0.8);
        }
        // Mundwinkel, Schatten unter der Lippe
        for s in [-1.0f32, 1.0] {
            let k = c(s);
            l.soft(k.0 + s * 1.5, k.1, 5.0, 4.5, sk.dark(0.7), 0.55);
        }
        let u = m(1., open + ll + 7.0);
        l.soft(u.0, u.1, mw * 0.62, 5.0, sk.dark(0.65), 0.5);
        if matches!(self.a.mouth, Mouth::Grinsen | Mouth::Laecheln | Mouth::Schief) {
            for s in [-1.0f32, 1.0] {
                if self.a.mouth == Mouth::Schief && s > 0.0 { continue; }
                l.fold(&[w(s * 20., 40.), w(s * (mw + 6.), 50.), w(s * (mw + 9.), 62.)], 3.0, 0.7);
            }
        }
    }

    fn tusks(&self, cv: &mut Cv) {
        let ivory = C(0.86, 0.80, 0.64);
        for s in [-1.0f32, 1.0] {
            let p = |x: f32, y: f32| w(s * x, y);
            match self.a.teeth {
                Teeth::Keine => {}
                Teeth::Faenge => cv.plain(&taper(&[p(11., 63.), p(11.5, 69.), p(11., 76.)], &[2.8, 2.2, 0.0]), ivory, Mat::bone(2.0).line(0.7).ao(0.3)),
                Teeth::KleineHauer => cv.plain(&taper(&[p(15., 71.), p(17.5, 62.), p(18.5, 51.)], &[4.0, 3.4, 0.0]), ivory, Mat::bone(3.0).line(0.8).ao(0.4)),
                Teeth::GrosseHauer => cv.plain(&taper(&[p(16., 76.), p(22., 65.), p(26., 50.), p(25., 34.)], &[5.6, 5.4, 3.8, 0.0]), ivory, Mat::bone(4.0).line(0.9).ao(0.5)),
            }
        }
    }

    fn face(&self, cv: &mut Cv) {
        let a = self.a;
        let sk = self.q.skin;
        let g = shape(a);
        let cat = a.race == Race::Katzenwesen;
        let f = TURN * 30.0;
        let mut half = vec![(0.0, -107.0), (32.0, -101.0), (57.0, -78.0), (g.temple - 1.0, -34.0), (g.cheek, 10.0), (g.jaw + 4.0, g.jaw_y - 18.0), (g.jaw - 4.0, g.jaw_y + 8.0), (g.chin * 1.35, 87.0), (g.chin * 0.6, g.len - 2.0), (0.0, g.len)];
        if a.face == FaceShape::Hager {
            half[4].0 = g.cheek + 1.0;
            half[5].0 = g.jaw + 1.0;
        }
        let pts: Vec<P> = sym(0.0, &half).iter().map(|p| if p.1 > 20.0 { (p.0 + f * (p.1 - 20.0) / 80.0, p.1) } else { *p }).collect();
        let path = blob(&pts);
        let dk = sk.dark(0.7);
        let fem = self.r.fem;
        cv.part(&path, sk, self.skin_mat(32.0).ao(0.7), |l| {
            // Augenhöhlen, Wangen, Schläfen, Stirn
            for s in [-1.0f32, 1.0] {
                let e = w(s * 30.0, -5.0);
                l.soft(e.0, e.1, 27.0, 17.0, dk, 0.46);
                let i = w(s * 14.0, -7.0);
                l.soft(i.0, i.1, 9.0, 14.0, dk, 0.55);
                // Brauenwulst, Jochbein, Falte zum Mundwinkel
                l.tone(&[w(s * 14., -25.), w(s * 32., -31.), w(s * 54., -22.)], &[1.0, 5.0, 1.0], -0.34 * (1.0 - fem * 0.5));
                l.tone(&[w(s * 66., 8.), w(s * 54., 27.), w(s * 38., 40.), w(s * 30., 58.)], &[2.0, 6.0, 6.0, 0.0], 0.42 - fem * 0.34);
                l.tone(&[w(s * 17., 42.), w(s * 26., 52.), w(s * 30., 66.)], &[1.0, 2.6, 0.5], 0.5 - fem * 0.36);
                l.tone(&[w(s * 4.5, 48.), w(s * 5., 56.)], &[1.4, 1.2], 0.3);
                let c = w(s * 44.0, 24.0);
                l.soft(c.0, c.1, 24.0, 17.0, C(0.72, 0.26, 0.2), 0.15 + 0.1 * fem);
                let h = w(s * 42.0, 16.0);
                l.soft_rot(h.0, h.1, 20.0, 9.0, s * -18.0, sk.light(0.6), 0.34);
                let hollow = match a.face { FaceShape::Hager => 0.62, FaceShape::Rund => 0.05, FaceShape::Schmal => 0.3, _ => 0.2 } * (1.0 - fem * 0.75) + a.age * 0.2;
                let q = w(s * 52.0, 44.0);
                l.soft_rot(q.0, q.1, 13.0, 27.0, s * 24.0, dk, hollow.min(0.85));
                let t = w(s * 70.0, -34.0);
                l.soft(t.0, t.1, 16.0, 30.0, dk, 0.35);
            }
            l.soft(-16.0, -58.0, 42.0, 24.0, sk.light(0.6), 0.28);
            let c = w(-2.0, 90.0);
            l.soft(c.0, c.1, 15.0, 9.0, sk.light(0.6), 0.3);
            l.soft(f, 110.0, 60.0, 14.0, dk, 0.35);
            // lichtabgewandte Seite
            l.soft(80.0, 12.0, 36.0, 92.0, dk, 0.55 - fem * 0.15);
            l.tone(&[w(62., 40.), w(46., 74.), w(22., 95.)], &[2.0, 8.0, 3.0], 0.45 - fem * 0.2);
            l.tone(&[w(-58., 46.), w(-42., 76.), w(-20., 94.)], &[1.0, 4.0, 1.5], 0.3);
            if matches!(a.beard, Beard::Stoppeln | Beard::Kurz | Beard::Voll | Beard::Lang) || (fem < 0.3 && !cat && a.beard == Beard::Keiner && a.race == Race::Mensch) {
                // Bartschatten
                let k = if a.beard == Beard::Keiner { 0.12 } else { 0.42 };
                let bc = C::from(a.beard_color).mix(C(0.2, 0.22, 0.28), 0.4);
                l.soft(f, 80.0, 62.0, 42.0, bc, k);
            }
            self.skin_details(l);
            self.wrinkles(l);
            self.paint_marks(l, false);
            for s in [-1.0f32, 1.0] {
                self.eye(l, s);
            }
            if cat {
                self.cat_nose(l);
            } else {
                self.nose(l);
                self.mouth(l);
            }
            for s in [-1.0f32, 1.0] {
                self.brow(l, s);
            }
            self.scars(l);
            self.paint_marks(l, true);
        });
        self.tusks(cv);
        if cat {
            for s in [-1.0f32, 1.0] {
                for i in 0..4 {
                    let y = 48. + i as f32 * 4.5;
                    let b = w(s * 24., y);
                    cv.stroke(&line(&[b, (b.0 + s * 34., y - 5. + i as f32 * 4.), (b.0 + s * 66., y - 3. + i as f32 * 9.)]), 1.1, C(0.92, 0.9, 0.85), 0.75);
                }
            }
        }
    }

    fn cat_nose(&self, l: &mut Layer) {
        let sk = self.q.skin;
        let wh = sk.mix(C(0.93, 0.89, 0.82), 0.72);
        let dk = C(0.10, 0.05, 0.05);
        let p = |x: f32, y: f32| { let q = w(x, y); (q.0 - 5.0, q.1) };
        // helle Schnauze, dunkle Streifen
        for s in [-1.0f32, 1.0] {
            let k = p(s * 15., 55.);
            l.soft(k.0, k.1, 28., 22., wh, 0.95);
            l.soft(k.0 - 3., k.1 - 3., 17., 13., wh.light(0.5), 0.5);
            for i in 0..3 {
                let y = -4. + i as f32 * 20.;
                l.fill(&taper(&[w(s * 76., y - 6.), w(s * 62., y + 1.), w(s * 50., y + 1.)], &[4.5, 3.4, 0.0]), sk.mul(0.35), 0.75);
            }
            l.fill(&taper(&[w(s * 12., -88.), w(s * 14., -66.), w(s * 11., -44.)], &[4., 4., 0.0]), sk.mul(0.35), 0.75);
            l.fill(&taper(&[w(s * 34., -84.), w(s * 34., -62.), w(s * 28., -48.)], &[4., 3.6, 0.0]), sk.mul(0.35), 0.75);
        }
        let c = p(0., 88.);
        l.soft(c.0, c.1, 22., 16., wh, 0.8);
        l.fill(&taper(&[p(-9., -6.), p(-9., 14.), p(-12., 32.)], &[3., 3., 2.]), sk.dark(0.7), 0.3);
        l.fill(&taper(&[p(9., -6.), p(9., 14.), p(12., 32.)], &[3., 4., 3.]), sk.dark(0.7), 0.45);
        l.soft(p(-1., 14.).0, 14., 8., 26., sk.light(0.6), 0.45);
        l.fill(&blob(&[p(-11., 34.), p(0., 31.), p(11., 34.), p(5., 43.), p(0., 46.), p(-5., 43.)]), C(0.62, 0.32, 0.30), 1.0);
        l.fill(&oval(p(-4., 36.).0, 36., 4., 1.8), C(1., 0.85, 0.8), 0.6);
        l.stroke(&line(&[p(0., 45.), p(0., 56.)]), 1.8, dk, 0.85);
        let up = if matches!(self.a.mouth, Mouth::Ernst | Mouth::Schrei) { 5. } else { -4. };
        l.stroke(&line(&[p(-27., 60. + up), p(-13., 64.), p(0., 56.), p(13., 64.), p(27., 60. + up)]), 2.0, dk, 0.9);
        for s in [-1.0f32, 1.0] {
            for i in 0..5 {
                let k = p(s * (11. + (i % 3) as f32 * 6.), 50. + (i / 3) as f32 * 6.);
                l.fill(&oval(k.0, k.1, 1.0, 1.0), dk, 0.7);
            }
        }
    }

    fn skin_details(&self, l: &mut Layer) {
        let sk = self.q.skin;
        let mut g = Rng::new(17);
        match self.a.skin_detail {
            SkinDetail::Sommersprossen => {
                let mut b = Pb::new();
                for _ in 0..46 {
                    let (x, y) = (g.s() * g.f().sqrt() * 50.0, 18.0 + g.s() * 15.0 - g.f() * 5.0);
                    let q = w(x, y);
                    let r = g.r(0.8, 1.7);
                    b.oval(q.0, q.1, r, r);
                }
                l.fill(&b.done(), C(0.45, 0.2, 0.08).mix(sk.mul(0.4), 0.3), 0.6);
            }
            SkinDetail::Wettergegerbt => {
                for _ in 0..12 {
                    l.soft(g.s() * 60., g.s() * 80., g.r(8., 20.), g.r(6., 14.), C(0.5, 0.2, 0.1), 0.2);
                }
            }
            SkinDetail::Adern => {
                for s in [-1.0f32, 1.0] {
                    for v in [[(62., -60.), (50., -48.), (54., -34.), (42., -28.)], [(66., 20.), (54., 30.), (56., 44.), (44., 56.)], [(28., -92.), (24., -74.), (30., -62.), (22., -48.)]] {
                        let q: Vec<P> = v.iter().map(|p| w(s * p.0, p.1)).collect();
                        l.stroke(&line(&q), 6.0, self.q.magic, 0.3);
                        l.stroke(&line(&q), 1.9, self.q.magic.light(0.6), 0.95);
                    }
                }
            }
            SkinDetail::Rinde => {
                for _ in 0..22 {
                    let (x, y) = (g.s() * 64., g.s() * 90.);
                    l.fold(&wv(&[(x, y - 16.), (x + g.s() * 4., y), (x + g.s() * 5., y + 18.)]), 3.0, 1.0);
                }
                for _ in 0..5 {
                    l.soft(g.s() * 60., -60. + g.s() * 40., 12., 8., C(0.35, 0.5, 0.2), 0.5);
                }
            }
            _ => {}
        }
        if matches!(self.a.race, Race::Untoter) {
            for (x, y, r) in [(-40., -50., 18.), (44., 40., 16.), (20., -70., 14.), (-30., 72., 14.)] {
                l.soft(x, y, r, r * 0.8, C(0.28, 0.2, 0.3), 0.45);
            }
        }
    }

    fn wrinkles(&self, l: &mut Layer) {
        let t = self.a.age;
        if t < 0.35 {
            return;
        }
        let s0 = ((t - 0.25) * 1.45).min(1.0);
        for y in [-62.0f32, -50., -39.] {
            l.fold(&wv(&[(-36., y + 3.), (-12., y), (12., y + 1.), (36., y + 4.)]), 2.6, 0.95 * s0);
        }
        for s in [-1.0f32, 1.0] {
            l.fold(&wv(&[(s * 17., 38.), (s * 29., 50.), (s * 33., 68.)]), 4.0, 1.2 * s0);
            for i in 0..3 {
                let y = -2. + i as f32 * 5.;
                l.fold(&wv(&[(s * 52., y), (s * 59., y - 2. + i as f32 * 2.), (s * 66., y - 4. + i as f32 * 4.)]), 1.8, 1.0 * s0);
            }
            l.fold(&wv(&[(s * 5., -26.), (s * 6., -18.), (s * 4., -10.)]), 2.0, 0.9 * s0);
            l.fold(&wv(&[(s * 18., 13.), (s * 32., 19.), (s * 46., 13.)]), 2.6, 0.9 * s0);
        }
    }

    pub fn scars(&self, l: &mut Layer) {
        let sk = self.q.skin;
        let mut cut = |p: &[P], w0: f32| {
            let v = wv(p);
            l.fill(&taper(&v, &[w0 * 0.6, w0 * 1.7, w0 * 1.6, w0 * 0.5]), C(0.5, 0.14, 0.12).mix(sk, 0.3), 0.55);
            l.fill(&taper(&v, &[0.0, w0 * 0.7, w0 * 0.7, 0.0]), sk.light(0.55), 0.8);
            for i in 1..5 {
                let k = along(&v, i as f32 / 5.0);
                l.stroke(&line(&[(k.0 - w0 * 2.0, k.1 - w0 * 0.8), (k.0 + w0 * 2.0, k.1 + w0 * 0.6)]), 0.8, sk.dark(0.7), 0.45);
            }
        };
        match self.a.scar {
            Scar::Keine => {}
            Scar::Wange => cut(&[(26., 22.), (38., 34.), (46., 50.)], 2.0),
            Scar::Auge => cut(&[(-22., -46.), (-29., -20.), (-33., 8.), (-38., 38.)], 2.1),
            Scar::Lippe => cut(&[(10., 48.), (12., 62.), (16., 80.)], 1.8),
            Scar::Kreuz => {
                cut(&[(-54., 18.), (-42., 32.), (-28., 48.)], 1.9);
                cut(&[(-30., 20.), (-42., 34.), (-52., 50.)], 1.9);
            }
            Scar::Kralle => {
                for i in 0..3 {
                    let x = i as f32 * 13.;
                    cut(&[(14. + x, -40. + x * 0.4), (24. + x, 0. + x * 0.3), (24. + x, 48. - x * 0.2)], 1.9);
                }
            }
            Scar::Brand => {
                let mut g = Rng::new(4);
                for _ in 0..26 {
                    let q = w(44. + g.s() * 22., 10. + g.s() * 56.);
                    l.soft(q.0, q.1, g.r(6., 13.), g.r(5., 10.), if g.chance(0.5) { C(0.5, 0.13, 0.1) } else { sk.light(0.4) }, 0.45);
                }
            }
        }
    }

    pub fn paint_marks(&self, l: &mut Layer, over: bool) {
        let c = C::from(self.a.paint_color);
        let a = 0.78;
        match (self.a.paint, over) {
            (FacePaint::Streifen, false) => {
                for s in [-1.0f32, 1.0] {
                    for i in 0..3 {
                        let y = 16. + i as f32 * 11.;
                        l.fill(&taper(&wv(&[(s * 18., y + 2.), (s * 40., y), (s * 66., y - 6.)]), &[2.2, 4.0, 2.4]), c, a);
                    }
                }
            }
            (FacePaint::Augenband, false) => {
                l.fill(&edges(&[&wv(&[(-88., -16.), (-40., -19.), (0., -14.), (40., -19.), (88., -16.)]), &wv(&[(88., 14.), (40., 20.), (0., 14.), (-40., 20.), (-88., 14.)])]), c, 0.85);
            }
            (FacePaint::Haelfte, false) => {
                l.fill(&edges(&[&wv(&[(0., -110.), (2., -40.), (-3., 0.), (3., 50.), (0., 112.)]), &[(90., 112.), (100., 0.), (90., -110.)]]), c, 0.72);
            }
            (FacePaint::Traenen, false) => {
                for s in [-1.0f32, 1.0] {
                    l.soft(w(s * 31., 0.).0, 2., 24., 17., c, 0.9);
                    l.fill(&taper(&wv(&[(s * 26., 8.), (s * 27., 34.), (s * 25., 60.)]), &[3.2, 2.4, 0.3]), c, a);
                    l.fill(&taper(&wv(&[(s * 37., 8.), (s * 39., 28.), (s * 38., 44.)]), &[2.8, 2.0, 0.3]), c, a);
                }
            }
            (FacePaint::Schminke, false) => {
                for s in [-1.0f32, 1.0] {
                    let k = w(s * 35., -8.);
                    l.soft(k.0, k.1, 25., 13., c, 0.85);
                    l.fill(&taper(&wv(&[(s * 40., 3.), (s * 52., -3.), (s * 62., -12.)]), &[2.0, 1.8, 0.0]), C(0.05, 0.03, 0.05), 0.9);
                }
            }
            (FacePaint::Runen, true) => {
                for (i, k) in [(0., -52.), (-48., 30.), (48., 30.), (-34., -54.), (34., -54.)].into_iter().enumerate() {
                    rune(l, w(k.0, k.1), if i == 0 { 11. } else { 8. }, i, c.light(0.15), true);
                }
            }
            (FacePaint::Sonne, true) => {
                let k = w(0., -48.);
                l.fill(&oval(k.0, k.1, 6., 6.), c, 0.95);
                for i in 0..8 {
                    let t = i as f32 * std::f32::consts::FRAC_PI_4;
                    let q = |r: f32| (k.0 + t.sin() * r, k.1 - t.cos() * r);
                    l.fill(&taper(&[q(9.), q(17.)], &[1.8, 0.2]), c, 0.95);
                }
            }
            (FacePaint::Stamm, true) => {
                for s in [-1.0f32, 1.0] {
                    for v in [&[(16., -70.), (30., -52.), (52., -40.), (72., -44.)][..], &[(46., 14.), (56., 34.), (44., 58.), (34., 82.)][..], &[(60., 6.), (66., 26.), (58., 46.)][..]] {
                        let q: Vec<P> = v.iter().map(|p| w(s * p.0, p.1)).collect();
                        l.fill(&taper(&q, &[0.3, 3.4, 2.6, 0.2]), c, 0.85);
                    }
                }
                l.fill(&taper(&wv(&[(0., 76.), (0., 88.), (0., 100.)]), &[2.4, 3.2, 1.0]), c, 0.85);
            }
            (FacePaint::Punkte, true) => {
                let mut b = Pb::new();
                for i in 0..9 {
                    let t = i as f32 / 8. * 2. - 1.;
                    let k = w(t * 50., -46. + t * t * 10.);
                    b.oval(k.0, k.1, 2.6, 2.6);
                    let k = w(t.signum() * (24. + t.abs() * 34.), 20. + t.abs() * 4.);
                    b.oval(k.0, k.1, 2.4, 2.4);
                }
                l.fill(&b.done(), c, 0.9);
            }
            _ => {}
        }
    }

    fn eye_glow(&self, cv: &mut Cv) {
        if self.a.eye_style != EyeStyle::Leuchtend || self.a.headgear == Headgear::Vollhelm {
            return;
        }
        let c = C::from(self.a.eye_color);
        for s in [-1.0f32, 1.0] {
            let k = match self.a.race {
                Race::Skelett => w(s * 34., 1.),
                Race::Echse | Race::Drachenblut => (s * 40. - 3., -20.),
                _ => { let e = self.eye_geo(); w(s * e.0, e.1 - 1.0) }
            };
            cv.glow(k.0, k.1, 34., 26., c, 0.55);
            cv.glow(k.0, k.1, 13., 9., c.light(0.4), 0.9);
            cv.glow(k.0, k.1, 6., 5., C(1., 1., 1.), 0.9);
        }
    }
    fn eyepatch(&self, cv: &mut Cv) {
        // „links“ aus Sicht der Figur ist im Bild rechts
        let s = match self.a.eye_style {
            EyeStyle::KlappeLinks => 1.0,
            EyeStyle::KlappeRechts => -1.0,
            _ => return,
        };
        let c = C(0.13, 0.10, 0.09);
        let p = |x: f32, y: f32| w(s * x, y);
        cv.plain(&taper(&[p(-74., -52.), p(-10., -34.), p(30., -14.), p(76., 10.)], &[2.6]), c, Mat::leather(2.0).ao(0.3));
        cv.part(&blob(&[p(10., -12.), p(31., -20.), p(53., -10.), p(48., 14.), p(31., 24.), p(14., 12.)]), c.mul(1.4), Mat::leather(9.0), |l| {
            l.stroke(&line(&[p(14., -8.), p(31., -14.), p(48., -6.)]), 1.2, C(0.6, 0.5, 0.4), 0.5);
        });
    }

    fn skull_head(&self, cv: &mut Cv) {
        let c = self.q.skin;
        let d = C(0.045, 0.03, 0.035);
        let open = matches!(self.a.mouth, Mouth::Schrei | Mouth::Grinsen);
        let drop = if open { 10.0 } else { 0.0 };
        // Unterkiefer
        let jaw = blob(&sym(-2.0, &[(0., 62. + drop), (40., 58. + drop), (54., 36. + drop * 0.4), (52., 64. + drop), (36., 90. + drop), (18., 100. + drop), (0., 102. + drop)]));
        cv.part(&jaw, c.mul(0.92), Mat::bone(16.), |l| {
            l.fill(&edges(&[&[(-34., 60. + drop), (0., 66. + drop), (32., 60. + drop)], &[(28., 76. + drop), (-2., 81. + drop), (-31., 76. + drop)]]), C(0.80, 0.74, 0.58), 1.0);
            for i in -4..5 {
                let x = i as f32 * 7.2 - 2.;
                l.stroke(&line(&[(x, 62. + drop), (x * 0.96, 79. + drop)]), 1.7, d, 0.85);
            }
        });
        let path = blob(&sym(0.0, &[(0., -101.), (42., -95.), (68., -66.), (75., -24.), (68., 6.), (62., 26.), (46., 38.), (36., 60.), (18., 66.), (0., 67.)]));
        cv.part(&path, c, Mat::bone(34.).ao(0.7), |l| {
            for s in [-1.0f32, 1.0] {
                let p = |x: f32, y: f32| w(s * x, y);
                l.soft(p(56., 36.).0, 36., 15., 13., d, 0.9);
                l.soft(p(68., -20.).0, -20., 14., 24., c.dark(0.7), 0.6);
                let so = blob(&[p(12., 6.), p(16., -12.), p(34., -19.), p(52., -12.), p(54., 8.), p(42., 20.), p(22., 19.)]);
                l.stroke(&so, 5.0, c.light(0.4), 0.45);
                l.fill(&so, d, 1.0);
                l.soft(p(34., 12.).0, 14., 18., 9., C(0.25, 0.16, 0.12), 0.6);
                l.fold(&[p(56., 14.), p(48., 26.), p(34., 32.)], 5., 1.2);
                l.fold(&[p(10., -22.), p(30., -29.), p(54., -20.)], 4.5, 0.9);
            }
            l.fill(&edges(&[&[(-5., 18.), (-13., 38.), (-9., 42.)], &[(-5., 38.), (-2., 42.)], &[(4., 41.), (7., 36.), (-1., 18.)]]), d, 1.0);
            // Zähne oben
            l.fill(&edges(&[&[(-34., 50.), (-2., 54.), (31., 50.)], &[(29., 64.), (-2., 69.), (-32., 64.)]]), C(0.84, 0.78, 0.62), 0.95);
            for i in -4..5 {
                let x = i as f32 * 7.2 - 2.;
                l.stroke(&line(&[(x, 51.), (x * 1.02, 68.)]), 1.7, d, 0.85);
            }
            l.stroke(&line(&[(-36., 65.), (-2., 68.5), (33., 65.)]), 2.2, d, 0.9);
            // Risse
            for v in [[(30., -92.), (22., -70.), (32., -56.), (24., -40.)], [(-52., -66.), (-44., -52.), (-48., -42.), (-40., -32.)]] {
                l.stroke(&line(&v), 2.0, d, 0.75);
                l.stroke(&line(&v.map(|p| (p.0 - 1.8, p.1))), 1.0, c.light(0.6), 0.5);
            }
            l.stroke(&line(&[(22., -70.), (12., -62.), (14., -52.)]), 1.4, d, 0.7);
            self.paint_marks(l, false);
            self.paint_marks(l, true);
        });
        self.tusks(cv);
    }

    fn reptile_head(&self, cv: &mut Cv) {
        let c = self.q.skin;
        let dragon = self.a.race == Race::Drachenblut;
        let belly = c.mix(C(0.85, 0.78, 0.55), 0.45);
        let dk = c.dark(0.8);
        let m = self.skin_mat(26.0);
        let off = -5.0;
        // Schädel
        let path = blob(&sym(0.0, &[(0., -92.), (38., -88.), (60., -62.), (72., -26.), (72., 14.), (62., 50.), (44., 84.), (0., 100.)]));
        cv.part(&path, c, m.ao(0.7), |l| {
            for s in [-1.0f32, 1.0] {
                l.soft(s * 42., 26., 26., 26., belly, 0.4);
                l.soft(s * 40. - 3., -18., 26., 18., dk, 0.8);
                l.fold(&[(s * 74., 20.), (s * 58., 40.), (s * 50., 66.)], 7., 1.0);
            }
            l.soft(-14., -62., 34., 22., c.light(0.5), 0.4);
            self.paint_marks(l, false);
        });
        // Unterkiefer
        let open = matches!(self.a.mouth, Mouth::Schrei | Mouth::Grinsen);
        let dy = if open { 13. } else { 0. };
        cv.part(&blob(&sym(off, &[(0., 62.), (44., 56.), (49., 68. + dy * 0.6), (38., 90. + dy), (18., 103. + dy), (0., 106. + dy)])), belly.mul(0.9), m, |l| {
            if open {
                l.fill(&oval(off, 74., 42., 14.), C(0.25, 0.04, 0.05), 1.0);
                l.soft(off, 80., 26., 9., C(0.75, 0.25, 0.25), 0.9);
            }
        });
        if open {
            for i in -3..4 {
                let x = off + i as f32 * 11.;
                cv.plain(&taper(&[(x, 88. - (i as f32).abs() * 2.), (x, 76. - (i as f32).abs() * 2.)], &[3.4, 0.0]), C(0.88, 0.82, 0.68), Mat::bone(2.).line(0.6));
            }
        }
        // Schnauze ragt nach vorn
        let sn = blob(&sym(off, &[(0., -14.), (20., -8.), (30., 14.), (45., 38.), (49., 60.), (38., 73.), (18., 75.), (0., 72.)]));
        cv.part(&sn, c, m.ao(0.65), |l| {
            l.soft(off - 8., 24., 15., 34., c.light(0.55), 0.45);
            l.soft(off, 70., 50., 14., belly, 0.75);
            for s in [-1.0f32, 1.0] {
                l.fill(&taper(&[(off + s * 9., 38.), (off + s * 15., 33.), (off + s * 21., 38.)], &[1.2, 4.0, 1.2]), C(0.05, 0.03, 0.03), 0.95);
                l.stroke(&line(&[(off + s * 7., 34.), (off + s * 15., 27.), (off + s * 24., 34.)]), 2.2, c.light(0.5), 0.5);
                l.fold(&[(off + s * 12., 0.), (off + s * 20., 16.), (off + s * 32., 34.)], 5., 0.8);
            }
            l.stroke(&line(&[(off - 48., 62.), (off - 34., 70.), (off, 67.), (off + 34., 70.), (off + 48., 62.)]), 3.0, C(0.06, 0.03, 0.03), 0.85);
        });
        for s in [-1.0f32, 1.0] {
            for (x, ln) in [(12., 8.), (23., 13.), (34., 9.)] {
                cv.plain(&taper(&[(off + s * x, 69.), (off + s * x, 69. + ln)], &[3.2, 0.0]), C(0.9, 0.85, 0.7), Mat::bone(2.).line(0.6).ao(0.3));
            }
        }
        // Augen unter schweren Brauenwülsten
        let ic = C::from(self.a.eye_color);
        for s in [-1.0f32, 1.0] {
            let k = |x: f32, y: f32| (s * x - 3.0, y);
            let eye = blob(&[k(24., -13.), k(33., -27.), k(48., -28.), k(57., -18.), k(48., -9.), k(34., -8.)]);
            let closed = self.a.eye_style == EyeStyle::Geschlossen;
            cv.part(&eye, if closed { c.mul(0.8) } else if self.a.eye_style == EyeStyle::Schwarz { C(0.05, 0.05, 0.06) } else if self.a.eye_style == EyeStyle::Blind { C(0.75, 0.8, 0.78) } else { ic }, Mat::metal(9.).line(2.2), |l| {
                if !closed && !matches!(self.a.eye_style, EyeStyle::Schwarz | EyeStyle::Blind) {
                    let q = k(41., -18.);
                    l.soft(q.0, q.1 + 6., 14., 9., ic.light(0.5), 0.7);
                    if self.a.eye_style == EyeStyle::Normal { l.fill(&oval(q.0, q.1, 5., 5.), C(0.02, 0.02, 0.02), 1.0); } else { l.fill(&taper(&[(q.0, q.1 - 12.), q, (q.0, q.1 + 12.)], &[0.2, 3.0, 0.2]), C(0.02, 0.02, 0.02), 1.0); }
                }
            });
            if !closed {
                let q = k(41., -18.);
                cv.flat(&oval(q.0 - 4., q.1 - 4., 2.4, 2.0), C(1., 1., 1.), 0.85);
            }
            let brow = taper(&[k(13., -14.), k(28., -31.), k(48., -36.), k(70., -22.)], &[3., 7., 7.5, 2.]);
            cv.plain(&brow, c.mul(0.9), self.skin_mat(5.));
        }
        // Kamm oder Stacheln
        if self.a.hair == Hair::Glatze {
            if dragon {
                for i in 0..4 {
                    let y = -78. + i as f32 * 16.;
                    let z = 9. - i as f32;
                    cv.plain(&blob(&[(-2., y - z * 1.6), (z, y), (-2., y + z), (-4. - z, y)]), c.mul(0.72), Mat::bone(4.));
                }
            } else {
                for i in 0..7 {
                    let t = i as f32 / 6. * 2. - 1.;
                    let (a, b) = ((t * 40., -86. + t * t * 12.), (t * 62., -122. + t * t * 34. - if i % 2 == 0 { 8. } else { 0. }));
                    cv.plain(&taper(&[a, lp(a, b, 0.5), b], &[9., 6., 0.0]), c.mix(self.q.c2, 0.35).mul(0.9), Mat::skin(5.));
                }
            }
        }
    }

    // ------------------------------------------------------------ Hörner

    /// Hörner; `back` zeichnet nur die hinter dem Kopf liegenden Teile.
    pub fn horns(&self, cv: &mut Cv, back: bool) {
        let c = self.q.horn;
        let ring = |cv: &mut Cv, p: &[P], w: &[f32]| {
            cv.part(&taper(p, w), c, Mat::bone(w[0] * 0.7).ao(0.55), |l| {
                let n = p.len() * 4;
                for i in 1..n {
                    let t = i as f32 / n as f32;
                    let (k, e) = (along(p, t), along(p, (t + 0.03).min(1.0)));
                    let (dx, dy) = (e.0 - k.0, e.1 - k.1);
                    let d = (dx * dx + dy * dy).sqrt().max(0.01);
                    let hw = w[0] * 1.1;
                    let q = [(k.0 - dy / d * hw, k.1 + dx / d * hw), (k.0 + dx / d * hw * 0.3, k.1 + dy / d * hw * 0.3), (k.0 + dy / d * hw, k.1 - dx / d * hw)];
                    l.stroke(&line(&q), 1.6, c.dark(0.75), 0.5 * (1.0 - t * 0.7));
                }
                l.stroke(&line(p), w[0] * 0.25, c.light(0.5), 0.3);
            });
        };
        let kind = self.a.horns;
        let behind = matches!(kind, Horns::Kranz);
        if behind != back {
            return;
        }
        if kind == Horns::Einhorn {
            ring(cv, &[(-7., -66.), (-9., -104.), (-12., -150.)], &[10., 6.5, 0.4]);
            return;
        }
        for s in [-1.0f32, 1.0] {
            let v = |q: &[P]| -> Vec<P> { q.iter().map(|p| (s * p.0, p.1)).collect() };
            match kind {
                Horns::Keine | Horns::Einhorn => {}
                Horns::Kurz => ring(cv, &v(&[(40., -76.), (49., -96.), (52., -118.)]), &[10., 7., 0.4]),
                Horns::Teufel => ring(cv, &v(&[(36., -76.), (56., -98.), (64., -126.), (54., -156.)]), &[11., 9.5, 6., 0.3]),
                Horns::Geschwungen => ring(cv, &v(&[(38., -76.), (62., -100.), (92., -112.), (116., -140.), (118., -178.)]), &[12.5, 11.5, 9., 5.5, 0.3]),
                Horns::Widder => ring(cv, &v(&[(42., -74.), (74., -98.), (106., -78.), (112., -34.), (92., 2.), (68., -8.), (72., -34.)]), &[16., 16., 14., 11.5, 8.5, 5., 0.5]),
                Horns::Kranz => {
                    for (a, b, wd) in [((30., -80.), (52., -142.), 10.), ((54., -62.), (96., -112.), 10.), ((66., -32.), (112., -56.), 8.), ((64., 6.), (100., 2.), 6.)] {
                        let k = lp(a, b, 0.5);
                        ring(cv, &v(&[a, (k.0 + 6., k.1 + 4.), b]), &[wd, wd * 0.7, 0.3]);
                    }
                }
                Horns::Geweih | Horns::Zweige => {
                    let tw = kind == Horns::Zweige;
                    let main = v(&[(36., -78.), (56., -108.), (88., -132.), (104., -168.), (98., -206.)]);
                    let tw0 = if tw { 5.5 } else { 7.5 };
                    let mut b = Pb::new();
                    b.taper(&main, &[tw0, tw0, tw0 * 0.8, tw0 * 0.6, 0.5]);
                    for (a, m, e) in [((60., -111.), (56., -130.), (44., -148.)), ((86., -130.), (112., -138.), (134., -160.)), ((101., -160.), (84., -178.), (70., -204.)), ((104., -172.), (122., -190.), (128., -214.))] {
                        b.taper(&v(&[a, m, e]), &[tw0 * 0.7, tw0 * 0.55, 0.4]);
                    }
                    cv.part(&b.done(), c, if tw { Mat::wood(4.) } else { Mat::bone(4.) }, |l| l.stroke(&line(&main), 1.4, c.light(0.4), 0.4));
                    if tw {
                        for (i, k) in [(44., -148.), (134., -160.), (70., -204.), (128., -214.), (98., -206.), (80., -124.), (58., -118.), (112., -140.)].into_iter().enumerate() {
                            let a = i as f32 * 1.9;
                            let e = (k.0 + a.sin() * 20., k.1 - 6. + a.cos() * 16.);
                            cv.plain(&taper(&v(&[k, lp(k, e, 0.5), e]), &[1., 7., 0.0]), C(0.36, 0.5, 0.2).mix(C(0.6, 0.5, 0.15), (i % 3) as f32 * 0.25), Mat::cloth(4.).line(0.8));
                        }
                    }
                }
            }
        }
    }
}
