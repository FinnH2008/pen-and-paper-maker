//! Kartengenerator als Fenster mit Vorschau (wie js/ui/scenes-generator.js).
use super::Shell;
use crate::session::Session;
use crate::terrain::{rows_of, Job, Worker};
use crate::theme;
use crate::design::{self as widgets, btn};
use egui::{pos2, vec2, Color32, Rect, TextureHandle, Ui};
use pnp_core::mapgen::{generate_map, generators, seed_of, GeneratedMap, Options};
use pnp_core::{Scene, Token};
use serde_json::{json, Value};

const SIZES: [(&str, usize, usize); 4] = [("Klein", 24, 18), ("Mittel", 36, 26), ("Groß", 52, 38), ("Riesig", 72, 56)];
const FILL: [(f64, &str); 4] = [(0.0, "Leer"), (0.5, "Sparsam"), (1.0, "Normal"), (1.7, "Voll")];

fn new_seed() -> String {
    ((pnp_core::util::random() * 1e6) as u32).to_string()
}

pub struct Generator {
    kind: usize,
    theme: usize,
    size: usize,
    fill: usize,
    seed: String,
    name: String,
    fog: bool,
    heroes: bool,
    replace_sure: bool,
    map: Option<(String, GeneratedMap)>,
    worker: Worker,
    wanted: u64,
    preview: Option<(u64, TextureHandle)>,
}

impl Generator {
    pub fn new(ctx: &egui::Context) -> Generator {
        Generator {
            kind: 0,
            theme: 0,
            size: 1,
            fill: 2,
            seed: new_seed(),
            name: String::new(),
            fog: false,
            heroes: true,
            replace_sure: false,
            map: None,
            worker: Worker::new(ctx.clone()),
            wanted: 0,
            preview: None,
        }
    }

    fn update(&mut self, ctx: &egui::Context) {
        let gen = &generators()[self.kind];
        let theme = &gen.themes[self.theme.min(gen.themes.len() - 1)];
        let (_, w, h) = SIZES[self.size];
        let fill = FILL[self.fill].0;
        let key = format!("{}/{}/{w}x{h}/{fill}/{}", gen.id, theme.id, self.seed);
        if self.map.as_ref().is_none_or(|m| m.0 != key) {
            let seed = self.seed.parse().unwrap_or_else(|_| seed_of(&self.seed));
            let map = generate_map(&Options { kind: gen.id.clone(), theme: theme.id.clone(), w, h, seed: Some(seed), fill });
            self.wanted += 1;
            let res = if map.w.max(map.h) > 48 { 12 } else { 20 };
            self.worker.request(Job { key: self.wanted, rows: rows_of(&map.rows), x: 0, y: 0, w: map.w as i32, h: map.h as i32, res });
            self.map = Some((key, map));
        }
        let done: Vec<_> = self.worker.poll().collect();
        for (k, img) in done {
            if k == self.wanted {
                self.preview = Some((k, ctx.load_texture("vorschau", img, egui::TextureOptions::LINEAR)));
            }
        }
    }

    fn tokens(map: &GeneratedMap) -> Vec<Token> {
        map.tokens.iter().map(|t| Token { id: pnp_core::util::uid("t", 10), ..t.clone() }).collect()
    }

    /// Helden rund um den Startpunkt auf freie, begehbare Felder.
    fn place_heroes(s: &Session, sc: &mut Scene, spawn: (f64, f64)) {
        let present: std::collections::HashSet<String> = sc.tokens.values().map(|t| t.char.clone()).collect();
        let used: std::collections::HashSet<(i32, i32)> = sc.tokens.values().map(|t| (t.x.floor() as i32, t.y.floor() as i32)).collect();
        let rows = rows_of(&sc.rows);
        let (x0, y0) = (spawn.0.floor() as i32, spawn.1.floor() as i32);
        let mut spots = Vec::new();
        for r in 0..sc.w.max(sc.h) as i32 {
            for y in y0 - r..=y0 + r {
                for x in x0 - r..=x0 + r {
                    let ring = (x - x0).abs().max((y - y0).abs()) == r;
                    let ok = crate::map::layers::cell(&rows, x, y).is_some_and(pnp_core::mapgen::is_passable);
                    if ring && ok && !used.contains(&(x, y)) {
                        spots.push((x as f64 + 0.5, y as f64 + 0.5));
                    }
                }
            }
            if spots.len() >= 16 {
                break;
            }
        }
        let heroes = s.state.chars.values().filter(|c| c.kind == "pc" && !present.contains(&c.id));
        for (i, c) in heroes.enumerate() {
            let (x, y) = spots.get(i).copied().unwrap_or(spawn);
            let t = Token { name: c.name.clone(), art: c.art.clone(), color: c.color.clone(), char: c.id.clone(), x, y, ..Token::new() };
            sc.tokens.insert(t.id.clone(), t);
        }
    }

