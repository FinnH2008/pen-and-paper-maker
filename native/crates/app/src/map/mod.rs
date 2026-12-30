//! Die Karte: Kamera, Werkzeuge und Bedienung (wie js/map/engine.js). Weltkoordinaten sind Zellen.
mod draw;
pub mod exits;
pub mod effects;
pub mod layers;
mod menu;
pub mod place;
pub mod sketch;
pub use draw::health;
pub use menu::Request;

use crate::art::Art;
use crate::terrain::{rows_of, Rows, Worker};
use egui::{pos2, vec2, CursorIcon, Key, PointerButton, Pos2, Rect, Response, Sense, TextureHandle, Ui, Vec2};
use pnp_core::data::terrain;
use pnp_core::{Campaign, Scene, Token};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pan,
    Paint,
    Fog,
    Measure,
    Ping,
    Draw,
}

impl Tool {
    /// (Werkzeug, Name, Symbol, Taste, nur Spielleitung)
    pub const ALL: [(Tool, &'static str, &'static str, Key, bool); 7] = [
        (Tool::Select, "Auswählen und ziehen (V)", "arrow-cursor", Key::V, false),
        (Tool::Pan, "Karte schieben (H)", "hand", Key::H, false),
        (Tool::Paint, "Gelände malen (B)", "paint-brush", Key::B, true),
        (Tool::Fog, "Nebel (F)", "fog", Key::F, true),
        (Tool::Measure, "Messen (M)", "measure-tape", Key::M, false),
        (Tool::Ping, "Auf eine Stelle zeigen (P)", "radar-sweep", Key::P, false),
        (Tool::Draw, "Auf der Karte zeichnen (Z)", "pencil", Key::Z, false),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Brush,
    Rect,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureShape {
    Line,
    Circle,
    Cone,
    Square,
}

pub struct Options {
    pub tool: Tool,
    pub terrain: char,
    pub paint_shape: Shape,
    pub paint_size: u32,
    pub fog_reveal: bool,
    pub fog_shape: Shape,
    pub fog_size: u32,
    pub measure: MeasureShape,
    pub pen: sketch::PenOptions,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            tool: Tool::Select,
            terrain: 'g',
            paint_shape: Shape::Brush,
            paint_size: 1,
            fog_reveal: true,
            fog_shape: Shape::Brush,
            fog_size: 3,
            measure: MeasureShape::Line,
            pen: sketch::PenOptions::default(),
        }
    }
}

struct Camera {
    center: Vec2,
    /// Punkte je Zelle
    s: f32,
}

enum DragKind {
    Pan,
    Tokens { primary: String, items: Vec<(String, f64, f64, f64)>, pos: HashMap<String, (f64, f64)> },
    /// auf leerer Fläche oder fremder Figur; wird beim Ziehen zu Rahmen oder Schieben
    Empty { token: bool, add: bool },
    Box,
    Area,
    Stroke { cells: BTreeSet<usize>, prev: Vec2 },
    Click,
    Measure,
    Sketch { pts: Vec<Vec2> },
    Erase { gone: BTreeSet<String> },
}

struct Drag {
    kind: DragKind,
    button: PointerButton,
    start: Pos2,
    from: Vec2,
    to: Vec2,
    moved: bool,
}

struct Ping {
    x: f64,
    y: f64,
    color: egui::Color32,
    name: String,
    at: Instant,
}

#[derive(Default)]
struct Chunk {
    tex: Option<TextureHandle>,
    hash: u64,
    pending: Option<u64>,
    used: u64,
    /// Geländestand, für den `hash` geprüft wurde, und das Ergebnis
    seen: (u64, u64),
}

type ChunkKey = (u32, i32, i32);

pub struct MapView {
    pub opts: Options,
    /// wer gerade im Sprach-Chat spricht: ihre Figuren bekommen einen Ring
    pub talking: BTreeSet<String>,
    /// Gefühlsregungen über Figuren (Figur → Kennung aus `deeds::MOODS`)
    pub moods: std::collections::BTreeMap<String, String>,
    /// Sprechblasen über Figuren und wohin sie schauen (Figur → Punkt in Feldern)
    pub says: std::collections::BTreeMap<String, crate::ki::Say>,
    pub looks: std::collections::BTreeMap<String, (f32, f32)>,
    /// wo die Blasen zuletzt standen: ein Klick darauf spricht die Figur an
    bubbles: Vec<(Rect, String)>,
    /// wo Figuren gerade gezeichnet werden: sie gleiten ans Ziel
    shown: HashMap<String, (f64, f64)>,
    pub selection: BTreeSet<String>,
    cam: Camera,
    scene_id: String,
    need_fit: bool,
    worker: Worker,
    rows: Rows,
    rows_src: Vec<String>,
    /// zählt jede Geländeänderung; Zwischenspeicher vergleichen nur diese Zahl
    rows_rev: u64,
    chunks: HashMap<ChunkKey, Chunk>,
    jobs: HashMap<u64, (ChunkKey, u64)>,
    job_seq: u64,
    frame: u64,
    overview: Option<TextureHandle>,
    fog: Option<(u64, Option<TextureHandle>)>,
    light: Option<(u64, Option<TextureHandle>, Option<TextureHandle>)>,
    drag: Option<Drag>,
    hover: Option<Vec2>,
    /// gezogene, noch nicht bestätigte Positionen
    /// gezogene Figuren bis zur Antwort: Ziel, Zeit, alter Platz
    pending: HashMap<String, (f64, f64, Instant, (f64, f64))>,
    preview: Option<(BTreeSet<usize>, Option<char>, bool, Instant)>,
    measure: Option<(Vec2, Vec2)>,
    pings: Vec<Ping>,
    /// Stelle und Figur des Rechtsklicks
    context: (Vec2, Option<String>),
    /// Wünsche aus dem Rechtsklick-Menü, die der Tisch erfüllt
    pub requests: Vec<Request>,
    /// gewählter Angriff, Zauber oder Gegner: der nächste Klick führt ihn aus
    pub aim: Option<effects::Aim>,
    /// der Rechtsklick hat gerade das Zielen abgebrochen und öffnet kein Kontextmenü
    swallow_menu: bool,
    /// „Hinlegen“ läuft: was am Zeiger hängt
    pub placing: Option<place::Placing>,
    /// hingelegte Sachen unter einer Figur: sie rücken in die Ecke
    covered: BTreeSet<String>,
    /// hierhin blicken, sobald die Karte gezeichnet ist (auch nach einem Szenenwechsel)
    jump: Option<(f64, f64)>,
    effects: effects::Effects,
    last_rect: Rect,
    started: Instant,
}

