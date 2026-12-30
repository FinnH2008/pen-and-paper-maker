//! Alles hinter der Figur: Flügel, Schwanz, Umhang, Rückentrage.

use crate::appearance::*;
use crate::canvas::*;
use crate::wear::{feather_shape, Ctx};

impl Ctx<'_> {
    pub fn wings(&self, cv: &mut Cv) {
        let r = self.r;
        let u = r.u;
        let c = { let c = C::from(self.a.wing_color); C(c.0.max(0.1), c.1.max(0.1), c.2.max(0.11)) };
        let kind = self.a.wings;
        if kind == Wings::Keine {
            return;
        }
        for s in [-1.0f32, 1.0] {
            // Spannweite an den Bildrand anpassen
            let fit = (292.0 / (2.72 * u)).min(1.0);
            let p = |x: f32, y: f32| r.p(s * x * fit, y);
            match kind {
                Wings::Keine => {}
                Wings::Federn | Wings::Licht => {
                    let li = kind == Wings::Licht;
                    // Flügelarm
                    let arm = [p(0.2, 0.35), p(0.75, -0.25), p(1.45, -0.95), p(2.05, -0.80), p(2.35, -0.3)];
                    let rows: [(usize, f32, f32, f32); 3] = [(11, 1.0, 0.150, 0.80), (10, 0.66, 0.125, 0.95), (9, 0.36, 0.105, 1.1)];
                    for (n, ln, wd, br) in rows {
                        for i in 0..n {
                            let t = 1.0 - i as f32 / (n - 1) as f32;
                            let a = along(&arm, 0.08 + t * 0.92);
                            // außen lang und nach außen, innen kürzer nach unten
                            let l = ln * lerp(1.25, 2.6, (t * 1.25).min(1.0)) * u;
                            let ang = lerp(0.12, 0.62, t * t) * s;
                            let e = (a.0 + ang.sin() * l, a.1 + ang.cos() * l);
                            let md = lp(a, e, 0.5);
                            let v = [a, (md.0 + s * 0.06 * u, md.1 - 0.02 * u), e];
                            if li {
                                let col = self.q.magic;
                                cv.flat(&taper(&v, &[wd * 0.4 * u, wd * u, wd * 0.12 * u]), col, 0.16);
                                cv.flat(&taper(&v, &[wd * 0.1 * u, wd * 0.35 * u, 0.0]), col.light(0.7), 0.5);
                            } else {
                                feather_shape(cv, &v, wd * u, c.mul(br).mix(C(0.3, 0.32, 0.42), 0.12 * t));
                            }
                        }
                    }
                    if li {
                        cv.glow(p(1.3, 0.2).0, p(0., 0.3).1, 1.6 * u, 2.0 * u, self.q.magic, 0.3);
                    } else {
                        let ws = [0.10, 0.15, 0.16, 0.13, 0.07].map(|v| v * u);
                        cv.part(&limb(&arm, &ws), c, Mat::hair(0.11 * u), |l| {
                            for i in 0..26 {
                                let k = along(&arm, i as f32 / 25.0);
                                for d in [-0.07f32, 0.03] {
                                    l.stroke(&line(&[(k.0 - 7., k.1 + d * u), (k.0, k.1 + (d + 0.05) * u), (k.0 + 7., k.1 + d * u)]), 1.3, c.dark(0.7), 0.45);
                                }
                            }
                        });
                    }
                }
                Wings::Drache | Wings::Fledermaus | Wings::Knochen => {
                    let dr = kind == Wings::Drache;
                    let bone = kind == Wings::Knochen;
                    // Drachen: weit gespannt; Fledermaus: steil und schmal
                    let el = if dr { p(1.05, -0.55) } else { p(0.95, -0.75) };
                    let wr = if dr { p(1.90, -1.45) } else { p(1.65, -1.25) };
                    let tips = if dr {
                        [p(2.90, -0.35), p(2.75, 0.95), p(2.05, 1.85), p(1.10, 2.25)]
                    } else {
                        [p(2.35, 0.25), p(2.05, 1.25), p(1.45, 1.75), p(0.85, 1.8)]
                    };
                    let bw = if dr { 1.35 } else { 1.0 };
                    let root = p(0.25, 0.4);
                    if !bone {
                        // Haut mit gebogten Rändern
                        let mut runs: Vec<Vec<P>> = vec![vec![root, el, wr], vec![wr, lp(wr, tips[0], 0.5), tips[0]]];
                        for i in 0..3 {
                            let m = lp(lp(tips[i], tips[i + 1], 0.5), wr, 0.24);
                            runs.push(vec![tips[i], m, tips[i + 1]]);
                        }
                        runs.push(vec![tips[3], lp(lp(tips[3], root, 0.5), p(1.0, 0.8), 0.25), root]);
                        let rr: Vec<&[P]> = runs.iter().map(|v| v.as_slice()).collect();
                        cv.part(&edges(&rr), c.mul(0.8), Mat::leather(0.22 * u), |l| {
                            for t in &tips {
                                let q = (t.0 + s * 0.08 * u, t.1);
                                if dr {
                                    // Adern
                                    for k in 1..5 {
                                        let a = lp(wr, *t, k as f32 * 0.19);
                                        l.stroke(&line(&[a, (a.0 - s * 0.12 * u, a.1 + 0.10 * u), (a.0 - s * 0.22 * u, a.1 + 0.30 * u)]), 0.012 * u, c.dark(0.7), 0.6);
                                    }
                                }
                                l.fold(&[wr, lp(wr, q, 0.5), q, t.to_owned()], 0.13 * u, 1.2);
                                l.soft_rot(lp(wr, *t, 0.6).0 - s * 0.16 * u, lp(wr, *t, 0.6).1, 0.12 * u, 0.6 * u, ((wr.0 - t.0) / (t.1 - wr.1)).atan().to_degrees(), c.light(0.45), 0.35);
                            }
                            l.soft(root.0, root.1, 0.9 * u, 0.9 * u, C(0., 0., 0.02), 0.6);
                        });
                    }
                    let bc = if bone { C(0.80, 0.75, 0.62) } else { c.mul(1.1).mix(self.q.skin, 0.2) };
                    let m = if bone { Mat::bone(0.05 * u) } else { Mat::leather(0.05 * u) };
                    for t in tips {
                        let md = lp(wr, t, 0.45);
                        cv.plain(&taper(&[wr, (md.0 + s * 0.09 * u, md.1 - 0.04 * u), t], &[0.055 * u * bw, 0.035 * u * bw, 0.008 * u]), bc, m);
                        if bone {
                            cv.plain(&oval(md.0 + s * 0.09 * u, md.1 - 0.04 * u, 0.05 * u, 0.05 * u), bc, m);
                        }
                    }
                    cv.plain(&limb(&[root, el, wr], &[0.10 * u * bw, 0.085 * u * bw, 0.06 * u * bw]), bc, m);
                    cv.plain(&taper(&[wr, (wr.0 + s * 0.03 * u, wr.1 - 0.2 * u * bw), (wr.0 - s * 0.09 * u, wr.1 - 0.37 * u * bw)], &[0.055 * u * bw, 0.035 * u * bw, 0.0]), if dr { self.q.horn } else { bc }, Mat::bone(0.03 * u));
                }
                Wings::Fee => {
                    for (tip, wd, k) in [(p(1.55, 1.55), 0.42, 0.8), (p(2.1, -0.95), 0.52, 1.0)] {
                        let a = p(0.12, 0.35);
                        let v = [a, lp(a, tip, 0.35), lp(a, tip, 0.72), tip];
                        let path = taper(&v, &[0.03 * u, wd * 0.75 * u, wd * u, 0.06 * u]);
                        cv.flat(&path, c.light(0.35).mul(k), 0.40);
                        cv.glow(lp(a, tip, 0.65).0, lp(a, tip, 0.65).1, wd * 1.6 * u, wd * 1.8 * u, c.light(0.4), 0.45);
                        for o in [-0.8f32, -0.45, 0.0, 0.45, 0.8] {
                            let d = (tip.0 - a.0, tip.1 - a.1);
                            let l = (d.0 * d.0 + d.1 * d.1).sqrt();
                            let n = (-d.1 / l * o * wd * u, d.0 / l * o * wd * u);
                            let q = |t: f32, f: f32| { let b = lp(a, tip, t); (b.0 + n.0 * f, b.1 + n.1 * f) };
                            cv.stroke(&line(&[a, q(0.35, 0.7), q(0.7, 0.95), q(0.95, 0.4)]), 1.5, c.light(0.7), 0.7);
                        }
                        cv.stroke(&path, 2.2, c.light(0.6), 0.85);
                    }
                }
            }
        }
    }

    pub fn tail(&self, cv: &mut Cv) {
        let r = self.r;
        let u = r.u;
        let p = |x: f32, y: f32| r.p(x, y);
        let g = r.ground_y;
        let sk = self.q.skin;
        match self.a.tail {
            Tail::Keiner => {}
            Tail::Federn => {
                let c = if self.a.race == Race::Kraehenvolk { sk } else { C::from(self.a.wing_color) };
                for i in [0i32, 4, 1, 3, 2] {
                    let t = i as f32 / 2.0 - 1.0;
                    let b = p(0.35 + t * 0.12, r.hip_y);
                    let e = p(0.62 + t * 0.42, g - 0.95 + t * t * 0.2);
                    feather_shape(cv, &[b, lp(b, e, 0.5), lp(b, e, 0.85), e], 0.16 * u, c.mix(C(0.22, 0.28, 0.45), 0.15 + 0.08 * i as f32).mul(1.1));
                }
            }
            Tail::Teufel => {
                let v = [p(0.0, r.hip_y), p(0.55, r.hip_y + 0.75), p(1.15, g - 1.1), p(1.55, g - 1.6), p(1.35, g - 2.2), p(1.62, g - 2.6)];
                cv.plain(&taper(&v, &[0.12 * u, 0.09 * u, 0.065 * u, 0.05 * u, 0.04 * u, 0.03 * u]), sk.mul(0.92), self.skin_mat(0.06 * u));
                let e = v[5];
                let q = |x: f32, y: f32| (e.0 + x * u, e.1 + y * u);
                cv.plain(&edges(&[&[q(-0.16, 0.0), q(-0.03, -0.16), q(0.14, -0.34)], &[q(0.14, -0.34), q(0.17, -0.12), q(0.18, 0.06)], &[q(0.18, 0.06), q(0.05, 0.02), q(-0.16, 0.0)]]), sk.mul(0.75), Mat::leather(0.06 * u));
            }
            Tail::Echse => {
                let v = [p(0.0, r.hip_y + 0.1), p(0.55, r.hip_y + 0.95), p(1.05, g - 0.75), p(1.6, g - 0.42), p(2.05, g - 0.7), p(2.0, g - 1.15)];
                cv.part(&taper(&v, &[0.34 * u, 0.30 * u, 0.22 * u, 0.15 * u, 0.09 * u, 0.0]), sk.mul(0.92), self.skin_mat(0.15 * u), |l| {
                    let o: Vec<P> = v.iter().map(|q| (q.0 - 0.1 * u, q.1 + 0.13 * u)).collect();
                    l.stroke(&line(&o), 0.2 * u, sk.mix(C(0.85, 0.78, 0.55), 0.5), 0.55);
                });
                for i in 0..7 {
                    let t = 0.3 + i as f32 * 0.09;
                    let k = along(&v, t);
                    let h = (0.2 - t * 0.14) * u;
                    let off = lerp(0.26, 0.05, t) * u;
                    let b = (k.0 + off * 0.75, k.1 - off * 0.7);
                    cv.plain(&taper(&[b, (b.0 + h * 0.9, b.1 - h)], &[h * 0.45, 0.0]), sk.mul(0.6), Mat::bone(0.03 * u));
                }
            }
            Tail::Katze | Tail::Fuchs => {
                let fox = self.a.tail == Tail::Fuchs;
                let c = if self.a.skin_detail == SkinDetail::Fell { sk } else { C::from(self.a.hair_color) };
                let v = [p(0.0, r.hip_y), p(0.6, r.hip_y + 0.6), p(1.2, r.hip_y + 0.95), p(1.65, r.hip_y + 0.45), p(1.62, r.hip_y - 0.25), p(1.9, r.hip_y - 0.75)];
                let w: &[f32] = if fox { &[0.09, 0.20, 0.32, 0.36, 0.27, 0.0] } else { &[0.09, 0.09, 0.095, 0.10, 0.10, 0.06] };
                let w: Vec<f32> = w.iter().map(|x| x * u).collect();
                let path = if fox { taper(&v, &w) } else { limb(&v, &w) };
                cv.part(&path, c.mul(0.95), Mat::hair(0.1 * u).tex(Tex::Fur), |l| {
                    if fox {
                        l.soft(v[5].0, v[5].1, 0.5 * u, 0.6 * u, C(0.92, 0.88, 0.8), 1.0);
                    } else {
                        for i in 0..8 {
                            let k = along(&v, 0.35 + i as f32 * 0.09);
                            l.stroke(&line(&[(k.0 - 0.12 * u, k.1 - 0.05 * u), (k.0 + 0.12 * u, k.1 + 0.05 * u)]), 0.07 * u, c.mul(0.35), 0.75);
                        }
                    }
                });
            }
        }
    }

    pub fn cloak_back(&self, cv: &mut Cv) {
        let r = self.r;
        let u = r.u;
        let k = self.a.cloak;
        let c = { let c = C::from(self.a.cloak_color); C(c.0.max(0.09), c.1.max(0.085), c.2.max(0.10)) };
        let p = |x: f32, y: f32| r.p(x, y);
        let (end, wd) = match k {
            Cloak::Keiner => return,
            Cloak::Schal => {
                // zwei wehende Enden
                for (y, ln, seed) in [(0.05f32, 1.0f32, 0.0f32), (0.18, 0.8, 0.12)] {
                    let v = [p(0.2, y - 0.15), p(r.sw + 0.35 * ln, y - 0.12 + seed), p(r.sw + 0.95 * ln, y + 0.22), p(r.sw + 1.5 * ln, y + 0.02 + seed), p(r.sw + 1.95 * ln, y + 0.30)];
                    cv.part(&taper(&v, &[0.10 * u, 0.13 * u, 0.15 * u, 0.15 * u, 0.17 * u]), c.mul(0.85), Mat::cloth(0.09 * u), |l| {
                        let o: Vec<P> = v.iter().map(|q| (q.0, q.1 + 0.05 * u)).collect();
                        l.fold(&o, 0.06 * u, 1.2);
                    });
                }
                return;
            }
            Cloak::Kurz => (r.hip_y + 0.75, r.sw + 0.28),
            Cloak::Federn => (r.ground_y - 0.9, r.sw + 0.40),
            _ => (r.ground_y - 0.22, r.sw + 0.52),
        };
        let torn = k == Cloak::Zerfetzt;
        let mut g = Rng::new(12);
        let n = if torn { 22 } else { 8 };
        let hem: Vec<P> = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32 * 2.0 - 1.0;
                let y = if torn { if i % 2 == 0 { end + g.r(-0.05, 0.12) } else { end - g.r(0.12, 0.65) } } else { end + if i % 2 == 0 { 0.0 } else { 0.07 } };
                p(t * wd, y)
            })
            .collect();
        let mut pts = vec![p(-0.25, -0.26), p(-r.sw * 0.7, -0.06), p(-r.sw - 0.07, 0.14), p(-lerp(r.sw, wd, 0.45) - 0.06, end * 0.42)];
        pts.extend(&hem);
        pts.extend([p(lerp(r.sw, wd, 0.45) + 0.06, end * 0.42), p(r.sw + 0.07, 0.14), p(r.sw * 0.7, -0.06), p(0.25, -0.26)]);
        let path = if torn { poly(&pts) } else {
            let l: Vec<P> = pts[..5].to_vec();
            let rr: Vec<P> = pts[pts.len() - 5..].to_vec();
            edges(&[&l, &hem, &rr])
        };
        cv.part(&path, c.mul(0.72), Mat::cloth(0.16 * u).shade(0.08), |l| {
            for i in 0..11 {
                let t = (i as f32 + 0.5) / 11.0;
                let e = along(&hem, t);
                let a = p(lerp(-r.sw, r.sw, t) * 0.9, 0.1);
                l.fold(&[a, lp(a, e, 0.35), lp(a, e, 0.75), e, (e.0, e.1 + 30.)], 0.10 * u * g.r(0.6, 1.5), g.r(0.8, 1.5));
            }
            // zur Körpermitte dunkel: die Figur steht davor
            l.soft(r.cx, r.sh_y + end * 0.5 * u, (wd * 0.9) * u, end * 0.7 * u, C(0., 0., 0.03), 0.62);
            if !torn {
                l.stroke(&line(&hem), 0.10 * u, c.mul(1.2), 0.7);
            }
        });
        if k == Cloak::Federn {
            for row in (0..5).rev() {
                let f = row as f32 / 4.0;
                let y = lerp(0.15, end - 0.35, f);
                let hw = lerp(r.sw + 0.02, wd - 0.02, f);
                for i in 0..11 {
                    let t = i as f32 / 5.0 - 1.0;
                    let a = p(t * hw, y);
                    let e = p(t * (hw + 0.08) + g.s() * 0.03, y + 0.72 + g.s() * 0.06);
                    feather_shape(cv, &[a, lp(a, e, 0.5), e], 0.12 * u, c.mul(g.r(0.6, 1.0)));
                }
            }
        }
    }

    pub fn cloak_front(&self, cv: &mut Cv) {
        let r = self.r;
        let u = r.u;
        let k = self.a.cloak;
        let c = { let c = C::from(self.a.cloak_color); C(c.0.max(0.09), c.1.max(0.085), c.2.max(0.10)) };
        let p = |x: f32, y: f32| r.p(x, y);
        let n = r.neck_w;
        match k {
            Cloak::Keiner => {}
            Cloak::Schal => {
                for (y, w) in [(0.03f32, 0.12f32), (-0.12, 0.115), (-0.25, 0.09)] {
                    let g = n + 0.10 + y * 0.15;
                    let v = [p(-g, y - 0.10), p(-g * 0.55, y + 0.02), p(0.0, y + 0.06), p(g * 0.55, y + 0.01), p(g, y - 0.11)];
                    cv.part(&taper(&v, &[w * 0.8 * u, w * u, w * 1.05 * u, w * u, w * 0.8 * u]), c, Mat::cloth(0.07 * u), |l| {
                        l.fold(&[v[0], (v[1].0, v[1].1 + 0.04 * u), (v[2].0, v[2].1 + 0.03 * u), v[4]], 0.05 * u, 1.0);
                        l.fold(&[p(-g * 0.7, y - 0.08), p(0.1, y - 0.01), p(g, y - 0.05)], 0.035 * u, 0.9);
                    });
                }
            }
            Cloak::Pelz => {
                let gd: Vec<Vec<P>> = (0..9)
                    .map(|i| {
                        let t = i as f32 / 4.0 - 1.0;
                        let a = t * 1.5;
                        vec![p(a.sin() * (n + 0.04), -0.26 + a.cos() * 0.20), p(a.sin() * (r.sw * 0.62), -0.16 + a.cos() * 0.40), p(a.sin() * (r.sw * 0.98), -0.02 + a.cos() * 0.52)]
                    })
                    .collect();
                let under = edges(&[&gd.iter().map(|g| g[0]).collect::<Vec<_>>(), &gd.iter().rev().map(|g| g[1]).collect::<Vec<_>>()]);
                let fc = C(0.42, 0.36, 0.30).mix(c, 0.15);
                cv.strands(&Strands { guides: &gd, n: 58, w: 0.045 * u, jitter: 8., seed: 13 }, Some(&under), fc, Mat::hair(0.12 * u).tex(Tex::Fur));
            }
            _ => {
                // Stoffbahnen über den Schultern, vorn mit Fibel gehalten
                for s in [1.0f32, -1.0] {
                    let path = edges(&[
                        &[p(s * (n + 0.02), -0.26), p(s * r.sw * 0.55, -0.15), p(s * r.sw * 0.95, -0.02), p(s * (r.sw + 0.10), 0.18)],
                        &[p(s * (r.sw + 0.02), 0.34), p(s * r.sw * 0.72, 0.24), p(s * 0.24, 0.20), p(-s * 0.02, 0.17)],
                        &[p(-s * 0.02, 0.05), p(s * n * 0.8, -0.10), p(s * (n + 0.02), -0.26)],
                    ]);
                    cv.part(&path, c, Mat::cloth(0.09 * u), |l| {
                        l.fold(&[p(s * r.sw * 1.05, 0.12), p(s * r.sw * 0.55, 0.06), p(0.0, 0.12)], 0.05 * u, 1.1);
                        l.fold(&[p(s * r.sw * 0.8, -0.08), p(s * r.sw * 0.45, -0.04), p(s * 0.04, 0.08)], 0.045 * u, 1.0);
                        l.fold(&[p(s * r.sw * 0.95, 0.26), p(s * r.sw * 0.5, 0.16), p(0.0, 0.15)], 0.045 * u, 1.0);
                    });
                }
                if k == Cloak::Federn {
                    for i in 0..12 {
                        let t = ((i * 5) % 12) as f32 / 5.5 - 1.0;
                        let a = p(t * r.sw * 0.95, -0.02 - 0.12 * (1.0 - t.abs()));
                        let e = p(t * (r.sw + 0.16), 0.40 + 0.05 * (1.0 - t * t));
                        feather_shape(cv, &[a, lp(a, e, 0.5), e], 0.10 * u, c.mul(0.75 + (i % 3) as f32 * 0.2));
                    }
                }
                let k = p(0.0, 0.11);
                cv.plain(&oval(k.0, k.1, 0.075 * u, 0.075 * u), self.q.trim, Mat::metal(0.035 * u));
                cv.plain(&oval(k.0, k.1, 0.04 * u, 0.04 * u), self.q.metal, Mat::metal(0.03 * u));
            }
        }
    }
}