    fn create(&self, s: &Session, out: &mut Vec<Value>) -> String {
        let (_, map) = self.map.as_ref().expect("Karte");
        let gen = &generators()[self.kind];
        let mut sc = Scene::new(map.w, map.h, 'g');
        sc.name = if self.name.trim().is_empty() { gen.themes[self.theme.min(gen.themes.len() - 1)].name.clone() } else { self.name.trim().into() };
        sc.rows = map.rows.clone();
        sc.tint = map.tint.clone();
        sc.weather = map.weather.clone();
        sc.fog.mode = if self.fog { "auto" } else { "off" }.into();
        for t in Self::tokens(map) {
            sc.tokens.insert(t.id.clone(), t);
        }
        if self.heroes {
            Self::place_heroes(s, &mut sc, (map.spawn.x, map.spawn.y));
        }
        let id = sc.id.clone();
        out.push(json!({ "type": "set", "path": ["scenes", id], "value": sc }));
        self.place_merchants(&id, map, out);
        id
    }

    /// Händler, die zu diesem Ort gehören (etwa 8 von 10 Dörfern und Stadtvierteln).
    fn merchants(&self) -> Vec<&'static str> {
        let seed = self.seed.parse().unwrap_or_else(|_| seed_of(&self.seed));
        pnp_rules::shop::merchants_for(&generators()[self.kind].id, u64::from(seed))
    }

    fn place_merchants(&self, scene: &str, map: &GeneratedMap, out: &mut Vec<Value>) {
        // rund um die Ortsmitte; der Gastgeber sucht das nächste freie Feld
        let (cx, cy) = (map.w as f64 / 2.0, map.h as f64 / 2.0);
        for (art, (dx, dy)) in self.merchants().into_iter().zip([(0.0, 0.0), (5.0, 3.0), (-5.0, -3.0)]) {
            out.push(json!({ "type": "shop.add", "scene": scene, "x": cx + dx, "y": cy + dy, "art": art }));
        }
    }

    fn replace(&self, s: &Session, old: &Scene, out: &mut Vec<Value>) {
        let (_, map) = self.map.as_ref().expect("Karte");
        let mut sc = Scene::new(map.w, map.h, 'g');
        sc.id = old.id.clone();
        sc.name = if self.name.trim().is_empty() { old.name.clone() } else { self.name.trim().into() };
        sc.rows = map.rows.clone();
        sc.tint = map.tint.clone();
        sc.weather = map.weather.clone();
        sc.grid = old.grid.clone();
        sc.fog.mode = if self.fog { "auto".into() } else { old.fog.mode.clone() };
        sc.fog.rows = vec!["0".repeat(map.w); map.h];
        for t in Self::tokens(map) {
            sc.tokens.insert(t.id.clone(), t);
        }
        // Helden bleiben und rücken an den neuen Startpunkt.
        let kept: Vec<Token> = old.tokens.values().filter(|t| s.state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).cloned().collect();
        let mut probe = sc.clone();
        Self::place_heroes(s, &mut probe, (map.spawn.x, map.spawn.y));
        for t in probe.tokens.values().filter(|t| !sc.tokens.contains_key(&t.id)).cloned().collect::<Vec<_>>() {
            if let Some(mut o) = kept.iter().find(|o| o.char == t.char).cloned() {
                o.x = t.x;
                o.y = t.y;
                sc.tokens.insert(o.id.clone(), o);
            } else if self.heroes {
                sc.tokens.insert(t.id.clone(), t);
            }
        }
        // Händler, die nur hier standen, gehen mit der alten Karte
        for id in pnp_core::shop::list(&s.state).keys() {
            let stood = |sc: &Scene| sc.tokens.values().any(|t| &t.char == id);
            if stood(old) && !s.state.scenes.values().any(|o| o.id != old.id && stood(o)) {
                out.push(json!({ "type": "shop.del", "shop": id, "figure": true }));
                sc.tokens.retain(|_, t| &t.char != id);
            }
        }
        out.push(json!({ "type": "set", "path": ["scenes", old.id], "value": sc }));
        self.place_merchants(&old.id, map, out);
    }

    /// false = Fenster schließen. `view` wird auf die neue Szene gesetzt.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, view: &mut String, out: &mut Vec<Value>) -> bool {
        self.update(ctx);
        let mut open = true;
        let avail = ctx.content_rect().size();
        let stay = widgets::window(ctx, "generator", (avail.x - 130.0).min(900.0), "Karte erzeugen", |ui| {
            let height = (avail.y - 235.0).clamp(300.0, 540.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    self.form(ui, shell, s);
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    let width = ui.available_width();
                    self.preview(ui, shell, vec2(width, height - 40.0));
                    let (_, map) = self.map.as_ref().expect("Karte");
                    let rooms = match map.rooms.len() {
                        0 => String::new(),
                        1 => "1 Bereich, ".into(),
                        n => format!("{n} Bereiche, "),
                    };
                    let traders: Vec<&str> = self.merchants().iter().map(|k| pnp_rules::shop::kind(k).name).collect();
                    let traders = if traders.is_empty() { String::new() } else { format!(" Händler: {}.", traders.join(", ")) };
                    widgets::hint(ui, format!("{} {rooms}{} Objekte.{traders}", generators()[self.kind].desc, map.tokens.len()));
                });
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn("Schließen").ghost().show(ui, &mut shell.art).clicked() {
                    open = false;
                }
                if btn("Als neue Szene").icon("treasure-map").primary().show(ui, &mut shell.art).clicked() {
                    *view = self.create(s, out);
                    open = false;
                }
                if let Some(old) = s.state.scenes.get(view.as_str()) {
                    let b = if self.replace_sure { btn("Wirklich ersetzen? Helden bleiben.").danger() } else { btn("Diese Szene ersetzen") };
                    if b.show(ui, &mut shell.art).clicked() {
                        if self.replace_sure {
                            self.replace(s, old, out);
                            open = false;
                        }
                        self.replace_sure = !self.replace_sure;
                    }
                }
                if btn("Neu würfeln").icon("rolling-dices").show(ui, &mut shell.art).clicked() {
                    self.seed = new_seed();
                }
            });
        });
        open && stay
    }

    fn form(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        let gens = generators();
        let width = ui.available_width();
        let combo = |ui: &mut Ui, label: &str, current: usize, names: Vec<String>| -> usize {
            let mut pick = current;
            widgets::label(ui, label);
            widgets::combo(ui, label, width, names.get(current).map_or("", String::as_str), |ui| {
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut pick, i, n);
                }
            });
            pick
        };
        let kind = combo(ui, "Art der Karte", self.kind, gens.iter().map(|g| g.name.clone()).collect());
        if kind != self.kind {
            self.kind = kind;
            self.theme = 0;
        }
        self.theme = combo(ui, "Thema", self.theme.min(gens[self.kind].themes.len() - 1), gens[self.kind].themes.iter().map(|t| t.name.clone()).collect());
        self.size = combo(ui, "Größe", self.size, SIZES.iter().map(|(n, w, h)| format!("{n} ({w}×{h})")).collect());
        self.fill = combo(ui, "Ausstattung", self.fill, FILL.iter().map(|f| f.1.to_string()).collect());
        widgets::label(ui, "Startwert (Seed)");
        ui.horizontal(|ui| {
            widgets::field(ui, widgets::input(&mut self.seed, "Zahl oder Wort").char_limit(40).desired_width(width - 72.0));
            if btn("").icon("rolling-dices").tip("Neue Karte würfeln").show(ui, &mut shell.art).clicked() {
                self.seed = new_seed();
            }
        });
        widgets::label(ui, "Name");
        let themes = &gens[self.kind].themes;
        widgets::field(ui, widgets::input(&mut self.name, &themes[self.theme.min(themes.len() - 1)].name).char_limit(100).desired_width(width));
        ui.add_space(4.0);
        widgets::toggle(ui, &mut self.fog, "Nebel: automatisch nach Sicht");
        if s.state.chars.values().any(|c| c.kind == "pc") {
            widgets::toggle(ui, &mut self.heroes, "Helden am Start aufstellen");
        }
    }

    fn preview(&mut self, ui: &mut Ui, shell: &mut Shell, size: egui::Vec2) {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0, theme::VOID);
        let kit = widgets::kit(ui.ctx());
        let Some((_, map)) = &self.map else { return };
        let s = (rect.width() / map.w as f32).min(rect.height() / map.h as f32);
        let world = Rect::from_center_size(rect.center(), vec2(map.w as f32, map.h as f32) * s);
        match &self.preview {
            Some((k, t)) if *k == self.wanted => {
                p.image(t.id(), world, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                for t in &map.tokens {
                    let c = world.min + vec2(t.x as f32, t.y as f32) * s;
                    shell.art.draw_prop(&p, &t.art, &t.color, c, t.size as f32 * s, t.rot as f32, t.flip, Color32::WHITE);
                }
            }
            _ => {
                p.text(rect.center(), egui::Align2::CENTER_CENTER, "Karte wird gemalt …", theme::body(16.0), theme::INK_2);
            }
        }
        ui.painter().add(widgets::inner_shadow(rect, 22.0, Color32::from_black_alpha(170)));
        ui.painter().add(kit.window.shape(rect.expand(4.0), 46.0, Color32::WHITE));
    }
}