pub struct View<'a> {
    pub state: &'a Campaign,
    pub scene: &'a Scene,
    pub me: &'a str,
    pub gm: bool,
}

impl View<'_> {
    pub fn owns(&self, t: &Token) -> bool {
        !t.char.is_empty() && self.state.chars.get(&t.char).is_some_and(|c| c.owners.get(self.me) == Some(&true))
    }
}

/// Hingelegter Gegenstand bzw. Beutel.
pub fn is_bag(t: &Token) -> bool {
    t.extra.contains_key("bag") && t.loot.is_some()
}

/// Meine Figur, die an das Hingelegte herankommt.
pub fn bag_hand(v: &View, t: &Token) -> Option<String> {
    v.scene.tokens.values().find(|o| v.owns(o) && (o.x - t.x).hypot(o.y - t.y) <= 1.6 + (o.size.max(1.0) - 1.0) / 2.0).map(|o| o.char.clone())
}

pub fn cell_of(v: Vec2) -> (i32, i32) {
    (v.x.floor() as i32, v.y.floor() as i32)
}

impl MapView {
    pub fn new(ctx: &egui::Context) -> MapView {
        MapView {
            opts: Options::default(),
            talking: BTreeSet::new(),
            moods: Default::default(),
            says: Default::default(),
            looks: Default::default(),
            bubbles: Vec::new(),
            shown: HashMap::new(),
            selection: BTreeSet::new(),
            cam: Camera { center: Vec2::ZERO, s: 48.0 },
            scene_id: String::new(),
            need_fit: true,
            worker: Worker::new(ctx.clone()),
            rows: Rows::default(),
            rows_src: Vec::new(),
            rows_rev: 0,
            chunks: HashMap::new(),
            jobs: HashMap::new(),
            job_seq: 0,
            frame: 0,
            overview: None,
            fog: None,
            light: None,
            drag: None,
            hover: None,
            pending: HashMap::new(),
            preview: None,
            measure: None,
            pings: Vec::new(),
            context: (Vec2::ZERO, None),
            requests: Vec::new(),
            aim: None,
            swallow_menu: false,
            placing: None,
            covered: BTreeSet::new(),
            jump: None,
            effects: Default::default(),
            last_rect: Rect::ZERO,
            started: Instant::now(),
        }
    }

    pub fn fit(&mut self) {
        self.need_fit = true;
    }

    pub fn ping(&mut self, x: f64, y: f64, color: &str, name: &str) {
        self.pings.push(Ping { x, y, color: crate::theme::hex(color), name: name.to_string(), at: Instant::now() });
    }

    /// Kampf- oder Zaubereffekt abspielen.
    pub fn effect(&mut self, kind: &pnp_core::EventKind, delay: f32) {
        if let pnp_core::EventKind::Fx { scene, element, form, color, from, to, size, hits } = kind {
            self.effects.add(delay, scene, element, form, color, *from, *to, *size, hits);
        }
    }

    pub fn focus(&mut self, x: f64, y: f64) {
        self.jump = Some((x, y));
        self.cam.center = vec2(x as f32, y as f32);
        self.cam.s = self.cam.s.max(40.0);
        self.need_fit = false;
    }

    pub fn zoom_by(&mut self, factor: f32) {
        let c = self.last_rect.center();
        self.zoom_at(factor, c);
    }

    fn to_screen(&self, rect: Rect, w: Vec2) -> Pos2 {
        rect.center() + (w - self.cam.center) * self.cam.s
    }

    fn to_world(&self, rect: Rect, p: Pos2) -> Vec2 {
        (p - rect.center()) / self.cam.s + self.cam.center
    }

