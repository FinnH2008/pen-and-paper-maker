//! Fenster rund um die Wege: anlegen und bearbeiten (Ziel auf der Zielkarte anklicken), neue Nachbarkarte an einer
//! Kante erzeugen und der Hinweis auf der Karte, wenn eine Figur an einem Weg steht.
use super::welt::{places_with, set_places, Thumbs};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::map::exits::way_label;
use crate::session::Session;
use crate::theme;
use egui::{vec2, Align2, Color32, Id, Rect, Sense, Stroke, Ui, Vec2};
use pnp_core::mapgen::{generate_map, generators, GeneratedMap, Options};
use pnp_core::util::uid;
use pnp_core::world::{at_exit, beside, edge_spot, layout, Edge, Exit};
use pnp_core::{Campaign, Scene, Token};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const SIZES: [(&str, usize, usize); 4] = [("Klein", 24, 18), ("Mittel", 36, 26), ("Groß", 52, 38), ("Riesig", 72, 56)];

/// Weg im Fenster.
struct Way {
    exit: Exit,
    new: bool,
    back: bool,
}

struct Neighbor {
    from: String,
    edge: Edge,
    kind: usize,
    theme: usize,
    size: usize,
    seed: u32,
    name: String,
    fog: bool,
    map: Option<(u64, GeneratedMap)>,
}

#[derive(Default)]
pub struct Wege {
    way: Option<Way>,
    near: Option<Neighbor>,
    thumbs: Thumbs,
    hash: u64,
}

fn set_exit(e: &Exit) -> Value {
    json!({ "type": "set", "path": ["world", "exits", e.id], "value": e })
}

