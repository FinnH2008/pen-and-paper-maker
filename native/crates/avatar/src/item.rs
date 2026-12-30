//! Waffen und Gegenstände. Eigener Raum: Griffpunkt (0,0), nach oben = -y, 100 Einheiten = Kopfhöhe.

use crate::appearance::*;
use crate::canvas::*;
use crate::rig::{Arm, GROUND};
use crate::wear::{gem, rune, skull, Ctx};

impl Ctx<'_> {
    /// Arm samt Gegenstand in der richtigen Reihenfolge.
    pub fn arm_with_item(&self, cv: &mut Cv, g: &Arm) {
        use Item::*;
        let k = self.r.k;
        let deg = g.rot * g.s;
        self.arm(cv, g);
        // Abstand Hand → Boden entlang des Schafts
        let below = (GROUND + 4.0 - g.ha.1) / (g.rot.to_radians().cos().abs().max(0.3) * k);
        let draw = |cv: &mut Cv| cv.at(g.ha, deg, k * g.s, k, |cv| self.item(cv, g.item, below));
        match g.item {
            Leer => match self.a.pose {
                Pose::Kampfbereit => self.fist(cv, g, 0.0),
                Pose::Zaubernd => {
                    let d = (g.ha.0 - g.el.0).atan2(g.ha.1 - g.el.1).to_degrees();
                    self.open_hand(cv, g, -d, true);
                    let e = lp(g.el, g.ha, 1.25);
                    self.sparkle(cv, e, 0.16 * self.r.u);
                }
                _ => {
                    let d = (g.ha.0 - g.el.0).atan2(g.ha.1 - g.el.1).to_degrees();
                    // Hand in der Hüfte: Finger liegen nach vorn innen
                    let hip = d * g.s < -20.0;
                    if hip { self.fist(cv, g, -60.0 * g.s) } else { self.open_hand(cv, g, -d, false) }
                }
            },
            Rundschild | Wappenschild | Turmschild => {
                self.fist(cv, g, 90.0);
                let m = lp(g.el, g.ha, 0.75);
                cv.at((m.0, m.1 + 0.05 * self.r.u), g.s * 3.0, k * g.s, k, |cv| self.shield(cv, g.item, g.s));
            }
            Buch | Kugel | Trank | Schaedel | Magie => {
                if g.item == Buch {
                    draw(cv);
                    self.palm_up(cv, g);
                } else {
                    self.palm_up(cv, g);
                    draw(cv);
                    if g.item == Trank {
                        self.fist(cv, g, 0.0);
                        cv.at(g.ha, 0.0, k, k, |cv| self.potion_top(cv));
                    }
                }
            }
            Krug => {
                draw(cv);
                self.fist(cv, g, 0.0);
            }
            _ => {
                draw(cv);
                self.fist(cv, g, deg);
            }
        }
    }

    fn sparkle(&self, cv: &mut Cv, p: P, s: f32) {
        let c = self.q.magic;
        cv.glow(p.0, p.1, s * 3.2, s * 3.2, c, 0.7);
        cv.glow(p.0, p.1, s * 1.2, s * 1.2, c.light(0.6), 0.9);
        let mut g = Rng::new(p.0 as u64);
        for i in 0..3 {
            let a0 = i as f32 * 2.1;
            let v: Vec<P> = (0..6).map(|j| { let a = a0 + j as f32 * 0.55; let r = s * (0.7 + j as f32 * 0.24); (p.0 + a.cos() * r, p.1 + a.sin() * r * 0.75) }).collect();
            cv.flat(&taper(&v, &[0.4, s * 0.10, 0.2]), c.light(0.55), 0.85);
        }
        for _ in 0..9 {
            let (a, r) = (g.f() * std::f32::consts::TAU, g.r(1.0, 2.4) * s);
            cv.flat(&oval(p.0 + a.cos() * r, p.1 + a.sin() * r, s * 0.06, s * 0.06), c.light(0.7), 0.9);
        }
    }

    /// Schaft mit Griffwicklung.
    fn shaft(&self, cv: &mut Cv, y0: f32, y1: f32, w: f32, c: C) {
        cv.part(&taper(&[(0., y0), (0., (y0 + y1) * 0.5), (0., y1)], &[w]), c, Mat::wood(w * 0.8), |l| {
            let mut g = Rng::new(14);
            for _ in 0..12 {
                let y = g.r(y0, y1);
                l.stroke(&line(&[(g.s() * w * 0.6, y), (g.s() * w * 0.6, y + 26.)]), 0.8, c.dark(0.8), 0.6);
            }
        });
    }
    fn grip(&self, cv: &mut Cv, y0: f32, y1: f32, w: f32) {
        let c = self.q.leather.mul(0.75);
        cv.part(&taper(&[(0., y0), (0., y1)], &[w]), c, Mat::leather(w * 0.8), |l| {
            let mut y = y0;
            while y < y1 {
                l.stroke(&line(&[(-w, y + 3.), (w, y - 2.)]), 1.2, C(0., 0., 0.), 0.5);
                y += 5.0;
            }
        });
    }
    fn blade(&self, cv: &mut Cv, path: &tiny_skia::Path, ridge: &[P], c: C) {
        cv.part(path, c, Mat::metal(3.5), |l| {
            // eine Hälfte im Licht, eine im Schatten
            let v: Vec<P> = ridge.iter().map(|p| (p.0 + 4.0, p.1)).collect();
            l.stroke(&line(&v), 8., C(0., 0., 0.05), 0.30);
            l.stroke(&line(ridge), 1.5, C(1., 1., 1.), 0.65);
            let mut g = Rng::new(15);
            for _ in 0..(8.0 * self.a.wear) as usize {
                let p = along(ridge, g.f());
                l.stroke(&line(&[(p.0 - 6., p.1), (p.0 + 6., p.1 - 5.)]), 0.8, C(0., 0., 0.), 0.4);
            }
        });
    }
    fn guard(&self, cv: &mut Cv, y: f32, w: f32, up: f32) {
        let c = self.q.trim;
        cv.plain(&taper(&[(-w, y - up), (-w * 0.5, y), (0., y + 1.), (w * 0.5, y), (w, y - up)], &[2.6, 3.6, 4.8, 3.6, 2.6]), c, Mat::metal(3.));
        cv.plain(&oval(-w, y - up, 4.2, 4.2), c, Mat::metal(3.));
        cv.plain(&oval(w, y - up, 4.2, 4.2), c, Mat::metal(3.));
    }

    fn item(&self, cv: &mut Cv, it: Item, below: f32) {
        use Item::*;
        let q = self.q;
        let mt = q.metal.mix(C(0.66, 0.68, 0.72), 0.35);
        let wood = C(0.36, 0.23, 0.14);
        match it {
            Leer | Rundschild | Wappenschild | Turmschild => {}
            Schwert | Langschwert => {
                let long = it == Langschwert;
                let (ln, w, gr) = if long { (250., 8.5, 36.) } else { (178., 8.8, 18.) };
                let p = edges(&[&[(-w, -20.), (-w * 0.86, -ln * 0.8)], &[(-w * 0.86, -ln * 0.8), (0., -ln - 20.)], &[(0., -ln - 20.), (w * 0.86, -ln * 0.8)], &[(w * 0.86, -ln * 0.8), (w, -20.)]]);
                self.blade(cv, &p, &[(0., -20.), (0., -ln * 0.5), (0., -ln - 12.)], mt);
                cv.stroke(&line(&[(-1.5, -24.), (-1.5, -ln * 0.6)]), 2.4, C(0.05, 0.05, 0.1), 0.4);
                self.grip(cv, -18., gr, 4.2);
                self.guard(cv, -19., if long { 34. } else { 27. }, if long { 0. } else { 4. });
                cv.plain(&oval(0., gr + 4., 7., 7.), q.trim, Mat::metal(4.));
                if long {
                    gem(cv, (0., gr + 4.), 3.6, q.magic);
                }
            }
            Saebel => {
                let p = edges(&[&[(-6., -18.), (-9., -70.), (-4., -130.), (26., -186.)], &[(26., -186.), (16., -130.), (8., -78.), (6., -18.)]]);
                self.blade(cv, &p, &[(0., -20.), (0., -76.), (7., -130.), (24., -180.)], mt);
                self.grip(cv, -16., 18., 4.4);
                cv.plain(&taper(&[(-16., -17.), (0., -18.), (18., -16.), (20., 0.), (6., 21.)], &[3., 3.6, 3.4, 2.8, 2.4]), q.trim, Mat::metal(2.5));
                cv.plain(&oval(1., 21., 6., 5.5), q.trim, Mat::metal(3.5));
            }
            Rapier => {
                let p = taper(&[(0., -18.), (0., -120.), (0., -222.)], &[3.6, 2.8, 0.2]);
                self.blade(cv, &p, &[(0., -20.), (0., -120.), (0., -215.)], mt);
                self.grip(cv, -14., 18., 3.8);
                cv.plain(&taper(&[(-26., -20.), (0., -17.), (26., -20.)], &[2., 3., 2.]), q.trim, Mat::metal(2.));
                let mut b = Pb::new();
                b.taper(&[(-14., -17.), (-19., 0.), (0., 20.)], &[1.8]);
                b.taper(&[(14., -17.), (19., 0.), (0., 20.)], &[1.8]);
                cv.plain(&b.done(), q.trim, Mat::metal(1.6));
                cv.plain(&oval(0., 21., 5.5, 5.5), q.trim, Mat::metal(3.));
            }
            Dolch => {
                let p = edges(&[&[(-6.5, -18.), (-7.5, -46.), (0., -92.)], &[(0., -92.), (7.5, -46.), (6.5, -18.)]]);
                self.blade(cv, &p, &[(0., -18.), (0., -50.), (0., -88.)], mt);
                self.grip(cv, -16., 17., 4.);
                self.guard(cv, -17., 17., -3.);
                cv.plain(&oval(0., 20., 5.4, 5.4), q.trim, Mat::metal(3.));
            }
            Axt => {
                self.shaft(cv, -118., 44., 4.6, wood);
                let p = edges(&[&[(-6., -112.), (14., -110.), (40., -128.)], &[(40., -128.), (50., -100.), (38., -68.)], &[(38., -68.), (14., -86.), (-6., -86.)]]);
                cv.part(&p, mt, Mat::metal(6.), |l| {
                    l.stroke(&line(&[(40., -128.), (50., -100.), (38., -68.)]), 11., C(1., 1., 1.), 0.4);
                    l.seam(&[(32., -122.), (39., -100.), (31., -76.)], 1.4);
                });
                cv.plain(&poly(&[(-6., -108.), (-18., -103.), (-18., -95.), (-6., -90.)]), mt.mul(0.85), Mat::metal(4.));
                self.grip(cv, -16., 34., 5.2);
            }
            Streitaxt => {
                self.shaft(cv, -170., below.min(150.), 5.2, wood.mul(0.8));
                for s in [1.0f32, -1.0] {
                    let p = edges(&[&[(s * 4., -156.), (s * 26., -156.), (s * 56., -190.)], &[(s * 56., -190.), (s * 74., -142.), (s * 52., -92.)], &[(s * 52., -92.), (s * 26., -124.), (s * 4., -124.)]]);
                    cv.part(&p, mt, Mat::metal(8.), |l| {
                        l.stroke(&line(&[(s * 56., -190.), (s * 74., -142.), (s * 52., -92.)]), 16., C(1., 1., 1.), 0.4);
                        l.seam(&[(s * 46., -178.), (s * 61., -142.), (s * 43., -104.)], 1.6);
                        rune(l, (s * 30., -140.), 8., 4, q.magic, true);
                    });
                }
                cv.plain(&taper(&[(0., -164.), (0., -184.), (0., -208.)], &[6., 5., 0.]), mt, Mat::metal(4.));
                cv.plain(&taper(&[(0., -166.), (0., -114.)], &[9.]), q.trim, Mat::metal(5.));
                self.grip(cv, -26., 30., 6.);
            }
            Hammer => {
                self.shaft(cv, -128., 46., 4.8, wood);
                let p = edges(&[&[(-34., -146.), (34., -146.)], &[(34., -146.), (40., -122.), (34., -98.)], &[(34., -98.), (-34., -98.)], &[(-34., -98.), (-40., -122.), (-34., -146.)]]);
                cv.part(&p, mt.mul(0.92), Mat::metal(9.), |l| {
                    for x in [-24., 24.] {
                        l.stroke(&line(&[(x, -150.), (x, -94.)]), 5., q.trim, 0.95);
                    }
                    rune(l, (0., -122.), 11., 0, q.magic, true);
                });
                cv.plain(&taper(&[(0., -146.), (0., -164.)], &[6., 1.]), mt, Mat::metal(3.));
                self.grip(cv, -16., 38., 5.4);
                cv.plain(&oval(0., 48., 7., 6.), q.trim, Mat::metal(4.));
            }
            Kolben => {
                self.shaft(cv, -96., 40., 4.4, mt.mul(0.7));
                cv.plain(&oval(0., -116., 17., 21.), mt.mul(0.8), Mat::metal(9.));
                for (x, w) in [(-19.0f32, 8.0f32), (19., 8.), (0., 5.)] {
                    let p = edges(&[&[(x * 0.4 - w * 0.3, -142.), (x * 1.25, -128.), (x * 1.35, -108.), (x * 0.4 - w * 0.3, -92.)], &[(x * 0.4 + w * 0.5, -92.), (x * 0.4 + w * 0.5, -142.)]]);
                    cv.plain(&p, mt, Mat::metal(4.));
                }
                cv.plain(&taper(&[(0., -136.), (0., -158.)], &[5., 0.3]), mt, Mat::metal(3.));
                self.grip(cv, -16., 32., 5.);
                cv.plain(&oval(0., 40., 6., 6.), q.trim, Mat::metal(4.));
            }
            Speer => {
                self.shaft(cv, -190., below, 4.2, wood);
                let p = edges(&[&[(-4., -186.), (-14., -208.), (0., -262.)], &[(0., -262.), (14., -208.), (4., -186.)]]);
                self.blade(cv, &p, &[(0., -188.), (0., -220.), (0., -256.)], mt);
                cv.plain(&taper(&[(0., -192.), (0., -166.)], &[6.]), q.c2, Mat::cloth(4.));
                let gd = vec![vec![(-5., -168.), (-12., -150.), (-10., -128.)], vec![(5., -168.), (12., -150.), (8., -130.)]];
                cv.strands(&Strands { guides: &gd, n: 7, w: 3., jitter: 4., seed: 16 }, None, q.c2, Mat::cloth(4.));
                self.grip(cv, -20., 26., 5.);
            }
            Hellebarde => {
                self.shaft(cv, -196., below, 4.4, wood);
                let p = edges(&[&[(3., -196.), (22., -196.), (44., -216.)], &[(44., -216.), (54., -180.), (40., -142.)], &[(40., -142.), (20., -164.), (3., -164.)]]);
                cv.part(&p, mt, Mat::metal(7.), |l| {
                    l.stroke(&line(&[(44., -216.), (54., -180.), (40., -142.)]), 11., C(1., 1., 1.), 0.4);
                    l.fill(&oval(20., -180., 4., 4.), C(0.03, 0.03, 0.05), 0.9);
                });
                cv.plain(&taper(&[(-3., -182.), (-20., -186.), (-36., -172.)], &[7., 5., 0.2]), mt, Mat::metal(4.));
                cv.plain(&edges(&[&[(-5., -200.), (-8., -216.), (0., -264.)], &[(0., -264.), (8., -216.), (5., -200.)]]), mt, Mat::metal(4.));
                cv.plain(&taper(&[(0., -204.), (0., -158.)], &[6.2]), mt.mul(0.7), Mat::metal(4.));
                self.grip(cv, -20., 26., 5.);
            }
            Sense => {
                cv.part(&taper(&[(4., -214.), (-3., -120.), (0., 0.), (2., below * 0.5), (0., below)], &[4.6]), wood.mul(0.8), Mat::wood(4.), |_| {});
                // Klinge zeigt zur Körperseite, über dem Kopf
                let p = edges(&[&[(8., -222.), (-34., -238.), (-86., -226.), (-128., -178.)], &[(-128., -178.), (-84., -204.), (-38., -212.), (2., -200.)]]);
                cv.part(&p, mt, Mat::metal(5.), |l| {
                    l.stroke(&line(&[(-128., -178.), (-84., -204.), (-38., -212.), (2., -200.)]), 6., C(1., 1., 1.), 0.5);
                });
                cv.plain(&taper(&[(4., -226.), (2., -190.)], &[7.]), mt.mul(0.6), Mat::metal(5.));
                self.grip(cv, -20., 26., 5.4);
            }
            Bogen => {
                let c = wood.mul(1.2).mix(q.leather, 0.3);
                let (t, b) = (-190.0f32, 190.0f32);
                cv.stroke(&line(&[(-34., t + 6.), (-35., 0.), (-34., b - 6.)]), 1.5, C(0.85, 0.82, 0.74), 0.9);
                let v = [(-38., t - 4.), (-28., t + 20.), (0., t * 0.52), (5., t * 0.25), (0., 0.), (5., b * 0.25), (0., b * 0.52), (-28., b - 20.), (-38., b + 4.)];
                cv.part(&taper(&v, &[1.6, 4.0, 6.0, 6.4, 5.4, 6.4, 6.0, 4.0, 1.6]), c, Mat::wood(4.5), |l| {
                    let o: Vec<P> = v.iter().map(|p| (p.0 - 1.5, p.1)).collect();
                    l.stroke(&line(&o), 1.3, c.light(0.5), 0.6);
                });
                for y in [t * 0.5, b * 0.5] {
                    cv.plain(&taper(&[(1., y - 8.), (1., y + 8.)], &[7.]), q.trim, Mat::metal(4.));
                }
                self.grip(cv, -20., 22., 6.6);
            }
            Armbrust => {
                let c = wood;
                cv.part(&edges(&[&[(-5., -86.), (5., -86.)], &[(5., -86.), (7., 10.), (10., 46.), (16., 74.)], &[(16., 74.), (-8., 76.)], &[(-8., 76.), (-8., 40.), (-6., 0.), (-5., -86.)]]), c, Mat::wood(6.), |_| {});
                cv.stroke(&line(&[(-66., -56.), (0., -34.), (66., -56.)]), 1.6, C(0.85, 0.82, 0.74), 0.95);
                cv.plain(&taper(&[(-68., -56.), (-44., -76.), (0., -84.), (44., -76.), (68., -56.)], &[2.6, 5., 6.6, 5., 2.6]), mt, Mat::metal(4.));
                cv.plain(&taper(&[(0., -34.), (0., -106.)], &[1.8]), C(0.6, 0.45, 0.3), Mat::wood(1.5));
                cv.plain(&poly(&[(0., -122.), (5., -104.), (-5., -104.)]), mt, Mat::metal(2.));
                cv.plain(&taper(&[(0., -80.), (0., -64.)], &[8.]), q.leather, Mat::leather(4.));
            }
            Stab | Kristallstab => {
                let c = wood.mul(1.05);
                let kr = it == Kristallstab;
                let v = [(3., -170.), (-4., -110.), (3., -50.), (0., 0.), (-3., below * 0.45), (2., below)];
                cv.part(&taper(&v, &[7.4, 6.2, 5.6, 5.6, 5.2, 4.4]), c, Mat::wood(5.), |l| {
                    for i in 0..7 {
                        let k = along(&v, 0.08 + i as f32 * 0.13);
                        l.fold(&[(k.0 - 3., k.1 - 14.), (k.0 + 1., k.1), (k.0 - 2., k.1 + 16.)], 3., 1.3);
                    }
                });
                if kr {
                    let k = (4., -214.);
                    cv.glow(k.0, k.1, 80., 80., q.magic, 0.6);
                    // Rückseitige Äste, Kristall, vordere Äste
                    cv.plain(&taper(&[(4., -172.), (30., -190.), (32., -222.), (18., -248.)], &[6.5, 5.5, 4., 0.4]), c.mul(0.8), Mat::wood(4.));
                    let cr = poly(&[(k.0, k.1 - 38.), (k.0 + 15., k.1 - 14.), (k.0 + 11., k.1 + 22.), (k.0 - 2., k.1 + 34.), (k.0 - 13., k.1 + 18.), (k.0 - 14., k.1 - 14.)]);
                    cv.part(&cr, q.magic, Mat::metal(6.).line(0.9), |l| {
                        l.fill(&poly(&[(k.0, k.1 - 38.), (k.0 + 3., k.1 - 8.), (k.0 - 2., k.1 + 34.), (k.0 - 13., k.1 + 18.), (k.0 - 14., k.1 - 14.)]), q.magic.light(0.7), 0.7);
                        l.fill(&poly(&[(k.0, k.1 - 38.), (k.0 + 3., k.1 - 8.), (k.0 - 14., k.1 - 14.)]), C(1., 1., 1.), 0.7);
                    });
                    cv.glow(k.0 - 2., k.1 - 4., 26., 34., q.magic.light(0.4), 0.7);
                    cv.plain(&taper(&[(2., -168.), (-24., -184.), (-30., -214.), (-12., -240.)], &[7., 6., 4.4, 0.4]), c, Mat::wood(4.));
                } else {
                    cv.plain(&taper(&[(3., -164.), (8., -196.), (36., -212.), (54., -186.), (36., -166.), (26., -182.)], &[7.4, 7., 6.4, 5.4, 4., 1.]), c, Mat::wood(5.));
                    let gd = vec![vec![(-6., -152.), (-14., -138.), (-12., -112.)], vec![(6., -152.), (13., -136.), (8., -108.)]];
                    cv.plain(&taper(&[(-1., -158.), (-2., -146.)], &[8.4]), q.leather, Mat::leather(4.));
                    cv.strands(&Strands { guides: &gd, n: 5, w: 4., jitter: 4., seed: 18 }, None, q.c2, Mat::cloth(4.));
                }
                self.grip(cv, -20., 24., 6.4);
            }
            Zauberstab => {
                let v = [(0., 22.), (0., -10.), (2., -50.), (-1., -92.)];
                cv.plain(&taper(&v, &[4.4, 4., 3., 1.6]), wood.mul(0.8), Mat::wood(3.));
                cv.plain(&taper(&[(0., -20.), (0., -28.)], &[4.6]), q.trim, Mat::metal(3.));
                self.sparkle(cv, (-1., -96.), 11.);
            }
            Buch => {
                // aufgeschlagen, zum Betrachter gekippt
                let cc = q.c2.mul(0.7).mix(q.leather, 0.4);
                cv.at((8., -34.), -6., 1.0, 1.0, |cv| {
                    cv.plain(&edges(&[&[(-58., -36.), (0., -28.), (58., -36.)], &[(58., -36.), (62., 34.)], &[(62., 34.), (0., 42.), (-62., 34.)], &[(-62., 34.), (-58., -36.)]]), cc, Mat::leather(4.));
                    for s in [-1.0f32, 1.0] {
                        let p = edges(&[&[(0., -26.), (s * 26., -40.), (s * 53., -36.)], &[(s * 53., -36.), (s * 56., 27.)], &[(s * 56., 27.), (s * 28., 24.), (0., 36.)]]);
                        cv.part(&p, C(0.84, 0.76, 0.58), Mat::cloth(8.), |l| {
                            for i in 0..7 {
                                let y = -24. + i as f32 * 7.4;
                                l.stroke(&line(&[(s * 9., y + 3.), (s * 28., y - 4.), (s * 47., y - 1.)]), 1.5, C(0.2, 0.12, 0.08), if i == 0 { 0.8 } else { 0.5 });
                            }
                            rune(l, (s * 30., 2.), 11., if s > 0. { 2 } else { 6 }, q.magic, true);
                            l.soft(0., 6., 15., 46., C(0.2, 0.1, 0.05), 0.6);
                        });
                    }
                    cv.glow(0., -34., 62., 44., q.magic, 0.4);
                    let mut g = Rng::new(19);
                    for _ in 0..10 {
                        cv.flat(&oval(g.s() * 40., -44. - g.f() * 46., 1.8, 1.8), q.magic.light(0.6), 0.85);
                    }
                });
            }
            Schriftrolle => {
                let pc = C(0.82, 0.73, 0.54);
                cv.part(&edges(&[&[(-24., -48.), (24., -48.)], &[(24., -48.), (27., 10.), (23., 78.)], &[(23., 78.), (0., 84.), (-25., 78.)], &[(-25., 78.), (-22., 10.), (-24., -48.)]]), pc, Mat::cloth(8.), |l| {
                    for i in 0..9 {
                        l.stroke(&line(&[(-17., -32. + i as f32 * 10.), (0., -34. + i as f32 * 10.), (17., -32. + i as f32 * 10.)]), 1.4, C(0.2, 0.12, 0.08), 0.55);
                    }
                    l.fill(&oval(12., 66., 7., 7.), C(0.6, 0.1, 0.1), 1.0);
                });
                for y in [-50., 80.] {
                    cv.plain(&taper(&[(-34., y), (34., y)], &[3.]), wood, Mat::wood(2.));
                    cv.plain(&taper(&[(-26., y), (26., y)], &[7.]), pc.mul(0.9), Mat::cloth(5.));
                }
            }
            Laterne => {
                let c = q.trim.mul(0.75);
                let k = (0., 62.);
                cv.glow(k.0, k.1, 130., 130., C(1., 0.62, 0.22), 0.55);
                let mut b = Pb::new();
                b.oval(0., 14., 12., 14.).oval(0., 14., 9., 11.);
                cv.plain(&b.done(), c, Mat::metal(2.).hole());
                cv.plain(&edges(&[&[(-6., 24.), (6., 24.)], &[(6., 24.), (22., 38.)], &[(22., 38.), (-22., 38.)], &[(-22., 38.), (-6., 24.)]]), c, Mat::metal(4.));
                cv.part(&poly(&[(-17., 38.), (17., 38.), (20., 84.), (-20., 84.)]), C(0.95, 0.55, 0.18), Mat::cloth(6.).shade(-0.35), |l| {
                    l.soft(0., 64., 18., 26., C(1., 0.92, 0.6), 1.0);
                    l.soft(0., 68., 7., 13., C(1., 1., 0.95), 1.0);
                });
                for (a, b) in [((-17., 38.), (-20., 84.)), ((17., 38.), (20., 84.)), ((-6., 38.), (-7., 84.)), ((7., 38.), (8., 84.))] {
                    cv.plain(&taper(&[a, b], &[1.9]), c, Mat::metal(1.5));
                }
                cv.plain(&poly(&[(-25., 84.), (25., 84.), (22., 93.), (-22., 93.)]), c, Mat::metal(3.));
                cv.glow(0., 64., 34., 40., C(1., 0.7, 0.3), 0.55);
            }
            Fackel => {
                self.shaft(cv, -58., 54., 5., wood);
                cv.plain(&edges(&[&[(-10., -52.), (-13., -82.)], &[(-13., -82.), (13., -82.)], &[(13., -82.), (10., -52.)]]), C(0.3, 0.2, 0.13), Mat::cloth(6.));
                self.flame(cv, (0., -82.), 1.0, C(1., 0.5, 0.12));
            }
            Trank => {}
            Kugel => {
                let k = (6., -34.);
                cv.glow(k.0, k.1, 76., 76., q.magic, 0.55);
                cv.part(&oval(k.0, k.1, 27., 27.), q.magic.mul(0.6), Mat::metal(13.).line(0.8), |l| {
                    l.soft(k.0 + 7., k.1 + 9., 20., 18., q.magic.light(0.55), 0.9);
                    l.stroke(&line(&[(k.0 - 18., k.1 + 6.), (k.0 - 4., k.1 - 4.), (k.0 + 8., k.1 + 4.), (k.0 + 19., k.1 - 6.)]), 3., q.magic.light(0.7), 0.6);
                });
                cv.flat(&oval(k.0 - 9., k.1 - 11., 6., 4.4), C(1., 1., 1.), 0.85);
                cv.flat(&oval(k.0 - 15., k.1 - 2., 2., 2.8), C(1., 1., 1.), 0.6);
            }
            Magie => match self.a.aura {
                Aura::Eis => {
                    self.sparkle(cv, (6., -44.), 16.);
                    for (a, l, w) in [(-0.7f32, 44.0f32, 6.0f32), (0.75, 42., 6.), (-0.32, 62., 7.5), (0.36, 58., 7.5), (0.0, 76., 9.)] {
                        let e = (6. + a.sin() * l, -10. - a.cos() * l);
                        cv.part(&taper(&[(6., -8.), lp((6., -8.), e, 0.6), e], &[w * 0.6, w, 0.]), q.magic.light(0.35), Mat::metal(4.).line(0.8), |_| {});
                    }
                }
                Aura::Blitz => {
                    self.sparkle(cv, (6., -40.), 18.);
                    for i in 0..4 {
                        bolt(cv, (6., -40.), (6. + (i as f32 - 1.5) * 34., -100. + (i % 2) as f32 * 30.), 20 + i, 2.4, q.magic);
                    }
                }
                _ => self.flame(cv, (6., -6.), 1.05, q.magic),
            },
            Laute => {
                let c = C(0.56, 0.34, 0.16);
                // Hals nach oben außen, Korpus nach unten zum Körper
                let body = blob(&[(-12., 40.), (12., 40.), (30., 74.), (42., 118.), (30., 156.), (0., 170.), (-30., 156.), (-42., 118.), (-30., 74.)]);
                cv.part(&body, c, Mat::wood(16.), |l| {
                    l.stroke(&body, 6., c.mul(0.5), 0.9);
                    l.fill(&oval(0., 104., 13., 13.), C(0.06, 0.03, 0.02), 1.0);
                    l.stroke(&oval(0., 104., 16., 16.), 2.2, q.trim, 0.9);
                    l.fill(&taper(&[(-17., 142.), (17., 142.)], &[3.]), C(0.2, 0.1, 0.05), 1.0);
                });
                cv.plain(&taper(&[(0., 56.), (0., -62.)], &[6.6, 5.4]), c.mul(0.6), Mat::wood(4.));
                cv.plain(&taper(&[(0., -58.), (3., -76.), (14., -96.)], &[7.5, 7., 6.]), c.mul(0.7), Mat::wood(4.));
                for i in 0..3 {
                    cv.plain(&taper(&[(-14. + i as f32 * 4., -70. - i as f32 * 9.), (18. + i as f32 * 4., -72. - i as f32 * 9.)], &[1.8]), C(0.8, 0.75, 0.62), Mat::bone(1.5));
                }
                for x in [-3.6f32, -1.2, 1.2, 3.6] {
                    cv.stroke(&line(&[(x, -60.), (x * 1.6, 142.)]), 0.8, C(0.95, 0.92, 0.8), 0.85);
                }
            }
            Krug => {
                let c = q.metal.mix(C(0.5, 0.42, 0.32), 0.3);
                let mut b = Pb::new();
                b.oval(8., 2., 23., 24.).oval(8., 2., 15., 16.);
                // Griff zur Hand, Krug nach außen
                cv.plain(&b.done(), c, Mat::metal(3.).hole());
                cv.part(&edges(&[&[(14., -36.), (66., -36.)], &[(66., -36.), (69., 32.)], &[(69., 32.), (40., 39.), (11., 32.)], &[(11., 32.), (14., -36.)]]), c, Mat::metal(13.), |l| {
                    for y in [-22., 22.] {
                        l.seam(&[(8., y), (40., y + 6.), (72., y)], 2.4);
                    }
                });
                let mut f = Pb::new();
                for (x, y, r) in [(20., -38., 9.), (33., -43., 11.), (48., -42., 11.), (61., -37., 8.), (18., -26., 5.), (40., -34., 10.), (55., -31., 7.)] {
                    f.oval(x, y, r, r * 0.8);
                }
                cv.plain(&f.done(), C(0.93, 0.89, 0.78), Mat::cloth(5.).line(0.7));
            }
            Schaedel => {
                skull(cv, (6., -30.), 25., C(0.80, 0.75, 0.60), Some(q.magic));
                cv.glow(6., -26., 62., 56., q.magic, 0.35);
            }
            Kraeuter => {
                let mut g = Rng::new(23);
                for i in 0..15 {
                    let a = (i as f32 / 14. * 2. - 1.) * 0.75 + g.s() * 0.1;
                    let ln = g.r(52., 88.);
                    let e = (a.sin() * ln, -a.cos() * ln);
                    let c = C(0.33, 0.45, 0.2).mix(C(0.55, 0.55, 0.3), g.f() * 0.6);
                    cv.stroke(&line(&[(0., 20.), (a.sin() * 12., -14.), e]), 1.8, c.mul(0.6), 1.0);
                    for t in [0.45f32, 0.65, 0.85, 1.0] {
                        let k = (a.sin() * ln * t, -a.cos() * ln * t);
                        for s in [-1.0f32, 1.0] {
                            let l = (k.0 + s * 11. + a * 5., k.1 - 9.);
                            cv.flat(&taper(&[k, lp(k, l, 0.5), l], &[0.6, 3.4, 0.]), c.mul(0.8 + 0.4 * t), 1.0);
                        }
                    }
                    if i % 3 == 0 {
                        cv.plain(&oval(e.0, e.1, 5.4, 5.4), if i % 2 == 0 { C(0.7, 0.45, 0.8) } else { C(0.9, 0.8, 0.4) }, Mat::cloth(3.).line(0.7));
                    }
                }
                cv.plain(&taper(&[(0., 16.), (0., 40.)], &[6., 10.]), C(0.33, 0.4, 0.2), Mat::cloth(5.));
            }
        }
    }

    fn potion_top(&self, cv: &mut Cv) {
        // Hals und Bauch des Fläschchens ragen aus der Faust
        crate::wear::flask(cv, (0., -40.), 24., self.q.magic);
    }

    pub fn flame(&self, cv: &mut Cv, p: P, k: f32, c: C) {
        cv.glow(p.0, p.1 - 30. * k, 110. * k, 110. * k, c, 0.6);
        let mut lay = |s: f32, col: C, a: f32| {
            let q = |x: f32, y: f32| (p.0 + x * s * k, p.1 + 6. - y * s * k);
            let mut b = Pb::new();
            b.edges(&[&[q(-15., 4.), q(-24., 24.), q(-12., 46.), q(-15., 66.)], &[q(-15., 66.), q(-2., 58.), q(0., 78.), q(8., 104.)], &[q(8., 104.), q(17., 70.), q(14., 54.), q(25., 62.)], &[q(25., 62.), q(26., 28.), q(15., 4.), q(0., -4.), q(-15., 4.)]]);
            cv.flat(&b.done(), col, a);
        };
        lay(1.0, c.mul(0.85), 0.75);
        lay(0.78, c.light(0.3), 0.85);
        lay(0.52, c.light(0.7), 0.9);
        lay(0.28, C(1., 1., 0.95), 0.9);
        let mut g = Rng::new(24);
        for _ in 0..8 {
            cv.flat(&oval(p.0 + g.s() * 32. * k, p.1 - g.r(50., 130.) * k, 1.8, 2.4), c.light(0.5), 0.9);
        }
    }

    fn shield(&self, cv: &mut Cv, it: Item, side: f32) {
        let q = self.q;
        let rim = if self.a.outfit == Outfit::Prunk { q.trim } else { q.metal };
        let c1 = C::from(self.a.color2);
        let field = C(c1.0.max(0.1), c1.1.max(0.1), c1.2.max(0.12));
        let field = if field.luma() > 0.45 { C(q.c1.0, q.c1.1, q.c1.2) } else { field };
        match it {
            Item::Rundschild => {
                let r = 86.;
                cv.part(&oval(0., 0., r, r), field, Mat::wood(26.).ao(0.6), |l| {
                    for i in -4..5 {
                        l.seam(&[(i as f32 * 19., -r), (i as f32 * 19., r)], 1.6);
                    }
                    // zwei Farbviertel
                    let alt = q.c1.mix(C(0.75, 0.7, 0.6), 0.35);
                    l.fill(&poly(&[(0., 0.), (0., -100.), (100., -100.), (100., 0.)]), alt, 0.65);
                    l.fill(&poly(&[(0., 0.), (0., 100.), (-100., 100.), (-100., 0.)]), alt, 0.65);
                    self.scratches(l, r);
                });
                let mut b = Pb::new();
                b.oval(0., 0., r + 3., r + 3.).oval(0., 0., r - 9., r - 9.);
                cv.part(&b.done(), rim, Mat::metal(5.).hole().ao(0.3), |l| {
                    for i in 0..12 {
                        let a = i as f32 / 12. * std::f32::consts::TAU;
                        l.stud(a.cos() * (r - 3.), a.sin() * (r - 3.), 3., rim.mul(1.3));
                    }
                });
                cv.plain(&oval(0., 0., 25., 25.), rim, Mat::metal(8.));
                cv.plain(&oval(0., 0., 17., 17.), rim.mul(1.1), Mat::metal(11.));
            }
            Item::Wappenschild => {
                let sh = |k: f32| edges(&[&[(-66. * k, -78. * k), (0., -88. * k), (66. * k, -78. * k)], &[(66. * k, -78. * k), (68. * k, 0.), (44. * k, 62. * k), (0., 104. * k)], &[(0., 104. * k), (-44. * k, 62. * k), (-68. * k, 0.), (-66. * k, -78. * k)]]);
                cv.plain(&sh(1.07), rim, Mat::metal(7.).ao(0.6));
                cv.part(&sh(0.93), field, Mat::metal(22.).ao(0.2), |l| {
                    let t = q.trim.mix(C(0.9, 0.85, 0.7), 0.3);
                    l.fill(&poly(&[(-8., -100.), (8., -100.), (8., 110.), (-8., 110.)]), t, 0.0);
                    // Löwe wäre zu fein: geflügelte Sonne
                    for i in 0..16 {
                        let a = i as f32 / 16. * std::f32::consts::TAU;
                        let ln = if i % 2 == 0 { 44. } else { 30. };
                        l.fill(&taper(&[(a.sin() * 16., -a.cos() * 16. - 6.), (a.sin() * ln, -a.cos() * ln - 6.)], &[4.6, 0.3]), t, 0.95);
                    }
                    l.fill(&oval(0., -6., 18., 18.), t, 1.0);
                    l.stroke(&oval(0., -6., 13., 13.), 2., t.mul(0.5), 0.8);
                    l.stroke(&sh(0.82), 2.4, t, 0.85);
                    self.scratches(l, 60.);
                });
            }
            _ => {
                let sh = |k: f32| edges(&[&[(-58. * k, -122. * k), (0., -132. * k), (58. * k, -122. * k)], &[(58. * k, -122. * k), (62. * k, 0.), (58. * k, 128. * k)], &[(58. * k, 128. * k), (0., 138. * k), (-58. * k, 128. * k)], &[(-58. * k, 128. * k), (-62. * k, 0.), (-58. * k, -122. * k)]]);
                cv.at((0., 26.), 0., 1., 1., |cv| {
                    cv.plain(&sh(1.05), rim, Mat::metal(7.).ao(0.6));
                    cv.part(&sh(0.94), field, Mat::wood(30.).ao(0.2), |l| {
                        for i in -2..3 {
                            l.seam(&[(i as f32 * 24. + 12., -140.), (i as f32 * 24. + 12., 140.)], 1.6);
                        }
                        self.scratches(l, 70.);
                    });
                    for y in [-74., 80.] {
                        cv.part(&taper(&[(-60., y), (0., y + 3.), (60., y)], &[9.]), rim, Mat::metal(5.), |l| {
                            for x in [-46., -16., 16., 46.] {
                                l.stud(x, y + 1., 3., rim.mul(1.3));
                            }
                        });
                    }
                    cv.plain(&oval(0., 2., 24., 28.), rim, Mat::metal(11.));
                });
            }
        }
        let _ = side;
    }
    fn scratches(&self, l: &mut Layer, r: f32) {
        let mut g = Rng::new(25);
        for i in 0..(26.0 * self.a.wear) as usize {
            let p = (g.s() * r * 0.8, g.s() * r * 0.8);
            let e = (p.0 + g.s() * 24., p.1 + g.r(4., 18.));
            l.fill(&taper(&[p, lp(p, e, 0.5), e], &[0., 1.1, 0.]), if i % 2 == 0 { C(0.8, 0.78, 0.7) } else { C(0., 0., 0.) }, 0.5);
        }
    }
}

/// Gezackter Blitz.
pub fn bolt(cv: &mut Cv, a: P, b: P, seed: u64, w: f32, c: C) {
    let mut g = Rng::new(seed);
    let n = 7;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let v: Vec<P> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let j = if i == 0 || i == n { 0.0 } else { g.s() * 0.16 };
            (a.0 + dx * t - dy * j, a.1 + dy * t + dx * j)
        })
        .collect();
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(v[0].0, v[0].1);
    v[1..].iter().for_each(|p| pb.line_to(p.0, p.1));
    if let Some(p) = pb.finish() {
        cv.stroke(&p, w * 4.0, c, 0.22);
        cv.stroke(&p, w * 1.8, c, 0.6);
        cv.stroke(&p, w * 0.8, C(1., 1., 1.), 0.95);
    }
}