    /// Pulsierender Ring um die Figuren derer, die gerade sprechen.
    fn draw_talking(&self, ctx: &egui::Context, p: &egui::Painter, rect: Rect, v: &View) {
        if self.talking.is_empty() {
            return;
        }
        let beat = if crate::design::kit(ctx).reduced() { 0.5 } else { (ctx.input(|i| i.time) * 7.0).sin() as f32 * 0.5 + 0.5 };
        for t in v.scene.tokens.values().filter(|t| t.layer != "prop") {
            let speaks = v.state.chars.get(&t.char).is_some_and(|c| c.owners.iter().any(|(id, on)| *on && self.talking.contains(id)));
            if speaks {
                let c = self.to_screen(rect, vec2(t.x as f32, t.y as f32));
                let r = t.size as f32 * self.cam.s * 0.5;
                p.circle_stroke(c, r + 2.0 + beat * 3.0, egui::Stroke::new(3.0, crate::theme::MOSS.gamma_multiply(0.6 + 0.4 * beat)));
            }
        }
        crate::design::keep_moving(ctx);
    }

    /// Figuren gleiten Feld für Feld an ihren neuen Platz; weite Sprünge (Versetzen) bleiben Sprünge.
    fn glide(&mut self, ctx: &egui::Context, sc: &Scene) {
        const CELLS_PER_SECOND: f64 = 7.0;
        let step = CELLS_PER_SECOND * f64::from(ctx.input(|i| i.stable_dt).min(0.1));
        let still = crate::design::kit(ctx).reduced();
        let mut moving = false;
        for t in sc.tokens.values() {
            // selbst Gezogenes steht sofort dort, wo man es hingelegt hat
            let dragged = match &self.drag {
                Some(Drag { kind: DragKind::Tokens { pos, .. }, moved: true, .. }) => pos.get(&t.id).copied(),
                _ => None,
            };
            let held = dragged.or_else(|| self.pending.get(&t.id).map(|p| (p.0, p.1)));
            let at = self.shown.entry(t.id.clone()).or_insert((t.x, t.y));
            if let Some(held) = held {
                *at = held;
                continue;
            }
            let (dx, dy) = (t.x - at.0, t.y - at.1);
            let far = dx.hypot(dy);
            if still || far <= step || far > 3.5 || t.layer == "prop" {
                *at = (t.x, t.y);
            } else {
                *at = (at.0 + dx / far * step, at.1 + dy / far * step);
                moving = true;
            }
        }
        if moving {
            crate::design::keep_moving(ctx);
        }
    }

    /// Kleine Blase mit dem Gefühl über der Figur.
    fn draw_moods(&self, p: &egui::Painter, rect: Rect, v: &View) {
        for t in self.tokens(v).into_iter().filter(|t| t.layer != "prop") {
            let Some(mood) = self.moods.get(&t.char) else { continue };
            // nur Zeichen, die die Schrift kennt; das Lächeln wird gemalt
            let (mark, color) = match mood.as_str() {
                "froh" => ("", crate::theme::MOSS),
                "wuetend" => ("!!", crate::theme::EMBER),
                "ueberrascht" => ("!?", crate::theme::BRASS_HI),
                "angst" => ("…!", crate::theme::TEAL),
                _ => continue,
            };
            let (x, y) = self.pos_of(t);
            let r = t.size as f32 * self.cam.s * 0.5;
            let size = (self.cam.s * 0.42).clamp(14.0, 30.0);
            let c = self.to_screen(rect, vec2(x as f32, y as f32)) + vec2(r * 0.75, -r - size * 0.35);
            p.circle(c, size * 0.75, egui::Color32::from_black_alpha(215), egui::Stroke::new(2.0, color));
            if mark.is_empty() {
                for x in [-0.25, 0.25] {
                    p.circle_filled(c + vec2(x, -0.18) * size, size * 0.09, color);
                }
                let mouth: Vec<_> = (0..=8).map(|i| 0.45 + i as f32 / 8.0 * (std::f32::consts::PI - 0.9)).map(|a| c + vec2(a.cos(), a.sin()) * (size * 0.4)).collect();
                p.add(egui::Shape::line(mouth, egui::Stroke::new((size * 0.11).max(1.5), color)));
            } else {
                p.text(c, egui::Align2::CENTER_CENTER, mark, crate::theme::bold(size * 0.9), color);
            }
        }
    }

    /// Kleine Spitze am Rand der Figur: dorthin schaut sie.
    fn draw_looks(&self, p: &egui::Painter, rect: Rect, v: &View) {
        for t in self.tokens(v).into_iter().filter(|t| t.layer != "prop") {
            let Some(&(tx, ty)) = self.looks.get(&t.char) else { continue };
            let (x, y) = self.pos_of(t);
            let dir = vec2(tx - x as f32, ty - y as f32).normalized();
            if dir == Vec2::ZERO {
                continue;
            }
            let r = t.size as f32 * self.cam.s * 0.5;
            let c = self.to_screen(rect, vec2(x as f32, y as f32));
            let side = vec2(-dir.y, dir.x) * (r * 0.3);
            let base = c + dir * (r * 0.98);
            let points = vec![base + side, c + dir * (r * 1.45), base - side];
            p.add(egui::Shape::convex_polygon(points, crate::theme::BRASS_HI, egui::Stroke::new(1.0, egui::Color32::from_black_alpha(200))));
        }
    }

