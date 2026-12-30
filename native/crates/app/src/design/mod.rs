//! Design-System „Kerzenlicht und Messing“. Übersicht der Bausteine: README.md dieses Crates.
pub mod dice3d;
mod forge;
pub mod fx;
pub mod math;
pub mod roll;
mod spin;
mod widgets;

pub use fx::Gate;
pub use widgets::*;

use dice3d::{Die, Look, Material};
use egui::{pos2, vec2, Color32, ColorImage, Context, Id, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, TextureWrapMode, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

include!(concat!(env!("OUT_DIR"), "/ui_art.rs"));

/// Bild, das in neun Teilen gestreckt wird; `corner` ist der Eckanteil je Achse (0..0,5).
pub struct Slice {
    tex: TextureHandle,
    corner: Vec2,
}

/// Mitgelieferte Bilder, die es auch nicht geben darf (dann springt eine gezeichnete Form ein).
#[derive(Default)]
pub struct Pictures {
    /// Startbildschirm
    pub title: Option<TextureHandle>,
    /// Beitreten
    pub tavern: Option<TextureHandle>,
    /// Beispielabenteuer
    pub tower: Option<TextureHandle>,
    pub logo: Option<TextureHandle>,
    pub rail: Option<TextureHandle>,
    pub portrait: Option<TextureHandle>,
    pub divider: Option<TextureHandle>,
    pub tab: Option<TextureHandle>,
    pub seal: Option<TextureHandle>,
    pub banner: Option<TextureHandle>,
}

pub struct Kit {
    pub window: Slice,
    pub button: Slice,
    pub pictures: Pictures,
    pub ring: TextureHandle,
    pub circle: TextureHandle,
    pub glow: TextureHandle,
    pub smoke: TextureHandle,
    pub table: TextureHandle,
    pub leather: TextureHandle,
    pub parchment: TextureHandle,
    pub marble: Material,
    reduced: AtomicBool,
    /// Funken, Dunst, Wetter, Blitze (Einstellungsmenü)
    effects: AtomicBool,
    fx: Mutex<fx::Fx>,
    icons: Mutex<HashMap<(u32, i64, u32, u32), TextureHandle>>,
    spins: Mutex<spin::Spins>,
}

/// Bild aus assets/ui (ohne Endung): zuerst neben der exe unter assets/ui, so lässt es sich ohne Neubau
/// tauschen; sonst das eingebettete.
pub fn picture(name: &str) -> Option<ColorImage> {
    let decode = |data: &[u8]| {
        let img = image::load_from_memory(data).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        ((8..=4096).contains(&w) && (8..=4096).contains(&h)).then(|| ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()))
    };
    let dir: Option<PathBuf> = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("assets").join("ui")));
    let beside = dir.and_then(|d| ["png", "jpg"].iter().find_map(|e| std::fs::read(d.join(format!("{name}.{e}"))).ok()));
    beside.and_then(|d| decode(&d)).or_else(|| UI_ART.iter().find(|a| a.0 == name).and_then(|a| decode(a.1)))
}

/// Gibt es das Bild? (ohne es zu entpacken)
pub fn has_picture(name: &str) -> bool {
    UI_ART.iter().any(|(n, _)| *n == name)
}

const KEY: &str = "design-kit";

