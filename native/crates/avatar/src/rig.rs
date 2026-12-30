//! Skelett der Figur: Proportionen und Haltung in einem Zeichenraum von 640 × 960.

use crate::appearance::*;
use crate::canvas::{lerp, C, P};

pub const W: f32 = 640.0;
pub const H: f32 = 960.0;
pub const GROUND: f32 = 896.0;

#[derive(Clone, Copy)]
pub struct Arm {
    /// -1 = im Bild links (rechte Hand der Figur), +1 = rechts
    pub s: f32,
    pub sh: P,
    pub el: P,
    pub ha: P,
    pub item: Item,
    /// Neigung des Gegenstands in Grad (0 = aufrecht, positiv = nach außen)
    pub rot: f32,
}
#[derive(Clone, Copy)]
pub struct Leg {
    pub s: f32,
    pub hip: P,
    pub knee: P,
    pub ankle: P,
    pub toe: P,
}
pub struct Rig {
    pub cx: f32,
    /// Kopfhöhe = Grundmaß
    pub u: f32,
    pub sh_y: f32,
    pub neck_w: f32,
    pub sw: f32,
    pub chest: f32,
    pub waist: f32,
    pub hip: f32,
    /// Höhen relativ zur Schulterlinie, in Kopfhöhen
    pub waist_y: f32,
    pub hip_y: f32,
    pub crotch_y: f32,
    pub ground_y: f32,
    /// Dicke der Gliedmaßen
    pub mu: f32,
    pub belly: f32,
    pub fem: f32,
    pub head: P,
    pub tilt: f32,
    pub arms: [Arm; 2],
    pub legs: [Leg; 2],
    /// Maßstab für Gegenstände
    pub k: f32,
}
impl Rig {
    /// Punkt relativ zur Schultermitte in Kopfhöhen.
    pub fn p(&self, x: f32, y: f32) -> P {
        (self.cx + x * self.u, self.sh_y + y * self.u)
    }
    pub fn top(&self) -> f32 {
        self.head.1 - self.u * 0.5
    }