/// Vorschau einer Karte; ein Klick liefert das Feld darunter.
#[allow(clippy::too_many_arguments)]
fn preview(ui: &mut Ui, thumbs: &mut Thumbs, key: &str, hash: u64, rows: &[String], size: Vec2, mark: Option<(f64, f64)>) -> Option<(f64, f64)> {
    let (area, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(area);
    p.rect_filled(area, 0, theme::VOID);
    let (w, h) = (rows.first().map_or(1, |r| r.len()).max(1), rows.len().max(1));
    let s = (area.width() / w as f32).min(area.height() / h as f32);
    let map = Rect::from_center_size(area.center(), vec2(w as f32, h as f32) * s);
    match thumbs.get(ui.ctx(), key, hash, rows, true) {
        Some(t) => {
            p.image(t, map, widgets::unit(), Color32::WHITE);
        }
        None => {
            p.text(area.center(), Align2::CENTER_CENTER, "Karte wird gemalt …", theme::body(14.0), theme::INK_2);
        }
    }
    if let Some((x, y)) = mark {
        let c = map.min + vec2(x as f32, y as f32) * s;
        p.circle(c, 8.0, Color32::from_black_alpha(160), Stroke::new(2.5, theme::BRASS_HI));
        p.circle_filled(c, 2.5, theme::BRASS_HI);
    }
    p.rect_stroke(map, 0, Stroke::new(1.0, theme::LINE_2), egui::StrokeKind::Outside);
    let at = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    let pos = at.clicked().then(|| at.interact_pointer_pos()).flatten().filter(|p| map.contains(*p))?;
    let cell = |v: f32| f64::from((v / s).floor()) + 0.5;
    Some((cell(pos.x - map.min.x), cell(pos.y - map.min.y)))
}

impl Wege {
    pub fn busy(&self) -> bool {
        self.way.is_some() || self.near.is_some()
    }

    /// Weg `id` bearbeiten; leer = neuer Weg ab Feld (x, y).
    pub fn edit(&mut self, state: &Campaign, from: &str, id: &str, x: f64, y: f64) {
        let way = match state.world.exits.get(id) {
            Some(e) => Way { exit: e.clone(), new: false, back: false },
            None => Way { exit: Exit { id: uid("w", 10), from: from.to_string(), x, y, ..Exit::default() }, new: true, back: true },
        };
        self.way = Some(way);
        self.near = None;
    }

    pub fn neighbor(&mut self, from: &str, edge: Edge) {
        let seed = (pnp_core::util::random() * 1e6) as u32;
        self.near = Some(Neighbor { from: from.to_string(), edge, kind: 0, theme: 0, size: 1, seed, name: String::new(), fog: false, map: None });
        self.way = None;
    }

    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        self.thumbs.poll(ctx);
        self.way_window(ctx, shell, s, out);
        self.neighbor_window(ctx, shell, s, out);
    }

    fn way_window(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let Some(way) = &mut self.way else { return };
        let thumbs = &mut self.thumbs;
        let state = &s.state;
        let mut done = false;
        let screen = ctx.content_rect().size();
        let title = if way.new { "Neuer Weg" } else { "Weg bearbeiten" };
        let open = widgets::window(ctx, "weg", (screen.x - 100.0).min(720.0), title, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    widgets::label(ui, "Name (sehen alle)");
                    widgets::field(ui, widgets::input(&mut way.exit.name, "z. B. Waldpfad").char_limit(100).desired_width(250.0));
                    widgets::label(ui, "Führt nach");
                    let name = state.scenes.get(&way.exit.to).map_or("Noch nirgendwohin", |s| s.name.as_str());
                    widgets::combo(ui, "wegziel", 250.0, name, |ui| {
                        for (id, sc) in &state.scenes {
                            if *id != way.exit.from && ui.selectable_label(way.exit.to == *id, &sc.name).clicked() {
                                way.exit.to = id.clone();
                                (way.exit.tx, way.exit.ty) = edge_spot(sc, Edge::West);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    let mut shown = !way.exit.hidden;
                    if widgets::toggle(ui, &mut shown, "Für Spieler sichtbar") {
                        way.exit.hidden = !shown;
                    }
                    widgets::toggle(ui, &mut way.exit.open, "Spieler dürfen selbst hindurch");
                    if way.new {
                        widgets::toggle(ui, &mut way.back, "Rückweg mit anlegen");
                    }
                    if way.exit.open {
                        widgets::hint(ui, "Dazu muss eine Figur am Weg stehen und die übrigen Helden in der Nähe sein.");
                    }
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    let size = vec2(ui.available_width(), (screen.y - 300.0).clamp(220.0, 380.0));
                    match state.scenes.get(&way.exit.to) {
                        Some(sc) => {
                            let hash = sc.rows.iter().flat_map(|r| r.bytes()).fold(1u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)));
                            if let Some(at) = preview(ui, thumbs, &sc.id, hash, &sc.rows, size, Some((way.exit.tx, way.exit.ty))) {
                                (way.exit.tx, way.exit.ty) = at;
                            }
                            widgets::hint(ui, "Klick auf die Karte: dort kommt man an.");
                        }
                        None => {
                            ui.allocate_exact_size(size, Sense::hover());
                            widgets::hint(ui, "Wähle links eine Zielkarte.");
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn("Abbrechen").ghost().show(ui, &mut shell.art).clicked() {
                    done = true;
                }
                if btn("Speichern").icon("check-mark").primary().show(ui, &mut shell.art).clicked() {
                    done = true;
                    out.push(set_exit(&way.exit));
                    let e = &way.exit;
                    if way.new && way.back && !e.to.is_empty() {
                        let back = Exit { id: uid("w", 10), from: e.to.clone(), x: e.tx, y: e.ty, to: e.from.clone(), tx: e.x, ty: e.y, ..e.clone() };
                        out.push(set_exit(&back));
                    }
                }
            });
        });
        if done || !open {
            self.way = None;
        }
    }

    /// Neue Karte samt Platz im Atlas und beiden Wegen.
    fn build(near: &Neighbor, state: &Campaign) -> Option<Vec<Value>> {
        let (_, map) = near.map.as_ref()?;
        let old = state.scenes.get(&near.from)?;
        let mut sc = Scene::new(map.w, map.h, 'g');
        let themes = &generators()[near.kind].themes;
        sc.name = if near.name.trim().is_empty() { themes[near.theme.min(themes.len() - 1)].name.clone() } else { near.name.trim().into() };
        sc.rows = map.rows.clone();
        sc.tint = map.tint.clone();
        sc.weather = map.weather.clone();
        sc.grid = old.grid.clone();
        sc.fog.mode = if near.fog { "auto" } else { "off" }.into();
        for t in &map.tokens {
            let t = Token { id: uid("t", 10), ..t.clone() };
            sc.tokens.insert(t.id.clone(), t);
        }
        let areas = layout(state);
        let place = beside(&areas, *areas.get(&near.from)?, near.edge, map.w as f64, map.h as f64);
        let mut all = places_with(state, &areas);
        all.insert(sc.id.clone(), json!({ "x": place.x, "y": place.y }));
        let (x, y) = edge_spot(old, near.edge);
        let (tx, ty) = edge_spot(&sc, near.edge.opposite());
        let there = Exit { id: uid("w", 10), from: near.from.clone(), x, y, to: sc.id.clone(), tx, ty, name: format!("Weg nach {}", near.edge.name()), ..Exit::default() };
        let back = Exit { id: uid("w", 10), from: sc.id.clone(), x: tx, y: ty, to: near.from.clone(), tx: x, ty: y, name: format!("Weg nach {}", near.edge.opposite().name()), ..Exit::default() };
        Some(vec![json!({ "type": "set", "path": ["scenes", sc.id], "value": sc }), set_places(all), set_exit(&there), set_exit(&back)])
    }

    fn neighbor_window(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let Some(near) = &mut self.near else { return };
        let gens = generators();
        let themes = &gens[near.kind].themes;
        near.theme = near.theme.min(themes.len() - 1);
        let (_, w, h) = SIZES[near.size];
        let key = [near.kind as u64, near.theme as u64, near.size as u64, u64::from(near.seed)].iter().fold(7u64, |h, v| h.wrapping_mul(1_000_003).wrapping_add(*v));
        if near.map.as_ref().is_none_or(|m| m.0 != key) {
            let map = generate_map(&Options { kind: gens[near.kind].id.clone(), theme: themes[near.theme].id.clone(), w, h, seed: Some(near.seed), fill: 1.0 });
            near.map = Some((key, map));
            self.hash = key;
        }
        let thumbs = &mut self.thumbs;
        let hash = self.hash;
        let mut done = false;
        let screen = ctx.content_rect().size();
        let from = s.state.scenes.get(&near.from).map_or("", |s| s.name.as_str());
        let title = format!("Im {} von {from}", near.edge.name());
        let open = widgets::window(ctx, "nachbar", (screen.x - 100.0).min(720.0), &title, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    let pick = |ui: &mut Ui, label: &str, current: &mut usize, names: Vec<String>| {
                        widgets::label(ui, label);
                        widgets::combo(ui, label, 250.0, names.get(*current).map_or("", String::as_str), |ui| {
                            for (i, n) in names.iter().enumerate() {
                                ui.selectable_value(current, i, n);
                            }
                        });
                    };
                    let kind = near.kind;
                    pick(ui, "Art der Karte", &mut near.kind, gens.iter().map(|g| g.name.clone()).collect());
                    if near.kind != kind {
                        near.theme = 0;
                    }
                    pick(ui, "Thema", &mut near.theme, gens[near.kind].themes.iter().map(|t| t.name.clone()).collect());
                    pick(ui, "Größe", &mut near.size, SIZES.iter().map(|(n, w, h)| format!("{n} ({w}×{h})")).collect());
                    widgets::label(ui, "Name");
                    widgets::field(ui, widgets::input(&mut near.name, "wie das Thema").char_limit(100).desired_width(250.0));
                    ui.add_space(4.0);
                    widgets::toggle(ui, &mut near.fog, "Nebel nach Sicht");
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    let size = vec2(ui.available_width(), (screen.y - 300.0).clamp(220.0, 380.0));
                    if let Some((_, map)) = &near.map {
                        preview(ui, thumbs, "nachbar", hash, &map.rows, size, None);
                    }
                    widgets::hint(ui, "Die Karte bekommt Wege hin und zurück.");
                });
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn("Abbrechen").ghost().show(ui, &mut shell.art).clicked() {
                    done = true;
                }
                if btn("Anlegen").icon("treasure-map").primary().show(ui, &mut shell.art).clicked() {
                    done = true;
                    out.extend(Self::build(near, &s.state).unwrap_or_default());
                }
                if btn("Neu würfeln").icon("rolling-dices").show(ui, &mut shell.art).clicked() {
                    near.seed = (pnp_core::util::random() * 1e6) as u32;
                }
            });
        });
        if done || !open {
            self.near = None;
        }
    }
}