    /// Sprechblasen; sie weichen einander nach oben aus.
    fn draw_bubbles(&mut self, p: &egui::Painter, rect: Rect, v: &View) {
        let mut placed: Vec<(Rect, String)> = Vec::new();
        let size = (self.cam.s * 0.27).clamp(13.0, 17.0);
        for t in self.tokens(v).into_iter().filter(|t| t.layer != "prop") {
            let Some(say) = self.says.get(&t.char) else { continue };
            let (x, y) = self.pos_of(t);
            let c = self.to_screen(rect, vec2(x as f32, y as f32));
            let r = t.size as f32 * self.cam.s * 0.5;
            if !rect.expand(r).contains(c) {
                continue;
            }
            let color = if say.stage { crate::theme::INK_2 } else { crate::theme::INK };
            let text = if say.stage { format!("{} {}", t.name, say.text) } else { say.text.clone() };
            let galley = p.layout(text, crate::theme::body(if say.stage { size - 1.0 } else { size }), color, 230.0);
            let pad = vec2(10.0, 6.0);
            let wide = galley.size() + pad * 2.0;
            let lift = if self.moods.contains_key(&t.char) { size * 1.4 } else { 0.0 };
            let left = (c.x - wide.x * 0.5).min(rect.right() - wide.x - 4.0).max(rect.left() + 4.0);
            let mut bubble = Rect::from_min_size(egui::pos2(left, c.y - r - 12.0 - lift - wide.y), wide);
            // oben kein Platz: unter die Figur
            let below = bubble.top() < rect.top() + 4.0;
            if below {
                bubble = Rect::from_min_size(egui::pos2(left, c.y + r + 12.0), wide);
            }
            while let Some(other) = placed.iter().find(|o| o.0.expand(3.0).intersects(bubble)) {
                let y = if below { other.0.bottom() + 6.0 } else { other.0.top() - 6.0 - wide.y };
                bubble = Rect::from_min_size(egui::pos2(left, y), wide);
            }
            let edge = if say.stage { crate::theme::INK_2.gamma_multiply(0.45) } else { crate::theme::BRASS_HI };
            let fill = egui::Color32::from_rgba_unmultiplied(0x0d, 0x12, 0x12, if say.stage { 200 } else { 238 });
            p.rect(bubble, 11.0, fill, egui::Stroke::new(1.5, edge), egui::StrokeKind::Inside);
            if !say.stage {
                let (from, tip) = if below { (bubble.top() + 1.0, c.y + r + 2.0) } else { (bubble.bottom() - 1.0, c.y - r - 2.0 - lift) };
                let x = c.x.clamp(bubble.left() + 14.0, bubble.right() - 14.0);
                let tail = [egui::pos2(x - 7.0, from), egui::pos2(c.x, tip.clamp(from - 14.0, from + 14.0)), egui::pos2(x + 7.0, from)];
                p.add(egui::Shape::convex_polygon(tail.to_vec(), fill, egui::Stroke::NONE));
                p.add(egui::Shape::line(tail.to_vec(), egui::Stroke::new(1.5, edge)));
            }
            p.galley(bubble.min + pad, galley, color);
            placed.push((bubble, t.char.clone()));
        }
        self.bubbles = placed;
    }

    /// Spielsteine, die man gerade angefasst hat: (ausgewählt, gezogen)
    pub fn held(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let dragged = match &self.drag {
            Some(Drag { kind: DragKind::Tokens { items, .. }, .. }) => items.iter().map(|t| t.0.clone()).collect(),
            _ => BTreeSet::new(),
        };
        (self.selection.clone(), dragged)
    }

    /// Die Figur, deren Sprechblase unter dem Zeiger liegt und die man ansprechen kann.
    fn bubble_at(&self, v: &View, p: Pos2) -> Option<String> {
        let cid = &self.bubbles.iter().rev().find(|b| b.0.contains(p))?.1;
        let ch = v.state.chars.get(cid)?;
        (ch.talk || (v.gm && crate::ki::talkable(v.state, cid))).then(|| cid.clone())
    }

    fn zoom_at(&mut self, factor: f32, at: Pos2) {
        let rect = self.last_rect;
        let before = self.to_world(rect, at);
        self.cam.s = (self.cam.s * factor).clamp(6.0, 220.0);
        let after = self.to_world(rect, at);
        self.cam.center += before - after;
        self.need_fit = false;
    }

    fn set_scene(&mut self, ctx: &egui::Context, sc: &Scene) {
        if self.scene_id != sc.id {
            self.scene_id = sc.id.clone();
            self.need_fit = true;
            self.chunks.clear();
            self.jobs.clear();
            self.selection.clear();
            self.pending.clear();
            self.shown.clear();
            self.preview = None;
            self.drag = None;
            self.aim = None;
            self.measure = None;
            self.rows_src.clear();
        }
        if self.rows_src != sc.rows || self.overview.is_none() {
            self.rows_src = sc.rows.clone();
            self.rows_rev += 1;
            self.rows = rows_of(&sc.rows);
            self.overview = Some(ctx.load_texture("übersicht", layers::overview(&self.rows, sc.w, sc.h), egui::TextureOptions::NEAREST));
        }
        self.covered = sc
            .tokens
            .values()
            .filter(|b| is_bag(b) && sc.tokens.values().any(|t| t.layer != "prop" && (t.x.floor(), t.y.floor()) == (b.x.floor(), b.y.floor())))
            .map(|b| b.id.clone())
            .collect();
        self.selection.retain(|id| sc.tokens.contains_key(id));
        // sobald sich die Figur bewegt hat (auch kürzer, etwa in eine Falle), gilt wieder ihr echter Platz
        self.pending.retain(|id, p| sc.tokens.get(id).is_some_and(|t| (t.x - p.3.0).abs() + (t.y - p.3.1).abs() < 0.01) && p.2.elapsed().as_millis() < 1200);
    }

