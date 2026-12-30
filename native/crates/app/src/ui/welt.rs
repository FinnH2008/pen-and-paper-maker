//! Ansicht „Welt“: der Atlas. Alle Karten liegen als Miniaturen frei nebeneinander, Wege verbinden sie.
//! Gezeichnet wird nur, was im Bild liegt; Miniaturen malt ein Nebenfaden und sie bleiben zwischengespeichert.
//! Spieler sehen nur, was `view_for` ihnen lässt (`state.world.places`).
use super::wege::Wege;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::map::exits::{target_name, way_label};
use crate::session::Session;
use crate::terrain::{rows_of, Job, Worker};
use crate::theme::{self, body, bold, head};
use egui::{epaint::CubicBezierShape, pos2, vec2, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Ui, Vec2};
use pnp_core::data::terrain;
use pnp_core::util::uid;
use pnp_core::world::{layout, Area, Edge, Exit, REGION_COLORS};
use pnp_core::{Campaign, Coll};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

const MIN_ZOOM: f32 = 0.15;
const MAX_ZOOM: f32 = 40.0;
/// so viele Miniaturen bleiben höchstens im Grafikspeicher
const KEEP: usize = 300;
/// so viele dürfen gleichzeitig in Arbeit sein
const IN_FLIGHT: usize = 6;
/// Gegenstände werden erst ab dieser Feldgröße (Punkte) einzeln gezeichnet
const PROP_ZOOM: f32 = 5.0;
const PROP_LIMIT: usize = 1500;

/// Was der Tisch nach dem Zeichnen tun soll.
pub enum Wish {
    /// diese Karte beim Spielen ansehen
    Open(String),
    NewMap,
}

#[derive(Default, Clone, PartialEq)]
enum Sel {
    #[default]
    None,
    Place(String),
    Way(String),
    Pin(String),
}

enum Grab {
    Pan,
    /// Karte oder Notiz verschieben; `off` = bisher gezogen (Felder)
    Place { id: String, off: Vec2 },
    Pin { id: String, off: Vec2 },
    /// neuen Weg ziehen, ab Feld `x`/`y`
    Link { from: String, x: f64, y: f64 },
    /// Ende eines Weges umhängen
    Retarget { exit: String },
}

struct Thumb {
    hash: u64,
    tex: Option<TextureHandle>,
    asked: bool,
    seen: u64,
}

/// Eine Karte im Atlas, egal ob aus den Szenen (Leitung) oder der Spielersicht.
struct Card<'a> {
    id: &'a str,
    name: &'a str,
    area: Area,
    rows: &'a [String],
    art: &'a str,
}

fn areas_of(s: &Campaign, gm: bool) -> Coll<Area> {
    if gm {
        return layout(s);
    }
    s.world.places.iter().map(|(k, p)| (k.clone(), Area { x: p.x, y: p.y, w: p.w as f64, h: p.h as f64 })).collect()
}

fn card_of<'a>(s: &'a Campaign, gm: bool, id: &'a str, area: Area) -> Option<Card<'a>> {
    if gm {
        let sc = s.scenes.get(id)?;
        Some(Card { id, name: &sc.name, area, rows: &sc.rows, art: &sc.bg.art })
    } else {
        let p = s.world.places.get(id)?;
        Some(Card { id, name: &p.name, area, rows: &p.rows, art: &p.art })
    }
}

/// Alle Lagen als gespeicherte Plätze: sonst rutschen automatisch gelegte Karten, sobald eine verschoben wird.
pub(super) fn places_with(s: &Campaign, areas: &Coll<Area>) -> serde_json::Map<String, Value> {
    areas
        .iter()
        .map(|(id, a)| {
            let old = s.world.places.get(id);
            let v = json!({ "x": a.x, "y": a.y, "note": old.map_or("", |p| &p.note), "region": old.map_or("", |p| &p.region) });
            (id.clone(), v)
        })
        .collect()
}

pub(super) fn set_places(places: serde_json::Map<String, Value>) -> Value {
    json!({ "type": "set", "path": ["world", "places"], "value": places })
}

/// Häufigstes Gelände als Farbe und ein Fingerabdruck für die Miniatur.
fn digest(rows: &[String]) -> (u64, Color32) {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut count = [0u32; 128];
    for r in rows {
        r.hash(&mut h);
        for b in r.bytes() {
            if b != b'.' && b != b'?' {
                count[usize::from(b & 127)] += 1;
            }
        }
    }
    let top = count.iter().enumerate().max_by_key(|x| x.1).filter(|x| *x.1 > 0).map(|x| x.0 as u8 as char);
    let color = top.and_then(|c| terrain().get(&c)).map_or(theme::PANEL_2, |t| theme::hex(&t.c[0]));
    (h.finish(), color)
}

#[derive(Default)]
pub(super) struct Thumbs {
    worker: Option<Worker>,
    map: HashMap<String, Thumb>,
    jobs: HashMap<u64, (String, u64)>,
    seq: u64,
    frame: u64,
}

impl Thumbs {
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        let done: Vec<_> = self.worker.iter().flat_map(Worker::poll).collect();
        for (k, img) in done {
            let Some((id, hash)) = self.jobs.remove(&k) else { continue };
            if let Some(t) = self.map.get_mut(&id) {
                t.tex = Some(ctx.load_texture("miniatur", img, egui::TextureOptions::LINEAR));
                (t.hash, t.asked) = (hash, false);
            }
        }
        if self.map.len() > KEEP {
            let limit = self.frame.saturating_sub(2);
            self.map.retain(|_, t| t.seen >= limit || t.asked);
        }
    }

    pub(super) fn get(&mut self, ctx: &egui::Context, id: &str, hash: u64, rows: &[String], want: bool) -> Option<egui::TextureId> {
        let free = self.jobs.len() < IN_FLIGHT;
        let t = self.map.entry(id.to_string()).or_insert(Thumb { hash: 0, tex: None, asked: false, seen: 0 });
        t.seen = self.frame;
        if want && free && !t.asked && (t.tex.is_none() || t.hash != hash) {
            let (w, h) = (rows.first().map_or(0, |r| r.len()), rows.len());
            if w > 0 && h > 0 {
                t.asked = true;
                self.seq += 1;
                self.jobs.insert(self.seq, (id.to_string(), hash));
                let res = (384 / w.max(h)).clamp(4, 16) as u32;
                let clean: Vec<String> = rows.iter().map(|r| r.replace('?', ".")).collect();
                let job = Job { key: self.seq, rows: rows_of(&clean), x: 0, y: 0, w: w as i32, h: h as i32, res };
                self.worker.get_or_insert_with(|| Worker::new(ctx.clone())).request(job);
            }
        }
        t.tex.as_ref().map(TextureHandle::id)
    }
}