/// Unten an der Karte: wohin der Weg führt, an dem gerade jemand steht.
pub fn board_hint(ctx: &egui::Context, shell: &mut Shell, area: Rect, s: &Session, view: &str, selection: &BTreeSet<String>, out: &mut Vec<Value>) {
    let state = &s.state;
    let Some(sc) = state.scenes.get(view) else { return };
    let gm = s.is_gm();
    let chosen: Vec<&Token> = if gm {
        selection.iter().filter_map(|id| sc.tokens.get(id)).filter(|t| t.layer != "prop").collect()
    } else {
        sc.tokens.values().filter(|t| state.chars.get(&t.char).is_some_and(|c| c.owners.get(s.me()) == Some(&true))).collect()
    };
    let Some(e) = state.world.exits_of(view).find(|e| (gm && !e.to.is_empty() || !gm) && chosen.iter().any(|t| at_exit(t, e))) else { return };
    let y = if area.width() < 760.0 { -68.0 } else { -12.0 };
    egui::Area::new(Id::unique("weghinweis")).order(egui::Order::Middle).pivot(Align2::CENTER_BOTTOM).fixed_pos(area.center_bottom() + vec2(0.0, y)).show(ctx, |ui| {
        widgets::frame(ui, 12, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(way_label(state, e)).font(theme::head(16.0)).color(theme::BRASS_HI));
                if gm {
                    let ids: Vec<&str> = chosen.iter().filter(|t| at_exit(t, e)).map(|t| t.id.as_str()).collect();
                    if btn("Auswahl hindurch").icon("exit-door").small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "exit.use", "exit": e.id, "tokens": ids }));
                    }
                    if btn("Ganze Gruppe").icon("meeple").small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "exit.use", "exit": e.id }));
                    }
                } else if e.open {
                    if btn("Hindurchgehen").icon("exit-door").small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "exit.use", "exit": e.id }));
                    }
                } else {
                    widgets::hint(ui, "Sag der Spielleitung Bescheid.");
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{apply_json, Actor, Env};

    #[test]
    fn nachbarkarte_liegt_daneben_und_ist_in_beide_richtungen_verbunden() {
        let mut c = pnp_core::state::new_campaign("x", None);
        let first = c.scene.clone();
        let map = generate_map(&Options { kind: "forest".into(), theme: String::new(), w: 24, h: 18, seed: Some(1), fill: 1.0 });
        let near = Neighbor { from: first.clone(), edge: Edge::East, kind: 0, theme: 0, size: 0, seed: 1, name: "Wald".into(), fog: false, map: Some((0, map)) };
        for a in Wege::build(&near, &c).unwrap() {
            apply_json(&mut c, &a, &Actor::Gm, &mut Env::new()).unwrap();
        }
        assert_eq!((c.scenes.len(), c.world.exits.len(), c.world.places.len()), (2, 2, 2));
        let areas = layout(&c);
        let (a, b) = (areas[&first], areas.values().copied().find(|a| a.x > 0.0).unwrap());
        assert!(!a.overlaps(&b, 0.0) && b.x >= a.x + a.w);
        let there = c.world.exits.values().find(|e| e.from == first).unwrap();
        assert!(c.world.exits.values().any(|e| e.from == there.to && e.to == first && (e.x, e.y) == (there.tx, there.ty)));
    }
}
