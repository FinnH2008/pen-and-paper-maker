//! Körper, Kleidung und Rüstung.

use crate::appearance::*;
use crate::beast::BRASS;
use crate::canvas::*;
use crate::rig::*;

#[derive(Clone, Copy, PartialEq)]
enum Top { Cloth, Wrap, Vest, Leather, Studded, Chain, Scale, Plate, Harness, Bodice, Doublet, Leaves, Rags }
#[derive(Clone, Copy, PartialEq)]
enum Sleeve { Bare, Short, Tight, Rolled, Wide, Puff, Leather, Chain, Plate }
#[derive(Clone, Copy, PartialEq)]
enum Skirt { Hem(f32), Long, Dress, Coat, Strips, Faulds, Fur, Leaves, Tabard, Rags, Motley }
#[derive(Clone, Copy, PartialEq)]
enum Pants { Bare, Cloth, Loose, Leather, Plate }
#[derive(Clone, Copy, PartialEq)]
enum Collar { None, Round, Open, Stand, High, Stole, Ruff, Mantle, Gorget }

pub struct Spec {
    top: Top,
    sleeve: Sleeve,
    skirt: Skirt,
    pants: Pants,
    collar: Collar,
    pub boots: Boots,
    pub gloves: Gloves,
    pub shoulders: Shoulders,
    c_top: C,
    c_sleeve: C,
    c_skirt: C,
    c_pants: C,
    trim: Option<C>,
}

pub fn spec(a: &Appearance, q: &Pal) -> Spec {
    use Outfit as O;
    let base = Spec {
        top: Top::Cloth, sleeve: Sleeve::Tight, skirt: Skirt::Hem(0.7), pants: Pants::Cloth, collar: Collar::Round,
        boots: Boots::Stiefel, gloves: Gloves::Keine, shoulders: Shoulders::Keine,
        c_top: q.c1, c_sleeve: q.c1, c_skirt: q.c1, c_pants: q.leather.desat(0.4).mul(0.85), trim: None,
    };
    let linen = C(0.66, 0.60, 0.48);
    let mut s = match a.outfit {
        O::Tunika => Spec { trim: Some(q.c2), ..base },
        O::Lumpen => Spec { top: Top::Rags, sleeve: Sleeve::Short, skirt: Skirt::Rags, collar: Collar::Open, boots: Boots::Barfuss, c_pants: q.c2.desat(0.4), ..base },
        O::Bauer => Spec { top: Top::Vest, sleeve: Sleeve::Rolled, skirt: Skirt::Hem(0.32), collar: Collar::Open, c_sleeve: q.c1, c_top: q.c2, c_skirt: q.c1, ..base },
        O::Reise => Spec { top: Top::Vest, sleeve: Sleeve::Tight, skirt: Skirt::Coat, collar: Collar::High, c_sleeve: q.c1, c_top: q.leather, c_skirt: q.c2, gloves: Gloves::Leder, boots: Boots::HoheStiefel, ..base },
        O::Hemd => Spec { top: Top::Vest, sleeve: Sleeve::Rolled, skirt: Skirt::Hem(0.25), collar: Collar::Open, c_top: q.c2, ..base },
        O::Kleid => Spec { top: Top::Bodice, sleeve: Sleeve::Wide, skirt: Skirt::Dress, collar: Collar::Open, c_top: q.c1.mul(0.85), trim: Some(q.c2), ..base },
        O::Adel => Spec { top: Top::Doublet, sleeve: Sleeve::Puff, skirt: Skirt::Hem(0.45), collar: Collar::Ruff, trim: Some(q.c2), c_pants: q.c1.mul(0.55), boots: Boots::HoheStiefel, ..base },
        O::Gaukler => Spec { top: Top::Doublet, sleeve: Sleeve::Puff, skirt: Skirt::Motley, collar: Collar::Stand, trim: Some(q.c2), c_sleeve: q.c2, c_pants: q.c1.mul(0.7), boots: Boots::HoheStiefel, ..base },
        O::Robe => Spec { top: Top::Wrap, sleeve: Sleeve::Wide, skirt: Skirt::Long, collar: Collar::None, ..base },
        O::Magierrobe => Spec { sleeve: Sleeve::Wide, skirt: Skirt::Long, collar: Collar::Mantle, trim: Some(q.c2), ..base },
        O::Priester => Spec { sleeve: Sleeve::Wide, skirt: Skirt::Long, collar: Collar::Stole, trim: Some(q.c2), ..base },
        O::Hexer => Spec { top: Top::Doublet, sleeve: Sleeve::Tight, skirt: Skirt::Coat, collar: Collar::High, trim: Some(q.c2), c_pants: q.c1.mul(0.8), c_skirt: q.c1, gloves: Gloves::Leder, boots: Boots::HoheStiefel, ..base },
        O::Druide => Spec { top: Top::Leaves, sleeve: Sleeve::Rolled, skirt: Skirt::Leaves, collar: Collar::None, c_sleeve: linen.mix(q.c2, 0.3), c_pants: q.c2, gloves: Gloves::Bandagen, ..base },
        O::Moench => Spec { top: Top::Wrap, sleeve: Sleeve::Bare, skirt: Skirt::Hem(0.55), pants: Pants::Loose, collar: Collar::None, c_pants: q.c2, boots: Boots::Sandalen, gloves: Gloves::Bandagen, ..base },
        O::Fell => Spec { top: Top::Harness, sleeve: Sleeve::Bare, skirt: Skirt::Fur, pants: Pants::Leather, collar: Collar::None, c_pants: q.c2.mul(0.8), boots: Boots::Fellstiefel, gloves: Gloves::Armschienen, shoulders: Shoulders::Fell, ..base },
        O::Leder => Spec { top: Top::Leather, sleeve: Sleeve::Tight, skirt: Skirt::Strips, collar: Collar::High, c_top: q.leather, c_skirt: q.leather, c_pants: q.c2.mul(0.7), gloves: Gloves::Armschienen, shoulders: Shoulders::Leder, ..base },
        O::Nietenleder => Spec { top: Top::Studded, sleeve: Sleeve::Leather, skirt: Skirt::Strips, collar: Collar::High, c_top: q.leather, c_sleeve: q.c1, c_skirt: q.leather, c_pants: q.c1.mul(0.8), gloves: Gloves::Leder, shoulders: Shoulders::Leder, boots: Boots::HoheStiefel, ..base },
        O::Schatten => Spec { top: Top::Wrap, sleeve: Sleeve::Leather, skirt: Skirt::Tabard, collar: Collar::High, c_skirt: q.c2, c_pants: q.c1.mul(0.8), gloves: Gloves::Armschienen, shoulders: Shoulders::Leder, boots: Boots::HoheStiefel, ..base },
        O::Kette => Spec { top: Top::Chain, sleeve: Sleeve::Chain, skirt: Skirt::Tabard, collar: Collar::Gorget, trim: Some(q.c2), gloves: Gloves::Leder, ..base },
        O::Schuppe => Spec { top: Top::Scale, sleeve: Sleeve::Tight, skirt: Skirt::Strips, collar: Collar::High, c_skirt: q.leather, gloves: Gloves::Armschienen, shoulders: Shoulders::Leder, ..base },
        O::Brustpanzer => Spec { top: Top::Plate, sleeve: Sleeve::Tight, skirt: Skirt::Strips, collar: Collar::High, c_skirt: q.leather, gloves: Gloves::Armschienen, shoulders: Shoulders::Platte, boots: Boots::HoheStiefel, ..base },
        O::Platte => Spec { top: Top::Plate, sleeve: Sleeve::Plate, skirt: Skirt::Faulds, pants: Pants::Plate, collar: Collar::Gorget, gloves: Gloves::Platte, shoulders: Shoulders::Platte, boots: Boots::Plattenstiefel, ..base },
        O::Prunk => Spec { top: Top::Plate, sleeve: Sleeve::Plate, skirt: Skirt::Tabard, pants: Pants::Plate, collar: Collar::Gorget, trim: Some(q.trim), c_skirt: q.c2, gloves: Gloves::Platte, shoulders: Shoulders::Platte, boots: Boots::Plattenstiefel, ..base },
        O::Dunkel => Spec { top: Top::Plate, sleeve: Sleeve::Plate, skirt: Skirt::Coat, pants: Pants::Plate, collar: Collar::Gorget, c_skirt: q.c1, gloves: Gloves::Platte, shoulders: Shoulders::Stacheln, boots: Boots::Plattenstiefel, ..base },
    };
    if a.shoulders != Shoulders::Passend {
        s.shoulders = a.shoulders;
    }
    if a.gloves != Gloves::Passend {
        s.gloves = a.gloves;
    }
    if a.boots != Boots::Passend {
        s.boots = a.boots;
    }
    s
}

pub struct Ctx<'a> {
    pub a: &'a Appearance,
    pub r: &'a Rig,
    pub q: &'a Pal,
    pub s: &'a Spec,
}