pub struct Welt {
    /// Mitte des Ausschnitts (Atlasfelder) und Punkte je Feld
    cam: Vec2,
    zoom: f32,
    need_fit: bool,
    goal: Option<(Vec2, f32)>,
    sel: Sel,
    grab: Option<Grab>,
    /// Wege ziehen statt Karten verschieben
    linking: bool,
    both: bool,
    thumbs: Thumbs,
    /// Fingerabdruck und Farbe je Karte, gültig für `meta_rev`
    meta: HashMap<String, (u64, Color32)>,
    meta_rev: u64,
    search: String,
    /// Textfeld in Arbeit: (Schlüssel, Inhalt)
    text: Option<(String, String)>,
    region_name: String,
    /// Wege- und Nachbarkarten-Fenster
    pub wege: Wege,
}

impl Default for Welt {
    fn default() -> Self {
        Welt {
            cam: Vec2::ZERO,
            zoom: 8.0,
            need_fit: true,
            goal: None,
            sel: Sel::None,
            grab: None,
            linking: false,
            both: true,
            thumbs: Thumbs::default(),
            meta: HashMap::new(),
            meta_rev: u64::MAX,
            search: String::new(),
            text: None,
            region_name: String::new(),
            wege: Wege::default(),
        }
    }
}

fn dashed(points: &[Pos2], stroke: Stroke) -> Vec<Shape> {
    Shape::dashed_line(points, stroke, 7.0, 5.0)
}

/// Richtung, in die ein Weg die Karte verlässt: zur nächsten Kante.
fn outward(a: &Area, x: f64, y: f64) -> Vec2 {
    let (l, r, t, b) = (x, a.w - x, y, a.h - y);
    let m = l.min(r).min(t).min(b);
    if m == l {
        vec2(-1.0, 0.0)
    } else if m == r {
        vec2(1.0, 0.0)
    } else if m == t {
        vec2(0.0, -1.0)
    } else {
        vec2(0.0, 1.0)
    }
}

/// Karte und Feld (Mitte) unter einer Stelle des Atlas.
fn spot(areas: &Coll<Area>, w: Vec2) -> Option<(&str, f64, f64)> {
    let (x, y) = (f64::from(w.x), f64::from(w.y));
    areas.iter().rev().find(|(_, a)| x >= a.x && y >= a.y && x < a.x + a.w && y < a.y + a.h).map(|(id, a)| (id.as_str(), (x - a.x).floor() + 0.5, (y - a.y).floor() + 0.5))
}

impl Welt {
    fn screen(&self, rect: Rect, x: f64, y: f64) -> Pos2 {
        rect.center() + (vec2(x as f32, y as f32) - self.cam) * self.zoom
    }

    fn atlas(&self, rect: Rect, p: Pos2) -> Vec2 {
        (p - rect.center()) / self.zoom + self.cam
    }

    fn zoom_at(&mut self, rect: Rect, at: Pos2, factor: f32) {
        let before = self.atlas(rect, at);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.cam += before - self.atlas(rect, at);
        self.goal = None;
    }

    fn fit(&mut self, rect: Rect, areas: &Coll<Area>) {
        let mut b = Rect::NOTHING;
        for a in areas.values() {
            b.extend_with(pos2(a.x as f32, a.y as f32));
            b.extend_with(pos2((a.x + a.w) as f32, (a.y + a.h) as f32));
        }
        if b.is_positive() {
            let z = ((rect.width() - 120.0) / b.width()).min((rect.height() - 120.0) / b.height()).clamp(MIN_ZOOM, 14.0);
            self.goal = Some((b.center().to_vec2(), z));
        }
    }

    /// Zur Karte fliegen und sie auswählen.
    fn go(&mut self, areas: &Coll<Area>, sid: &str) {
        if let Some(a) = areas.get(sid) {
            let center = vec2((a.x + a.w / 2.0) as f32, (a.y + a.h / 2.0) as f32);
            self.goal = Some((center, self.zoom.clamp(6.0, 14.0)));
            self.sel = Sel::Place(sid.to_string());
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) -> Option<Wish> {
        let gm = s.is_gm();
        let ctx = ui.ctx().clone();
        let areas = areas_of(&s.state, gm);
        if self.meta_rev != s.rev {
            self.meta_rev = s.rev;
            self.meta.clear();
        }
        let mut wish = None;
        let width = (ui.available_width() * 0.3).clamp(280.0, 360.0);
        egui::Panel::right("atlasleiste").resizable(false).show_separator_line(false).exact_size(width).frame(egui::Frame::new()).show(ui, |ui| {
            let r = ui.max_rect();
            let inner = widgets::rail(ui, r);
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("atlasinhalt").max_rect(inner));
            ui.set_clip_rect(inner);
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.vertical_centered(|ui| ui.label(egui::RichText::new("Die Welt").font(head(21.0)).color(theme::BRASS_HI)));
            wish = self.inspector(&mut ui, shell, s, view, &areas, out);
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::VOID)).show(ui, |ui| {
            if let Some(w) = self.board(ui, shell, s, view, &areas, out) {
                wish = Some(w);
            }
        });
        if gm {
            self.wege.show(&ctx, shell, s, out);
        }
        wish
    }

    // ───────────── Fläche ─────────────