/// Baut alle Bilder und merkt sie sich im Kontext. Einmal beim Start.
pub fn install(ctx: &Context, reduced: bool) {
    let load = |name: &str, img: ColorImage, repeat: bool| {
        let o = TextureOptions {
            wrap_mode: if repeat { TextureWrapMode::Repeat } else { TextureWrapMode::ClampToEdge },
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..TextureOptions::LINEAR
        };
        ctx.load_texture(name, img, o)
    };
    // Jedes Bild auf eigenem Faden, damit der Start nicht wartet
    let kit = std::thread::scope(|s| {
        let window = s.spawn(|| picture("rahmen_fenster").unwrap_or_else(forge::window_frame));
        let button = s.spawn(|| picture("rahmen_knopf").unwrap_or_else(forge::button_frame));
        let parchment = s.spawn(|| picture("pergament").unwrap_or_else(forge::parchment));
        let table = s.spawn(|| picture("holztisch").unwrap_or_else(forge::wood));
        let leather = s.spawn(|| picture("hintergrund").unwrap_or_else(forge::leather));
        let dice = s.spawn(|| picture("wuerfel").map_or_else(|| Material::new(&forge::dice_marble(), false), |i| Material::new(&i, true)));
        let more = ["titelbild", "titelbild_beitreten", "glockenturm", "logo", "rahmen_leiste", "rahmen_portraet", "trenner", "reiter", "siegel", "banner"].map(|n| s.spawn(move || (n, picture(n))));
        let own = s.spawn(|| (forge::ring_outer(), forge::circle(), forge::glow(), forge::smoke()));
        let [title, tavern, tower, logo, rail, portrait, divider, tab, seal, banner] = more.map(|t| {
            let (n, img) = t.join().expect("Bild");
            img.map(|i| load(n, i, false))
        });
        let (ring, circle, glow, smoke) = own.join().expect("Schmiede");
        let slice = |name: &str, img: ColorImage, px: Vec2| {
            let corner = px / vec2(img.resolution()[0] as f32, img.resolution()[1] as f32);
            Slice { tex: load(name, img, false), corner }
        };
        Kit {
            // Ecken an den Bildern abgemessen (assets/ui/README.md)
            window: slice("rahmen", window.join().expect("Rahmen"), vec2(136.0, 136.0)),
            button: slice("knopf", button.join().expect("Knopf"), vec2(30.0, 30.0)),
            pictures: Pictures { title, tavern, tower, logo, rail, portrait, divider, tab, seal, banner },
            ring: load("ring", ring, false),
            circle: load("kreis", circle, false),
            glow: load("schein", glow, false),
            smoke: load("dunst", smoke, true),
            table: load("holz", table.join().expect("Holz"), true),
            leather: load("leder", leather.join().expect("Leder"), true),
            parchment: load("pergament", parchment.join().expect("Pergament"), true),
            marble: dice.join().expect("Würfel"),
            reduced: AtomicBool::new(reduced),
            effects: AtomicBool::new(true),
            fx: Mutex::default(),
            icons: Mutex::default(),
            spins: Mutex::default(),
        }
    });
    ctx.data_mut(|d| d.insert_temp(Id::unique(KEY), Arc::new(kit)));
    // Ziffern und Körper vorab rechnen, sonst stockt der erste Wurf
    std::thread::spawn(|| {
        for die in [4, 6, 8, 10, 12, 20].into_iter().map(|n| Die::new(n, 1)).chain(Die::percent(100)).chain([Die::fate(1)]) {
            die.body();
        }
    });
}

/// Der Baukasten dieses Fensters.
pub fn kit(ctx: &Context) -> Arc<Kit> {
    ctx.data(|d| d.get_temp::<Arc<Kit>>(Id::unique(KEY))).expect("design::install fehlt")
}

pub fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Für Dauerbewegung (Wetter, Flackern, Glut, Dunst): jedes Bild neu im Bildschirmtakt. Gedrosselte
/// Wiederholungen (alle 33 oder 120 ms) ergeben 8 bis 30 ungleichmäßige Bilder je Sekunde und ruckeln.
/// Im Hintergrundfenster und wenn lange niemand die Maus bewegt, läuft es gemächlich weiter.
pub fn keep_moving(ctx: &Context) {
    if kit(ctx).reduced() {
        return;
    }
    let (focused, idle) = ctx.input(|i| (i.focused, i.pointer.time_since_last_movement().min(i.time as f32)));
    if focused && idle < 300.0 {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(if focused { 500 } else { 100 }));
    }
}

/// Deckkraft/Fortschritt 0..1 seit etwas zuletzt neu erschienen ist (verschwindet es, beginnt es von vorn).
pub fn appear(ctx: &Context, id: Id, seconds: f32) -> f32 {
    let (t, pass) = (now(ctx), ctx.cumulative_pass_nr());
    let start = ctx.data_mut(|d| {
        let e = d.get_temp_mut_or(id.with("erscheint"), (t, pass));
        if e.1 + 2 < pass {
            e.0 = t;
        }
        e.1 = pass;
        e.0
    });
    if kit(ctx).reduced() {
        return 1.0;
    }
    let k = ((t - start) as f32 / seconds).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    k
}

/// Weicher Übergang eines Zustands (0..1); mit „Weniger Animationen“ sofort.
pub fn soft(ctx: &Context, id: Id, on: bool, seconds: f32) -> f32 {
    let s = if kit(ctx).reduced() { 0.0 } else { seconds };
    ctx.animate_bool_with_time(id, on, s)
}

/// Weicher Übergang eines Werts.
pub fn glide(ctx: &Context, id: Id, value: f32, seconds: f32) -> f32 {
    let s = if kit(ctx).reduced() { 0.0 } else { seconds };
    ctx.animate_value_with_time(id, value, s)
}

/// Farbe zum Aufaddieren (Licht statt Fläche).
pub fn light(c: Color32, strength: f32) -> Color32 {
    let s = |v: u8| (f32::from(v) * strength).clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(s(c.r()), s(c.g()), s(c.b()), 0)
}

pub fn unit() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