impl Ctx<'_> {
    fn bony(&self) -> bool {
        self.a.race == Race::Skelett
    }
    pub fn skin_mat(&self, round: f32) -> Mat {
        let m = if self.bony() { Mat::bone(round) } else if self.a.race == Race::Uhrwerk { Mat::wood(round) } else { Mat::skin(round) };
        match self.a.skin_detail {
            SkinDetail::Schuppen => m.tex(Tex::Scale(9.0)),
            SkinDetail::Fell => m.tex(Tex::Fur),
            SkinDetail::Federn => m.tex(Tex::Scale(15.0)),
            SkinDetail::Rinde => Mat::wood(round).tex(Tex::Fur),
            _ => m,
        }
    }
    fn wear_marks(&self, l: &mut Layer, c: P, r: P, n: usize, seed: u64) {
        // Kratzer und Flecken nach Abnutzung
        let mut g = Rng::new(seed);
        let n = (n as f32 * self.a.wear) as usize;
        let mut b = Pb::new();
        let mut d = Pb::new();
        for i in 0..n {
            let p = (c.0 + g.s() * r.0, c.1 + g.s() * r.1);
            let e = (p.0 + g.s() * 14.0, p.1 + g.r(4.0, 16.0));
            if i % 2 == 0 { &mut b } else { &mut d }.taper(&[p, lp(p, e, 0.5), e], &[0.0, 0.8, 0.0]);
        }
        if n > 1 {
            l.fill(&b.done(), C(1., 0.96, 0.9), 0.35);
            l.fill(&d.done(), C(0., 0., 0.02), 0.4);
        }
        for _ in 0..n / 3 {
            l.soft(c.0 + g.s() * r.0, c.1 + g.s() * r.1, g.r(6., 18.), g.r(5., 14.), C(0.2, 0.12, 0.07), 0.35);
        }
    }

    // ------------------------------------------------------------ Beine

    pub fn legs(&self, cv: &mut Cv) {
        for l in &self.r.legs {
            self.leg(cv, l);
        }
    }
    fn leg(&self, cv: &mut Cv, g: &Leg) {
        let (r, q, s) = (self.r, self.q, self.s);
        let (u, m) = (r.u, r.mu);
        let th = (0.27 * m.powf(0.8)).min(r.hip * 0.62) * u;
        let widths = [th, th * 0.93, 0.165 * m * u, 0.175 * m * u, 0.095 * m.powf(0.6) * u];
        let mid1 = lp(g.hip, g.knee, 0.5);
        let mid2 = lp(g.knee, g.ankle, 0.42);
        let c = [g.hip, (mid1.0 + g.s * 0.02 * u, mid1.1), g.knee, (mid2.0 + g.s * 0.02 * u, mid2.1), g.ankle];
        let wide = |f: f32, o: f32| widths.map(|w| w * f + o);
        let bare = s.pants == Pants::Bare || (matches!(s.boots, Boots::Barfuss | Boots::Sandalen) && s.pants != Pants::Loose);
        if bare || s.boots == Boots::Barfuss {
            self.foot(cv, g);
            self.bare_limb(cv, &c, &widths, 0.12, None);
        }
        match s.pants {
            Pants::Bare => {}
            Pants::Loose => {
                let w = [th * 1.05, th * 1.15, 0.27 * m * u, 0.25 * m * u, 0.13 * u];
                let p = limb(&c, &w);
                cv.part(&p, s.c_pants, Mat::cloth(0.15 * u), |l| {
                    for i in 0..5 {
                        let t = i as f32 / 5.0;
                        let k = along(&c, 0.45 + t * 0.5);
                        l.fold(&[(k.0 - 0.2 * u, k.1 - 0.05 * u), (k.0, k.1 + 0.05 * u), (k.0 + 0.2 * u, k.1 - 0.02 * u)], 0.05 * u, 0.9);
                    }
                });
            }
            p => {
                let (col, mat) = match p {
                    Pants::Leather => (s.c_pants, Mat::leather(0.13 * u)),
                    Pants::Plate => (q.metal.mul(0.45), Mat::cloth(0.13 * u).tex(Tex::Chain)),
                    _ => (s.c_pants, Mat::cloth(0.13 * u)),
                };
                let end = if bare { 0.78 } else { 1.0 };
                let cc: Vec<P> = (0..5).map(|i| along(&c, i as f32 / 4.0 * end)).collect();
                cv.part(&limb(&cc, &wide(1.05, 1.0)), col, mat, |l| {
                    let k = g.knee;
                    let w = widths[2];
                    for (dy, t) in [(-0.12, 0.9), (0.02, 1.0), (0.12, 0.8)] {
                        l.fold(&[(k.0 - w, k.1 + dy * u), (k.0 - g.s * 0.1 * w, k.1 + (dy + 0.05) * u), (k.0 + w, k.1 + (dy - 0.03) * u)], 0.035 * u, t);
                    }
                    let h = g.hip;
                    l.fold(&[(h.0 - g.s * th, h.1 + 0.25 * u), (h.0, h.1 + 0.4 * u), (h.0 + g.s * th, h.1 + 0.42 * u)], 0.05 * u, 0.8);
                    l.soft(h.0 - g.s * th * 0.9, h.1 + 0.4 * u, 0.16 * u, 0.7 * u, C(0., 0., 0.03), 0.5);
                });
            }
        }
        self.boot(cv, g, &c, &widths);
        if s.pants == Pants::Plate {
            self.plate_leg(cv, g, &widths);
        }
    }

    /// Nackte Gliedmaße oder Knochen.
    fn bare_limb(&self, cv: &mut Cv, c: &[P], w: &[f32], round: f32, seam: Option<(P, P)>) {
        let u = self.r.u;
        if self.bony() {
            let half = c.len() / 2;
            for (seg, double) in [(&c[..=half], false), (&c[half..], true)] {
                let (a, b) = (seg[0], seg[seg.len() - 1]);
                let d = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1.0);
                let n = (-(b.1 - a.1) / d, (b.0 - a.0) / d);
                let offs: &[f32] = if double { &[-0.045, 0.045] } else { &[0.0] };
                let mut pb = Pb::new();
                for o in offs {
                    let bow = o * 0.7 * u;
                    let e = |t: f32, k: f32| {
                        let p = lp(a, b, t);
                        (p.0 + n.0 * (o * u + bow * k), p.1 + n.1 * (o * u + bow * k))
                    };
                    pb.taper(&[e(0., 0.), e(0.12, 0.3), e(0.5, 1.), e(0.88, 0.3), e(1., 0.)], &[0.062 * u, 0.04 * u, 0.03 * u, 0.04 * u, 0.058 * u]);
                }
                let k = 0.072 * u;
                pb.oval(a.0, a.1, k, k).oval(b.0, b.1, k * 0.95, k * 0.95);
                cv.plain(&pb.done(), self.q.skin, Mat::bone(0.05 * u));
            }
            return;
        }
        if self.a.race == Race::Uhrwerk {
            return self.clock_limb(cv, c, w);
        }
        let skin = self.q.skin;
        let mut mat = self.skin_mat(round * u);
        mat.fade = seam;
        cv.part(&limb(c, w), skin, mat, |l| {
            // Muskelandeutung
            let m = along(c, 0.28);
            l.soft(m.0 - 0.03 * u, m.1, w[0] * 0.55, w[0] * 1.6, skin.light(0.5), 0.25);
            for t in [0.5, 0.97] {
                let k = along(c, t);
                l.soft(k.0, k.1, w[2] * 1.2, w[2] * 0.7, C(0.5, 0.16, 0.12), 0.18);
            }
            let k = along(c, 0.5);
            l.fold(&[(k.0 - w[2] * 0.8, k.1 + 0.03 * u), (k.0, k.1 + 0.06 * u), (k.0 + w[2] * 0.8, k.1 + 0.02 * u)], 0.03 * u, 0.6);
            self.glow_veins(l, c, w[2]);
        });
    }
    fn glow_veins(&self, l: &mut Layer, c: &[P], w: f32) {
        if self.a.skin_detail == SkinDetail::Adern {
            let mut g = Rng::new(9);
            for _ in 0..3 {
                let o = g.s() * w * 0.6;
                let p: Vec<P> = (0..7).map(|i| along(c, i as f32 / 6.0)).map(|p| (p.0 + o + g.s() * w * 0.5, p.1)).collect();
                l.stroke(&line(&p), w * 0.28, self.q.magic, 0.3);
                l.stroke(&line(&p), w * 0.09, self.q.magic.light(0.6), 0.95);
            }
        }
    }

    fn foot(&self, cv: &mut Cv, g: &Leg) {
        let u = self.r.u;
        let (a, t) = (g.ankle, g.toe);
        let big = if self.a.race == Race::Halbling { 1.25 } else { 1.0 };
        let w = 0.15 * u * big;
        let skin = self.paw_col();
        let clawed = matches!(self.a.race, Race::Echse | Race::Drachenblut | Race::Katzenwesen | Race::Kraehenvolk | Race::Fuchsvolk);
        let p = edges(&[&[(a.0 - 0.09 * u, a.1 - 0.05 * u), (a.0 - 0.10 * u, a.1 + 0.05 * u), (t.0 - w, t.1 - 0.05 * u), (t.0 - w * 0.8, t.1 + 0.01 * u), (t.0, t.1 + 0.025 * u), (t.0 + w * 0.85, t.1 + 0.005 * u), (t.0 + w, t.1 - 0.06 * u), (a.0 + 0.11 * u, a.1 + 0.05 * u), (a.0 + 0.09 * u, a.1 - 0.05 * u)]]);
        cv.part(&p, skin, self.skin_mat(0.07 * u), |l| {
            for i in 0..4 {
                let x = t.0 + (i as f32 - 1.5) * w * 0.42;
                l.stroke(&line(&[(x, t.1 - 0.045 * u), (x + g.s * 0.005 * u, t.1 + 0.02 * u)]), 1.4, C(0.12, 0.05, 0.04), 0.65);
            }
        });
        if clawed {
            for i in 0..3 {
                let x = t.0 + (i as f32 - 1.0) * w * 0.75;
                cv.plain(&taper(&[(x, t.1 - 0.02 * u), (x + g.s * 2.0, t.1 + 0.035 * u)], &[0.026 * u, 0.0]), C(0.16, 0.14, 0.13), Mat::bone(3.0));
            }
        }
        if self.a.race == Race::Halbling {
            let gd: Vec<Vec<P>> = [-1.0f32, 1.0].iter().map(|s| vec![(t.0 + s * w * 0.6 - g.s * 0.05 * u, t.1 - 0.13 * u), (t.0 + s * w * 0.7, t.1 - 0.09 * u), (t.0 + s * w * 0.8, t.1 - 0.045 * u)]).collect();
            let c = C::from(self.a.hair_color);
            cv.strands(&Strands { guides: &gd, n: 9, w: 2.2, jitter: 4.0, seed: 3 }, None, c, Mat::hair(4.0).ao(0.2));
        }
    }

    fn boot(&self, cv: &mut Cv, g: &Leg, c: &[P], w: &[f32; 5]) {
        let u = self.r.u;
        let q = self.q;
        let (a, t) = (g.ankle, g.toe);
        let b = self.s.boots;
        if b == Boots::Sandalen {
            if self.s.pants == Pants::Loose {
                self.foot(cv, g);
            }
            let mut p = Pb::new();
            p.taper(&[(t.0 - 0.13 * u, t.1 - 0.06 * u), (t.0, t.1 - 0.085 * u), (t.0 + 0.13 * u, t.1 - 0.05 * u)], &[0.02 * u]);
            p.taper(&[(a.0 - 0.11 * u, a.1 + 0.03 * u), (a.0, a.1 + 0.06 * u), (a.0 + 0.12 * u, a.1 + 0.03 * u)], &[0.018 * u]);
            p.taper(&[(a.0, a.1 + 0.06 * u), (t.0, t.1 - 0.08 * u)], &[0.018 * u]);
            cv.plain(&p.done(), q.leather, Mat::leather(2.5));
            cv.plain(&taper(&[(t.0 - 0.13 * u, t.1 + 0.015 * u), (t.0, t.1 + 0.03 * u), (t.0 + 0.13 * u, t.1 + 0.015 * u)], &[0.015 * u]), q.leather.mul(0.6), Mat::leather(2.0));
            return;
        }
        if matches!(b, Boots::Barfuss | Boots::Passend) {
            return;
        }
        let plate = b == Boots::Plattenstiefel;
        let fur = b == Boots::Fellstiefel;
        let (col, mat) = if plate { (q.metal, Mat::metal(0.10 * u)) } else { (q.leather.mul(0.82), Mat::leather(0.10 * u)) };
        // Schaft
        let start = match b {
            Boots::HoheStiefel => 0.50,
            Boots::Plattenstiefel => 0.60,
            _ => 0.68,
        };
        let sp: Vec<P> = (0..4).map(|i| along(c, start + (1.0 - start) * i as f32 / 3.0)).collect();
        let wa = |x: f32| along(&w.map(|v| (v, 0.0)), x).0;
        let sw: Vec<f32> = (0..4).map(|i| wa(start + (1.0 - start) * i as f32 / 3.0) * 1.12 + if i == 0 { 0.035 * u } else { 0.015 * u }).collect();
        // Fuß
        let fw = 0.165 * u;
        let foot = edges(&[&[(a.0 - 0.13 * u, a.1 - 0.10 * u), (a.0 - 0.145 * u, a.1 + 0.03 * u), (t.0 - fw * 1.02, t.1 - 0.10 * u), (t.0 - fw, t.1 - 0.01 * u), (t.0 - fw * 0.6, t.1 + 0.045 * u), (t.0, t.1 + 0.055 * u), (t.0 + fw * 0.62, t.1 + 0.045 * u), (t.0 + fw * 1.05, t.1 - 0.015 * u), (t.0 + fw * 1.02, t.1 - 0.11 * u), (a.0 + 0.145 * u, a.1 + 0.02 * u), (a.0 + 0.13 * u, a.1 - 0.10 * u)]]);
        cv.part(&foot, col, mat, |l| {
            if plate {
                for i in 0..4 {
                    let k = lp(a, t, 0.25 + i as f32 * 0.2);
                    l.seam(&[(k.0 - fw, k.1 + 0.02 * u), (k.0, k.1 - 0.02 * u), (k.0 + fw, k.1 + 0.02 * u)], 1.8);
                }
            } else {
                l.fold(&[(a.0 - 0.12 * u, a.1 + 0.02 * u), (a.0, a.1 + 0.07 * u), (a.0 + 0.13 * u, a.1 + 0.02 * u)], 0.03 * u, 1.0);
                l.stroke(&line(&[(t.0 - fw * 1.1, t.1 - 0.015 * u), (t.0 - fw * 0.5, t.1 + 0.035 * u), (t.0 + fw * 0.5, t.1 + 0.035 * u), (t.0 + fw * 1.1, t.1 - 0.02 * u)]), 0.035 * u, C(0.05, 0.03, 0.03), 0.8);
                l.soft(t.0 - fw * 0.3, t.1 - 0.06 * u, fw * 0.6, 0.05 * u, C(1., 0.9, 0.75), 0.3);
            }
        });
        cv.part(&taper(&sp, &sw), col, mat, |l| {
            if plate {
                l.seam(&[sp[0], sp[1], sp[2], sp[3]], 1.6);
            } else {
                let k = sp[2];
                for d in [-0.06, 0.05] {
                    l.fold(&[(k.0 - 0.14 * u, k.1 + d * u), (k.0, k.1 + (d + 0.05) * u), (k.0 + 0.14 * u, k.1 + (d - 0.01) * u)], 0.035 * u, 1.0);
                }
                self.wear_marks(l, sp[1], (0.12 * u, 0.3 * u), 10, 5);
            }
        });
        // Stulpe
        let k = sp[0];
        let cw = sw[0] * 1.08;
        if fur {
            let gd: Vec<Vec<P>> = [-1.0f32, 0.0, 1.0].iter().map(|s| vec![(k.0 + s * cw, k.1 - 0.05 * u), (k.0 + s * cw * 1.15, k.1 + 0.06 * u), (k.0 + s * cw * 1.1, k.1 + 0.2 * u)]).collect();
            cv.strands(&Strands { guides: &gd, n: 16, w: 0.035 * u, jitter: 5.0, seed: 8 }, None, q.leather.mix(C(0.6, 0.55, 0.48), 0.5), Mat::hair(0.05 * u));
        } else if !plate {
            let hc = if b == Boots::HoheStiefel { 0.10 } else { 0.05 };
            cv.part(&taper(&[(k.0, k.1 - hc * 0.4 * u), (k.0, k.1 + hc * u)], &[cw * 1.04, cw]), col.mul(1.2), mat, |l| {
                l.stroke(&line(&[(k.0 - cw, k.1 + hc * 0.7 * u), (k.0 + cw, k.1 + hc * 0.7 * u)]), 1.0, C(0.8, 0.65, 0.45), 0.5);
            });
            let z = sp[2];
            cv.part(&taper(&[(z.0 - sw[2] * 1.03, z.1), (z.0, z.1 + 0.03 * u), (z.0 + sw[2] * 1.03, z.1)], &[0.026 * u]), col.mul(0.75), Mat::leather(3.0), |_| {});
            self.buckle(cv, (z.0 + g.s * 0.05 * u, z.1 + 0.025 * u), 0.05 * u, 0.0);
        }
    }
    fn buckle(&self, cv: &mut Cv, p: P, s: f32, deg: f32) {
        cv.at(p, deg, 1.0, 1.0, |cv| {
            let mut b = Pb::new();
            b.poly(&[(-s, -s * 0.8), (s, -s * 0.8), (s, s * 0.8), (-s, s * 0.8)]);
            b.poly(&[(-s * 0.55, -s * 0.4), (s * 0.55, -s * 0.4), (s * 0.55, s * 0.4), (-s * 0.55, s * 0.4)]);
            b.poly(&[(-s * 0.1, -s * 0.12), (s * 0.95, -s * 0.12), (s * 0.95, s * 0.12), (-s * 0.1, s * 0.12)]);
            cv.plain(&b.done(), self.q.trim, Mat::metal(s * 0.35).hole().line(0.6));
        });
    }

    fn plate_leg(&self, cv: &mut Cv, g: &Leg, w: &[f32; 5]) {
        let u = self.r.u;
        let q = self.q;
        let edge = self.s.trim.unwrap_or(q.metal.mul(1.25));
        // Oberschenkel, Schienbein, Kniebuckel
        let t0 = lp(g.hip, g.knee, 0.3);
        let t1 = lp(g.hip, g.knee, 0.92);
        cv.part(&taper(&[t0, lp(t0, t1, 0.5), t1], &[w[0] * 1.03, w[1] * 0.98, w[2] * 1.15]), q.metal, Mat::metal(0.15 * u), |l| {
            l.seam(&[(t0.0 - w[0], lerp(t0.1, t1.1, 0.3)), (t0.0, lerp(t0.1, t1.1, 0.36)), (t0.0 + w[0], lerp(t0.1, t1.1, 0.3))], 2.0);
            self.wear_marks(l, lp(t0, t1, 0.5), (w[0], 0.4 * u), 14, 21);
        });
        let s0 = lp(g.knee, g.ankle, 0.10);
        let s1 = lp(g.knee, g.ankle, 0.94);
        cv.part(&taper(&[s0, lp(s0, s1, 0.35), s1], &[w[2] * 1.1, w[3] * 1.18, w[4] * 1.45]), q.metal, Mat::metal(0.12 * u), |l| {
            l.stroke(&line(&[s0, lp(s0, s1, 0.5), s1]), 2.2, C(1., 1., 1.), 0.35);
            let m = [(s0.0 + 2.5, s0.1), (lerp(s0.0, s1.0, 0.5) + 2.5, lerp(s0.1, s1.1, 0.5)), (s1.0 + 2.5, s1.1)];
            l.stroke(&line(&m), 2.0, C(0., 0., 0.05), 0.4);
            self.wear_marks(l, lp(s0, s1, 0.5), (w[3], 0.4 * u), 12, 22);
        });
        let k = g.knee;
        let kw = w[2] * 1.28;
        let kp = blob(&[(k.0, k.1 - 0.2 * u), (k.0 + kw, k.1 - 0.08 * u), (k.0 + kw * 0.9, k.1 + 0.08 * u), (k.0, k.1 + 0.2 * u), (k.0 - kw * 0.9, k.1 + 0.08 * u), (k.0 - kw, k.1 - 0.08 * u)]);
        cv.part(&kp, q.metal.mul(1.08), Mat::metal(0.1 * u), |l| {
            l.stroke(&kp, 0.045 * u, edge, 1.0);
        });
        if self.a.outfit == Outfit::Dunkel {
            cv.plain(&taper(&[(k.0, k.1 + 0.02 * u), (k.0 + g.s * 0.08 * u, k.1 - 0.12 * u), (k.0 + g.s * 0.2 * u, k.1 - 0.24 * u)], &[0.06 * u, 0.035 * u, 0.0]), q.metal, Mat::metal(0.04 * u));
        }
    }

    // ------------------------------------------------------------ Rumpf

    fn torso_half(&self, g: f32) -> Vec<P> {
        let r = self.r;
        let b = r.belly;
        vec![
            (0.0, -0.10),
            (r.neck_w + g, -0.24),
            (r.sw * 0.55, -0.095 - g),
            (r.sw * 0.84 + g, -0.02),
            (r.sw * 0.98 + g, 0.14),
            (r.chest + 0.02 + g, 0.50),
            (lerp(r.chest, r.waist, 0.7) + g + b * 0.10, r.waist_y * 0.82),
            (r.waist + g + b * 0.04, r.waist_y),
            (r.hip * 0.96 + g, r.hip_y),
            (r.hip * 0.95 + g, r.hip_y + 0.12),
            (0.0, r.crotch_y + 0.08),
        ]
    }
    fn half(&self, h: &[P]) -> Vec<P> {
        let v: Vec<P> = h.iter().map(|p| (p.0 * self.r.u, self.r.sh_y + p.1 * self.r.u)).collect();
        sym(self.r.cx, &v)
    }

    pub fn torso(&self, cv: &mut Cv) {
        let (r, q, s) = (self.r, self.q, self.s);
        let u = r.u;
        let p = |x, y| r.p(x, y);
        // Hals
        self.neck(cv);
        let mut bh = self.torso_half(0.0);
        bh.splice(0..3, [(0.0, -0.64), (r.neck_w * 0.98, -0.62), (r.neck_w * 0.94, -0.36), (r.neck_w * 1.25, -0.17), (r.sw * 0.58, -0.06)]);
        let body = blob(&self.half(&bh));
        let bare = matches!(s.top, Top::Harness | Top::Wrap | Top::Rags | Top::Bodice) || s.collar == Collar::Open;
        if bare {
            self.bare_torso(cv, &body);
        }
        if !self.bony() || s.pants != Pants::Loose {
            // Hosenbund schließt die Lücke zwischen den Beinen
            let c = if s.pants == Pants::Plate { q.metal.mul(0.45) } else { s.c_pants };
            let h = [(0.0, r.waist_y + 0.02), (r.waist + 0.01, r.waist_y + 0.02), (r.hip * 1.0, r.hip_y), (r.hip * 0.98, r.hip_y + 0.16), (r.hip * 0.5, r.crotch_y + 0.10), (0.0, r.crotch_y + 0.03)];
            cv.plain(&blob(&self.half(&h)), c, Mat::cloth(0.16 * u));
        }
        let shirt = |cv: &mut Cv, col: C, neck: f32, depth: f32| {
            // Hemd mit Ausschnitt
            let mut h = self.torso_half(0.015);
            h[0] = (0.0, depth);
            h[1] = (neck, -0.17);
            let path = self.half(&h);
            cv.part(&blob(&path), col, Mat::cloth(0.20 * u), |l| self.torso_folds(l));
        };
        match s.top {
            Top::Cloth | Top::Leaves => shirt(cv, if s.top == Top::Leaves { s.c_sleeve } else { s.c_top }, r.neck_w + 0.02, if s.collar == Collar::Open { 0.3 } else { -0.05 }),
            Top::Vest => {
                let open = s.collar == Collar::Open;
                shirt(cv, s.c_sleeve, r.neck_w + 0.03, if open { 0.28 } else { -0.04 });
                for sd in [-1.0f32, 1.0] {
                    let g = 0.03;
                    let path = edges(&[
                        &[p(sd * (r.neck_w + 0.05), -0.16), p(sd * r.sw * 0.55, -0.09), p(sd * r.sw * 0.80, 0.0)],
                        &[p(sd * r.sw * 0.76, 0.25), p(sd * (r.chest + g), 0.52), p(sd * (lerp(r.chest, r.waist, 0.7) + g + r.belly * 0.1), r.waist_y * 0.82), p(sd * (r.waist + g + 0.02), r.waist_y), p(sd * (r.hip + g), r.hip_y + 0.05)],
                        &[p(sd * 0.05, r.hip_y + 0.16), p(sd * 0.03, r.waist_y), p(sd * 0.07, 0.5), p(sd * (r.neck_w + 0.05), -0.16)],
                    ]);
                    cv.part(&path, s.c_top, Mat::leather(0.13 * u), |l| {
                        l.stroke(&path, 0.05 * u, s.c_top.mul(0.65), 0.7);
                        l.fold(&[p(sd * r.chest * 0.9, 0.45), p(sd * r.chest * 0.5, 0.6), p(sd * 0.1, 0.66)], 0.06 * u, 0.9);
                        l.fold(&[p(sd * r.waist, r.waist_y - 0.08), p(sd * r.waist * 0.5, r.waist_y), p(sd * 0.05, r.waist_y - 0.03)], 0.05 * u, 0.9);
                        self.wear_marks(l, p(sd * 0.3, 0.5), (0.25 * u, 0.6 * u), 12, 31);
                    });
                }
                // Schnürung
                let mut b = Pb::new();
                for i in 0..5 {
                    let y = lerp(0.55, r.waist_y - 0.08, i as f32 / 4.0);
                    b.taper(&[p(-0.10, y), p(0.0, y + 0.03), p(0.10, y + 0.06)], &[0.011 * u]);
                    b.taper(&[p(0.10, y), p(0.0, y + 0.03), p(-0.10, y + 0.06)], &[0.011 * u]);
                }
                cv.plain(&b.done(), C(0.55, 0.45, 0.3), Mat::cloth(2.0).line(0.5));
            }
            Top::Rags => {
                let mut h = self.torso_half(0.01);
                h[0] = (0.0, 0.2);
                let mut path = self.half(&h);
                // eine Schulter frei
                let n = path.len();
                path[n - 1] = p(-r.neck_w * 0.6, 0.28);
                path[n - 2] = p(-r.sw * 0.5, 0.34);
                path[n - 3] = p(-r.sw * 0.72, 0.36);
                cv.part(&blob(&path), s.c_top, Mat::cloth(0.16 * u).tex(Tex::Weave), |l| {
                    self.torso_folds(l);
                    self.wear_marks(l, p(0.0, 0.7), (0.5 * u, 0.7 * u), 40, 33);
                    // Flicken
                    let f = [p(0.12, 0.62), p(0.34, 0.58), p(0.36, 0.84), p(0.15, 0.86)];
                    l.fill(&poly(&f), q.c2.desat(0.3), 0.9);
                    l.stroke(&poly(&f), 1.6, C(0.05, 0.04, 0.03), 0.7);
                });
            }
            Top::Wrap => {
                let monk = s.sleeve == Sleeve::Bare;
                for (sd, c) in [(1.0f32, s.c_top.mul(0.9)), (-1.0, s.c_top)] {
                    let nw = r.neck_w;
                    let xr = if monk { r.sw * 0.86 } else { r.sw * 0.97 };
                    let path = edges(&[
                        &[p(sd * (nw + 0.04), -0.2), p(sd * r.sw * 0.55, -0.095), p(sd * xr, 0.03)],
                        &[p(sd * xr, 0.2), p(sd * (r.chest + 0.02), 0.5), p(sd * (lerp(r.chest, r.waist, 0.7) + 0.02 + r.belly * 0.1), r.waist_y * 0.82), p(sd * (r.waist + 0.03), r.waist_y), p(sd * (r.hip + 0.01), r.hip_y + 0.1)],
                        &[p(-sd * 0.2, r.hip_y + 0.1), p(-sd * r.waist * 0.75, r.waist_y)],
                        &[p(sd * 0.02, if monk { 0.55 } else { 0.32 }), p(sd * (nw + 0.04), -0.2)],
                    ]);
                    cv.part(&path, c, Mat::cloth(0.16 * u), |l| {
                        for i in 0..5 {
                            let t = i as f32 * 0.14;
                            l.fold(&[p(sd * (r.sw * 0.7 - t * 0.3), 0.15 + t), p(sd * (0.25 - t * 0.2), 0.5 + t), p(-sd * 0.25, r.waist_y - 0.1 + t * 0.3)], 0.05 * u, 0.85);
                        }
                        let e = [p(sd * (nw + 0.04), -0.2), p(sd * 0.02, if monk { 0.55 } else { 0.32 }), p(-sd * r.waist * 0.75, r.waist_y)];
                        let k = [e[0], e[1], e[1], e[2]];
                        let mut b = Pb::new();
                        b.poly(&[(k[0].0, k[0].1), (k[1].0, k[1].1), (k[3].0, k[3].1), (k[3].0 + sd * 0.09 * u, k[3].1 + 0.02 * u), (k[1].0 + sd * 0.09 * u, k[1].1 + 0.03 * u), (k[0].0 + sd * 0.10 * u, k[0].1 + 0.02 * u)]);
                        l.fill(&b.done(), q.c2, 0.95);
                        l.stroke(&line(&[(e[0].0 + sd * 0.1 * u, e[0].1), (e[1].0 + sd * 0.09 * u, e[1].1 + 0.03 * u)]), 1.6, C(0., 0., 0.), 0.5);
                    });
                }
            }
            Top::Doublet => {
                shirt(cv, s.c_top, r.neck_w + 0.02, -0.06);
                let t = s.trim.unwrap_or(q.trim);
                let motley = s.skirt == Skirt::Motley;
                cv.part(&blob(&self.half(&self.torso_half(0.018))), s.c_top, Mat::cloth(0.18 * u).ao(0.0), |l| {
                    if motley {
                        // Rautenmuster
                        let mut b = Pb::new();
                        for i in -4..5i32 {
                            for j in 0..6i32 {
                                if (i + j) & 1 == 0 {
                                    let (x, y) = (i as f32 * 0.17, j as f32 * 0.26);
                                    b.poly(&[p(x, y - 0.26), p(x + 0.17, y), p(x, y + 0.26), p(x - 0.17, y)]);
                                }
                            }
                        }
                        l.fill(&b.done(), t, 0.85);
                    }
                    self.torso_folds(l);
                    for x in [-0.27f32, 0.27] {
                        l.stroke(&line(&[p(x * 1.3, -0.05), p(x * 1.05, 0.5), p(x * 0.8, r.waist_y), p(x, r.hip_y + 0.1)]), 0.035 * u, t, 0.9);
                        l.stroke(&line(&[p(x * 1.3 + 0.025, -0.05), p(x * 1.05 + 0.025, 0.5), p(x * 0.8 + 0.025, r.waist_y)]), 1.4, C(0., 0., 0.), 0.5);
                    }
                    l.seam(&[p(0.0, -0.1), p(0.01, 0.5), p(0.0, r.hip_y + 0.2)], 1.8);
                    for i in 0..6 {
                        let k = p(0.05, 0.05 + i as f32 * 0.17);
                        l.stud(k.0, k.1, 0.024 * u, t);
                    }
                });
            }
            Top::Bodice => {
                let t = s.trim.unwrap_or(q.trim);
                let mut h = self.torso_half(0.012);
                h[0] = (0.0, 0.40);
                h[1] = (r.chest * 0.55, 0.26);
                h[2] = (r.sw * 0.72, 0.1);
                h[3] = (r.sw * 0.86, 0.06);
                h[4] = (r.sw * 0.90, 0.2);
                let path = blob(&self.half(&h));
                cv.part(&path, s.c_top, Mat::cloth(0.17 * u), |l| {
                    self.torso_folds(l);
                    l.stroke(&path, 0.07 * u, t, 0.95);
                    let w = 0.12;
                    let pan = poly(&[p(-w * 1.6, 0.3), p(w * 1.6, 0.3), p(w, r.waist_y), p(0.0, r.waist_y + 0.2), p(-w, r.waist_y)]);
                    l.fill(&pan, s.c_top.mul(0.6), 0.9);
                    l.stroke(&pan, 1.6, t, 0.8);
                    for i in 0..5 {
                        let y = lerp(0.42, r.waist_y - 0.05, i as f32 / 4.0);
                        l.stroke(&line(&[p(-w * 1.2, y), p(w * 1.2, y + 0.07)]), 1.8, t, 0.9);
                        l.stroke(&line(&[p(w * 1.2, y), p(-w * 1.2, y + 0.07)]), 1.8, t, 0.9);
                    }
                });
            }
            Top::Leather | Top::Studded => {
                shirt(cv, s.c_sleeve, r.neck_w + 0.02, -0.06);
                self.cuirass(cv, s.c_top, Mat::leather(0.17 * u), false);
                if s.top == Top::Leather {
                    // Schultergurt über die Brust
                    let b = [p(-r.sw * 0.55, -0.08), p(-0.05, 0.45), p(r.waist + 0.02, r.waist_y - 0.05)];
                    cv.part(&taper(&b, &[0.055 * u]), s.c_top.mul(0.6), Mat::leather(0.03 * u), |l| {
                        let o: Vec<P> = b.iter().map(|p| (p.0 + 0.03 * u, p.1 - 0.03 * u)).collect();
                        l.stroke(&line(&o), 0.8, C(0.85, 0.7, 0.5), 0.5);
                    });
                    self.buckle(cv, lp(b[0], b[1], 0.62), 0.065 * u, 42.0);
                }
            }
            Top::Chain | Top::Scale => {
                shirt(cv, s.c_sleeve.mul(0.6), r.neck_w + 0.02, -0.06);
                let mut h = self.torso_half(0.03);
                h[0] = (0.0, -0.02);
                h[1] = (r.neck_w + 0.03, -0.14);
                let (c, m) = if s.top == Top::Chain { (q.metal.mul(0.95), Tex::Chain) } else { (q.metal, Tex::Scale(17.0)) };
                cv.part(&blob(&self.half(&h)), c, Mat::metal(0.20 * u).tex(m), |l| {
                    l.soft(r.cx + 0.3 * u, r.sh_y + 0.9 * u, 0.4 * u, 0.7 * u, C(0., 0., 0.03), 0.4);
                });
            }
            Top::Plate => {
                shirt(cv, s.c_sleeve.mul(0.7), r.neck_w + 0.02, -0.06);
                self.cuirass(cv, q.metal, Mat::metal(0.24 * u), true);
            }
            Top::Harness => {
                let mut b = Pb::new();
                b.taper(&[p(-r.sw * 0.6, -0.07), p(0.0, 0.55), p(r.waist, r.waist_y)], &[0.05 * u]);
                b.taper(&[p(r.sw * 0.6, -0.07), p(0.0, 0.55), p(-r.waist, r.waist_y)], &[0.05 * u]);
                if r.fem > 0.4 {
                    let band = edges(&[&[p(-r.chest * 1.02, 0.3), p(-r.chest * 0.5, 0.24), p(0.0, 0.36), p(r.chest * 0.5, 0.24), p(r.chest * 1.02, 0.3)], &[p(r.chest * 0.99, 0.66), p(0.0, 0.72), p(-r.chest * 0.99, 0.66)]]);
                    cv.part(&band, s.c_top.mix(C(0.6, 0.5, 0.38), 0.3), Mat::leather(0.12 * u).tex(Tex::Fur), |l| {
                        l.soft(r.cx, r.sh_y + 0.55 * u, 0.1 * u, 0.25 * u, C(0., 0., 0.), 0.5);
                    });
                }
                cv.part(&b.done(), q.leather, Mat::leather(0.03 * u), |_| {});
                let c = p(0.0, 0.55);
                cv.plain(&oval(c.0, c.1, 0.10 * u, 0.10 * u), q.metal, Mat::metal(0.06 * u));
                cv.plain(&oval(c.0, c.1, 0.05 * u, 0.05 * u), q.c1, Mat::metal(0.04 * u));
            }
        }
        if s.top == Top::Leaves {
            // Blätterlagen über der Brust
            for i in (0..5).rev() {
                let y = -0.02 + i as f32 * 0.21;
                self.leaf_row(cv, y, lerp(r.sw * 0.80, r.waist, (y / r.waist_y).clamp(0., 1.)), 0.30, 40 + i as u64);
            }
        }
        if s.trim.is_some() && s.top == Top::Cloth {
            self.emblem_trim(cv);
        }
    }

    fn emblem_trim(&self, cv: &mut Cv) {
        let (r, s) = (self.r, self.s);
        let u = r.u;
        let t = s.trim.unwrap_or(self.q.trim);
        if s.skirt == Skirt::Long {
            return;
        }
        // Zierborte am Ausschnitt und senkrecht
        let b = [r.p(0.0, -0.02), r.p(0.0, 0.3), r.p(0.0, 0.62)];
        cv.part(&taper(&b, &[0.07 * u, 0.06 * u, 0.04 * u]), t, Mat::cloth(4.0), |l| {
            for i in 0..5 {
                let k = r.p(0.0, 0.05 + i as f32 * 0.12);
                l.stroke(&poly(&[(k.0, k.1 - 5.), (k.0 + 4., k.1), (k.0, k.1 + 5.), (k.0 - 4., k.1)]), 1.2, t.dark(0.7), 0.9);
            }
        });
    }

    fn leaf_row(&self, cv: &mut Cv, y: f32, hw: f32, len: f32, seed: u64) {
        let (r, u) = (self.r, self.r.u);
        let mut g = Rng::new(seed);
        let n = 7;
        for i in 0..n {
            let x = ((i as f32 + 0.5) / n as f32 * 2.0 - 1.0) * hw + g.s() * 0.02;
            let l = len * g.r(0.85, 1.15);
            let c = self.s.c_top.mix(if i % 3 == 0 { self.q.c2 } else { C(0.55, 0.55, 0.2) }, g.f() * 0.45);
            let a = r.p(x, y);
            let b = r.p(x * 1.08 + g.s() * 0.04, y + l);
            let w = 0.095 * u;
            let p = taper(&[a, lp(a, b, 0.35), lp(a, b, 0.75), b], &[w * 0.5, w, w * 0.7, 0.0]);
            cv.part(&p, c, Mat::cloth(0.06 * u).ao(0.5), |l| {
                l.stroke(&line(&[a, b]), 1.4, c.dark(0.55), 0.8);
                for t in [0.3, 0.5, 0.7] {
                    let k = lp(a, b, t);
                    l.stroke(&line(&[(k.0 - w * 0.7, k.1 - 0.05 * u), k, (k.0 + w * 0.7, k.1 - 0.05 * u)]), 0.8, c.light(0.3), 0.6);
                }
            });
        }
    }

    fn torso_folds(&self, l: &mut Layer) {
        let r = self.r;
        let p = |x, y| r.p(x, y);
        let u = r.u;
        for s in [-1.0f32, 1.0] {
            l.fold(&[p(s * r.sw * 0.85, 0.32), p(s * r.chest * 0.6, 0.5), p(s * 0.12, 0.55)], 0.06 * u, 0.9);
            l.fold(&[p(s * r.sw * 0.7, 0.1), p(s * r.chest * 0.55, 0.3), p(s * 0.1, 0.36)], 0.045 * u, 0.6);
            l.fold(&[p(s * r.chest, 0.65), p(s * r.waist * 0.6, r.waist_y * 0.85), p(s * 0.08, r.waist_y)], 0.06 * u, 0.9);
            l.fold(&[p(s * r.waist * 1.05, r.waist_y * 0.9), p(s * r.waist * 0.5, r.waist_y), p(0.0, r.waist_y + 0.05)], 0.045 * u, 0.8);
            if r.fem > 0.4 {
                let f = r.fem;
                l.soft(r.cx + s * r.chest * 0.46 * u - 0.05 * u, r.sh_y + 0.40 * u, 0.2 * u, 0.2 * u, C(1., 0.95, 0.85), 0.16 * f);
                l.soft(r.cx + s * r.chest * 0.46 * u + 0.04 * u, r.sh_y + 0.68 * u, 0.24 * u, 0.12 * u, C(0., 0., 0.04), 0.42 * f);
            }
        }
        if r.fem > 0.4 {
            l.soft(r.cx, r.sh_y + 0.5 * u, 0.09 * u, 0.24 * u, C(0., 0., 0.04), 0.3);
        }
        if r.belly > 0.2 {
            l.soft(r.cx - 0.1 * u, r.sh_y + r.waist_y * 0.8 * u, 0.35 * u, 0.35 * u, C(1., 0.95, 0.85), 0.2 * r.belly);
            l.soft(r.cx, r.sh_y + (r.waist_y + 0.16) * u, 0.5 * u, 0.16 * u, C(0., 0., 0.04), 0.5 * r.belly);
        }
        l.soft(r.cx, r.sh_y - 0.1 * u, 0.35 * u, 0.22 * u, C(0., 0., 0.04), 0.5);
    }

    fn neck(&self, cv: &mut Cv) {
        let r = self.r;
        let u = r.u;
        if self.bony() {
            for i in 0..5 {
                let k = r.p(0.0, -0.5 + i as f32 * 0.11);
                cv.plain(&oval(k.0, k.1, 0.095 * u, 0.055 * u), self.q.skin, Mat::bone(0.04 * u));
            }
            return;
        }
        if self.a.race == Race::Uhrwerk {
            for i in 0..6 {
                let k = r.p(0.0, -0.5 + i as f32 * 0.085);
                let w = r.neck_w * if i % 2 == 0 { 0.95 } else { 0.78 };
                cv.plain(&oval(k.0, k.1, w * u, 0.06 * u), BRASS.mul(if i % 2 == 0 { 1.0 } else { 0.6 }), Mat::metal(0.05 * u));
            }
            return;
        }
        let w = r.neck_w;
        let path = edges(&[&[r.p(-w * 0.98, -0.62), r.p(-w * 0.94, -0.35), r.p(-w * 1.15, -0.18), r.p(-r.sw * 0.6, 0.02)], &[r.p(0.0, 0.3), r.p(r.sw * 0.6, 0.02)], &[r.p(w * 1.15, -0.18), r.p(w * 0.94, -0.35), r.p(w * 0.98, -0.62)]]);
        let sk = self.q.skin;
        cv.part(&path, sk, self.skin_mat(0.12 * u), |l| self.neck_details(l));
    }
    fn neck_details(&self, l: &mut Layer) {
        let (r, u, w, sk) = (self.r, self.r.u, self.r.neck_w, self.q.skin);
        // Schatten unter dem Kinn
        l.soft(r.cx + 0.02 * u, r.sh_y - 0.42 * u, w * 1.4 * u, 0.24 * u, sk.dark(0.8), 0.8);
        for s in [-1.0f32, 1.0] {
            l.fold(&[r.p(s * w * 0.85, -0.42), r.p(s * w * 0.5, -0.15), r.p(s * 0.06, 0.02)], 0.03 * u, 0.7);
            l.fold(&[r.p(s * 0.07, 0.03), r.p(s * 0.3, -0.02), r.p(s * r.sw * 0.6, -0.03)], 0.035 * u, 0.7);
        }
    }

    fn bare_torso(&self, cv: &mut Cv, body: &tiny_skia::Path) {
        let r = self.r;
        let u = r.u;
        let p = |x, y| r.p(x, y);
        if self.bony() {
            // Brustkorb
            let hole = blob(&self.half(&[(0.0, 0.0), (r.sw * 0.5, 0.02), (r.chest * 0.9, 0.4), (r.chest * 0.8, 0.8), (r.waist * 0.4, r.waist_y), (0.12, r.hip_y), (0.0, r.hip_y)]));
            cv.plain(&hole, C(0.09, 0.075, 0.08), Mat::cloth(0.2 * u).line(0.0));
            let c = self.q.skin;
            for i in 0..9 {
                let k = p(0.0, 0.75 + i as f32 * 0.1);
                cv.plain(&oval(k.0, k.1, 0.08 * u, 0.045 * u), c.mul(0.9), Mat::bone(0.04 * u));
            }
            for i in (0..6).rev() {
                let y = 0.08 + i as f32 * 0.135;
                let w = r.chest * (0.72 + 0.28 * ((i as f32) * 0.6).sin());
                for s in [-1.0f32, 1.0] {
                    cv.plain(&taper(&[p(s * 0.04, y + 0.03), p(s * w * 0.6, y - 0.04), p(s * w * 0.98, y + 0.08), p(s * w * 0.8, y + 0.22)], &[0.032 * u, 0.036 * u, 0.034 * u, 0.012 * u]), c, Mat::bone(0.03 * u));
                }
            }
            let mut b = Pb::new();
            b.taper(&[p(0.0, 0.05), p(0.0, 0.45), p(0.0, 0.72)], &[0.07 * u, 0.05 * u, 0.02 * u]);
            for s in [-1.0f32, 1.0] {
                b.taper(&[p(s * 0.03, 0.06), p(s * r.sw * 0.5, 0.0), p(s * r.sw * 0.95, 0.08)], &[0.04 * u, 0.03 * u, 0.045 * u]);
            }
            cv.plain(&b.done(), c, Mat::bone(0.04 * u));
            let pel = edges(&[&[p(-r.hip * 0.95, r.hip_y - 0.12), p(-r.hip * 0.4, r.hip_y), p(0.0, r.hip_y - 0.05), p(r.hip * 0.4, r.hip_y), p(r.hip * 0.95, r.hip_y - 0.12)], &[p(r.hip * 0.7, r.hip_y + 0.22), p(0.0, r.crotch_y), p(-r.hip * 0.7, r.hip_y + 0.22)]]);
            cv.plain(&pel, c, Mat::bone(0.08 * u));
            return;
        }
        let sk = self.q.skin;
        cv.part(body, sk, self.skin_mat(0.2 * u), |l| {
            self.neck_details(l);
            let dk = sk.dark(0.65);
            let m = lerp(0.5, 1.0, ((r.mu - 0.7) * 1.6).clamp(0., 1.)) * (1.0 - r.belly * 0.8);
            for s in [-1.0f32, 1.0] {
                // Schlüsselbein, Brust, Bauch
                l.fold(&[p(s * 0.06, 0.04), p(s * 0.3, -0.01), p(s * r.sw * 0.75, 0.0)], 0.04 * u, 0.9);
                let c = p(s * r.chest * 0.5, 0.40);
                l.soft(c.0 - 0.04 * u, c.1 - 0.05 * u, 0.24 * u, 0.19 * u, sk.light(0.5), 0.3);
                l.fold(&[p(s * 0.04, 0.50), p(s * r.chest * 0.5, 0.60), p(s * r.chest * 0.92, 0.46)], 0.06 * u, 0.9 * (1.0 - r.fem * 0.4));
                if self.a.figure == Figure::Maskulin || r.fem < 0.5 {
                    let k = p(s * r.chest * 0.55, 0.50);
                    l.soft(k.0, k.1, 0.035 * u, 0.028 * u, C(0.45, 0.2, 0.16), 0.7);
                }
                for i in 0..3 {
                    let y = 0.68 + i as f32 * 0.16;
                    let k = p(s * 0.10, y);
                    l.soft(k.0 - 0.01 * u, k.1, 0.08 * u, 0.07 * u, sk.light(0.4), 0.22 * m);
                    l.fold(&[p(s * 0.03, y + 0.08), p(s * 0.12, y + 0.09), p(s * 0.2, y + 0.06)], 0.022 * u, 0.7 * m);
                }
                l.fold(&[p(s * r.chest * 0.8, 0.6), p(s * r.waist * 0.72, r.waist_y), p(s * r.hip * 0.6, r.hip_y)], 0.05 * u, 0.6 * m);
            }
            l.stroke(&line(&[p(0.0, 0.2), p(0.0, 0.6), p(0.0, r.waist_y + 0.1)]), 0.03 * u, dk, 0.3);
            let n = p(0.0, r.waist_y + 0.05);
            l.soft(n.0, n.1, 0.02 * u, 0.03 * u, dk, 0.9);
            if r.fem > 0.4 {
                l.soft(r.cx, r.sh_y + 0.42 * u, 0.05 * u, 0.2 * u, dk, 0.55);
            }
            self.glow_veins(l, &[p(-r.sw * 0.6, 0.05), p(-0.1, 0.4), p(0.1, 0.8), p(0.05, r.hip_y)], 0.16 * u);
        });
    }

    /// Brustpanzer aus Leder oder Metall.
    fn cuirass(&self, cv: &mut Cv, c: C, m: Mat, plate: bool) {
        let (r, q, s) = (self.r, self.q, self.s);
        let u = r.u;
        let p = |x, y| r.p(x, y);
        let g = 0.045;
        let wy = r.waist_y;
        let side = |s: f32| [p(s * r.sw * 0.80, 0.0), p(s * r.sw * 0.74, 0.22), p(s * (r.chest + g), 0.46), p(s * (lerp(r.chest, r.waist, 0.65) + g + r.belly * 0.1), wy * 0.82), p(s * (r.waist + g), wy + 0.02)];
        let (mut left, right) = (side(-1.0), side(1.0));
        left.reverse();
        let nw = r.neck_w + 0.06;
        let path = edges(&[&right, &[p(r.waist + g, wy + 0.02), p(0.0, wy + 0.12), p(-r.waist - g, wy + 0.02)], &left, &[p(-r.sw * 0.80, 0.0), p(-r.sw * 0.5, -0.10), p(-nw, -0.12)], &[p(-nw, -0.12), p(0.0, 0.06), p(nw, -0.12)], &[p(nw, -0.12), p(r.sw * 0.5, -0.10), p(r.sw * 0.80, 0.0)]]);
        let edge = s.trim.unwrap_or(if plate { c.mul(1.25) } else { c.mul(0.6) });
        // untere Schicht: Taillenlamellen
        if plate {
            let low = edges(&[&[p(-r.waist - g, wy - 0.08), p(0.0, wy), p(r.waist + g, wy - 0.08)], &[p(r.hip + 0.05, r.hip_y - 0.02), p(0.0, r.hip_y + 0.12), p(-r.hip - 0.05, r.hip_y - 0.02)]]);
            cv.part(&low, c.mul(0.9), Mat::metal(0.12 * u), |l| {
                for i in 1..3 {
                    let y = lerp(wy, r.hip_y, i as f32 / 3.0);
                    l.seam(&[p(-r.hip - 0.1, y - 0.06), p(0.0, y + 0.06), p(r.hip + 0.1, y - 0.06)], 2.4);
                }
            });
        }
        cv.part(&path, c, m, |l| {
            if plate {
                // Mittelgrat und Brustwölbung
                l.soft(r.cx - 0.2 * u, r.sh_y + 0.3 * u, 0.26 * u, 0.3 * u, C(1., 1., 1.), 0.28);
                l.soft(r.cx + 0.26 * u, r.sh_y + 0.62 * u, 0.3 * u, 0.36 * u, C(0., 0., 0.05), 0.42);
                l.stroke(&line(&[p(-0.012, 0.05), p(-0.012, 0.5), p(-0.012, wy + 0.1)]), 2.6, C(1., 1., 1.), 0.5);
                l.stroke(&line(&[p(0.012, 0.05), p(0.012, 0.5), p(0.012, wy + 0.1)]), 2.6, C(0., 0., 0.05), 0.45);
                for sd in [-1.0f32, 1.0] {
                    l.seam(&[p(sd * r.chest, 0.6), p(sd * 0.3, 0.74), p(0.0, 0.70)], 2.2);
                    if s.trim.is_some() {
                        // Ranken
                        l.stroke(&line(&[p(sd * 0.05, 0.62), p(sd * 0.16, 0.42), p(sd * 0.36, 0.40), p(sd * 0.38, 0.24), p(sd * 0.26, 0.22)]), 2.6, edge, 0.95);
                        l.stroke(&line(&[p(sd * 0.05, 0.62), p(sd * 0.24, 0.56), p(sd * 0.44, 0.52)]), 2.0, edge, 0.95);
                    }
                }
            } else {
                for sd in [-1.0f32, 1.0] {
                    l.seam(&[p(sd * r.sw * 0.45, -0.08), p(sd * r.chest * 0.62, 0.45), p(sd * r.waist * 0.55, wy + 0.1)], 2.0);
                    l.seam(&[p(sd * r.chest * 0.62, 0.45), p(sd * r.chest, 0.56)], 1.8);
                }
                l.seam(&[p(0.0, 0.02), p(0.0, wy + 0.14)], 2.0);
                if s.top == Top::Studded {
                    for i in 0..6 {
                        for j in -4..5 {
                            let k = p(j as f32 * 0.13 + if i % 2 == 0 { 0.065 } else { 0.0 }, 0.1 + i as f32 * 0.16);
                            l.stud(k.0, k.1, 0.021 * u, q.metal.mul(1.1));
                        }
                    }
                }
            }
            if r.fem > 0.7 {
                for sd in [-1.0f32, 1.0] {
                    l.soft(r.cx + sd * r.chest * 0.45 * u - 0.05 * u, r.sh_y + 0.36 * u, 0.2 * u, 0.2 * u, C(1., 1., 1.), 0.18);
                    l.soft(r.cx + sd * r.chest * 0.45 * u + 0.05 * u, r.sh_y + 0.66 * u, 0.24 * u, 0.12 * u, C(0., 0., 0.04), 0.45);
                }
            }
            l.stroke(&path, 0.10 * u, edge, 1.0);
            l.stroke(&path, 0.108 * u, C(0., 0., 0.03), 0.0);
            self.wear_marks(l, p(0.0, 0.45), (r.chest * u, 0.5 * u), 40, 51);
        });
        if plate {
            for sd in [-1.0f32, 1.0] {
                for (x, y) in [(r.sw * 0.68, 0.02), (r.waist, wy - 0.02)] {
                    let k = p(sd * x, y);
                    cv.plain(&oval(k.0, k.1, 0.024 * u, 0.024 * u), edge.mul(1.1), Mat::metal(2.0));
                }
            }
        }
    }

    // ------------------------------------------------------------ Rock, Gürtel

    /// Hinterer Teil langer Kleidung, vor den Beinen gezeichnet.
    pub fn skirt_back(&self, cv: &mut Cv) {
        let r = self.r;
        if matches!(self.s.skirt, Skirt::Coat | Skirt::Leaves | Skirt::Tabard) {
            let b = r.ground_y - if self.s.skirt == Skirt::Coat { 0.55 } else { 1.0 };
            let c = if self.s.skirt == Skirt::Leaves { self.s.c_sleeve } else { self.s.c_skirt };
            let path = edges(&[&[r.p(-r.waist, r.waist_y), r.p(-r.hip - 0.12, r.hip_y + 0.4), r.p(-r.hip - 0.26, b)], &[r.p(0.0, b + 0.06), r.p(r.hip + 0.26, b)], &[r.p(r.hip + 0.12, r.hip_y + 0.4), r.p(r.waist, r.waist_y)]]);
            cv.plain(&path, c.mul(0.5), Mat::cloth(0.1 * r.u).shade(0.35));
        }
    }
    pub fn skirt(&self, cv: &mut Cv) {
        let (r, q, s) = (self.r, self.q, self.s);
        let u = r.u;
        let p = |x, y| r.p(x, y);
        let wy = r.waist_y - 0.04;
        let (w0, h0) = (r.waist + 0.035 + r.belly * 0.03, r.hip + 0.07);
        // allgemeiner Rock mit Falten; Saum als Punktliste von links nach rechts
        let panel = |cv: &mut Cv, x0: f32, x1: f32, hem: &[P], c: C, seed: u64, folds: usize, trim: Option<(C, f32)>, torn: bool| {
            let end = hem[hem.len() - 1];
            let start = hem[0];
            let hy = r.hip_y;
            let hx = |x: f32, e: f32| if x.abs() > r.waist * 0.8 { x.signum() * h0 } else { lerp(x, e, (hy - wy) / (end.1 - wy)) };
            let hemp: Vec<P> = hem.iter().map(|q| p(q.0, q.1)).collect();
            let l0 = [p(x0, wy), p(hx(x0, start.0), hy), p(start.0, start.1)];
            let r0 = [p(end.0, end.1), p(hx(x1, end.0), hy), p(x1, wy)];
            let lh: Vec<P> = hemp.clone();
            let mid = p((x0 + x1) * 0.5, wy + 0.03);
            let path = if torn {
                let mut b = l0.to_vec();
                b.extend(&hemp);
                b.extend(&r0);
                Pb::new().poly(&b).done()
            } else {
                edges(&[&l0, &lh, &r0, &[p(x1, wy), mid, p(x0, wy)]])
            };
            // auf hellem Stoff wirken gleich starke Falten viel härter
            let short = ((end.1 - wy) / 1.6).clamp(0.55, 1.0);
            let soft = (1.15 - 0.55 * (c.0 * 0.3 + c.1 * 0.6 + c.2 * 0.1)) * short;
            cv.part(&path, c, Mat::cloth(0.17 * u), |l| {
                let mut g = Rng::new(seed);
                for i in 0..folds {
                    let t = (i as f32 + 0.5 + g.s() * 0.25) / folds as f32;
                    let top = p(lerp(x0, x1, 0.15 + t * 0.7), wy + g.r(0.02, 0.3));
                    let e = along(&hemp, t);
                    let e = (e.0, e.1 + 4.0);
                    let m = lp(top, e, 0.45);
                    l.fold(&[top, (m.0 + (e.0 - m.0) * 0.1, m.1), lp(m, e, 0.6), e, (e.0, e.1 + 0.3 * u)], 0.075 * u * g.r(0.5, 1.6), g.r(0.7, 1.4) * soft);
                }
                l.grad(p(0.0, wy), p(0.0, wy + 0.4), (C(0., 0., 0.04), 0.4), (C(0., 0., 0.04), 0.0));
                if let Some((tc, tw)) = trim {
                    let up: Vec<P> = hemp.iter().map(|q| (q.0, q.1 - tw * u)).collect();
                    let mut b = Pb::new();
                    let mut dn: Vec<P> = hemp.iter().map(|q| (q.0, q.1 + 6.0)).collect();
                    dn.reverse();
                    b.edges(&[&up, &dn]);
                    l.fill(&b.done(), tc, 0.92);
                    l.stroke(&line(&up), 1.8, C(0., 0., 0.), 0.5);
                    let n = 9;
                    for i in 0..n {
                        let k = along(&up, (i as f32 + 0.5) / n as f32);
                        let (y, d) = (k.1 + tw * 0.5 * u, tw * 0.24 * u);
                        l.stroke(&poly(&[(k.0, y - d), (k.0 + d, y), (k.0, y + d), (k.0 - d, y)]), 1.3, tc.dark(0.65), 0.8);
                    }
                }
                self.wear_marks(l, p((x0 + x1) * 0.5, end.1 - 0.4), ((x1 - x0) * 0.6 * u, 0.5 * u), 12, seed);
            });
        };
        let arc = |w: f32, y: f32, wav: f32| -> Vec<P> {
            (0..9)
                .map(|i| {
                    let t = i as f32 / 4.0 - 1.0;
                    (t * w, y + 0.07 * (1.0 - t * t) + if i % 2 == 0 { 0.0 } else { wav })
                })
                .collect()
        };
        let ragged = |w: f32, y: f32, seed: u64| -> Vec<P> {
            let mut g = Rng::new(seed);
            (0..17)
                .map(|i| {
                    let t = i as f32 / 8.0 - 1.0;
                    (t * w, y + if i % 2 == 0 { g.r(0.0, 0.08) } else { -g.r(0.05, 0.26) })
                })
                .collect()
        };
        let long = r.ground_y - 0.06;
        match s.skirt {
            Skirt::Hem(n) => panel(cv, -w0, w0, &arc(h0 + n * 0.17, r.hip_y + n, 0.02), s.c_skirt, 61, 6, s.trim.map(|c| (c, 0.11)), false),
            Skirt::Rags => panel(cv, -w0, w0, &ragged(h0 + 0.1, r.hip_y + 0.62, 7), s.c_skirt, 62, 6, None, true),
            Skirt::Long | Skirt::Dress => {
                let dress = s.skirt == Skirt::Dress;
                let feet = (r.legs[1].toe.0 - r.cx) / u + 0.1;
                let hw = (h0 + if dress { 0.72 } else { 0.42 }).max(feet);
                panel(cv, -w0, w0, &arc(hw, long, 0.03), s.c_skirt, 63, if dress { 11 } else { 8 }, s.trim.map(|c| (c, 0.15)), false);
                if s.collar == Collar::Mantle || s.collar == Collar::Stole {
                    // Mittelbahn mit Zeichen
                    let t = s.trim.unwrap_or(q.c2);
                    let stole = s.collar == Collar::Stole;
                    let runs: Vec<(f32, f32, f32)> = if stole { vec![(-0.2, -0.27, 0.085), (0.2, 0.27, 0.085)] } else { vec![(0.0, 0.0, 0.15)] };
                    for (x0, x1, w) in runs {
                        let top = if stole { -0.05 } else { r.waist_y };
                        let end = if stole { r.ground_y - 1.1 } else { long - 0.1 };
                        let c = [p(x0 * 0.9, top), p(x0 * 0.9, r.waist_y), p(x1, lerp(r.waist_y, end, 0.5)), p(x1 * 1.12, end)];
                        let path = taper(&c, &[w * u, w * u, w * 1.15 * u, w * 1.35 * u]);
                        cv.part(&path, if stole { t } else { s.c_skirt.mul(0.62) }, Mat::cloth(0.05 * u), |l| {
                            l.stroke(&path, 0.05 * u, if stole { t.mul(0.55) } else { t }, 0.95);
                            for i in 0..5 {
                                let k = along(&c, 0.42 + i as f32 * 0.125);
                                rune(l, k, 0.062 * u, i + if stole { 3 } else { 0 }, if stole { t.dark(0.7) } else { q.magic }, !stole);
                            }
                        });
                    }
                }
            }
            Skirt::Coat => {
                let b = r.ground_y - 0.62;
                for sd in [1.0f32, -1.0] {
                    let hem: Vec<P> = [(0.30, b - 0.12), (0.45, b + 0.02), (r.hip + 0.24, b + 0.02), (r.hip + 0.36, b - 0.03)].iter().map(|q| (sd * q.0, q.1)).collect();
                    let hem = if sd > 0.0 { hem } else { hem.into_iter().rev().collect() };
                    let (x0, x1) = if sd > 0.0 { (0.08, w0) } else { (-w0, -0.08) };
                    panel(cv, x0, x1, &hem, s.c_skirt, 64, 4, s.trim.map(|c| (c, 0.07)), false);
                }
            }
            Skirt::Tabard => {
                // Kette darunter, Waffenrock darüber
                if s.top == Top::Chain {
                    let path = edges(&[&[p(-w0, wy), p(-h0, r.hip_y), p(-h0 - 0.06, r.hip_y + 0.5)], &[p(0.0, r.hip_y + 0.58), p(h0 + 0.06, r.hip_y + 0.5)], &[p(h0, r.hip_y), p(w0, wy)]]);
                    cv.plain(&path, q.metal.mul(0.85), Mat::metal(0.16 * u).tex(Tex::Chain));
                } else if s.top == Top::Plate {
                    self.faulds(cv, wy, w0, h0);
                }
                let e = r.hip_y + if s.top == Top::Wrap { 1.15 } else { 0.95 };
                let hw = r.waist * 0.62;
                let hem = [(-hw * 1.15, e), (-hw * 0.5, e + 0.05), (0.0, e + 0.1), (hw * 0.5, e + 0.05), (hw * 1.15, e)];
                panel(cv, -hw, hw, &hem, s.c_skirt, 65, 3, Some((s.trim.unwrap_or(s.c_skirt.mul(0.6)), 0.09)), false);
                if s.top != Top::Wrap {
                    self.crest(cv, p(0.0, r.hip_y + 0.42), 0.16 * u, s.trim.unwrap_or(q.trim));
                }
            }
            Skirt::Strips => {
                let n = 7;
                let order: Vec<usize> = (0..n).filter(|i| i % 2 == 0).chain((0..n).filter(|i| i % 2 == 1)).collect();
                for i in order {
                    let t = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
                    let ln = 0.52 + 0.06 * (1.0 - t * t);
                    let (a, b) = (p(t * w0 * 0.9, wy), p(t * (h0 + 0.10), r.hip_y + ln));
                    let w = h0 / n as f32 * 1.2 * u;
                    let m = lp(a, b, 0.45);
                    let path = edges(&[&[(a.0 - w * 0.8, a.1), (m.0 - w, m.1), (b.0 - w, b.1 - 0.05 * u)], &[(b.0, b.1 + 0.03 * u)], &[(b.0 + w, b.1 - 0.05 * u), (m.0 + w, m.1), (a.0 + w * 0.8, a.1)]]);
                    cv.part(&path, s.c_skirt.mul(if i % 2 == 0 { 0.8 } else { 1.0 }), Mat::leather(0.06 * u), |l| {
                        l.stroke(&path, 3.6, s.c_skirt.mul(0.5), 0.8);
                        for j in 0..3 {
                            let k = lp(a, b, 0.5 + j as f32 * 0.18);
                            l.stud(k.0, k.1, 0.022 * u, q.metal);
                        }
                    });
                }
            }
            Skirt::Faulds => self.faulds(cv, wy, w0, h0),
            Skirt::Fur => {
                let g: Vec<Vec<P>> = (0..5)
                    .map(|i| {
                        let t = i as f32 / 2.0 - 1.0;
                        vec![p(t * w0, wy), p(t * h0 * 1.04, r.hip_y), p(t * (h0 + 0.05), r.hip_y + 0.3), p(t * (h0 + 0.1), r.hip_y + 0.62 - 0.08 * t.abs())]
                    })
                    .collect();
                let c = s.c_skirt.mix(C(0.5, 0.42, 0.33), 0.3);
                cv.strands(&Strands { guides: &g, n: 30, w: 0.05 * u, jitter: 9.0, seed: 66 }, None, c, Mat::hair(0.16 * u).tex(Tex::Fur));
                panel(cv, -0.17, 0.17, &[(-0.2, r.hip_y + 0.8), (0.0, r.hip_y + 0.92), (0.2, r.hip_y + 0.8)], q.leather, 67, 2, None, false);
            }
            Skirt::Leaves => {
                panel(cv, -w0, w0, &ragged(h0 + 0.12, r.hip_y + 0.85, 17), s.c_sleeve.mul(0.8), 68, 6, None, true);
                for i in (0..3).rev() {
                    let y = r.waist_y - 0.05 + i as f32 * 0.24;
                    self.leaf_row(cv, y, h0 + i as f32 * 0.04 - 0.06, 0.42, 70 + i as u64);
                }
            }
            Skirt::Motley => {
                let n = 6;
                for i in 0..n {
                    let t = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    let (a, b) = (p(t * w0 * 0.92, wy), p(t * (h0 + 0.18), r.hip_y + 0.42));
                    let w = h0 / n as f32 * 1.25 * u;
                    let path = edges(&[&[(a.0 - w * 0.7, a.1), (b.0 - w, b.1 - 0.2 * u)], &[(b.0, b.1)], &[(b.0 + w, b.1 - 0.2 * u), (a.0 + w * 0.7, a.1)]]);
                    cv.plain(&path, if i % 2 == 0 { q.c1 } else { q.c2 }, Mat::cloth(0.07 * u));
                    cv.plain(&oval(b.0, b.1 + 0.03 * u, 0.035 * u, 0.035 * u), q.trim, Mat::metal(3.0));
                }
            }
        }
    }
    fn faulds(&self, cv: &mut Cv, wy: f32, w0: f32, h0: f32) {
        let (r, q) = (self.r, self.q);
        let u = r.u;
        let edge = self.s.trim.unwrap_or(q.metal.mul(1.2));
        for i in (0..4).rev() {
            let t = i as f32 / 3.0;
            let (y0, y1) = (wy + i as f32 * 0.15, wy + 0.22 + i as f32 * 0.15);
            let (a, b) = (lerp(w0, h0 + 0.04, t), lerp(w0, h0 + 0.10, (t + 0.3).min(1.0)));
            let path = edges(&[&[r.p(-a, y0), r.p(0.0, y0 + 0.06), r.p(a, y0)], &[r.p(b, y1), r.p(0.0, y1 + 0.08), r.p(-b, y1)]]);
            cv.part(&path, q.metal, Mat::metal(0.09 * u), |l| {
                l.stroke(&line(&[r.p(-b, y1 - 0.01), r.p(0.0, y1 + 0.07), r.p(b, y1 - 0.01)]), 0.04 * u, edge, 0.9);
            });
        }
        for sd in [-1.0f32, 1.0] {
            // Beintaschen
            let (x, y) = (sd * (h0 * 0.62), r.hip_y + 0.12);
            let path = edges(&[&[r.p(x - 0.2, y), r.p(x + 0.2, y)], &[r.p(x + 0.22, y + 0.32), r.p(x + sd * 0.02, y + 0.52)], &[r.p(x - 0.22, y + 0.32), r.p(x - 0.2, y)]]);
            cv.part(&path, q.metal, Mat::metal(0.1 * u), |l| {
                l.stroke(&path, 0.05 * u, edge, 1.0);
                l.seam(&[r.p(x - 0.2, y + 0.18), r.p(x, y + 0.22), r.p(x + 0.2, y + 0.18)], 2.0);
            });
        }
    }
    /// Kleines Wappen (Flamme/Stern).
    fn crest(&self, cv: &mut Cv, c: P, s: f32, col: C) {
        let mut b = Pb::new();
        let v: Vec<P> = (0..16)
            .map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let k = match i % 4 { 0 => 1.0, 2 => 0.55, _ => 0.28 } * s;
                (c.0 + a.cos() * k, c.1 + a.sin() * k)
            })
            .collect();
        b.poly(&v);
        cv.plain(&b.done(), col, Mat::cloth(3.0).ao(0.2).line(0.8));
    }

    pub fn belt(&self, cv: &mut Cv) {
        let (r, q) = (self.r, self.q);
        let u = r.u;
        let b = self.a.belt;
        if b == Belt::Keiner {
            return;
        }
        let y = r.waist_y + 0.0;
        let w = r.waist + 0.055 + r.belly * 0.04 + if self.s.top == Top::Plate { 0.02 } else { 0.0 };
        let c = [r.p(-w, y - 0.02), r.p(-w * 0.5, y + 0.03), r.p(0.0, y + 0.045), r.p(w * 0.5, y + 0.03), r.p(w, y - 0.02)];
        match b {
            Belt::Schaerpe => {
                cv.part(&taper(&c, &[0.12 * u]), q.c2, Mat::cloth(0.08 * u), |l| {
                    for d in [-0.05, 0.0, 0.05] {
                        l.fold(&[r.p(-w, y + d - 0.03), r.p(0.0, y + d + 0.05), r.p(w, y + d - 0.01)], 0.03 * u, 1.0);
                    }
                });
                for (dx, ln) in [(0.13, 0.85), (0.02, 0.68)] {
                    let k = r.p(-r.waist * 0.45, y + 0.05);
                    let e = (k.0 - dx * u, k.1 + ln * u);
                    cv.part(&taper(&[k, lp(k, (e.0 + 0.05 * u, e.1), 0.5), e], &[0.05 * u, 0.075 * u, 0.09 * u]), q.c2, Mat::cloth(0.05 * u), |l| {
                        l.fold(&[k, lp(k, e, 0.5), e, (e.0, e.1 + 20.)], 0.04 * u, 1.0);
                    });
                }
                let k = r.p(-r.waist * 0.45, y + 0.03);
                cv.plain(&oval(k.0, k.1, 0.085 * u, 0.09 * u), q.c2, Mat::cloth(0.06 * u));
            }
            Belt::Seil => {
                cv.part(&taper(&c, &[0.036 * u]), C(0.62, 0.52, 0.36), Mat::cloth(0.03 * u), |l| {
                    for i in 0..30 {
                        let k = along(&c, i as f32 / 29.0);
                        l.stroke(&line(&[(k.0 - 3., k.1 + 5.), (k.0 + 3., k.1 - 5.)]), 1.3, C(0.2, 0.13, 0.07), 0.7);
                    }
                });
                let k = r.p(0.12, y + 0.04);
                cv.plain(&limb(&[k, (k.0 + 0.03 * u, k.1 + 0.35 * u), (k.0 + 0.02 * u, k.1 + 0.62 * u)], &[0.028 * u, 0.024 * u, 0.035 * u]), C(0.6, 0.5, 0.35), Mat::cloth(0.03 * u));
            }
            _ => {
                let hw = if b == Belt::Prunk { 0.075 } else { 0.058 };
                cv.part(&taper(&c, &[hw * u]), q.leather.mul(0.8), Mat::leather(0.045 * u), |l| {
                    for d in [-0.75, 0.75] {
                        let e: Vec<P> = c.iter().map(|p| (p.0, p.1 + d * hw * u)).collect();
                        l.stroke(&line(&e), if b == Belt::Prunk { 2.4 } else { 0.9 }, q.trim, if b == Belt::Prunk { 0.95 } else { 0.4 });
                    }
                });
                let m = r.p(0.0, y + 0.045);
                if b == Belt::Prunk {
                    cv.plain(&oval(m.0, m.1, 0.14 * u, 0.11 * u), q.trim, Mat::metal(0.05 * u));
                    cv.plain(&oval(m.0, m.1, 0.07 * u, 0.055 * u), q.magic.mul(0.8), Mat::metal(0.04 * u));
                    cv.flat(&oval(m.0 - 0.02 * u, m.1 - 0.02 * u, 0.018 * u, 0.012 * u), C(1., 1., 1.), 0.8);
                } else {
                    self.buckle(cv, m, 0.09 * u, 0.0);
                }
                if matches!(b, Belt::Taschen | Belt::Traenke) {
                    for (x, k) in [(-0.68f32, 1.0f32), (0.66, 0.9)] {
                        let c = r.p(x * w, y + 0.13);
                        let (a, h) = (0.115 * u * k, 0.14 * u * k);
                        let body = blob(&[(c.0 - a, c.1 - h * 0.7), (c.0 + a, c.1 - h * 0.7), (c.0 + a * 1.1, c.1 + h * 0.6), (c.0, c.1 + h), (c.0 - a * 1.1, c.1 + h * 0.6)]);
                        cv.plain(&body, q.leather, Mat::leather(0.06 * u));
                        cv.plain(&edges(&[&[(c.0 - a * 1.1, c.1 - h * 0.8), (c.0 + a * 1.1, c.1 - h * 0.8)], &[(c.0 + a, c.1), (c.0, c.1 + h * 0.4), (c.0 - a, c.1)]]), q.leather.mul(1.15), Mat::leather(0.04 * u));
                        cv.plain(&oval(c.0, c.1 + h * 0.18, 0.02 * u, 0.02 * u), q.trim, Mat::metal(2.0));
                    }
                }
                if b == Belt::Traenke {
                    for (i, (x, col)) in [(-0.33f32, C(0.85, 0.2, 0.2)), (0.24, C(0.25, 0.7, 0.4)), (0.40, C(0.3, 0.5, 0.95))].into_iter().enumerate() {
                        let k = r.p(x * w, y + 0.10 + 0.01 * i as f32);
                        flask(cv, k, 0.062 * u, col);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ Arme

    /// Arm samt Ärmel; der Gegenstand kommt aus `item.rs` dazwischen.
    pub fn arm(&self, cv: &mut Cv, g: &Arm) {
        let (r, q, s) = (self.r, self.q, self.s);
        let (u, m) = (r.u, r.mu);
        let bulge = 0.02 * u * g.s;
        // breite Arme tiefer ansetzen, damit die Rundung nicht über die Schulterlinie ragt
        let top = (g.sh.0, g.sh.1 + (0.152 * m * 1.14 - 0.125).max(0.0) * u);
        let c = [top, { let p = lp(g.sh, g.el, 0.45); (p.0 + bulge, p.1) }, g.el, { let p = lp(g.el, g.ha, 0.35); (p.0 + bulge, p.1) }, g.ha];
        let w = [0.152 * m * u, 0.150 * m * u, 0.106 * m * u, 0.117 * m * u, 0.064 * m.powf(0.6) * u];
        // Übergang in die Schulter: innen oben ausgeblendet statt mit rundem Gelenk abgesetzt
        let seam = ((g.sh.0 - g.s * 0.13 * u, g.sh.1 - 0.07 * u), (g.sh.0 + g.s * 0.01 * u, g.sh.1 + 0.10 * u));
        if self.a.race == Race::Kraehenvolk {
            self.arm_feathers(cv, g, &c);
        }
        let bare = matches!(s.sleeve, Sleeve::Bare | Sleeve::Short | Sleeve::Rolled) || self.bony() && s.sleeve == Sleeve::Wide;
        if bare {
            self.bare_limb(cv, &c, &w, 0.11, Some(seam));
        }
        let part = |t0: f32, t1: f32, f: f32, o: f32| -> (Vec<P>, Vec<f32>) {
            const N: usize = 9;
            let t = |i: usize| lerp(t0, t1, i as f32 / (N - 1) as f32);
            let ww = w.map(|v| (v, 0.0));
            ((0..N).map(|i| along(&c, t(i))).collect(), (0..N).map(|i| along(&ww, t(i)).0 * f + o * u).collect())
        };
        let folds = |l: &mut Layer, n: usize| {
            for i in 0..n {
                let t = 0.12 + i as f32 / n as f32 * 0.82;
                let k = along(&c, t);
                let e = along(&c, (t + 0.05).min(1.0));
                let (dx, dy) = (e.0 - k.0, e.1 - k.1);
                let d = (dx * dx + dy * dy).sqrt().max(1.0);
                let nn = (-dy / d, dx / d);
                let hw = 0.18 * u * m;
                let sg = if i % 2 == 0 { 1.0 } else { -1.0 };
                l.fold(&[(k.0 - nn.0 * hw * sg, k.1 - nn.1 * hw * sg), (k.0 + dx, k.1 + dy), (k.0 + nn.0 * hw * 0.5 * sg + dx * 2.0, k.1 + nn.1 * hw * 0.5 * sg + dy * 2.0)], 0.04 * u, 0.9);
            }
        };
        match s.sleeve {
            Sleeve::Bare => {
                if s.top == Top::Wrap {
                    let (p, w) = part(0.0, 0.2, 1.12, 0.02);
                    cv.plain(&limb(&p, &w), s.c_top, Mat::cloth(0.1 * u).fade(seam.0, seam.1));
                }
            }
            Sleeve::Short => {
                let (p, w) = part(0.0, 0.36, 1.12, 0.02);
                if g.s > 0.0 || s.top != Top::Rags {
                    cv.part(&limb(&p, &w), s.c_sleeve, Mat::cloth(0.1 * u).fade(seam.0, seam.1), |l| folds(l, 6));
                }
            }
            Sleeve::Rolled => {
                let (p, w) = part(0.0, 0.56, 1.14, 0.02);
                cv.part(&limb(&p, &w), s.c_sleeve, Mat::cloth(0.1 * u).fade(seam.0, seam.1), |l| folds(l, 7));
                let (p, w) = part(0.53, 0.60, 1.18, 0.03);
                cv.plain(&taper(&p, &w), s.c_sleeve.mul(1.06), Mat::cloth(0.05 * u));
            }
            Sleeve::Tight | Sleeve::Leather | Sleeve::Chain | Sleeve::Plate => {
                let (p, w2) = part(0.0, 0.99, 1.08, 0.014);
                let (col, mat) = match s.sleeve {
                    Sleeve::Leather => (s.c_sleeve, Mat::leather(0.11 * u)),
                    Sleeve::Chain => (q.metal.mul(0.92), Mat::metal(0.11 * u).tex(Tex::Chain)),
                    Sleeve::Plate => (q.metal.mul(0.5), Mat::metal(0.11 * u).tex(Tex::Chain)),
                    _ => (s.c_sleeve, Mat::cloth(0.11 * u)),
                };
                cv.part(&limb(&p, &w2), col, mat.fade(seam.0, seam.1), |l| {
                    if matches!(s.sleeve, Sleeve::Tight | Sleeve::Leather) {
                        folds(l, 9);
                    }
                });
                if s.sleeve == Sleeve::Plate {
                    self.plate_arm(cv, g, &c, &w);
                }
            }
            Sleeve::Puff => {
                let (p, w2) = part(0.4, 0.99, 1.1, 0.012);
                cv.part(&limb(&p, &w2), s.c_sleeve.mul(0.8), Mat::cloth(0.1 * u), |l| folds(l, 9));
                let k = along(&c, 0.2);
                let (dx, dy) = (g.el.0 - g.sh.0, g.el.1 - g.sh.1);
                let ang = dy.atan2(dx).to_degrees() - 90.0;
                cv.at(k, ang, 1.0, 1.0, |cv| {
                    let (a, b) = (0.25 * u * m.sqrt(), 0.36 * u);
                    let path = blob(&[(0.0, -b * 0.95), (a * 0.8, -b * 0.7), (a, 0.0), (a * 0.6, b * 0.85), (0.0, b), (-a * 0.6, b * 0.85), (-a, 0.0), (-a * 0.8, -b * 0.7)]);
                    cv.part(&path, s.c_sleeve, Mat::cloth(0.13 * u), |l| {
                        for i in -2..3 {
                            let x = i as f32 * 0.4 * a;
                            l.fill(&taper(&[(x * 0.5, -b), (x * 1.1, 0.0), (x * 0.5, b)], &[0.0, a * 0.12, 0.0]), if s.skirt == Skirt::Motley { q.c1 } else { q.c2 }, 0.9);
                            l.fold(&[(x * 0.6 + 4., -b), (x * 1.2 + 6., 0.0), (x * 0.6 + 4., b)], 0.03 * u, 1.0);
                        }
                    });
                    cv.plain(&taper(&[(-a * 0.65, b * 0.9), (0.0, b), (a * 0.65, b * 0.9)], &[0.03 * u]), s.trim.unwrap_or(q.trim), Mat::cloth(3.0));
                });
            }
            Sleeve::Wide => {
                // weiter Ärmel, Öffnung am Handgelenk hängt nach unten
                if !bare {
                    let (p, w2) = part(0.45, 0.98, 1.05, 0.008);
                    cv.part(&limb(&p, &w2), s.c_sleeve.mul(0.55), Mat::cloth(0.1 * u), |l| folds(l, 9));
                }
                let e = lp(g.el, g.ha, 0.80);
                let (dx, dy) = (g.ha.0 - g.el.0, g.ha.1 - g.el.1);
                let d = (dx * dx + dy * dy).sqrt().max(1.0);
                let (ax, ay) = (dx / d, dy / d);
                let mut n = (-ay, ax);
                if n.1 < 0.0 {
                    n = (-n.0, -n.1);
                }
                let drop = (0.24 + 0.42 * ax.abs().max(if ay < 0.0 { 1.0 } else { 0.0 })) * u;
                let hw = w[0] * 1.12 + 0.02 * u;
                // Ober- und Unterkante des Ärmels
                let up = |p: P, k: f32| (p.0 - n.0 * k, p.1 - n.1 * k);
                let dn = (e.0 + n.0 * drop * 0.6 - ax * 0.05 * u, e.1 + n.1 * drop * 0.6 + drop * 0.45);
                let top = up(e, 0.12 * u);
                // Innenseite der Öffnung
                let mo = blob(&[top, (e.0 + ax * 0.09 * u, e.1 + ay * 0.09 * u), (lp(e, dn, 0.6).0 + ax * 0.09 * u, lp(e, dn, 0.6).1 + ay * 0.05 * u), dn, lp(top, dn, 0.5)]);
                let sx = g.s;
                let sleeve = edges(&[
                    &[(g.sh.0 - sx * hw * 0.55, g.sh.1 - hw * 0.72), (g.sh.0 + sx * hw * 0.45, g.sh.1 - hw * 0.62), (g.sh.0 + sx * hw * 1.02, g.sh.1 + hw * 0.35), { let p = lp(g.sh, g.el, 0.6); if ay < 0.3 { (p.0 + sx * hw * 0.95, p.1) } else { (p.0 + sx * hw * 1.05, p.1) } }, up(lp(g.el, g.ha, 0.15), 0.13 * u), top],
                    &[top, (lp(top, dn, 0.5).0 + ax * 0.02 * u, lp(top, dn, 0.5).1), dn],
                    &[dn, { let p = lp(g.el, dn, 0.35); (p.0 - sx * 0.10 * u, p.1 + 0.10 * u) }, (lp(g.sh, g.el, 0.7).0 - sx * hw * 1.0, lp(g.sh, g.el, 0.7).1 + 0.02 * u), (g.sh.0 - sx * hw * 0.85, g.sh.1 + hw * 0.9)],
                ]);
                cv.plain(&mo, s.c_sleeve.mul(0.38), Mat::cloth(0.05 * u).shade(0.3));
                self.arm_front(cv, g, &c, &w);
                let t = s.trim;
                cv.part(&sleeve, s.c_sleeve, Mat::cloth(0.13 * u).fade(seam.0, seam.1), |l| {
                    for i in 0..5 {
                        let f = i as f32 / 4.0;
                        let a = lp(g.sh, g.el, 0.25 + f * 0.6);
                        let b = lp(top, dn, 0.25 + f * 0.7);
                        l.fold(&[a, (lp(a, b, 0.5).0, lp(a, b, 0.5).1 + 0.10 * u), b, (b.0 + ax * 30., b.1 + ay * 30.)], 0.05 * u, 1.0);
                    }
                    if let Some(t) = t {
                        let o = |p: P| (p.0 - ax * 0.045 * u, p.1 - ay * 0.045 * u);
                        l.stroke(&line(&[o(top), o((lp(top, dn, 0.5).0 + ax * 0.02 * u, lp(top, dn, 0.5).1)), o(dn)]), 0.075 * u, t, 0.95);
                        l.stroke(&line(&[(top.0 - ax * 0.09 * u, top.1 - ay * 0.09 * u), (dn.0 - ax * 0.09 * u, dn.1 - ay * 0.09 * u)]), 1.6, C(0., 0., 0.), 0.45);
                    }
                });
                return;
            }
        }
        if s.top == Top::Vest {
            // Armloch der Weste liegt über dem Ärmelansatz
            let p = |x: f32, y: f32| r.p(g.s * x, y);
            let k = r.sw;
            let path = edges(&[&[p(k * 0.45, -0.12), p(k * 0.62, -0.10), p(k * 0.80, -0.045)], &[p(k * 0.80, -0.045), p(k * 0.83, 0.10), p(k * 0.80, 0.26), p(r.chest * 0.93, 0.44)], &[p(r.chest * 0.93, 0.44), p(k * 0.6, 0.46), p(k * 0.45, 0.2), p(k * 0.45, -0.12)]]);
            cv.part(&path, s.c_top, Mat::leather(0.10 * u).fade(p(k * 0.52, 0.0), p(k * 0.70, 0.0)), |l| {
                l.stroke(&line(&[p(k * 0.80, -0.045), p(k * 0.83, 0.10), p(k * 0.80, 0.26), p(r.chest * 0.93, 0.44)]), 0.05 * u, s.c_top.mul(0.65), 0.7);
            });
        }
        self.arm_front(cv, g, &c, &w);
    }
    /// Unterarmschutz, Handschuh-Stulpen.
    fn arm_front(&self, cv: &mut Cv, g: &Arm, c: &[P; 5], w: &[f32; 5]) {
        let q = self.q;
        let u = self.r.u;
        let ww = w.map(|v| (v, 0.0));
        let seg = |t0: f32, t1: f32, f: f32, o: f32| -> tiny_skia::Path {
            let p: Vec<P> = (0..4).map(|i| along(c, lerp(t0, t1, i as f32 / 3.0))).collect();
            let v: Vec<f32> = (0..4).map(|i| along(&ww, lerp(t0, t1, i as f32 / 3.0)).0 * f + o * u).collect();
            taper(&p, &v)
        };
        match self.s.gloves {
            Gloves::Leder => {
                cv.part(&seg(0.72, 1.0, 1.12, 0.03), q.leather.mul(0.85), Mat::leather(0.07 * u), |l| self.wear_marks(l, lp(g.el, g.ha, 0.7), (10., 14.), 8, 81));
                cv.plain(&seg(0.70, 0.76, 1.16, 0.045), q.leather.mul(1.1), Mat::leather(0.03 * u));
            }
            Gloves::Platte => {
                cv.part(&seg(0.62, 1.0, 1.15, 0.03), q.metal, Mat::metal(0.08 * u), |l| {
                    l.stroke(&line(&[along(c, 0.62), along(c, 0.82), along(c, 1.0)]), 1.6, C(1., 1., 1.), 0.4);
                });
                cv.plain(&seg(0.60, 0.68, 1.2, 0.055), self.s.trim.unwrap_or(q.metal.mul(1.2)), Mat::metal(0.03 * u));
            }
            Gloves::Armschienen => {
                cv.part(&seg(0.60, 0.93, 1.14, 0.022), q.leather, Mat::leather(0.07 * u), |l| {
                    for t in [0.66, 0.76, 0.86] {
                        let (a, b) = (along(c, t), along(c, t + 0.02));
                        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                        let d = (dx * dx + dy * dy).sqrt().max(0.1);
                        let n = (-dy / d * 0.16 * u, dx / d * 0.16 * u);
                        l.stroke(&line(&[(a.0 - n.0, a.1 - n.1), (a.0 + n.0, a.1 + n.1)]), 0.036 * u, q.leather.mul(0.5), 0.95);
                        l.stud(a.0, a.1, 0.018 * u, q.trim);
                    }
                });
            }
            Gloves::Bandagen => {
                cv.part(&seg(0.60, 1.0, 1.08, 0.008), C(0.72, 0.66, 0.54), Mat::cloth(0.06 * u), |l| {
                    for i in 0..9 {
                        let (a, b) = (along(c, 0.6 + i as f32 * 0.05), along(c, 0.64 + i as f32 * 0.05));
                        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                        let n = (-dy * 1.6, dx * 1.6);
                        l.stroke(&line(&[(a.0 - n.0 - dx, a.1 - n.1 - dy), (a.0 + n.0 + dx, a.1 + n.1 + dy)]), 1.4, C(0.2, 0.14, 0.08), 0.6);
                    }
                });
            }
            _ => {}
        }
    }
    fn plate_arm(&self, cv: &mut Cv, g: &Arm, c: &[P; 5], w: &[f32; 5]) {
        let q = self.q;
        let u = self.r.u;
        let edge = self.s.trim.unwrap_or(q.metal.mul(1.2));
        let (a, b) = (along(c, 0.12), along(c, 0.44));
        cv.part(&taper(&[a, lp(a, b, 0.5), b], &[w[1] * 1.15, w[1] * 1.18, w[2] * 1.2]), q.metal, Mat::metal(0.11 * u), |l| {
            l.seam(&[(lp(a, b, 0.6).0 - 0.2 * u, lp(a, b, 0.6).1), (lp(a, b, 0.6).0 + 0.2 * u, lp(a, b, 0.6).1)], 2.0);
        });
        let e = g.el;
        let k = w[2] * 1.35;
        let p = blob(&[(e.0, e.1 - k * 1.2), (e.0 + k, e.1 - k * 0.3), (e.0 + k * 0.7, e.1 + k), (e.0 - k * 0.7, e.1 + k), (e.0 - k, e.1 - k * 0.3)]);
        cv.part(&p, q.metal, Mat::metal(0.08 * u), |l| l.stroke(&p, 0.035 * u, edge, 1.0));
        if self.a.outfit == Outfit::Dunkel {
            cv.plain(&taper(&[(e.0 + g.s * 0.05 * u, e.1), (e.0 + g.s * 0.16 * u, e.1 - 0.02 * u), (e.0 + g.s * 0.3 * u, e.1 - 0.12 * u)], &[0.05 * u, 0.03 * u, 0.0]), q.metal, Mat::metal(0.03 * u));
        }
    }

    fn hand_look(&self) -> (C, Mat) {
        let u = self.r.u;
        match self.s.gloves {
            Gloves::Leder => (self.q.leather.mul(0.8), Mat::leather(0.045 * u)),
            Gloves::Platte => (self.q.metal, Mat::metal(0.045 * u)),
            _ => (self.paw_col(), self.skin_mat(0.045 * u)),
        }
    }
    /// Faust um einen Griff; `deg` = Neigung des Griffs (0 = senkrecht).
    pub fn fist(&self, cv: &mut Cv, g: &Arm, deg: f32) {
        let u = self.r.u * lerp(1.0, self.r.mu, 0.4) * 1.08;
        let (c, m) = self.hand_look();
        let m = m.line(0.6);
        cv.at(g.ha, deg, g.s, 1.0, |cv| {
            // Handrücken außen, Finger greifen nach innen herum
            let back = blob(&[(0.10 * u, -0.13 * u), (0.115 * u, 0.02 * u), (0.08 * u, 0.15 * u), (-0.05 * u, 0.15 * u), (-0.09 * u, 0.0), (-0.05 * u, -0.14 * u)]);
            cv.plain(&back, c.mul(0.92), m);
            for i in 0..4 {
                let y = (-0.095 + i as f32 * 0.066) * u;
                let l = [0.098, 0.108, 0.102, 0.085][i] * u;
                let p = limb(&[(0.075 * u, y - 0.006 * u), (0.0, y), (-l, y + 0.008 * u)], &[0.036 * u, 0.037 * u, 0.031 * u]);
                cv.part(&p, c, m, |l| {
                    l.stroke(&line(&[(-0.02 * u, y - 0.03 * u), (-0.016 * u, y + 0.03 * u)]), 1.2, c.dark(0.7), 0.45);
                });
            }
            cv.plain(&limb(&[(0.06 * u, -0.10 * u), (-0.01 * u, -0.145 * u), (-0.075 * u, -0.135 * u)], &[0.045 * u, 0.038 * u, 0.03 * u]), c, m);
        });
    }
    /// Offene Hand; `deg` 0 = Finger nach unten, `cast` = gespreizt.
    pub fn open_hand(&self, cv: &mut Cv, g: &Arm, deg: f32, cast: bool) {
        let u = self.r.u * lerp(1.0, self.r.mu, 0.4) * 1.14;
        let (c, m) = self.hand_look();
        let claw = matches!(self.a.race, Race::Echse | Race::Drachenblut | Race::Goblin | Race::Kraehenvolk | Race::Fuchsvolk) && !matches!(self.s.gloves, Gloves::Leder | Gloves::Platte);
        let bare = !matches!(self.s.gloves, Gloves::Leder | Gloves::Platte);
        // nackte Handgelenke gehen ohne Naht in den Unterarm über
        let wrist = |m: Mat| if bare { m.fade((0.0, -0.07 * u), (0.0, 0.035 * u)) } else { m };
        cv.at(g.ha, deg, -g.s, 1.0, |cv| {
            // x positiv = Daumenseite (zum Körper); Finger und Handfläche bilden eine Silhouette
            let mut b = Pb::new();
            let palm = blob(&[(-0.056 * u, -0.07 * u), (-0.095 * u, 0.06 * u), (-0.088 * u, 0.18 * u), (0.0, 0.21 * u), (0.084 * u, 0.18 * u), (0.086 * u, 0.06 * u), (0.052 * u, -0.07 * u)]);
            b.add(&palm);
            let fingers: Vec<[P; 4]> = [-0.068f32, -0.024, 0.022, 0.064]
                .into_iter()
                .enumerate()
                .map(|(i, x)| {
                    let ln = [0.145, 0.19, 0.205, 0.175][i] * if cast { 0.85 } else { 1.0 };
                    // gespreizt beim Zaubern, sonst locker nebeneinander und leicht gekrümmt
                    let a = if cast { x * 6.0 } else { x * 0.7 - 0.05 };
                    let curl = if cast { 0.0 } else { 0.10 + 0.05 * (3 - i) as f32 };
                    let at = |t: f32| ((x + (a * t + curl * t * t).sin() * ln * t) * u, (0.165 + (a * t).cos() * ln * t) * u);
                    [at(0.0), at(0.4), at(0.75), at(1.0)]
                })
                .collect();
            for f in &fingers {
                b.limb(f, &[0.030 * u, 0.029 * u, 0.025 * u, 0.017 * u]);
            }
            let th: [P; 4] = if cast { [(0.04, 0.03), (0.105, 0.075), (0.165, 0.10), (0.215, 0.10)] } else { [(0.04, 0.03), (0.092, 0.10), (0.108, 0.17), (0.094, 0.235)] }.map(|p| (p.0 * u, p.1 * u));
            b.limb(&th, &[0.036 * u, 0.036 * u, 0.029 * u, 0.018 * u]);
            cv.part(&b.done(), c, wrist(m.line(0.0)), |l| {
                for i in 0..3 {
                    // Fugen zwischen den Fingern
                    let (f, h) = (&fingers[i], &fingers[i + 1]);
                    let v: Vec<P> = (0..4).map(|j| lp(f[j], h[j], 0.5)).collect();
                    if !cast {
                        l.fill(&taper(&v, &[0.2, 0.007 * u, 0.008 * u, 0.006 * u]), c.dark(0.85), 0.75);
                    }
                    l.soft(v[0].0, v[0].1 + 0.01 * u, 0.012 * u, 0.03 * u, c.dark(0.7), 0.6);
                }
                for f in &fingers {
                    // Knöchel, Glieder, Nägel
                    l.soft(f[0].0 - 0.004 * u, f[0].1 - 0.005 * u, 0.022 * u, 0.018 * u, c.light(0.5), 0.45);
                    l.stroke(&line(&[(f[1].0 - 0.02 * u, f[1].1), (f[1].0 + 0.02 * u, f[1].1 + 0.003 * u)]), 1.0, c.dark(0.7), 0.4);
                    if !claw && !matches!(self.s.gloves, Gloves::Leder | Gloves::Platte) {
                        l.fill(&oval(f[3].0, f[3].1 - 0.001 * u, 0.010 * u, 0.014 * u), c.light(0.45), 0.6);
                    }
                }
                l.fill(&taper(&[lp(th[0], th[1], 0.6), (0.066 * u, 0.13 * u), (0.074 * u, 0.19 * u)], &[0.2, 0.008 * u, 0.3]), c.dark(0.8), 0.6);
            });
            if claw {
                for f in fingers.iter().chain([&th]) {
                    let (e, q) = (f[3], f[2]);
                    let d = ((e.0 - q.0).powi(2) + (e.1 - q.1).powi(2)).sqrt().max(0.01);
                    let n = ((e.0 - q.0) / d, (e.1 - q.1) / d);
                    cv.plain(&taper(&[e, (e.0 + n.0 * 0.075 * u, e.1 + n.1 * 0.075 * u)], &[0.018 * u, 0.0]), C(0.13, 0.11, 0.11), Mat::bone(2.0));
                }
            }
        });
    }
    pub fn palm_up(&self, cv: &mut Cv, g: &Arm) {
        let u = self.r.u * lerp(1.0, self.r.mu, 0.4);
        let (c, m) = self.hand_look();
        cv.at(g.ha, 0.0, g.s, 1.0, |cv| {
            let palm = blob(&[(-0.10 * u, -0.03 * u), (0.0, 0.0), (0.12 * u, -0.045 * u), (0.13 * u, 0.02 * u), (0.05 * u, 0.09 * u), (-0.05 * u, 0.09 * u), (-0.11 * u, 0.03 * u)]);
            for i in 0..4 {
                let x = 0.10 + i as f32 * 0.012;
                let y = 0.03 - i as f32 * 0.022;
                cv.plain(&limb(&[(x * 0.6 * u, y * u), ((x + 0.07) * u, (y - 0.01) * u), ((x + 0.12) * u, (y - 0.075) * u)], &[0.03 * u, 0.027 * u, 0.018 * u]), c, m);
            }
            cv.plain(&palm, c, m);
            cv.plain(&limb(&[(-0.06 * u, 0.03 * u), (-0.13 * u, -0.01 * u), (-0.14 * u, -0.085 * u)], &[0.036 * u, 0.03 * u, 0.02 * u]), c, m);
        });
    }

    // ------------------------------------------------------------ Schultern, Kragen

    pub fn shoulders(&self, cv: &mut Cv) {
        let (r, q) = (self.r, self.q);
        let u = r.u;
        let kind = self.s.shoulders;
        if matches!(kind, Shoulders::Keine | Shoulders::Passend) {
            return;
        }
        let edge = self.s.trim.unwrap_or(q.metal.mul(1.2));
        for g in &r.arms {
            let sd = g.s;
            // leichte Drehung mit dem Oberarm
            let lift = (g.el.0 - g.sh.0).atan2(g.el.1 - g.sh.1).to_degrees() * -0.35;
            let k = lerp(1.0, r.mu, 0.5) * u;
            cv.at((g.sh.0, g.sh.1 - 0.02 * u), lift, sd, 1.0, |cv| match kind {
                Shoulders::Leder | Shoulders::Platte | Shoulders::Stacheln => {
                    let metal = kind != Shoulders::Leder;
                    let (c, m) = if metal { (q.metal, Mat::metal(0.12 * u)) } else { (q.leather, Mat::leather(0.10 * u)) };
                    let ec = if metal { edge } else { q.leather.mul(0.55) };
                    for i in (0..3).rev() {
                        let y = i as f32 * 0.135 * k;
                        let w = (0.265 - i as f32 * 0.018) * k;
                        let p = edges(&[&[(-w * 0.95, y - 0.02 * k), (-w * 0.55, y - 0.17 * k), (w * 0.2, y - 0.2 * k), (w * 0.9, y - 0.06 * k), (w * 1.05, y + 0.13 * k)], &[(w * 0.3, y + 0.19 * k), (-w * 0.7, y + 0.15 * k)]]);
                        cv.part(&p, c.mul(1.0 - i as f32 * 0.06), m, |l| {
                            l.stroke(&line(&[(w * 1.05, y + 0.125 * k), (w * 0.3, y + 0.18 * k), (-w * 0.7, y + 0.14 * k)]), 0.045 * k, ec, 0.95);
                            for t in [-0.45f32, 0.2, 0.8] {
                                l.stud(t * w, y + (0.10 - 0.02 * t) * k, 0.018 * k, if metal { ec.mul(1.1) } else { q.trim });
                            }
                            self.wear_marks(l, (0.0, y), (w, 0.12 * k), 8, 91 + i as u64);
                        });
                    }
                    if kind == Shoulders::Stacheln {
                        for (x, a) in [(-0.10f32, -0.25f32), (0.06, 0.3), (0.2, 0.9)] {
                            let b = (x * k, (-0.13 + x * x * 1.6) * k);
                            let e = (b.0 + a.sin() * 0.36 * k, b.1 - a.cos() * 0.36 * k);
                            let md = lp(b, e, 0.5);
                            cv.plain(&taper(&[b, (md.0 - 0.02 * k, md.1), e], &[0.055 * k, 0.034 * k, 0.0]), q.metal.mul(1.1), Mat::metal(0.035 * k));
                        }
                    }
                }
                Shoulders::Fell | Shoulders::Federn => {
                    let feather = kind == Shoulders::Federn;
                    let gd: Vec<Vec<P>> = [(-0.34f32, -0.10f32, -0.34f32, 0.28f32), (-0.12, -0.20, -0.10, 0.42), (0.10, -0.19, 0.20, 0.44), (0.20, -0.08, 0.36, 0.26)]
                        .iter()
                        .map(|v| {
                            let (a, b) = ((v.0 * k, v.1 * k), (v.2 * k, v.3 * k));
                            let m = lp(a, b, 0.5);
                            vec![a, (m.0 + 0.05 * k, m.1 - 0.05 * k), b]
                        })
                        .collect();
                    if feather {
                        let c = q.c1.mul(0.7);
                        for row in 0..2 {
                            for i in 0..8 {
                                let t = i as f32 / 7.0 * (gd.len() - 1) as f32;
                                let j = (t as usize).min(gd.len() - 2);
                                let f = t - j as f32;
                                let s = 1.0 - row as f32 * 0.32;
                                let v: Vec<P> = (0..3).map(|n| { let p = lp(gd[j][n], gd[j + 1][n], f); let r0 = lp(gd[j][0], gd[j + 1][0], f); lp(r0, p, s) }).collect();
                                feather_shape(cv, &v, 0.05 * k, if (i + row) % 3 == 0 { q.c2 } else { c });
                            }
                        }
                    } else {
                        let c = q.leather.mix(C(0.5, 0.45, 0.4), 0.55);
                        cv.strands(&Strands { guides: &gd, n: 26, w: 0.045 * k, jitter: 7.0, seed: 95 }, None, c, Mat::hair(0.11 * u).tex(Tex::Fur));
                    }
                }
                Shoulders::Schaedel => {
                    let p = blob(&[(-0.24 * k, 0.0), (-0.12 * k, -0.18 * k), (0.12 * k, -0.17 * k), (0.27 * k, 0.05 * k), (0.2 * k, 0.2 * k), (-0.1 * k, 0.17 * k)]);
                    cv.plain(&p, q.leather, Mat::leather(0.1 * u));
                    skull(cv, (0.05 * k, -0.02 * k), 0.17 * k, C(0.78, 0.73, 0.6), None);
                }
                _ => {}
            });
        }
    }

    /// Kragen; der Schulterkragen liegt über den Ärmeln und kommt daher später (`late`).
    pub fn collar(&self, cv: &mut Cv, late: bool) {
        let (r, q, s) = (self.r, self.q, self.s);
        if (s.collar == Collar::Mantle) != late {
            return;
        }
        let u = r.u;
        let n = r.neck_w;
        let p = |x, y| r.p(x, y);
        match s.collar {
            Collar::None | Collar::Open => {
                if s.collar == Collar::Open && s.top == Top::Vest {
                    for sd in [1.0f32, -1.0] {
                        let f = edges(&[&[p(sd * (n + 0.02), -0.2), p(sd * (n + 0.18), -0.06), p(sd * 0.22, 0.12)], &[p(sd * 0.05, 0.26), p(sd * (n + 0.02), -0.2)]]);
                        cv.plain(&f, s.c_sleeve.mul(1.08), Mat::cloth(0.05 * u));
                    }
                }
            }
            Collar::Round => {
                let c = [p(-n - 0.03, -0.19), p(-n * 0.6, -0.06), p(0.0, -0.015), p(n * 0.6, -0.06), p(n + 0.03, -0.19)];
                cv.plain(&taper(&c, &[0.04 * u]), s.trim.unwrap_or(s.c_top.mul(0.8)), Mat::cloth(0.03 * u));
            }
            Collar::High | Collar::Stand => {
                // hoher Stoffkragen in Lagen
                let c = if s.collar == Collar::Stand { s.trim.unwrap_or(q.c2) } else { s.c_sleeve.mul(0.85) };
                for (i, (y, w)) in [(-0.10f32, 0.085f32), (-0.2, 0.075)].into_iter().enumerate() {
                    let g = n + 0.05 - i as f32 * 0.015;
                    let v = [p(-g, y - 0.09), p(-g * 0.6, y + 0.01), p(0.0, y + 0.05), p(g * 0.6, y + 0.01), p(g, y - 0.09)];
                    cv.part(&taper(&v, &[w * u]), c, Mat::cloth(0.06 * u), |l| {
                        l.fold(&[p(-g, y - 0.08), p(0.0, y + 0.07), p(g, y - 0.1)], 0.04 * u, 0.9);
                        l.fold(&[p(-g * 0.4, y - 0.05), p(0.1, y + 0.03), p(g, y - 0.02)], 0.03 * u, 0.8);
                    });
                }
            }
            Collar::Ruff => {
                let mut b = Pb::new();
                let m = 17;
                for i in 0..m {
                    let t = i as f32 / (m - 1) as f32 * 2.0 - 1.0;
                    let c = p(t * (n + 0.13), -0.17 + 0.14 * (1.0 - t * t));
                    b.oval(c.0, c.1, 0.045 * u, 0.075 * u);
                }
                cv.part(&b.done(), C(0.84, 0.81, 0.74), Mat::cloth(0.03 * u), |l| {
                    for i in 0..m {
                        let t = i as f32 / (m - 1) as f32 * 2.0 - 1.0;
                        let c = p(t * (n + 0.13), -0.17 + 0.14 * (1.0 - t * t));
                        l.fill(&oval(c.0, c.1 + 0.02 * u, 0.018 * u, 0.045 * u), C(0.3, 0.28, 0.3), 0.6);
                    }
                });
            }
            Collar::Stole => {
                let t = s.trim.unwrap_or(q.c2);
                for sd in [1.0f32, -1.0] {
                    let c = [p(sd * (n * 0.75), -0.27), p(sd * (n + 0.07), -0.12), p(sd * 0.23, 0.12), p(sd * 0.18, 0.4)];
                    cv.part(&taper(&c, &[0.07 * u, 0.085 * u, 0.085 * u, 0.085 * u]), t, Mat::cloth(0.05 * u), |l| {
                        l.stroke(&taper(&c, &[0.07 * u, 0.085 * u, 0.085 * u, 0.085 * u]), 0.045 * u, t.mul(0.55), 0.9);
                    });
                }
            }
            Collar::Mantle => {
                // Schulterkragen mit Borte
                let t = s.trim.unwrap_or(q.c2);
                let x = r.sw + 0.09;
                let path = edges(&[&[p(-n - 0.02, -0.26), p(-r.sw * 0.6, -0.13), p(-x * 0.97, 0.03), p(-x, 0.22)], &[p(-r.chest * 0.8, 0.36), p(0.0, 0.62), p(r.chest * 0.8, 0.36)], &[p(x, 0.22), p(x * 0.97, 0.03), p(r.sw * 0.6, -0.13), p(n + 0.02, -0.26)], &[p(n * 0.6, -0.08), p(0.0, 0.0), p(-n * 0.6, -0.08)]]);
                cv.part(&path, s.c_top.mul(1.05), Mat::cloth(0.12 * u), |l| {
                    let e = [p(-x - 0.03, 0.2), p(-r.chest * 0.8, 0.33), p(0.0, 0.59), p(r.chest * 0.8, 0.33), p(x + 0.03, 0.2)];
                    l.stroke(&line(&e), 0.11 * u, t, 0.95);
                    let e2: Vec<P> = e.iter().map(|p| (p.0, p.1 - 0.06 * u)).collect();
                    l.stroke(&line(&e2), 1.8, C(0., 0., 0.), 0.5);
                    for sd in [-1.0f32, 1.0] {
                        l.fold(&[p(sd * r.sw * 0.4, -0.12), p(sd * r.sw * 0.6, 0.1), p(sd * r.sw * 0.7, 0.4)], 0.05 * u, 0.9);
                        l.fold(&[p(sd * 0.12, 0.0), p(sd * 0.16, 0.2), p(sd * 0.12, 0.5)], 0.045 * u, 0.9);
                        l.stroke(&line(&[p(sd * (n + 0.03), -0.24), p(sd * n * 0.8, -0.05), p(0.0, 0.03)]), 0.07 * u, t, 0.95);
                    }
                });
                let k = p(0.0, 0.08);
                cv.plain(&oval(k.0, k.1, 0.062 * u, 0.07 * u), q.trim, Mat::metal(0.03 * u));
                gem(cv, k, 0.042 * u, q.magic);
            }
            Collar::Gorget => {
                let edge = s.trim.unwrap_or(q.metal.mul(1.2));
                for (y, g, w) in [(-0.03f32, n + 0.12, 0.09f32), (-0.15, n + 0.06, 0.08)] {
                    let v = [p(-g, y - 0.12), p(-g * 0.6, y), p(0.0, y + 0.05), p(g * 0.6, y), p(g, y - 0.12)];
                    cv.part(&taper(&v, &[w * u]), q.metal, Mat::metal(0.06 * u), |l| {
                        let e: Vec<P> = v.iter().map(|p| (p.0, p.1 - w * 0.85 * u)).collect();
                        l.stroke(&line(&e), 0.035 * u, edge, 0.9);
                    });
                }
            }
        }
        self.jewel(cv);
    }
    fn jewel(&self, cv: &mut Cv) {
        let (r, q) = (self.r, self.q);
        let u = r.u;
        let n = r.neck_w;
        let chain = |d: f32| [r.p(-n - 0.06, -0.17), r.p(-n * 0.75, d * 0.55), r.p(0.0, d), r.p(n * 0.75, d * 0.55), r.p(n + 0.06, -0.17)];
        match self.a.jewelry {
            Jewelry::Amulett | Jewelry::Heilig => {
                let c = chain(0.36);
                cv.stroke(&line(&c), 3.0, C(0.05, 0.04, 0.04), 0.5);
                cv.stroke(&line(&c), 1.7, q.trim.mul(1.1), 1.0);
                let k = (c[2].0, c[2].1 + 0.06 * u);
                if self.a.jewelry == Jewelry::Amulett {
                    cv.plain(&oval(k.0, k.1, 0.07 * u, 0.08 * u), q.trim, Mat::metal(0.03 * u));
                    gem(cv, k, 0.045 * u, q.magic);
                } else {
                    let mut b = Pb::new();
                    for i in 0..8 {
                        let a = i as f32 * std::f32::consts::FRAC_PI_4;
                        let l = if i % 2 == 0 { 0.13 } else { 0.085 } * u;
                        b.taper(&[k, (k.0 + a.sin() * l, k.1 - a.cos() * l)], &[0.028 * u, 0.004 * u]);
                    }
                    b.oval(k.0, k.1, 0.05 * u, 0.05 * u);
                    cv.plain(&b.done(), C(0.88, 0.70, 0.32), Mat::metal(0.03 * u));
                }
            }
            Jewelry::Zahnkette | Jewelry::Perlen => {
                let c = chain(0.24);
                cv.stroke(&line(&c), 2.0, C(0.2, 0.13, 0.08), 1.0);
                let teeth = self.a.jewelry == Jewelry::Zahnkette;
                for i in 0..13 {
                    let k = along(&c, i as f32 / 12.0);
                    if teeth {
                        if i % 2 == 0 {
                            cv.plain(&taper(&[k, (k.0 + 1.0, k.1 + 0.06 * u), (k.0 - 1.5, k.1 + 0.115 * u)], &[0.02 * u, 0.017 * u, 0.0]), C(0.85, 0.79, 0.64), Mat::bone(2.5));
                        } else {
                            cv.plain(&oval(k.0, k.1, 0.018 * u, 0.018 * u), q.c2, Mat::bone(2.0));
                        }
                    } else {
                        cv.plain(&oval(k.0, k.1, 0.034 * u, 0.034 * u), C(0.5, 0.26, 0.13), Mat::metal(0.02 * u));
                    }
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- gemeinsame Kleinteile

pub fn gem(cv: &mut Cv, k: P, s: f32, c: C) {
    cv.glow(k.0, k.1, s * 3.0, s * 3.0, c, 0.45);
    cv.plain(&poly(&[(k.0, k.1 - s * 1.2), (k.0 + s, k.1 - s * 0.2), (k.0 + s * 0.6, k.1 + s), (k.0 - s * 0.6, k.1 + s), (k.0 - s, k.1 - s * 0.2)]), c, Mat::metal(s * 0.6).line(0.7).ao(0.2));
    cv.flat(&poly(&[(k.0 - s * 0.1, k.1 - s * 0.95), (k.0 - s * 0.75, k.1 - s * 0.2), (k.0 - s * 0.1, k.1 - s * 0.1)]), C(1., 1., 1.), 0.65);
}
pub fn flask(cv: &mut Cv, k: P, s: f32, c: C) {
    let body = blob(&[(k.0 - s * 0.35, k.1 - s * 1.1), (k.0 + s * 0.35, k.1 - s * 1.1), (k.0 + s * 0.4, k.1 - s * 0.5), (k.0 + s, k.1 + s * 0.3), (k.0 + s * 0.6, k.1 + s), (k.0 - s * 0.6, k.1 + s), (k.0 - s, k.1 + s * 0.3), (k.0 - s * 0.4, k.1 - s * 0.5)]);
    cv.part(&body, C(0.55, 0.62, 0.62), Mat::metal(s * 0.5).line(0.9), |l| {
        l.fill(&edges(&[&[(k.0 - s * 1.2, k.1), (k.0, k.1 + s * 0.08), (k.0 + s * 1.2, k.1)], &[(k.0 + s * 1.2, k.1 + s * 1.3), (k.0 - s * 1.2, k.1 + s * 1.3)]]), c, 0.95);
        l.soft(k.0 + s * 0.2, k.1 + s * 0.6, s * 0.7, s * 0.4, c.light(0.5), 0.7);
    });
    cv.glow(k.0, k.1 + s * 0.4, s * 1.8, s * 1.8, c, 0.25);
    cv.flat(&taper(&[(k.0 - s * 0.6, k.1 + s * 0.1), (k.0 - s * 0.62, k.1 + s * 0.4), (k.0 - s * 0.4, k.1 + s * 0.7)], &[0.0, s * 0.09, 0.0]), C(1., 1., 1.), 0.8);
    cv.plain(&poly(&[(k.0 - s * 0.3, k.1 - s * 1.5), (k.0 + s * 0.3, k.1 - s * 1.5), (k.0 + s * 0.27, k.1 - s), (k.0 - s * 0.27, k.1 - s)]), C(0.5, 0.35, 0.2), Mat::wood(s * 0.3));
}
/// Einfaches Runenzeichen.
pub fn rune(l: &mut Layer, k: P, s: f32, i: usize, c: C, glow: bool) {
    const R: [&[(f32, f32)]; 8] = [
        &[(0., -1.), (0., 1.), (0., -1.), (0.7, -0.4), (0., 0.1)],
        &[(-0.6, 1.), (-0.6, -1.), (0.6, 1.), (0.6, -1.)],
        &[(0., -1.), (0.7, 0.), (0., 1.), (-0.7, 0.), (0., -1.)],
        &[(0., 1.), (0., -0.2), (-0.7, -1.), (0., -0.2), (0.7, -1.)],
        &[(-0.5, 1.), (-0.5, -1.), (0.6, -0.5), (-0.5, 0.), (0.6, 1.)],
        &[(0.5, -1.), (-0.5, -0.2), (0.5, 0.3), (-0.4, 1.)],
        &[(0., 1.), (0., -1.), (-0.6, -0.3), (0., -1.), (0.6, -0.3)],
        &[(-0.6, -1.), (0.6, 1.), (0., 0.), (0.6, -1.), (-0.6, 1.)],
    ];
    let mut b = tiny_skia::PathBuilder::new();
    for (j, p) in R[i % 8].iter().enumerate() {
        let q = (k.0 + p.0 * s, k.1 + p.1 * s);
        if j == 0 { b.move_to(q.0, q.1) } else { b.line_to(q.0, q.1) }
    }
    if let Some(p) = b.finish() {
        if glow {
            l.soft(k.0, k.1, s * 2.0, s * 2.2, c, 0.4);
            l.stroke(&p, s * 0.5, c, 0.4);
            l.stroke(&p, s * 0.24, c.light(0.6), 1.0);
        } else {
            l.stroke(&p, s * 0.26, c, 0.9);
        }
    }
}
pub fn feather_shape(cv: &mut Cv, v: &[P], w: f32, c: C) {
    let p = taper(v, &[w * 0.3, w, w * 0.9, w * 0.12]);
    cv.part(&p, c, Mat::cloth(w * 0.8).ao(0.4).line(0.8), |l| {
        l.stroke(&line(v), w * 0.14, c.light(0.35), 0.8);
        let mut b = Pb::new();
        for i in 1..7 {
            let t = i as f32 / 7.0;
            let (k, e) = (along(v, t), along(v, (t + 0.14).min(1.0)));
            let (dx, dy) = (e.0 - k.0, e.1 - k.1);
            let d = (dx * dx + dy * dy).sqrt().max(0.1);
            for s in [-1.0f32, 1.0] {
                b.taper(&[k, (e.0 - dy / d * w * s, e.1 + dx / d * w * s)], &[w * 0.05, w * 0.03]);
            }
        }
        l.fill(&b.done(), c.dark(0.7), 0.6);
    });
}
/// Schädel, `s` = halbe Breite.
pub fn skull(cv: &mut Cv, k: P, s: f32, c: C, glow: Option<C>) {
    cv.at(k, 0.0, s, s, |cv| {
        let p = blob(&sym(0.0, &[(0.0, -1.1), (0.65, -0.95), (0.98, -0.3), (0.82, 0.25), (0.55, 0.5), (0.5, 1.0), (0.0, 1.12)]));
        cv.part(&p, c, Mat::bone(0.45).line(0.05), |l| {
            let d = C(0.05, 0.03, 0.04);
            for x in [-1.0f32, 1.0] {
                l.fill(&blob(&[(x * 0.16, 0.02), (x * 0.4, -0.22), (x * 0.68, -0.08), (x * 0.62, 0.26), (x * 0.32, 0.32)]), d, 0.95);
                if let Some(g) = glow {
                    l.soft(x * 0.42, 0.06, 0.28, 0.28, g, 1.0);
                    l.soft(x * 0.42, 0.06, 0.1, 0.1, C(1., 1., 1.), 1.0);
                }
            }
            l.fill(&poly(&[(0.0, 0.25), (0.13, 0.5), (0.0, 0.45), (-0.13, 0.5)]), d, 0.9);
            for i in -2..3 {
                l.stroke(&line(&[(i as f32 * 0.18, 0.68), (i as f32 * 0.17, 0.98)]), 0.05, d, 0.8);
            }
            l.stroke(&line(&[(-0.45, 0.82), (0.0, 0.86), (0.45, 0.82)]), 0.05, d, 0.8);
        });
    });
}