    fn board(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, areas: &Coll<Area>, out: &mut Vec<Value>) -> Option<Wish> {
        let gm = s.is_gm();
        let ctx = ui.ctx().clone();
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        let kit = widgets::kit(&ctx);
        p.add(widgets::tile(&kit.table, rect, self.screen(rect, 0.0, 0.0), 700.0, Color32::from_rgb(120, 108, 100)));
        p.add(widgets::inner_shadow(rect, 170.0, Color32::from_black_alpha(190)));
        if areas.is_empty() {
            let text = if gm { "Noch keine Karte. Rechts kannst du eine erzeugen." } else { "Die Spielleitung hat die Welt noch nicht aufgeschlagen." };
            p.text(rect.center(), egui::Align2::CENTER_CENTER, text, body(17.0), theme::INK_2);
            return None;
        }
        if self.need_fit && rect.width() > 200.0 {
            self.need_fit = false;
            self.fit(rect, areas);
            if let Some((c, z)) = self.goal.take() {
                (self.cam, self.zoom) = (c, z);
            }
        }
        if let Some((c, z)) = self.goal {
            let k = if kit.reduced() { 1.0 } else { 1.0 - (-ctx.input(|i| i.stable_dt).min(0.05) * 12.0).exp() };
            self.cam += (c - self.cam) * k;
            self.zoom *= (z / self.zoom).powf(k);
            if (c - self.cam).length() * self.zoom < 0.6 && (z / self.zoom - 1.0).abs() < 0.01 {
                (self.cam, self.zoom, self.goal) = (c, z, None);
            }
            ctx.request_repaint();
        }
        self.thumbs.poll(&ctx);
        if resp.contains_pointer() {
            let (scroll, pinch, pos) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta(), i.pointer.latest_pos()));
            if let Some(at) = pos {
                if (pinch - 1.0).abs() > 0.001 {
                    self.zoom_at(rect, at, pinch);
                } else if scroll.abs() > 0.1 {
                    self.zoom_at(rect, at, (scroll * 0.004).exp());
                }
            }
        }
        let open = self.input(ui, rect, &resp, s, areas, out);
        self.draw(ui, rect, shell, s, view, areas);
        self.controls(&ctx, shell, rect, areas, gm, out);
        open
    }

    fn hit_pin(&self, rect: Rect, s: &Campaign, at: Pos2) -> Option<String> {
        s.world.pins.values().rev().find(|q| self.screen(rect, q.x, q.y).distance(at) < 14.0).map(|q| q.id.clone())
    }

    /// Weg, dessen Start- (false) oder Zielpunkt (true) getroffen ist.
    fn hit_way(&self, rect: Rect, s: &Campaign, areas: &Coll<Area>, at: Pos2) -> Option<(String, bool)> {
        let reach = (self.zoom * 0.7).clamp(7.0, 16.0);
        let near = |sid: &str, x: f64, y: f64| areas.get(sid).is_some_and(|a| self.screen(rect, a.x + x, a.y + y).distance(at) < reach);
        let start = s.world.exits.values().rev().find(|e| near(&e.from, e.x, e.y)).map(|e| (e.id.clone(), false));
        start.or_else(|| s.world.exits.values().rev().find(|e| near(&e.to, e.tx, e.ty)).map(|e| (e.id.clone(), true)))
    }

    fn input(&mut self, ui: &mut Ui, rect: Rect, resp: &egui::Response, s: &Session, areas: &Coll<Area>, out: &mut Vec<Value>) -> Option<Wish> {
        let gm = s.is_gm();
        let state = &s.state;
        let at = resp.interact_pointer_pos().or_else(|| resp.hover_pos());
        if resp.drag_started() {
            // Beim Erkennen des Ziehens ist der Zeiger schon gewandert: vom Druckpunkt ausgehen.
            let origin = ui.input(|i| i.pointer.press_origin()).or(at)?;
            let middle = ui.input(|i| i.pointer.middle_down() || i.pointer.secondary_down());
            let world = self.atlas(rect, origin);
            self.goal = None;
            let under = spot(areas, world);
            self.grab = Some(if middle || !gm {
                Grab::Pan
            } else if let Some(id) = self.hit_pin(rect, state, origin) {
                Grab::Pin { id, off: Vec2::ZERO }
            } else if let Some((exit, _)) = self.hit_way(rect, state, areas, origin) {
                Grab::Retarget { exit }
            } else if let Some((from, x, y)) = under.filter(|_| self.linking) {
                Grab::Link { from: from.to_string(), x, y }
            } else if let Some((id, ..)) = under {
                self.sel = Sel::Place(id.to_string());
                Grab::Place { id: id.to_string(), off: Vec2::ZERO }
            } else {
                Grab::Pan
            });
        }
        if resp.dragged() {
            let delta = resp.drag_delta() / self.zoom;
            match &mut self.grab {
                Some(Grab::Pan) => self.cam -= delta,
                Some(Grab::Place { off, .. } | Grab::Pin { off, .. }) => *off += delta,
                _ => {}
            }
        }
        if resp.drag_stopped() {
            let end = at.map(|p| self.atlas(rect, p));
            match self.grab.take() {
                Some(Grab::Place { id, off }) if off.length() * self.zoom > 3.0 => {
                    if let Some(a) = areas.get(&id) {
                        let mut moved = areas.clone();
                        moved[&id] = Area { x: (a.x + f64::from(off.x)).round(), y: (a.y + f64::from(off.y)).round(), ..*a };
                        out.push(set_places(places_with(state, &moved)));
                    }
                }
                Some(Grab::Pin { id, off }) => {
                    if let Some(q) = state.world.pins.get(&id) {
                        out.push(json!({ "type": "merge", "path": ["world", "pins", id], "value": { "x": q.x + f64::from(off.x), "y": q.y + f64::from(off.y) } }));
                        self.sel = Sel::Pin(id);
                    }
                }
                Some(Grab::Link { from, x, y }) => {
                    if let Some((to, tx, ty)) = end.and_then(|w| spot(areas, w)).filter(|t| t.0 != from) {
                        let id = uid("w", 10);
                        let e = Exit { id: id.clone(), from: from.clone(), x, y, to: to.to_string(), tx, ty, ..Exit::default() };
                        out.push(json!({ "type": "set", "path": ["world", "exits", id], "value": e }));
                        if self.both {
                            let back = uid("w", 10);
                            let e = Exit { id: back.clone(), from: to.to_string(), x: tx, y: ty, to: from, tx: x, ty: y, ..Exit::default() };
                            out.push(json!({ "type": "set", "path": ["world", "exits", back], "value": e }));
                        }
                        self.sel = Sel::Way(id);
                    }
                }
                Some(Grab::Retarget { exit }) => {
                    if let Some((to, tx, ty)) = end.and_then(|w| spot(areas, w)) {
                        out.push(json!({ "type": "merge", "path": ["world", "exits", exit], "value": { "to": to, "tx": tx, "ty": ty } }));
                        self.sel = Sel::Way(exit);
                    }
                }
                _ => {}
            }
        }
        if resp.double_clicked() {
            if let Some((id, ..)) = at.and_then(|p| spot(areas, self.atlas(rect, p))) {
                if gm || id == state.scene {
                    return Some(Wish::Open(id.to_string()));
                }
            }
        } else if resp.clicked() {
            if let Some(p) = at {
                self.sel = if let Some(id) = self.hit_pin(rect, state, p) {
                    Sel::Pin(id)
                } else if let Some((id, _)) = self.hit_way(rect, state, areas, p) {
                    Sel::Way(id)
                } else if let Some((id, ..)) = spot(areas, self.atlas(rect, p)) {
                    Sel::Place(id.to_string())
                } else {
                    Sel::None
                };
            }
        }
        None
    }

    /// Lage einer Karte samt laufendem Ziehen.
    fn lifted(&self, id: &str, a: Area) -> Area {
        match &self.grab {
            Some(Grab::Place { id: g, off }) if g == id => Area { x: a.x + f64::from(off.x), y: a.y + f64::from(off.y), ..a },
            _ => a,
        }
    }

    fn draw(&mut self, ui: &mut Ui, rect: Rect, shell: &mut Shell, s: &Session, view: &str, areas: &Coll<Area>) {
        let gm = s.is_gm();
        let state = &s.state;
        let ctx = ui.ctx().clone();
        let p = ui.painter_at(rect);
        let kit = widgets::kit(&ctx);
        let z = self.zoom;
        let cam = self.cam;
        let bounds = |a: Area| Rect::from_min_size(rect.center() + (vec2(a.x as f32, a.y as f32) - cam) * z, vec2(a.w as f32, a.h as f32) * z);
        self.draw_regions(&p, rect, state, areas);
        let mut props = 0;
        for (id, a) in areas {
            let a = self.lifted(id, *a);
            let r = bounds(a);
            if !r.expand(24.0).intersects(rect) {
                continue;
            }
            let Some(card) = card_of(state, gm, id, a) else { continue };
            let (hash, color) = *self.meta.entry(id.clone()).or_insert_with(|| digest(card.rows));
            if r.width() < 5.0 {
                p.rect_filled(r.expand(1.0), 0, color);
                continue;
            }
            let lifted = matches!(&self.grab, Some(Grab::Place { id: g, .. }) if g == card.id);
            if r.width() > 40.0 {
                let depth = if lifted { 26.0 } else { 10.0 };
                p.add(egui::epaint::Shadow { offset: [0, depth as i8], blur: depth as u8 * 2, spread: 3, color: Color32::from_black_alpha(190) }.as_shape(r, 0));
            }
            p.rect_filled(r, 0, theme::VOID);
            let tex = self.thumbs.get(&ctx, card.id, hash, card.rows, r.width() >= 32.0);
            if !card.art.is_empty() {
                let bg = state.scenes.get(card.id).map(|sc| &sc.bg).filter(|b| b.w > 0.0 && b.h > 0.0);
                let at = bg.map_or(r, |b| Rect::from_min_size(r.min + vec2(b.x as f32, b.y as f32) * z, vec2(b.w as f32, b.h as f32) * z));
                shell.art.picture(&p.with_clip_rect(r.intersect(rect)), card.art, at);
            }
            match tex {
                Some(t) => {
                    p.image(t, r, widgets::unit(), Color32::WHITE);
                }
                None if card.art.is_empty() => {
                    p.rect_filled(r, 0, color);
                }
                None => {}
            }
            let tokens = state.scenes.get(card.id).map(|sc| &sc.tokens);
            if let Some(tokens) = tokens.filter(|_| z >= PROP_ZOOM) {
                for t in tokens.values().filter(|t| t.layer == "prop") {
                    let c = r.min + vec2(t.x as f32, t.y as f32) * z;
                    if props < PROP_LIMIT && rect.expand(z * t.size as f32).contains(c) {
                        props += 1;
                        let alpha = if t.hidden { 120 } else { 255 };
                        shell.art.draw_prop(&p, &t.art, &t.color, c, t.size as f32 * z, t.rot as f32, t.flip, Color32::from_white_alpha(alpha));
                    }
                }
            }
            if let Some(tokens) = tokens.filter(|_| r.width() > 26.0) {
                for t in tokens.values().filter(|t| state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")) {
                    let c = r.min + vec2(t.x as f32, t.y as f32) * z;
                    widgets::gem(ui, c, (z * 0.55).clamp(3.5, 9.0), theme::hex(&t.color), 0.7);
                }
            }
            let here = card.id == state.scene;
            let selected = self.sel == Sel::Place(card.id.to_string());
            let line = if selected {
                Stroke::new(3.0, theme::BRASS_HI)
            } else if here {
                Stroke::new(2.5, theme::MOSS)
            } else if gm && card.id == view {
                Stroke::new(2.0, theme::BRASS)
            } else {
                Stroke::new(1.0, theme::LINE_2)
            };
            p.rect_stroke(r.expand(line.width * 0.5), 0, line, egui::StrokeKind::Middle);
            if selected {
                kit.shine(&p, r.center(), r.size() * 0.7, Color32::from_rgb(255, 205, 120), 0.14);
            }
            if r.width() >= 46.0 {
                let font = head((z * 2.2).clamp(12.0, 20.0));
                let mut job = egui::text::LayoutJob::simple_singleline(card.name.to_string(), font, if here { theme::MOSS } else { theme::INK });
                job.wrap = egui::text::TextWrapping::truncate_at_width(r.width().max(90.0));
                let g = p.layout_job(job);
                let at = pos2(r.center().x - g.size().x / 2.0, r.top() - g.size().y - 5.0);
                p.rect_filled(Rect::from_min_size(at, g.size()).expand2(vec2(7.0, 1.0)), 3, Color32::from_black_alpha(200));
                p.galley(at, g, theme::INK);
            }
            if here {
                let c = r.left_top();
                p.circle(c, 12.0, Color32::from_black_alpha(220), Stroke::new(1.5, theme::MOSS));
                shell.art.paint(&p, "meeple", Rect::from_center_size(c, Vec2::splat(17.0)), theme::MOSS);
            }
        }
        self.draw_ways(&p, rect, state, areas);
        if gm {
            for q in state.world.pins.values() {
                let off = match &self.grab {
                    Some(Grab::Pin { id, off }) if *id == q.id => *off,
                    _ => Vec2::ZERO,
                };
                let c = self.screen(rect, q.x + f64::from(off.x), q.y + f64::from(off.y));
                if !rect.expand(200.0).contains(c) {
                    continue;
                }
                if z >= 2.5 {
                    let g = p.layout(q.text.lines().next().unwrap_or("Notiz").to_string(), body(13.0), theme::PARCH_INK, 160.0);
                    let paper = Rect::from_min_size(c + vec2(8.0, -9.0), g.size() + vec2(12.0, 6.0));
                    p.add(egui::epaint::Shadow { offset: [0, 4], blur: 10, spread: 0, color: Color32::from_black_alpha(150) }.as_shape(paper, 2));
                    p.rect_filled(paper, 2, theme::PARCH);
                    p.galley(paper.min + vec2(6.0, 3.0), g, theme::PARCH_INK);
                }
                let ring = if self.sel == Sel::Pin(q.id.clone()) { theme::BRASS_HI } else { theme::EMBER };
                p.circle(c, 7.0, theme::EMBER, Stroke::new(2.0, ring));
            }
        }
    }

    fn draw_regions(&self, p: &egui::Painter, rect: Rect, state: &Campaign, areas: &Coll<Area>) {
        for reg in state.world.regions.values() {
            let mut b = Rect::NOTHING;
            for (id, place) in &state.world.places {
                if place.region != reg.id {
                    continue;
                }
                if let Some(a) = areas.get(id) {
                    let a = self.lifted(id, *a);
                    b.extend_with(self.screen(rect, a.x, a.y));
                    b.extend_with(self.screen(rect, a.x + a.w, a.y + a.h));
                }
            }
            let b = b.expand((self.zoom * 3.0).clamp(10.0, 44.0));
            if !b.is_positive() || !b.expand(30.0).intersects(rect) {
                continue;
            }
            let color = theme::hex(&reg.color);
            p.rect(b, 16, color.gamma_multiply(0.11), Stroke::new(2.0, color.gamma_multiply(0.75)), egui::StrokeKind::Inside);
            p.text(b.left_top() + vec2(14.0, -4.0), egui::Align2::LEFT_BOTTOM, &reg.name, head((self.zoom * 2.6).clamp(14.0, 27.0)), color);
        }
    }

    fn draw_ways(&self, p: &egui::Painter, rect: Rect, state: &Campaign, areas: &Coll<Area>) {
        let pos = |sid: &str, x: f64, y: f64| {
            let a = self.lifted(sid, *areas.get(sid)?);
            Some((self.screen(rect, a.x + x, a.y + y), outward(&a, x, y)))
        };
        let dot = (self.zoom * 0.45).clamp(2.5, 9.0);
        for e in state.world.exits.values() {
            let Some((a, da)) = pos(&e.from, e.x, e.y) else { continue };
            let selected = self.sel == Sel::Way(e.id.clone()) || matches!(&self.sel, Sel::Place(s) if *s == e.from);
            let color = if selected { theme::BRASS_HI } else { theme::BRASS };
            let target = pos(&e.to, e.tx, e.ty);
            let Some((b, db)) = target else {
                if rect.expand(20.0).contains(a) {
                    p.circle(a, dot, theme::VOID, Stroke::new(1.5, theme::INK_2));
                    let tip = a + da * (dot + 14.0);
                    p.line_segment([a + da * dot, tip], Stroke::new(1.5, theme::INK_2));
                    p.text(tip + da * 7.0, egui::Align2::CENTER_CENTER, "?", bold(14.0), theme::INK_2);
                }
                continue;
            };
            let reach = (a.distance(b) * 0.42).min(self.zoom * 22.0);
            let points = [a, a + da * reach, b + db * reach, b];
            let mut hull = Rect::NOTHING;
            points.iter().for_each(|q| hull.extend_with(*q));
            if !hull.expand(10.0).intersects(rect) {
                continue;
            }
            let width = if selected { 3.5 } else { 2.2 };
            let curve = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::new(width, color));
            if e.hidden {
                let line = curve.flatten(Some(1.0));
                p.extend(dashed(&line, Stroke::new(width, color.gamma_multiply(0.7))));
            } else {
                let under = CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::new(width + 3.0, Color32::from_black_alpha(170)));
                p.add(under);
                p.add(curve);
            }
            // Pfeil am Ziel: er zeigt in die Karte hinein
            let into = -db;
            let side = vec2(-into.y, into.x);
            let size = (self.zoom * 0.7).clamp(6.0, 12.0);
            p.add(Shape::convex_polygon(vec![b + into * size * 0.4, b - into * size + side * size * 0.7, b - into * size - side * size * 0.7], color, Stroke::NONE));
            p.circle(a, dot, color, Stroke::new(1.5, Color32::from_black_alpha(200)));
            if self.sel == Sel::Way(e.id.clone()) && self.zoom >= 3.0 {
                let mid = curve_mid(points);
                let g = p.layout_no_wrap(way_label(state, e), bold(12.5), theme::INK);
                let at = mid - g.size() / 2.0;
                p.rect_filled(Rect::from_min_size(at, g.size()).expand2(vec2(6.0, 2.0)), 3, Color32::from_black_alpha(220));
                p.galley(at, g, theme::INK);
            }
        }
        // Gummiband beim Ziehen
        let from = match &self.grab {
            Some(Grab::Link { from, x, y }) => pos(from, *x, *y),
            Some(Grab::Retarget { exit }) => state.world.exits.get(exit).and_then(|e| pos(&e.from, e.x, e.y)),
            _ => None,
        };
        if let (Some((a, _)), Some(to)) = (from, p.ctx().input(|i| i.pointer.latest_pos())) {
            p.extend(dashed(&[a, to], Stroke::new(3.0, theme::BRASS_HI)));
            p.circle_filled(a, dot + 1.0, theme::BRASS_HI);
            p.circle_stroke(to, dot + 2.0, Stroke::new(2.0, theme::BRASS_HI));
        }
    }

    fn controls(&mut self, ctx: &egui::Context, shell: &mut Shell, rect: Rect, areas: &Coll<Area>, gm: bool, out: &mut Vec<Value>) {
        if gm {
            egui::Area::new(Id::unique("atlaswerkzeug")).order(egui::Order::Middle).fixed_pos(rect.left_top() + vec2(10.0, 10.0)).show(ctx, |ui| {
                widgets::frame(ui, 11, |ui| {
                    ui.horizontal(|ui| {
                        if btn("Anordnen").icon("expand").ghost().small().on(!self.linking).tip("Karten verschieben").show(ui, &mut shell.art).clicked() {
                            self.linking = false;
                        }
                        if btn("Wege ziehen").icon("exit-door").ghost().small().on(self.linking).tip("Von einem Feld zum Feld einer anderen Karte ziehen").show(ui, &mut shell.art).clicked() {
                            self.linking = true;
                        }
                        if self.linking {
                            widgets::toggle(ui, &mut self.both, "mit Rückweg");
                        }
                        if btn("Notiz").icon("notebook").ghost().small().tip("Zettel in die Mitte legen").show(ui, &mut shell.art).clicked() {
                            let id = uid("n", 10);
                            out.push(json!({ "type": "set", "path": ["world", "pins", id], "value": { "x": self.cam.x, "y": self.cam.y, "text": "Neue Notiz" } }));
                            self.sel = Sel::Pin(id);
                        }
                    });
                });
            });
        }
        egui::Area::new(Id::unique("atlaszoom")).order(egui::Order::Middle).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(rect.left_bottom() + vec2(10.0, -10.0)).show(ctx, |ui| {
            widgets::frame(ui, 11, |ui| {
                ui.horizontal(|ui| {
                    if btn("").icon("expand").ghost().small().tip("Ganze Welt zeigen").show(ui, &mut shell.art).clicked() {
                        self.fit(rect, areas);
                    }
                    if btn(" + ").ghost().small().tip("Vergrößern").show(ui, &mut shell.art).clicked() {
                        self.zoom_at(rect, rect.center(), 1.3);
                    }
                    if btn(" − ").ghost().small().tip("Verkleinern").show(ui, &mut shell.art).clicked() {
                        self.zoom_at(rect, rect.center(), 1.0 / 1.3);
                    }
                });
            });
        });
    }

    // ───────────── Leiste ─────────────

    /// Treffer der Suche: (Zeile, Karte, Auswahl).
    fn hits(&self, state: &Campaign, gm: bool, areas: &Coll<Area>) -> Vec<(String, Option<String>, Sel, Vec2)> {
        let q = self.search.trim().to_lowercase();
        let found = |t: &str| t.to_lowercase().contains(&q);
        let center = |a: &Area| vec2((a.x + a.w / 2.0) as f32, (a.y + a.h / 2.0) as f32);
        let mut out = Vec::new();
        for (id, a) in areas {
            let Some(card) = card_of(state, gm, id, *a) else { continue };
            let place = state.world.places.get(id);
            let region = place.and_then(|p| state.world.regions.get(&p.region)).map_or("", |r| r.name.as_str());
            let figure = state.scenes.get(id).filter(|_| gm).and_then(|sc| sc.tokens.values().find(|t| !t.name.is_empty() && found(&t.name)));
            let note = place.map_or("", |p| p.note.as_str());
            let line = if found(card.name) {
                card.name.to_string()
            } else if let Some(t) = figure {
                format!("{}: {}", card.name, t.name)
            } else if found(region) || found(note) {
                format!("{} ({})", card.name, if found(region) { region } else { "Notiz" })
            } else {
                continue;
            };
            out.push((line, Some(id.clone()), Sel::Place(id.clone()), center(a)));
        }
        for e in state.world.exits.values().filter(|e| found(&e.name)) {
            if let Some(a) = areas.get(&e.from) {
                out.push((format!("Weg: {}", way_label(state, e)), None, Sel::Way(e.id.clone()), center(a)));
            }
        }
        for n in state.world.pins.values().filter(|n| found(&n.text)) {
            out.push((format!("Notiz: {}", n.text.lines().next().unwrap_or("")), None, Sel::Pin(n.id.clone()), vec2(n.x as f32, n.y as f32)));
        }
        out
    }

    /// Textfeld, das erst beim Verlassen speichert; Some = neuer Inhalt.
    fn edit(&mut self, ui: &mut Ui, key: String, current: &str, lines: usize, hint: &str) -> Option<String> {
        let mut text = match &self.text {
            Some((k, t)) if *k == key => t.clone(),
            _ => current.to_string(),
        };
        let id = Id::unique(("atlastext", &key));
        let edit = if lines > 1 { egui::TextEdit::multiline(&mut text).desired_rows(lines).hint_text(hint.to_owned()).desired_width(f32::INFINITY) } else { widgets::input(&mut text, hint) };
        let resp = widgets::field(ui, edit.id(id).char_limit(if lines > 1 { 1000 } else { 100 }));
        if resp.changed() || resp.has_focus() {
            self.text = Some((key, text.clone()));
        }
        if !resp.lost_focus() {
            return None;
        }
        self.text = None;
        (text != current).then_some(text)
    }

    fn inspector(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, areas: &Coll<Area>, out: &mut Vec<Value>) -> Option<Wish> {
        let gm = s.is_gm();
        let state = &s.state;
        let mut wish = None;
        widgets::field(ui, widgets::input(&mut self.search, "Suchen: Ort, Figur, Weg, Notiz …"));
        egui::ScrollArea::vertical().id_salt("atlasliste").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(4).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !self.search.trim().is_empty() {
                    let hits = self.hits(state, gm, areas);
                    if hits.is_empty() {
                        widgets::hint(ui, "Nichts gefunden.");
                    }
                    for (i, (line, sid, sel, center)) in hits.iter().take(30).enumerate() {
                        widgets::card(ui, ("treffer", i), theme::BRASS, self.sel == *sel, |ui| {
                            let label = egui::Label::new(egui::RichText::new(line).font(bold(14.0))).truncate().sense(Sense::click());
                            if ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                match sid {
                                    Some(id) => self.go(areas, id),
                                    None => {
                                        self.goal = Some((*center, self.zoom.clamp(5.0, 14.0)));
                                        self.sel = sel.clone();
                                    }
                                }
                            }
                        });
                    }
                    widgets::divider(ui);
                }
                match self.sel.clone() {
                    Sel::Place(id) if areas.contains_key(&id) => wish = self.place_panel(ui, shell, s, &id, areas, out),
                    Sel::Way(id) if state.world.exits.contains_key(&id) => self.way_panel(ui, shell, s, &id, areas, out),
                    Sel::Pin(id) if gm && state.world.pins.contains_key(&id) => {
                        widgets::section(ui, "Notiz");
                        if let Some(text) = self.edit(ui, format!("zettel-{id}"), &state.world.pins[&id].text, 6, "Was ist hier?") {
                            out.push(json!({ "type": "set", "path": ["world", "pins", id, "text"], "value": text }));
                        }
                        if btn("Zettel entfernen").icon("cross-mark").small().danger().show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "del", "path": ["world", "pins", id] }));
                            self.sel = Sel::None;
                        }
                    }
                    _ => wish = self.overview(ui, shell, s, view, areas, out),
                }
            });
        });
        wish
    }

    fn overview(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, areas: &Coll<Area>, out: &mut Vec<Value>) -> Option<Wish> {
        let state = &s.state;
        let mut wish = None;
        let ways = state.world.exits.len();
        let count = if areas.len() == 1 { "1 Ort".to_string() } else { format!("{} Orte", areas.len()) };
        widgets::hint(ui, format!("{count} · {ways} {}", if ways == 1 { "Weg" } else { "Wege" }));
        if !s.is_gm() {
            widgets::hint(ui, "Hier liegen die Orte, die ihr besucht habt. Ziehen schiebt, das Mausrad vergrößert.");
            if areas.contains_key(&state.scene) && btn("Wo sind wir?").icon("meeple").wide().show(ui, &mut shell.art).clicked() {
                self.go(areas, &state.scene);
            }
            return None;
        }
        if btn("Neue Karte").icon("treasure-map").primary().wide().show(ui, &mut shell.art).clicked() {
            wish = Some(Wish::NewMap);
        }
        let current = if areas.contains_key(view) { view } else { state.scene.as_str() };
        if btn("Wo ist die Gruppe?").icon("meeple").wide().show(ui, &mut shell.art).clicked() {
            self.go(areas, &state.scene);
        }
        if current != state.scene && btn("Zur angeschauten Karte").icon("eyeball").wide().show(ui, &mut shell.art).clicked() {
            self.go(areas, current);
        }
        let mut show = state.world.show;
        if widgets::toggle(ui, &mut show, "Spieler dürfen Besuchtes sehen") {
            out.push(json!({ "type": "set", "path": ["world", "show"], "value": show }));
        }
        widgets::divider(ui);
        widgets::section(ui, "Regionen");
        for (id, reg) in &state.world.regions {
            widgets::card(ui, id, theme::hex(&reg.color), false, |ui| {
                ui.horizontal(|ui| {
                    ui.set_width(ui.available_width());
                    let n = state.world.places.values().filter(|p| p.region == *id).count();
                    ui.add(egui::Label::new(egui::RichText::new(format!("{} ({n})", reg.name)).font(bold(14.0))).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn("").icon("cross-mark").ghost().small().tip("Region auflösen").show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "del", "path": ["world", "regions", id] }));
                        }
                    });
                });
            });
        }
        ui.horizontal(|ui| {
            widgets::field(ui, widgets::input(&mut self.region_name, "Neue Region").char_limit(100).desired_width(ui.available_width() - 56.0));
            if btn("+").small().enabled(!self.region_name.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                let id = uid("r", 8);
                let color = REGION_COLORS[state.world.regions.len() % REGION_COLORS.len()];
                out.push(json!({ "type": "set", "path": ["world", "regions", id], "value": { "name": self.region_name.trim(), "color": color } }));
                self.region_name.clear();
            }
        });
        widgets::divider(ui);
        widgets::hint(ui, "Karte anklicken: Angaben und Nachbarkarten. Ziehen verschiebt sie. Punkte eines Weges lassen sich auf ein anderes Ziel ziehen. Doppelklick öffnet die Karte.");
        wish
    }

    fn place_panel(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, id: &str, areas: &Coll<Area>, out: &mut Vec<Value>) -> Option<Wish> {
        let gm = s.is_gm();
        let state = &s.state;
        let card = card_of(state, gm, id, *areas.get(id)?)?;
        let here = id == state.scene;
        let mut wish = None;
        widgets::section(ui, card.name);
        let note = if here { " · hier ist die Gruppe" } else if state.world.visited.get(id) == Some(&true) { " · besucht" } else { "" };
        widgets::hint(ui, format!("{} × {}{note}", card.area.w, card.area.h));
        let ways: Vec<&Exit> = state.world.exits_of(id).collect();
        if gm {
            ui.horizontal_wrapped(|ui| {
                if btn("Öffnen").icon("open-book").small().primary().show(ui, &mut shell.art).clicked() {
                    wish = Some(Wish::Open(id.to_string()));
                }
                if !here && btn("Für alle zeigen").icon("eyeball").small().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "scene.activate", "id": id }));
                }
            });
            widgets::label(ui, "Name");
            if let Some(name) = self.edit(ui, format!("name-{id}"), card.name, 1, "Name").filter(|n| !n.trim().is_empty()) {
                out.push(json!({ "type": "set", "path": ["scenes", id, "name"], "value": name.trim() }));
            }
            let place = state.world.places.get(id);
            widgets::label(ui, "Notiz (nur für dich)");
            if let Some(text) = self.edit(ui, format!("notiz-{id}"), place.map_or("", |p| &p.note), 3, "Was wartet hier?") {
                let mut all = places_with(state, areas);
                all[id]["note"] = json!(text);
                out.push(set_places(all));
            }
            widgets::label(ui, "Region");
            let region = place.map_or("", |p| p.region.as_str());
            let name = state.world.regions.get(region).map_or("Keine", |r| r.name.as_str());
            widgets::combo(ui, "atlasregion", ui.available_width(), name, |ui| {
                for (rid, label) in std::iter::once(("", "Keine")).chain(state.world.regions.values().map(|r| (r.id.as_str(), r.name.as_str()))) {
                    if ui.selectable_label(rid == region, label).clicked() && rid != region {
                        let mut all = places_with(state, areas);
                        all[id]["region"] = json!(rid);
                        out.push(set_places(all));
                    }
                }
            });
        } else if here && btn("Zur Karte").icon("treasure-map").small().primary().show(ui, &mut shell.art).clicked() {
            wish = Some(Wish::Open(id.to_string()));
        }
        widgets::section(ui, "Wege");
        if ways.is_empty() {
            widgets::hint(ui, "Von hier führt noch kein Weg weg.");
        }
        for e in ways {
            widgets::card(ui, &e.id, theme::BRASS, false, |ui| {
                ui.horizontal(|ui| {
                    ui.set_width(ui.available_width());
                    let text = format!("{}{}", way_label(state, e), if e.hidden { " (versteckt)" } else { "" });
                    let label = egui::Label::new(egui::RichText::new(text).font(bold(14.0))).truncate().sense(Sense::click());
                    ui.scope(|ui| {
                        ui.set_max_width((ui.available_width() - 40.0).max(60.0));
                        if ui.add(label).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.sel = Sel::Way(e.id.clone());
                        }
                    });
                    if areas.contains_key(&e.to) && btn("").icon("return-arrow").ghost().small().tip("Zum Ziel").show(ui, &mut shell.art).clicked() {
                        self.go(areas, &e.to);
                    }
                });
            });
        }
        if gm {
            if let Some(sc) = state.scenes.get(id) {
                if btn("Weg anlegen").icon("exit-door").small().show(ui, &mut shell.art).clicked() {
                    let (x, y) = pnp_core::world::edge_spot(sc, Edge::East);
                    self.wege.edit(state, id, "", x, y);
                }
                widgets::section(ui, "Neue Nachbarkarte");
                ui.horizontal_wrapped(|ui| {
                    for edge in Edge::ALL {
                        if btn(edge.name()).small().show(ui, &mut shell.art).clicked() {
                            self.wege.neighbor(id, edge);
                        }
                    }
                });
            }
        }
        wish
    }

    fn way_panel(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, id: &str, areas: &Coll<Area>, out: &mut Vec<Value>) {
        let gm = s.is_gm();
        let state = &s.state;
        let e = &state.world.exits[id];
        widgets::section(ui, "Weg");
        widgets::hint(ui, way_label(state, e));
        let from = target_name(state, &e.from).unwrap_or_else(|| "Unbekannt".into());
        widgets::hint(ui, format!("Beginnt in: {from}"));
        ui.horizontal_wrapped(|ui| {
            for (label, sid) in [("Zum Start", &e.from), ("Zum Ziel", &e.to)] {
                if areas.contains_key(sid) && btn(label).small().show(ui, &mut shell.art).clicked() {
                    let sel = self.sel.clone();
                    self.go(areas, sid);
                    self.sel = sel;
                }
            }
        });
        if gm {
            if !e.to.is_empty() && btn("Gruppe hindurchreisen").icon("meeple").primary().wide().show(ui, &mut shell.art).clicked() {
                out.push(json!({ "type": "exit.use", "exit": id }));
            }
            ui.horizontal_wrapped(|ui| {
                if btn("Bearbeiten").icon("pencil").small().show(ui, &mut shell.art).clicked() {
                    self.wege.edit(state, &e.from, id, e.x, e.y);
                }
                if btn("Entfernen").icon("cross-mark").small().danger().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "del", "path": ["world", "exits", id] }));
                    self.sel = Sel::None;
                }
            });
        } else if e.open && e.from == state.scene && btn("Hindurchgehen").icon("meeple").primary().wide().show(ui, &mut shell.art).clicked() {
            out.push(json!({ "type": "exit.use", "exit": id }));
        }
    }
}