impl Slice {
    /// `corner` = Eckgröße in Punkten.
    pub fn shape(&self, r: Rect, corner: f32, tint: Color32) -> Shape {
        let c = corner.min(r.width() / 2.0).min(r.height() / 2.0);
        let xs = [(r.left(), 0.0), (r.left() + c, self.corner.x), (r.right() - c, 1.0 - self.corner.x), (r.right(), 1.0)];
        let ys = [(r.top(), 0.0), (r.top() + c, self.corner.y), (r.bottom() - c, 1.0 - self.corner.y), (r.bottom(), 1.0)];
        let mut m = Mesh::with_texture(self.tex.id());
        for y in ys {
            for x in xs {
                m.vertices.push(egui::epaint::Vertex { pos: pos2(x.0, y.0), uv: pos2(x.1, y.1), color: tint });
            }
        }
        for y in 0..3u32 {
            for x in 0..3u32 {
                let i = y * 4 + x;
                m.add_triangle(i, i + 1, i + 5);
                m.add_triangle(i, i + 5, i + 4);
            }
        }
        Shape::mesh(m)
    }
}

/// Gekacheltes Bild; `size` = Kachelgröße in Punkten, `origin` = Nullpunkt des Musters.
pub fn tile(tex: &TextureHandle, r: Rect, origin: Pos2, size: f32, tint: Color32) -> Shape {
    let uv = Rect::from_min_max(((r.min - origin) / size).to_pos2(), ((r.max - origin) / size).to_pos2());
    let mut m = Mesh::with_texture(tex.id());
    m.add_rect_with_uv(r, uv, tint);
    Shape::mesh(m)
}

/// Ausschnitt eines Bildes; `src` in Anteilen 0..1.
pub fn cutout(p: &Painter, tex: &TextureHandle, dst: Rect, src: Rect, tint: Color32) {
    p.image(tex.id(), dst, src, tint);
}

/// Füllt `r` mit dem Bild, ohne es zu verzerren (Rest wird abgeschnitten). `at` = gezeigte Mitte 0..1, `zoom` ab 1.
/// Liefert das ganze Bildfeld, um Lichter an Bildstellen zu setzen.
pub fn cover(p: &Painter, tex: &TextureHandle, r: Rect, at: Vec2, zoom: f32, tint: Color32) -> Rect {
    let size = tex.resolution_vec2();
    let k = (r.width() / size.x).max(r.height() / size.y) * zoom.max(1.0);
    let full = size * k;
    let spare = full - r.size();
    let min = r.min - vec2(spare.x * at.x, spare.y * at.y);
    let whole = Rect::from_min_size(min, full);
    p.with_clip_rect(r.intersect(p.clip_rect())).image(tex.id(), whole, unit(), tint);
    whole
}

/// Mittig gezeichnetes, drehbares Bild.
pub fn sprite(p: &Painter, tex: &TextureHandle, c: Pos2, size: Vec2, angle: f32, tint: Color32) {
    let mut m = Mesh::with_texture(tex.id());
    m.add_rect_with_uv(Rect::from_center_size(c, size), unit(), tint);
    if angle != 0.0 {
        m.rotate(egui::emath::Rot2::from_angle(angle), c);
    }
    p.add(Shape::mesh(m));
}

impl Kit {
    pub fn reduced(&self) -> bool {
        self.reduced.load(Ordering::Relaxed)
    }
    pub fn set_reduced(&self, on: bool) {
        self.reduced.store(on, Ordering::Relaxed);
    }
    pub fn effects(&self) -> bool {
        self.effects.load(Ordering::Relaxed)
    }
    pub fn set_effects(&self, on: bool) {
        self.effects.store(on, Ordering::Relaxed);
    }

    /// Lichtschein (additiv).
    pub fn shine(&self, p: &Painter, c: Pos2, radius: Vec2, color: Color32, strength: f32) {
        if strength > 0.003 {
            sprite(p, &self.glow, c, radius * 2.0, 0.0, light(color, strength));
        }
    }