    pub fn new(a: &Appearance) -> Rig {
        // Volk: Körpergröße, Kopfgröße, Breite, Beinanteil
        let (hgt, head, wide, leg) = match a.race {
            Race::Elf => (785., 122., 0.95, 0.54),
            Race::Zwerg => (610., 134., 1.10, 0.43),
            Race::Halbling => (565., 122., 0.94, 0.47),
            Race::Gnom => (540., 128., 0.90, 0.46),
            Race::Halbork => (790., 125., 1.08, 0.52),
            Race::Ork => (805., 125., 1.16, 0.51),
            Race::Goblin => (575., 130., 0.88, 0.47),
            Race::Echse => (790., 126., 1.02, 0.52),
            Race::Drachenblut => (805., 130., 1.10, 0.52),
            Race::Feenwesen => (690., 120., 0.88, 0.53),
            Race::Kraehenvolk => (735., 128., 0.92, 0.53),
            Race::Fuchsvolk => (710., 126., 0.92, 0.51),
            Race::Uhrwerk => (760., 126., 1.04, 0.51),
            Race::Moorwesen => (770., 128., 1.08, 0.49),
            Race::Waldwesen => (790., 122., 0.98, 0.54),
            _ => (760., 124., 1.0, 0.525),
        };
        let g = lerp(0.92, 1.05, a.height);
        let h = hgt * g;
        let u = head * 1.06 * lerp(0.97, 1.02, a.height);
        let (bw, mu, belly, wst) = match a.build {
            Build::Schmaechtig => (0.86, 0.76, 0.0, 0.88),
            Build::Schlank => (0.94, 0.88, 0.0, 0.93),
            Build::Athletisch => (1.03, 1.02, 0.0, 0.94),
            Build::Kraeftig => (1.11, 1.17, 0.1, 1.06),
            Build::Staemmig => (1.09, 1.2, 0.35, 1.2),
            Build::Fuellig => (1.06, 1.18, 0.9, 1.42),
            Build::Huenenhaft => (1.24, 1.38, 0.1, 1.16),
        };
        let fem = match a.figure {
            Figure::Feminin => 1.0,
            Figure::Neutral => 0.45,
            Figure::Maskulin => 0.0,
        };
        let sw = lerp(0.86, 0.72, fem) * bw * wide;
        let hip = lerp(0.47, 0.50, fem) * lerp(bw, wst, 0.55) * wide;
        let waist = lerp(0.46, 0.37, fem) * wst * wide;
        let chest = lerp(0.60, 0.50, fem) * lerp(bw, wst, 0.25) * wide;
        let bend = match a.pose {
            Pose::Kampfbereit => 0.16,
            Pose::Wachsam => 0.09,
            _ => 0.0,
        } * u;
        let top = GROUND - h + bend;
        let sh_y = top + u * 1.33;
        let crotch = GROUND - h * leg + bend;
        let crotch_y = (crotch - sh_y) / u;
        let hip_y = crotch_y - 0.24;
        let waist_y = crotch_y * 0.60;
        let sway = if a.pose == Pose::Laessig { 0.07 * u } else { 0.0 };
        let cx = W / 2.0;
        let reach = ((h - u) / u / 5.1).clamp(0.8, 1.06);
        let arm = |s: f32, item: Item| {
            let (a1, a2, f1, f2, rot) = arm_pose(a.pose, item, s);
            let sh = (cx + s * (sw - 0.11) * u, sh_y + 0.14 * u);
            let d = |t: f32, l: f32| (s * t.to_radians().sin() * l * u, t.to_radians().cos() * l * u);
            let e = d(a1, 1.12 * f1 * reach);
            let el = (sh.0 + e.0, sh.1 + e.1);
            let f = d(a2, 0.98 * f2 * reach);
            let mut ha = (el.0 + f.0, el.1 + f.1);
            let mut el = el;
            // im Bild bleiben: breite Figuren halten Gegenstände näher am Körper
            let zoom = 1.0 + (760.0 / h - 1.0).clamp(0.0, 0.5) * 0.45;
            let lim = match item {
                Item::Leer => 270.0,
                Item::Streitaxt => 204.0,
                Item::Rundschild | Item::Wappenschild | Item::Turmschild => 212.0,
                Item::Hammer | Item::Axt | Item::Laute | Item::Armbrust | Item::Langschwert if rot.abs() > 20.0 => 196.0,
                Item::Buch | Item::Krug | Item::Hellebarde => 228.0,
                _ => 246.0,
            } - 320.0 * (1.0 - 1.0 / zoom);
            let out = (ha.0 - cx) * s;
            if out > lim {
                let from = (sh.0 - cx) * s;
                let k = ((lim - from) / (out - from)).clamp(0.2, 1.0);
                el.0 = sh.0 + (el.0 - sh.0) * k;
                ha.0 = cx + s * lim;
            }
            // Klingen so weit aufrichten, dass die Spitze im Bild bleibt
            let len = match item {
                Item::Schwert => 200.0,
                Item::Langschwert => 272.0,
                Item::Rapier => 224.0,
                Item::Saebel => 206.0,
                Item::Dolch => 110.0,
                _ => 0.0,
            } * u / 100.0;
            let mut rot = rot;
            if len > 0.0 {
                let room = ((310.0 / zoom - (ha.0 - cx) * s) / len).clamp(0.02, 1.0);
                if rot.to_radians().sin() > room {
                    let a = room.asin().to_degrees();
                    rot = if rot > 90.0 { 180.0 - a } else { a };
                }
            }
            Arm { s, sh, el, ha, item, rot }
        };
        let (stance, knee_out) = match a.pose {
            Pose::Heroisch => (0.56, 0.02),
            Pose::Kampfbereit => (0.74, 0.13),
            Pose::Wachsam => (0.62, 0.10),
            Pose::Zaubernd => (0.44, 0.0),
            _ => (0.38, 0.0),
        };
        let leg_at = |s: f32| {
            let relaxed = a.pose == Pose::Laessig && s > 0.0;
            let st = stance * if relaxed { 1.7 } else { 1.0 } * lerp(1.0, wide * bw, 0.6);
            let hipj = (cx + s * hip * 0.52 * u + sway, sh_y + (hip_y + 0.05) * u);
            let ank = (cx + s * st * u, GROUND - 0.25 * u);
            let mut knee = ((hipj.0 + ank.0) * 0.5 + s * knee_out * u, hipj.1 + (ank.1 - hipj.1) * 0.5);
            if relaxed {
                knee.0 += 0.07 * u;
            }
            let spread = if relaxed { 0.24 } else { 0.10 };
            Leg { s, hip: hipj, knee, ankle: ank, toe: (ank.0 + s * spread * u, GROUND) }
        };
        let tilt = match a.pose {
            Pose::Laessig => 4.0,
            Pose::Kampfbereit => -3.0,
            Pose::Zaubernd => 2.5,
            _ => 0.0,
        };
        Rig {
            cx,
            u,
            sh_y,
            neck_w: lerp(0.235, 0.165, fem) * lerp(1.0, mu, 0.6),
            sw,
            chest,
            waist,
            hip,
            waist_y,
            hip_y,
            crotch_y,
            ground_y: (GROUND - sh_y) / u,
            mu: mu * lerp(1.0, 0.86, fem) * lerp(1.0, wide, 0.6),
            belly,
            fem,
            head: (cx - sway * 0.4, top + u * 0.5),
            tilt,
            arms: [arm(-1.0, a.hand_right), arm(1.0, a.hand_left)],
            legs: [leg_at(-1.0), leg_at(1.0)],
            k: lerp(u, 124.0, 0.5) * lerp(0.86, 1.0, ((h - 540.) / 220.).clamp(0., 1.)) / 100.0,
        }
    }
}