    pub fn visible(&self, v: &View, t: &Token) -> bool {
        v.gm || v.owns(t) || (!t.hidden && !layers::hidden_cell(v.scene, &self.rows, v.gm, t.x, t.y))
    }

    /// Sichtbare Figuren, unten liegende zuerst.
    fn tokens<'a>(&self, v: &View<'a>) -> Vec<&'a Token> {
        let mut list: Vec<&Token> = v.scene.tokens.values().filter(|t| self.visible(v, t)).collect();
        // Hingelegtes liegt obenauf, damit man es nicht übersieht
        let rank = |t: &Token| if is_bag(t) { 2 } else { u8::from(t.layer != "prop") };
        list.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.z.total_cmp(&b.z)).then(a.y.total_cmp(&b.y)));
        list
    }

    pub fn pos_of(&self, t: &Token) -> (f64, f64) {
        if let Some(Drag { kind: DragKind::Tokens { pos, .. }, moved: true, .. }) = &self.drag {
            if let Some(p) = pos.get(&t.id) {
                return *p;
            }
        }
        let (x, y) = self.pending.get(&t.id).map(|p| (p.0, p.1)).or_else(|| self.shown.get(&t.id).copied()).unwrap_or((t.x, t.y));
        let aside = if self.covered.contains(&t.id) { 0.32 } else { 0.0 };
        (x + aside, y + aside)
    }

    fn hit(&self, v: &View, w: Vec2) -> Option<String> {
        let min = 11.0 / self.cam.s;
        let hits: Vec<&Token> = self
            .tokens(v)
            .into_iter()
            .rev()
            .filter(|t| {
                let (x, y) = self.pos_of(t);
                let r = (t.size as f32 / 2.0).max(min);
                let d = w - vec2(x as f32, y as f32);
                if t.layer == "prop" {
                    d.x.abs() <= r * 0.95 && d.y.abs() <= r * 0.95
                } else {
                    d.length() <= r
                }
            })
            .collect();
        // Spieler greifen zuerst die eigene Figur.
        hits.iter().find(|t| !v.gm && v.owns(t)).or_else(|| hits.first()).map(|t| t.id.clone())
    }

    fn can_drag(&self, v: &View, t: &Token) -> bool {
        !t.locked && (v.gm || (t.layer != "prop" && v.owns(t)) || (is_bag(t) && bag_hand(v, t).is_some()))
    }

    fn snap(sc: &Scene, size: f64, x: f64, y: f64, free: bool) -> (f64, f64) {
        let (mut nx, mut ny) = (x, y);
        if !free {
            if size < 0.75 {
                nx = (x * 2.0).floor() / 2.0 + 0.25;
                ny = (y * 2.0).floor() / 2.0 + 0.25;
            } else if (size.round().max(1.0) as i64) % 2 == 1 {
                nx = x.floor() + 0.5;
                ny = y.floor() + 0.5;
            } else {
                nx = x.round();
                ny = y.round();
            }
        }
        let m = size.min(1.0) / 2.0;
        (nx.clamp(m, sc.w as f64 - m), ny.clamp(m, sc.h as f64 - m))
    }

    fn brush(&self, sc: &Scene, w: Vec2) -> Vec<usize> {
        let n = if self.opts.tool == Tool::Fog { self.opts.fog_size } else { self.opts.paint_size }.clamp(1, 15) as i32;
        let (x0, y0) = ((w.x - n as f32 / 2.0).round() as i32, (w.y - n as f32 / 2.0).round() as i32);
        let mut out = Vec::new();
        for j in 0..n {
            for i in 0..n {
                if n >= 4 && (i as f32 + 0.5 - n as f32 / 2.0).hypot(j as f32 + 0.5 - n as f32 / 2.0) > n as f32 / 2.0 {
                    continue;
                }
                let (x, y) = (x0 + i, y0 + j);
                if x >= 0 && y >= 0 && (x as usize) < sc.w && (y as usize) < sc.h {
                    out.push(y as usize * sc.w + x as usize);
                }
            }
        }
        out
    }

    fn flood(&self, sc: &Scene, w: Vec2) -> BTreeSet<usize> {
        let (x0, y0) = cell_of(w);
        let mut seen = BTreeSet::new();
        if x0 < 0 || y0 < 0 || x0 as usize >= sc.w || y0 as usize >= sc.h {
            return seen;
        }
        let fog = self.opts.tool == Tool::Fog;
        let val = |i: usize| {
            let (x, y) = (i % sc.w, i / sc.w);
            if fog {
                sc.fog.rows.get(y).and_then(|r| r.as_bytes().get(x)).map(|&b| b as char)
            } else {
                layers::cell(&self.rows, x as i32, y as i32)
            }
        };
        let start = y0 as usize * sc.w + x0 as usize;
        let target = val(start);
        let mut list = vec![start];
        seen.insert(start);
        let mut k = 0;
        while k < list.len() {
            let (x, y) = ((list[k] % sc.w) as i32, (list[k] / sc.w) as i32);
            k += 1;
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if nx < 0 || ny < 0 || nx as usize >= sc.w || ny as usize >= sc.h {
                    continue;
                }
                let n = ny as usize * sc.w + nx as usize;
                if val(n) == target && seen.insert(n) {
                    list.push(n);
                }
            }
        }
        seen
    }

    fn commit(&mut self, sc: &Scene, cells: BTreeSet<usize>, out: &mut Vec<Value>) {
        if cells.is_empty() {
            return;
        }
        let flat: Vec<usize> = cells.iter().flat_map(|i| [i % sc.w, i / sc.w]).collect();
        if self.opts.tool == Tool::Fog {
            out.push(json!({ "type": "fog.paint", "scene": sc.id, "on": self.opts.fog_reveal, "cells": flat }));
            self.preview = Some((cells, None, self.opts.fog_reveal, Instant::now()));
        } else {
            out.push(json!({ "type": "terrain.paint", "scene": sc.id, "ch": self.opts.terrain.to_string(), "cells": flat }));
            self.preview = Some((cells, Some(self.opts.terrain), false, Instant::now()));
        }
    }

    /// Zeigt die Karte im gesamten verfügbaren Platz; Aktionen landen in `out`.
    pub fn show(&mut self, ui: &mut Ui, art: &mut Art, v: &View, out: &mut Vec<Value>) -> Response {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.last_rect = rect;
        self.frame += 1;
        self.set_scene(ui.ctx(), v.scene);
        if self.need_fit && rect.width() > 50.0 {
            let (w, h) = (v.scene.w as f32, v.scene.h as f32);
            self.cam = Camera { center: vec2(w / 2.0, h / 2.0), s: ((rect.width() - 24.0) / w).min((rect.height() - 24.0) / h).clamp(6.0, 140.0) };
            self.need_fit = false;
        }
        if let Some((x, y)) = self.jump.take_if(|_| rect.width() > 50.0) {
            self.cam = Camera { center: vec2(x as f32, y as f32), s: self.cam.s.max(40.0) };
        }
        self.input(ui, &resp, v, out);
        self.glide(ui.ctx(), v.scene);
        self.draw(ui, rect, art, v);
        self.draw_talking(ui.ctx(), &ui.painter_at(rect), rect, v);
        self.draw_looks(&ui.painter_at(rect), rect, v);
        self.draw_moods(&ui.painter_at(rect), rect, v);
        self.draw_bubbles(&ui.painter_at(rect), rect, v);
        self.draw_sketch(&ui.painter_at(rect), rect);
        self.draw_place(ui, rect, art, v);
        self.context_menu(&resp, art, v, out);
        resp
    }

    fn input(&mut self, ui: &mut Ui, resp: &Response, v: &View, out: &mut Vec<Value>) {
        let rect = resp.rect;
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (pos, space, alt, add, escape, scroll, zoom) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.key_down(Key::Space),
                i.modifiers.alt,
                i.modifiers.shift || i.modifiers.command,
                i.key_pressed(Key::Escape),
                i.smooth_scroll_delta(),
                i.zoom_delta(),
            )
        });
        let space = space && !typing;
        let over = resp.contains_pointer();
        self.hover = pos.filter(|_| over).map(|p| self.to_world(rect, p));
        if escape {
            self.placing = None;
            self.aim = None;
            self.drag = None;
            self.measure = None;
        }
        if let Some(p) = pos.filter(|_| over) {
            if (zoom - 1.0).abs() > 0.001 {
                self.zoom_at(zoom, p);
            } else if scroll.y.abs() > 0.1 {
                self.zoom_at((scroll.y * 0.004).exp(), p);
            }
        }
        let buttons = [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle];
        if self.drag.is_none() && over {
            // aus den Ereignissen lesen: Drücken und Loslassen können im selben Bild liegen
            let pressed = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::PointerButton { pos, button, pressed: true, .. } if buttons.contains(button) => Some((*button, *pos)),
                    _ => None,
                })
            });
            if let Some((button, p)) = pressed {
                self.press(v, self.to_world(rect, p), p, button, space, alt, add, out);
            }
        }
        if let (Some(mut drag), Some(p)) = (self.drag.take(), pos) {
            let w = self.to_world(rect, p);
            if !drag.moved && (p.distance(drag.start) > 4.0 || matches!(drag.kind, DragKind::Stroke { .. } | DragKind::Measure | DragKind::Sketch { .. } | DragKind::Erase { .. })) {
                drag.moved = true;
                if let DragKind::Empty { token, .. } = drag.kind {
                    drag.kind = if v.gm && !token && drag.button == PointerButton::Primary { DragKind::Box } else { DragKind::Pan };
                }
            }
            if drag.moved {
                drag.to = w;
                match &mut drag.kind {
                    DragKind::Pan => {
                        // Weltpunkt unter dem Zeiger festhalten
                        self.cam.center += drag.from - w;
                        self.cam.center.x = self.cam.center.x.clamp(-1.0, v.scene.w as f32 + 1.0);
                        self.cam.center.y = self.cam.center.y.clamp(-1.0, v.scene.h as f32 + 1.0);
                        self.need_fit = false;
                    }
                    DragKind::Tokens { primary, items, pos } => {
                        if let Some(&(_, x, y, size)) = items.iter().find(|t| t.0 == *primary) {
                            let snapped = Self::snap(v.scene, size, x + f64::from(w.x - drag.from.x), y + f64::from(w.y - drag.from.y), alt);
                            let (dx, dy) = (snapped.0 - x, snapped.1 - y);
                            for (id, x, y, size) in items.iter() {
                                let p = if id == primary { snapped } else { Self::snap(v.scene, *size, x + dx, y + dy, true) };
                                pos.insert(id.clone(), p);
                            }
                        }
                    }
                    DragKind::Stroke { cells, prev } => {
                        let steps = ((w - *prev).length() * 2.0).ceil().max(1.0) as i32;
                        for i in 1..=steps {
                            cells.extend(self.brush(v.scene, *prev + (w - *prev) * (i as f32 / steps as f32)));
                        }
                        *prev = w;
                    }
                    DragKind::Sketch { pts } => Self::sketch_move(self.opts.pen.pen, pts, w),
                    DragKind::Erase { gone } => self.erase(v, w, gone, out),
                    DragKind::Measure => {
                        let b = measure_point(w, alt);
                        if let Some(m) = &mut self.measure {
                            m.1 = b;
                        }
                    }
                    _ => {}
                }
            }
            let released = ui.input(|i| i.pointer.button_released(drag.button) || !i.pointer.button_down(drag.button));
            if released {
                self.release(v, drag, w, out);
            } else {
                self.drag = Some(drag);
            }
        }
        if over {
            let dragging = self.drag.as_ref().map(|d| (&d.kind, d.moved));
            let cursor = match (dragging, self.opts.tool) {
                (Some((DragKind::Pan, true)), _) => CursorIcon::Grabbing,
                (Some((DragKind::Tokens { .. }, true)), _) => CursorIcon::Grabbing,
                _ if space => CursorIcon::Grab,
                (_, Tool::Pan) => CursorIcon::Grab,
                (_, Tool::Select) => match self.hover.and_then(|w| self.hit(v, w)) {
                    Some(id) if v.scene.tokens.get(&id).is_some_and(|t| self.can_drag(v, t)) => CursorIcon::Grab,
                    Some(_) => CursorIcon::PointingHand,
                    None if self.hover.is_some_and(|w| self.door_at(w).is_some()) => CursorIcon::PointingHand,
                    None => CursorIcon::Default,
                },
                _ => CursorIcon::Crosshair,
            };
            let talks = self.drag.is_none() && self.opts.tool == Tool::Select && pos.is_some_and(|p| self.bubble_at(v, p).is_some());
            ui.ctx().set_cursor_icon(if talks { CursorIcon::PointingHand } else { cursor });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn press(&mut self, v: &View, w: Vec2, p: Pos2, button: PointerButton, space: bool, alt: bool, add: bool, out: &mut Vec<Value>) {
        let mut kind = DragKind::Pan;
        if let Some(pl) = &self.placing {
            // Hinlegen: Linksklick legt ab, Rechtsklick bricht ab; Schieben bleibt möglich.
            if button == PointerButton::Primary && !space {
                if let Some(a) = pl.action(v, w) {
                    out.push(a);
                    self.placing = None;
                }
                return;
            }
            if button == PointerButton::Secondary {
                self.placing = None;
                self.swallow_menu = true;
                return;
            }
        }
        if self.aim.is_some() {
            // Zielen: Linksklick führt aus, Rechtsklick bricht ab; Schieben bleibt möglich.
            if button == PointerButton::Primary && !space {
                self.aim_click(v, w, out);
                return;
            }
            if button == PointerButton::Secondary {
                self.aim = None;
                self.swallow_menu = true;
                return;
            }
        }
        if button == PointerButton::Secondary {
            let token = self.hit(v, w);
            if let Some(id) = &token {
                if !self.selection.contains(id) {
                    self.selection = [id.clone()].into();
                }
            }
            self.context = (w, token);
        } else if button == PointerButton::Primary && !space {
            match self.opts.tool {
                Tool::Pan => {}
                Tool::Select => {
                    if let Some(cid) = self.bubble_at(v, p) {
                        self.requests.push(Request::Talk { char: cid });
                        return;
                    }
                    let hit = self.hit(v, w);
                    if alt && hit.is_none() {
                        out.push(json!({ "type": "ping", "x": w.x, "y": w.y }));
                        return;
                    }
                    kind = match hit {
                        Some(id) if add && v.gm => {
                            if !self.selection.remove(&id) {
                                self.selection.insert(id);
                            }
                            return;
                        }
                        Some(id) => {
                            if !self.selection.contains(&id) {
                                self.selection = [id.clone()].into();
                            }
                            let can = v.scene.tokens.get(&id).is_some_and(|t| self.can_drag(v, t));
                            if can {
                                let ids: Vec<String> = if v.gm { self.selection.iter().cloned().collect() } else { vec![id.clone()] };
                                let items: Vec<(String, f64, f64, f64)> = ids
                                    .iter()
                                    .filter_map(|i| v.scene.tokens.get(i))
                                    .filter(|t| self.can_drag(v, t))
                                    .map(|t| {
                                        let (x, y) = self.pos_of(t);
                                        (t.id.clone(), x, y, t.size)
                                    })
                                    .collect();
                                let pos = items.iter().map(|t| (t.0.clone(), (t.1, t.2))).collect();
                                DragKind::Tokens { primary: id, items, pos }
                            } else {
                                DragKind::Empty { token: true, add }
                            }
                        }
                        None => DragKind::Empty { token: false, add },
                    };
                }
                Tool::Paint | Tool::Fog if v.gm => {
                    self.measure = None;
                    if self.opts.tool == Tool::Paint && alt {
                        let (x, y) = cell_of(w);
                        if let Some(c) = layers::cell(&self.rows, x, y) {
                            self.opts.terrain = c;
                        }
                        return;
                    }
                    let shape = if self.opts.tool == Tool::Fog { self.opts.fog_shape } else { self.opts.paint_shape };
                    kind = match shape {
                        Shape::Rect => DragKind::Area,
                        Shape::Fill => DragKind::Click,
                        Shape::Brush => DragKind::Stroke { cells: self.brush(v.scene, w).into_iter().collect(), prev: w },
                    };
                }
                Tool::Paint | Tool::Fog => {}
                Tool::Measure => {
                    let a = measure_point(w, alt);
                    self.measure = Some((a, a));
                    kind = DragKind::Measure;
                }
                Tool::Ping => kind = DragKind::Click,
                Tool::Draw if v.gm || v.state.settings.draw => kind = self.sketch_press(v, w, out),
                Tool::Draw => {}
            }
        }
        self.drag = Some(Drag { kind, button, start: p, from: w, to: w, moved: false });
    }

    fn release(&mut self, v: &View, drag: Drag, w: Vec2, out: &mut Vec<Value>) {
        let sc = v.scene;
        if drag.button != PointerButton::Primary {
            return;
        }
        match drag.kind {
            DragKind::Empty { token: false, add } => {
                if !add {
                    self.selection.clear();
                }
                if let Some((x, y)) = self.door_at(w) {
                    out.push(json!({ "type": "door", "scene": sc.id, "x": x, "y": y }));
                }
            }
            DragKind::Tokens { primary, items, pos } => {
                if !drag.moved {
                    if self.selection.len() > 1 {
                        self.selection = [primary].into();
                    }
                    return;
                }
                let mut moves = serde_json::Map::new();
                for (id, x, y, _) in &items {
                    let Some(&q) = pos.get(id) else { continue };
                    if (q.0 - x).abs() < 0.001 && (q.1 - y).abs() < 0.001 {
                        continue;
                    }
                    moves.insert(id.clone(), json!([q.0, q.1]));
                    self.pending.insert(id.clone(), (q.0, q.1, Instant::now(), (*x, *y)));
                }
                if let Some(t) = sc.tokens.get(&primary).filter(|t| !v.gm && is_bag(t)) {
                    if let (Some(p), Some(hand)) = (moves.get(&primary), bag_hand(v, t)) {
                        out.push(json!({ "type": "item.move", "scene": sc.id, "id": primary, "x": p[0], "y": p[1], "char": hand }));
                    }
                } else if moves.len() == 1 && (items.len() == 1 || !v.gm) {
                    if let Some((id, p)) = moves.iter().next() {
                        out.push(json!({ "type": "token.move", "scene": sc.id, "id": id, "x": p[0], "y": p[1] }));
                    }
                } else if !moves.is_empty() {
                    out.push(json!({ "type": "tokens.move", "scene": sc.id, "moves": moves }));
                }
            }
            DragKind::Box => {
                let r = Rect::from_two_pos(drag.from.to_pos2(), w.to_pos2());
                let inside: Vec<&Token> = self.tokens(v).into_iter().filter(|t| !t.locked && r.contains(pos2(t.x as f32, t.y as f32))).collect();
                let figures = inside.iter().any(|t| t.layer != "prop");
                let picked: BTreeSet<String> = inside.iter().filter(|t| !figures || t.layer != "prop").map(|t| t.id.clone()).collect();
                self.selection = picked;
            }
            DragKind::Stroke { cells, .. } => self.commit(sc, cells, out),
            DragKind::Sketch { pts } => self.sketch_release(v, pts, out),
            DragKind::Area => {
                let mut cells = BTreeSet::new();
                let (a, b) = (cell_of(drag.from.min(w)), cell_of(drag.from.max(w)));
                for y in a.1.max(0)..=b.1.min(sc.h as i32 - 1) {
                    for x in a.0.max(0)..=b.0.min(sc.w as i32 - 1) {
                        cells.insert(y as usize * sc.w + x as usize);
                    }
                }
                self.commit(sc, cells, out);
            }
            DragKind::Click if !drag.moved => match self.opts.tool {
                Tool::Ping => out.push(json!({ "type": "ping", "x": w.x, "y": w.y })),
                Tool::Paint | Tool::Fog => {
                    let cells = self.flood(sc, w);
                    self.commit(sc, cells, out);
                }
                _ => {}
            },
            DragKind::Measure if !drag.moved => self.measure = None,
            _ => {}
        }
    }

    fn door_at(&self, w: Vec2) -> Option<(i32, i32)> {
        let (x, y) = cell_of(w);
        layers::cell(&self.rows, x, y).and_then(|c| terrain().get(&c))?.door.as_ref()?;
        Some((x, y))
    }
}

fn measure_point(w: Vec2, free: bool) -> Vec2 {
    if free {
        w
    } else {
        vec2(w.x.floor() + 0.5, w.y.floor() + 0.5)
    }
}

fn hash_of(v: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