    /// Weicher Schatten.
    pub fn shade(&self, p: &Painter, c: Pos2, radius: Vec2, alpha: f32) {
        sprite(p, &self.glow, c, radius * 2.0, 0.0, Color32::from_black_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8));
    }

    /// Zehner- und Einerwürfel nebeneinander als ein Bild.
    pub fn percent_icon(&self, ctx: &Context, color: Color32, px: f32) -> TextureHandle {
        let size = ((px / 8.0).ceil() * 8.0).clamp(24.0, 320.0) as usize;
        let key = (100, 100, u32::from_le_bytes(color.to_array()), size as u32);
        let mut icons = self.icons.lock().unwrap();
        icons
            .entry(key)
            .or_insert_with(|| {
                let part = size * 4 / 3;
                let mut out = ColorImage::filled([size * 2, size * 2], Color32::TRANSPARENT);
                for (die, at) in Die::percent(100).into_iter().zip([[0, 0], [size * 2 - part, size * 2 - part]]) {
                    let img = dice3d::render(&die, &die.facing(&rest(die.kind, 0.0, 0.0)), &Look::of(color), &self.marble, part);
                    for y in 0..part {
                        for x in 0..part {
                            let o = &mut out.pixels_mut()[(at[1] + y) * size * 2 + at[0] + x];
                            *o = o.blend(img.pixels()[y * part + x]);
                        }
                    }
                }
                ctx.load_texture("würfel", half(&out), TextureOptions::LINEAR)
            })
            .clone()
    }

    /// Stehendes Würfelbild mit `value` oben; Kantenlänge `px` in echten Bildpunkten.
    pub fn die_icon(&self, ctx: &Context, sides: u32, value: i64, color: Color32, px: f32) -> TextureHandle {
        let size = ((px / 8.0).ceil() * 8.0).clamp(24.0, 320.0) as u32;
        let key = (sides, value, u32::from_le_bytes(color.to_array()), size);
        let mut icons = self.icons.lock().unwrap();
        if icons.len() > 700 {
            icons.clear();
        }
        icons
            .entry(key)
            .or_insert_with(|| {
                let die = if sides == 0 { Die::fate(value) } else { Die::new(sides, value) };
                let rot = die.facing(&rest(die.kind, 0.0, 0.0));
                let big = dice3d::render(&die, &rot, &Look::of(color), &self.marble, size as usize * 2);
                ctx.load_texture("würfel", half(&big), TextureOptions::LINEAR)
            })
            .clone()
    }
}

/// Ruhelage: leicht gekippt, damit der Körper räumlich wirkt.
pub fn rest(kind: dice3d::Kind, x: f32, y: f32) -> math::M3 {
    use dice3d::Kind::*;
    let (a, b) = match kind {
        D6 => (0.42, -0.4),
        D4 => (0.18, -0.16),
        D8 => (-0.2, -0.16),
        D10 => (-0.12, -0.18),
        D12 => (0.16, -0.14),
        D20 => (0.1, -0.1),
    };
    math::matmul(&math::rotation([1.0, 0.0, 0.0], a + x), &math::rotation([0.0, 1.0, 0.0], b + y))
}

fn half(img: &ColorImage) -> ColorImage {
    let [w, h] = [img.resolution()[0] / 2, img.resolution()[1] / 2];
    let px = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w * 2, i / w * 2);
            let mut s = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                for (a, b) in s.iter_mut().zip(img.pixels()[(y + dy) * img.resolution()[0] + x + dx].to_array()) {
                    *a += u32::from(b);
                }
            }
            let [r, g, b, a] = s.map(|v| (v / 4) as u8);
            Color32::from_rgba_premultiplied(r, g, b, a)
        })
        .collect();
    ColorImage::new([w, h], px)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Schreibt alle gerechneten Bilder als PNG (zum Anschauen): `SCHMIEDE=ordner cargo test bilder`.
    #[test]
    fn bilder_ausgeben() {
        let Some(dir) = std::env::var_os("SCHMIEDE").map(PathBuf::from) else { return };
        let save = |name: &str, img: &ColorImage| {
            let data: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
            let size = tiny_skia::IntSize::from_wh(img.resolution()[0] as u32, img.resolution()[1] as u32).unwrap();
            tiny_skia::Pixmap::from_vec(data, size).unwrap().save_png(dir.join(format!("{name}.png"))).unwrap();
        };
        save("fenster", &forge::window_frame());
        save("knopf", &forge::button_frame());
        save("ring-a", &forge::ring_outer());
        save("holz", &forge::wood());
        save("leder", &forge::leather());
        save("pergament", &forge::parchment());
        save("kreis", &forge::circle());
        let mat = picture("wuerfel").map_or_else(|| Material::new(&forge::dice_marble(), false), |i| Material::new(&i, true));
        let colors = ["#c0392b", "#2f6f8f", "#4c8c4a", "#7d4fa3", "#c9812b", "#3a3f4a", "#8a2f55"];
        for (i, (s, v)) in [(4, 3), (6, 5), (8, 7), (10, 9), (12, 11), (20, 20), (20, 1)].into_iter().enumerate() {
            let die = Die::new(s, v);
            let mut look = Look::of(Color32::from_hex(colors[i]).unwrap());
            if i == 6 {
                look.doom = 1.0;
            }
            let t = std::time::Instant::now();
            let img = dice3d::render(&die, &die.facing(&rest(die.kind, 0.0, 0.0)), &look, &mat, 320);
            println!("W{s}: {:?}", t.elapsed());
            save(&format!("w{i}"), &img);
        }
    }

    #[test]
    fn alle_eingebetteten_bilder_sind_lesbar() {
        for (name, _) in UI_ART {
            assert!(picture(name).is_some(), "{name}");
        }
        assert!(picture("gibt-es-nicht").is_none());
    }
}