/// Oberarm- und Unterarmwinkel (0 = hängend, 90 = waagrecht außen), Verkürzung, Neigung.
fn arm_pose(pose: Pose, item: Item, s: f32) -> (f32, f32, f32, f32, f32) {
    use Item::*;
    match item {
        Leer => match pose {
            Pose::Ruhig => (13., 5., 1., 1., 0.),
            Pose::Heroisch => (40., -52., 0.95, 0.86, 0.),
            Pose::Kampfbereit => (34., 118., 0.95, 0.72, 0.),
            Pose::Zaubernd if s < 0.0 => (34., 128., 1., 0.85, 0.),
            Pose::Zaubernd => (30., 66., 1., 0.9, 0.),
            Pose::Laessig if s > 0.0 => (36., -48., 0.95, 0.86, 0.),
            Pose::Laessig => (10., 2., 1., 1., 0.),
            Pose::Wachsam => (24., 34., 1., 0.95, 0.),
        },
        Schwert | Langschwert | Saebel | Rapier | Axt | Hammer | Kolben | Dolch | Zauberstab => {
            let short = matches!(item, Dolch | Zauberstab);
            match pose {
                Pose::Kampfbereit => (46., 128., 1., 0.85, if short { 20. } else { 8. }),
                Pose::Heroisch => (24., 84., 1., 0.80, 7.),
                Pose::Zaubernd => (34., 122., 1., 0.85, 14.),
                Pose::Wachsam => (26., 72., 1., 0.85, if short { 40. } else { 16. }),
                _ if short => (18., 66., 1., 0.8, 14.),
                _ => (15., 24., 1., 1., 158.),
            }
        }
        Streitaxt | Speer | Hellebarde | Sense | Stab | Kristallstab => match pose {
            Pose::Kampfbereit => (30., 74., 1., 0.95, 6.),
            _ => (22., 62., 1., 0.92, 2.5),
        },
        Bogen => (22., 54., 1., 0.95, 4.),
        Armbrust => (20., 62., 1., 0.8, 22.),
        Rundschild | Wappenschild | Turmschild => match pose {
            Pose::Kampfbereit => (26., 72., 1., 0.62, 0.),
            _ => (20., 46., 1., 0.62, 0.),
        },
        Buch => (12., 84., 1., 0.62, 6.),
        Schriftrolle => (14., 92., 1., 0.62, 0.),
        Laterne => (20., 88., 1., 0.78, 0.),
        Fackel => (24., 108., 1., 0.85, 9.),
        Trank | Kugel | Magie | Schaedel => match pose {
            Pose::Zaubernd => (32., 118., 1., 0.85, 0.),
            _ => (16., 104., 1., 0.68, 0.),
        },
        Laute => (26., 44., 1., 0.9, 24.),
        Krug => (15., 96., 1., 0.66, 0.),
        Kraeuter => (15., 84., 1., 0.66, 14.),
    }
}

/// Aufgelöste Farben.
pub struct Pal {
    pub skin: C,
    pub c1: C,
    pub c2: C,
    pub leather: C,
    pub metal: C,
    pub trim: C,
    pub magic: C,
    pub horn: C,
}
impl Pal {
    pub fn new(a: &Appearance) -> Pal {
        let metal = match a.metal {
            MetalTone::Stahl => C(0.55, 0.57, 0.60),
            MetalTone::Eisen => C(0.38, 0.38, 0.40),
            MetalTone::Schwarz => C(0.20, 0.20, 0.24),
            MetalTone::Bronze => C(0.58, 0.42, 0.24),
            MetalTone::Gold => C(0.78, 0.60, 0.26),
            MetalTone::Mithril => C(0.70, 0.76, 0.82),
            MetalTone::Kupfer => C(0.64, 0.38, 0.25),
            MetalTone::Rost => C(0.42, 0.33, 0.28),
        };
        let trim = match a.metal {
            MetalTone::Gold | MetalTone::Bronze | MetalTone::Kupfer => C(0.70, 0.68, 0.62),
            _ => C(0.72, 0.55, 0.26),
        };
        // Schwarz bleibt nie ganz schwarz, sonst verschwinden die Falten
        let lift = |c: Rgb| {
            let c = C::from(c);
            C(c.0.max(0.09), c.1.max(0.085), c.2.max(0.10))
        };
        Pal {
            skin: lift(a.skin),
            c1: lift(a.color1),
            c2: lift(a.color2),
            leather: lift(a.leather),
            metal,
            trim,
            magic: a.magic_color.into(),
            horn: lift(a.horn_color),
        }
    }
}