fn curve_mid(p: [Pos2; 4]) -> Pos2 {
    pos2((p[0].x + 3.0 * p[1].x + 3.0 * p[2].x + p[3].x) / 8.0, (p[0].y + 3.0 * p[1].y + 3.0 * p[2].y + p[3].y) / 8.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feld_unter_dem_zeiger_und_wegrichtung() {
        let a = Area { x: 10.0, y: 0.0, w: 20.0, h: 10.0 };
        let areas: Coll<Area> = [("a".to_string(), a)].into_iter().collect();
        assert_eq!(spot(&areas, vec2(29.9, 4.2)), Some(("a", 19.5, 4.5)));
        assert_eq!(spot(&areas, vec2(30.1, 4.2)), None);
        assert_eq!(outward(&a, 19.5, 5.0), vec2(1.0, 0.0));
        assert_eq!(outward(&a, 9.0, 0.5), vec2(0.0, -1.0));
    }

    #[test]
    fn gespeicherte_plaetze_behalten_notiz_und_region() {
        let mut c = pnp_core::state::new_campaign("x", None);
        let sid = c.scene.clone();
        c.world.places.insert(sid.clone(), pnp_core::world::Place { note: "n".into(), region: "r".into(), ..Default::default() });
        let all = places_with(&c, &layout(&c));
        assert_eq!((all[&sid]["note"].as_str(), all[&sid]["region"].as_str()), (Some("n"), Some("r")));
    }
}
