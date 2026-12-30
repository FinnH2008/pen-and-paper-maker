//! Rechtsklick-Menü der Karte, je nach Ziel: Figur, Gegenstand, Kiste, Tür, leeres Feld.
//! Jeder Eintrag erscheint nur, wenn er jetzt auch wirkt.
use crate::ui::proben::{Ask, LockEdit};
use crate::ui::geben::{What, Wish};
use super::place::{Placing, Put};
use pnp_core::proben::Goal;
use super::{cell_of, sketch::Pen, MapView, Tool, View};
use crate::art::Art;
use crate::theme;
use egui::{Response, Ui};
use pnp_core::data::terrain;
use pnp_core::state::{Item, Token};
use pnp_core::util::{fmt_num, uid};
use pnp_core::{field_value, Char, FieldValue};
use serde_json::{json, Value};

/// Was ein Menüeintrag außerhalb der Karte braucht (Dialog, anderer Reiter).
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Gespräch mit einer Figur öffnen
    Talk { char: String },
    Chest { scene: String, id: String },
    /// Probe verlangen (Vorgaben) bzw. Schloss oder Falle festlegen
    Check(Ask),
    Lock(LockEdit),
    /// „Geben …“ und „Hinlegen“
    Items(Wish),
    /// Weitergeben oder tauschen
    Trade { from: String, to: String },
    Rename { scene: String, id: String, name: String },
    Info { scene: String, id: String, info: String },
    Whisper { pid: String, name: String },
    SayAs { char: String, name: String },
    Text { scene: String, x: f64, y: f64 },
    NewFigure { scene: String, x: f64, y: f64, monster: bool },
    Picture { scene: String, id: String },
    /// Weg anlegen (`id` leer) oder bearbeiten
    Way { scene: String, id: String, x: f64, y: f64 },
    /// andere Karte anschauen
    Look(String),
    /// bleibt in der Karte: Gelände aufnehmen
    Terrain(char),
    /// bleibt in der Karte: Zeichenstift nehmen
    /// Laden eines Händlers
    Shop { shop: String },
    Draw,
    /// „Etwas tun …“: frei beschreiben, was die eigene Figur hier macht
    Act { scene: String, token: String, cell: Option<(i64, i64)> },
}

fn item(ui: &mut Ui, on: bool, text: impl Into<String>) -> bool {
    let text = text.into();
    let hit = ui.add(egui::Button::selectable(on, text)).clicked();
    if hit {
        ui.close();
    }
    hit
}

/// Menüzeilen enger als Knöpfe auf den Seiten, sonst passt es nicht auf kleine Bildschirme.
fn compact(ui: &mut Ui) {
    let s = ui.spacing_mut();
    s.button_padding = egui::vec2(8.0, 3.0);
    s.item_spacing.y = 1.0;
    s.interact_size.y = 22.0;
}

/// Alles mit Rollbalken, falls das Fenster klein ist.
fn scrolled(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    compact(ui);
    let height = (ui.ctx().content_rect().height() - 40.0).max(200.0);
    egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, add);
}

fn sub(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.menu_button(title, |ui| {
        ui.set_min_width(170.0);
        scrolled(ui, add);
    });
}

fn header(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::head(17.0)).color(theme::BRASS));
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::body(12.5)).color(theme::INK_2));
}

fn batch(actions: Vec<Value>) -> Value {
    json!({ "type": "batch", "actions": actions })
}

fn use_label(i: &Item) -> String {
    match i.verb() {
        "essen" => format!("Essen: {}", label_of(i)),
        "trinken" => format!("Trinken: {}", label_of(i)),
        _ => label_of(i),
    }
}

fn label_of(i: &Item) -> String {
    if i.qty == 1.0 {
        i.name.clone()
    } else {
        format!("{} ({})", i.name, fmt_num(i.qty))
    }
}

/// Wert eines Vorrats-Gegenstands für `set`/`char.set`.
fn item_value(i: &Item) -> Value {
    let mut v = serde_json::to_value(i).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("id");
    }
    v
}

const CHESTS: [(&str, &str); 6] = [("Truhe", "ui:props/truhe"), ("Kiste", "ui:props/kiste"), ("Fass", "ui:props/fass"), ("Regal", "ui:props/regal"), ("Sarkophag", "ui:props/sarkophag"), ("Beutel", "gi:knapsack")];
const SIZES: [(&str, f64); 7] = [("Winzig", 0.5), ("Normal", 1.0), ("Etwas größer", 1.5), ("Groß", 2.0), ("Riesig", 3.0), ("Gewaltig", 4.0), ("Ungeheuer", 6.0)];

struct Menu<'a> {
    v: &'a View<'a>,
    w: egui::Vec2,
    rows: &'a crate::terrain::Rows,
}

impl Menu<'_> {
    fn path(&self, id: &str, rest: &[&str]) -> Value {
        let mut p = vec!["scenes", self.v.scene.id.as_str(), "tokens", id];
        p.extend(rest);
        json!(p)
    }

    /// Mitte des angeklickten Feldes.
    fn cell(&self) -> (f64, f64) {
        let (x, y) = cell_of(self.w);
        (f64::from(x) + 0.5, f64::from(y) + 0.5)
    }

    /// Meine Figuren auf dieser Karte.
    fn own(&self) -> Vec<(&Token, &Char)> {
        self.v.scene.tokens.values().filter(|t| self.v.owns(t)).filter_map(|t| Some((t, self.v.state.chars.get(&t.char)?))).collect()
    }

    fn reaches(a: &Token, b: &Token) -> bool {
        let extra = |t: &Token| (t.size.max(1.0) - 1.0) / 2.0;
        (a.x - b.x).hypot(a.y - b.y) <= 1.6 + extra(a) + extra(b) + 1e-9
    }

    fn distance(&self, a: &Token, b: &Token) -> String {
        let cells = (a.x - b.x).abs().max((a.y - b.y).abs()).round();
        let g = &self.v.scene.grid;
        format!("{} {} ({} Felder)", fmt_num((cells * g.size * 10.0).round() / 10.0), g.unit, fmt_num(cells))
    }

    fn put_token(&self, t: Token, out: &mut Vec<Value>) {
        out.push(json!({ "type": "set", "path": self.path(&t.id, &[]), "value": t }));
    }

    // ───────────── Figur ─────────────

    fn act(&self, ui: &mut Ui, token: String, cell: Option<(i64, i64)>, requests: &mut Vec<Request>) {
        if (self.v.gm || !self.own().is_empty()) && item(ui, false, "Hier etwas tun …") {
            requests.push(Request::Act { scene: self.v.scene.id.clone(), token, cell });
        }
    }

    fn hit_points(&self, ui: &mut Ui, c: &Char, out: &mut Vec<Value>) {
        let state = self.v.state;
        let Some(f) = state.system.fields.iter().find(|f| f.kind == "bar") else { return };
        let Some(FieldValue::Bar { cur, max }) = field_value(state, &c.id, &f.id) else { return };
        sub(ui, &format!("{} {}/{}", f.name, fmt_num(cur), fmt_num(max)), |ui| {
            let mut set = |v: f64| out.push(json!({ "type": "char.set", "id": c.id, "path": ["values", f.id, "cur"], "value": v.clamp(0.0, max) }));
            let free = self.v.gm || pnp_rules::guard::free_sheets(state);
            for d in [-10.0, -5.0, -1.0, 1.0, 5.0, 10.0] {
                if (d < 0.0 || free) && item(ui, false, format!("{d:+}")) {
                    set(cur + d);
                }
            }
            ui.separator();
            if item(ui, false, "Ganz geheilt") {
                set(max);
            }
            if item(ui, false, "Am Boden (0)") {
                set(0.0);
            }
        });
    }

    fn dice(&self, ui: &mut Ui, c: &Char, out: &mut Vec<Value>) {
        let system = &self.v.state.system;
        sub(ui, "Würfeln", |ui| {
            let mut roll = |formula: &str, label: &str| out.push(json!({ "type": "roll", "formula": formula, "label": label, "char": c.id }));
            for f in system.fields.iter().filter(|f| f.kind == "dice") {
                if let Some(r) = f.roll.as_deref() {
                    if item(ui, false, &f.name) {
                        roll(r, &f.name);
                    }
                }
            }
            for q in &system.quick {
                if item(ui, false, q) {
                    roll(q, "");
                }
            }
        });
    }

    fn fight(&self, ui: &mut Ui, ids: &[String], c: Option<&Char>, out: &mut Vec<Value>) {
        let combat = &self.v.state.combat;
        let active = self.v.scene.id == self.v.state.scene;
        if self.v.gm {
            let listed: Vec<&String> = combat.list.values().filter(|e| ids.contains(&e.token)).map(|e| &e.id).collect();
            if listed.len() < ids.len() && active && item(ui, false, "In den Kampf") {
                out.push(json!({ "type": "combat.add", "tokens": ids }));
            }
            if !combat.on && active && item(ui, false, "Kampf damit beginnen") {
                out.push(batch(vec![json!({ "type": "combat.add", "tokens": ids }), json!({ "type": "combat.start" })]));
            }
            if !listed.is_empty() && item(ui, false, "Aus dem Kampf") {
                out.extend(listed.iter().map(|id| json!({ "type": "combat.del", "id": id })));
            }
        }
        let Some(c) = c else { return };
        let mine = self.v.gm || c.owners.get(self.v.me) == Some(&true);
        let entry = combat.list.values().find(|e| e.char == c.id);
        if mine && combat.on && (self.v.gm || entry.is_none_or(|e| e.init.is_none())) && item(ui, false, "Initiative würfeln") {
            out.push(json!({ "type": "init.roll", "char": c.id }));
        }
        if mine && combat.on && entry.is_some_and(|e| e.id == combat.turn) && item(ui, false, "Zug beenden") {
            out.push(json!({ "type": "turn.end" }));
        }
    }

    /// Eigene Sachen benutzen, ablegen; anderen geben.
    fn belongings(&self, ui: &mut Ui, t: &Token, c: &Char, requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let mine = self.v.gm || self.v.owns(t);
        if mine {
            let usable: Vec<&Item> = c.items.values().filter(|i| i.qty >= 1.0 && (!i.roll.is_empty() || pnp_rules::consume::consumable(i).is_some())).collect();
            if !usable.is_empty() {
                sub(ui, "Benutzen", |ui| {
                    for i in usable {
                        if item(ui, false, use_label(i)) {
                            out.push(json!({ "type": "item.use", "char": c.id, "item": i.id }));
                        }
                    }
                });
            }
            let things: Vec<&Item> = c.items.values().filter(|i| i.cat != "skill").collect();
            if !things.is_empty() {
                sub(ui, "Geben …", |ui| {
                    for i in &things {
                        if item(ui, false, label_of(i)) {
                            requests.push(Request::Items(Wish::Give(What::Own { from: c.id.clone(), item: i.id.clone() })));
                        }
                    }
                });
                sub(ui, "Hinlegen", |ui| {
                    for i in &things {
                        if item(ui, false, label_of(i)) {
                            let what = Put::Drop { char: c.id.clone(), item: i.id.clone(), qty: 1.0 };
                            requests.push(Request::Items(Wish::Place(Placing { what, name: i.name.clone(), art: i.art.clone() })));
                        }
                    }
                });
            }
        }
        // Weitergeben: von meiner Figur an diese hier
        let givers: Vec<(&Token, &Char)> = self.own().into_iter().filter(|(o, g)| g.id != c.id && Self::reaches(o, t)).collect();
        if self.v.scene.id == self.v.state.scene {
            for (_, g) in givers {
                let things: Vec<&Item> = g.items.values().filter(|i| i.cat != "skill").collect();
                if !things.is_empty() {
                    sub(ui, &format!("Von {} geben", g.name), |ui| {
                        for i in &things {
                            if item(ui, false, label_of(i)) {
                                out.push(json!({ "type": "item.give", "from": g.id, "to": c.id, "item": i.id, "qty": i.qty.min(1.0) }));
                            }
                        }
                    });
                }
                if c.kind != "pc" {
                    continue;
                }
                let purse = pnp_rules::trade::silver(g);
                if purse > 0 {
                    sub(ui, &format!("Von {} Silber geben", g.name), |ui| {
                        for n in [1, 5, 10, 50, purse] {
                            if n <= purse && item(ui, false, if n == purse { format!("alles ({n})") } else { n.to_string() }) {
                                out.push(json!({ "type": "deal.offer", "from": g.id, "to": c.id, "silver": n }));
                            }
                        }
                    });
                }
                let works: Vec<&Item> = things.iter().copied().filter(|i| i.qty >= 1.0 && pnp_rules::consume::consumable(i).is_some()).collect();
                if !works.is_empty() {
                    sub(ui, &format!("{}: anwenden / einflößen", g.name), |ui| {
                        for i in works {
                            if item(ui, false, label_of(i)) {
                                out.push(json!({ "type": "item.use", "char": g.id, "item": i.id, "on": c.id }));
                            }
                        }
                    });
                }
                if item(ui, false, format!("{}: tauschen / handeln …", g.name)) {
                    requests.push(Request::Trade { from: g.id.clone(), to: c.id.clone() });
                }
            }
        }
        if self.v.gm {
            sub(ui, "Aus dem Pool schenken", |ui| {
                self.pool(ui, |i| out.push(json!({ "type": "item.grant", "to": c.id, "item": item_value(i) })));
            });
        }
    }

    /// Vorrat und Pool, nach Arten sortiert.
    fn pool(&self, ui: &mut Ui, mut pick: impl FnMut(&Item)) {
        let all = pnp_rules::pool::all(self.v.state);
        for group in pnp_rules::pool::GROUPS {
            let list: Vec<&Item> = all.iter().filter(|i| pnp_rules::pool::group_of(i) == group).collect();
            if list.is_empty() {
                continue;
            }
            sub(ui, group, |ui| {
                for i in list {
                    if item(ui, false, i.name.as_str()) {
                        pick(i);
                    }
                }
            });
        }
    }

    fn talk(&self, ui: &mut Ui, c: &Char, requests: &mut Vec<Request>) {
        let listens = c.talk || (self.v.gm && crate::ki::talkable(self.v.state, &c.id));
        if listens && item(ui, false, format!("{} ansprechen …", c.name)) {
            requests.push(Request::Talk { char: c.id.clone() });
        }
        if self.v.gm && item(ui, false, format!("Als {} sprechen …", c.name)) {
            requests.push(Request::SayAs { char: c.id.clone(), name: c.name.clone() });
        }
        let owner = c.owners.keys().find(|p| p.as_str() != self.v.me && self.v.state.players.get(*p).is_some_and(|x| x.online));
        if let Some(pid) = owner {
            let name = self.v.state.players[pid].name.clone();
            if item(ui, false, format!("{name} zuflüstern …")) {
                requests.push(Request::Whisper { pid: pid.clone(), name });
            }
        }
    }

    // ───────────── Alles, was auf der Karte liegt (Spielleitung) ─────────────

    fn arrange(&self, ui: &mut Ui, t: &Token, tokens: &[&Token], requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let sc = self.v.scene;
        let merge = |value: Value| batch(tokens.iter().map(|t| json!({ "type": "merge", "path": self.path(&t.id, &[]), "value": value })).collect());
        ui.separator();
        if item(ui, t.hidden, "Versteckt") {
            out.push(merge(json!({ "hidden": !t.hidden })));
        }
        if item(ui, t.locked, "Festgesetzt") {
            out.push(merge(json!({ "locked": !t.locked })));
        }
        sub(ui, "Aussehen und Lage", |ui| {
            sub(ui, "Größe", |ui| {
                for (label, size) in SIZES {
                    if item(ui, t.size == size, label) {
                        out.push(merge(json!({ "size": size })));
                    }
                }
            });
            sub(ui, "Drehen", |ui| {
                for (label, by) in [("45° rechts", 45.0), ("45° links", -45.0), ("Umdrehen", 180.0)] {
                    if item(ui, false, label) {
                        out.push(merge(json!({ "rot": (t.rot + by).rem_euclid(360.0) })));
                    }
                }
                if t.rot != 0.0 && item(ui, false, "Gerade richten") {
                    out.push(merge(json!({ "rot": 0 })));
                }
            });
            if item(ui, t.flip, "Gespiegelt") {
                out.push(merge(json!({ "flip": !t.flip })));
            }
            for (title, key, value) in [("Lichtschein", "light", t.light), ("Sichtweite", "vision", t.vision)] {
                sub(ui, title, |ui| {
                    for r in [0, 2, 4, 6, 9, 12, 18] {
                        let label = if r == 0 { "Keins".to_string() } else { format!("{r} Felder") };
                        if item(ui, value == f64::from(r), label) {
                            let mut m = serde_json::Map::new();
                            m.insert(key.into(), r.into());
                            out.push(merge(Value::Object(m)));
                        }
                    }
                });
            }
            sub(ui, "Reihenfolge", |ui| {
                let zs = sc.tokens.values().map(|t| t.z);
                if item(ui, false, "Ganz nach vorne") {
                    out.push(merge(json!({ "z": zs.clone().fold(0.0, f64::max) + 1.0 })));
                }
                if item(ui, false, "Ganz nach hinten") {
                    out.push(merge(json!({ "z": zs.fold(0.0, f64::min) - 1.0 })));
                }
            });
        });
        if tokens.len() == 1 {
            if item(ui, false, "Umbenennen …") {
                requests.push(Request::Rename { scene: sc.id.clone(), id: t.id.clone(), name: t.name.clone() });
            }
            if item(ui, false, if t.info.is_empty() { "Notiz anheften …" } else { "Notiz ändern …" }) {
                requests.push(Request::Info { scene: sc.id.clone(), id: t.id.clone(), info: t.info.clone() });
            }
            if item(ui, false, "Bild ändern …") {
                requests.push(Request::Picture { scene: sc.id.clone(), id: t.id.clone() });
            }
        }
        if item(ui, false, "Verdoppeln") {
            out.push(batch(
                tokens
                    .iter()
                    .map(|o| {
                        let mut n = (*o).clone();
                        n.id = uid("t", 10);
                        n.x = (n.x + 1.0).min(sc.w as f64 - 0.5);
                        json!({ "type": "set", "path": self.path(&n.id, &[]), "value": n })
                    })
                    .collect(),
            ));
        }
        if self.v.state.scenes.len() > 1 {
            sub(ui, "In andere Szene bringen", |ui| {
                for other in self.v.state.scenes.values().filter(|o| o.id != sc.id) {
                    if item(ui, false, &other.name) {
                        let mut actions: Vec<Value> = tokens
                            .iter()
                            .enumerate()
                            .map(|(n, t)| {
                                let mut moved = (*t).clone();
                                moved.x = (other.w as f64 / 2.0 + n as f64).min(other.w as f64 - 0.5);
                                moved.y = other.h as f64 / 2.0;
                                json!({ "type": "set", "path": ["scenes", other.id, "tokens", t.id], "value": moved })
                            })
                            .collect();
                        actions.push(json!({ "type": "tokens.del", "scene": sc.id, "ids": tokens.iter().map(|t| &t.id).collect::<Vec<_>>() }));
                        out.push(batch(actions));
                    }
                }
            });
        }
        if item(ui, false, "Löschen") {
            out.push(json!({ "type": "tokens.del", "scene": sc.id, "ids": tokens.iter().map(|t| &t.id).collect::<Vec<_>>() }));
        }
    }

    fn figure(&self, ui: &mut Ui, art: &mut Art, t: &Token, tokens: &[&Token], requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let ids: Vec<String> = tokens.iter().map(|t| t.id.clone()).collect();
        let c = self.v.state.chars.get(&t.char).filter(|_| tokens.len() == 1);
        let own = self.v.owns(t);
        if let Some(c) = c {
            if self.v.gm || own {
                self.hit_points(ui, c, out);
                self.dice(ui, c, out);
            }
        }
        self.fight(ui, &ids, c, out);
        if let Some(c) = c {
            self.belongings(ui, t, c, requests, out);
            self.talk(ui, c, requests);
            self.merchant(ui, c, requests, out);
        }
        if !own {
            if let Some((o, _)) = self.own().first() {
                note(ui, &format!("Abstand zu dir: {}", self.distance(o, t)));
            }
        }
        if !self.v.gm {
            return;
        }
        let heroes: Vec<String> = tokens.iter().filter(|t| self.v.state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).map(|t| t.char.clone()).collect();
        if !heroes.is_empty() && item(ui, false, "Probe verlangen …") {
            requests.push(Request::Check(Ask { chars: heroes, ..Ask::default() }));
        }
        if let Some(c) = c.filter(|c| c.kind != "pc") {
            if item(ui, false, "Vergleichende Probe dagegen …") {
                let ask = Ask { kind: "fertigkeit".into(), what: "heimlichkeit".into(), reason: format!("Gegen {}", c.name), vs: c.id.clone(), ..Ask::default() };
                requests.push(Request::Check(ask));
            }
        }
        let merge = |value: Value| batch(tokens.iter().map(|t| json!({ "type": "merge", "path": self.path(&t.id, &[]), "value": value })).collect());
        sub(ui, "Zustände", |ui| {
            for cond in &self.v.state.system.conditions {
                let on = tokens.iter().all(|t| t.conds.get(&cond.id) == Some(&true));
                ui.horizontal(|ui| {
                    art.show(ui, &cond.icon, 18.0, theme::hex(&cond.color));
                    if item(ui, on, &cond.name) {
                        if on {
                            out.push(batch(tokens.iter().map(|t| json!({ "type": "del", "path": self.path(&t.id, &["conds", &cond.id]) })).collect()));
                        } else {
                            let mut value = serde_json::Map::new();
                            value.insert(cond.id.clone(), true.into());
                            out.push(batch(tokens.iter().map(|t| json!({ "type": "merge", "path": self.path(&t.id, &["conds"]), "value": value })).collect()));
                        }
                    }
                });
            }
        });
        if tokens.iter().any(|t| !t.conds.is_empty()) && item(ui, false, "Alle Zustände entfernen") {
            out.push(merge(json!({ "conds": {} })));
        }
        self.hex_voice(ui, tokens, out);
        if let Some(c) = c.filter(|_| !self.v.state.players.is_empty()) {
            sub(ui, "Gehört …", |ui| {
                for p in self.v.state.players.values() {
                    let on = c.owners.get(&p.id) == Some(&true);
                    if item(ui, on, &p.name) {
                        let path = json!(["chars", c.id, "owners", p.id]);
                        out.push(if on { json!({ "type": "del", "path": path }) } else { json!({ "type": "set", "path": path, "value": true }) });
                    }
                }
            });
        }
        self.arrange(ui, t, tokens, requests, out);
    }

    /// Stimmzauber auf alle, denen diese Figuren gehören (Sprach-Chat; wirkt bei den Zuhörern).
    fn hex_voice(&self, ui: &mut Ui, tokens: &[&Token], out: &mut Vec<Value>) {
        let state = self.v.state;
        let mut owners: Vec<&str> = tokens
            .iter()
            .filter_map(|t| state.chars.get(&t.char))
            .flat_map(|c| c.owners.iter().filter(|o| *o.1).map(|o| o.0.as_str()))
            .filter(|id| *id == "gm" || state.players.contains_key(*id))
            .collect();
        owners.sort_unstable();
        owners.dedup();
        if owners.is_empty() {
            return;
        }
        let cast = |effect: &str, secs: u32| batch(owners.iter().map(|id| json!({ "type": "voice.fx", "id": id, "effect": effect, "secs": secs })).collect());
        sub(ui, "Stimme verhexen", |ui| {
            for e in pnp_audio::VOICE_FX {
                sub(ui, e.name, |ui| {
                    for (secs, label) in crate::ui::VOICE_DURATIONS {
                        if item(ui, false, label) {
                            out.push(cast(e.id, secs));
                        }
                    }
                });
            }
        });
        if owners.iter().any(|id| state.voice_fx.get(*id).is_some()) && item(ui, false, "Stimme entzaubern") {
            out.push(cast("", 0));
        }
    }

    // ───────────── Gegenstände und Kisten ─────────────

    fn prop(&self, ui: &mut Ui, t: &Token, tokens: &[&Token], requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let sc = self.v.scene;
        let single = tokens.len() == 1;
        let goal = |art: &str| Goal { art: art.into(), scene: sc.id.clone(), token: t.id.clone(), ..Goal::default() };
        let trap = single && pnp_core::proben::traps(self.v.state).contains(&t.id);
        if single {
            let near = self.own().into_iter().find(|(o, _)| Self::reaches(o, t)).map(|(_, c)| c.id.clone());
            if let Some(c) = near.filter(|_| !self.v.gm) {
                let locked = t.loot.as_ref().is_some_and(|l| l.state == "locked");
                for (on, label, how) in [(locked, "Schloss knacken", "knacken"), (locked, "Aufbrechen", "brechen"), (trap, "Falle entschärfen", "entschaerfen")] {
                    if on && item(ui, false, label) {
                        out.push(json!({ "type": "probe.try", "scene": sc.id, "token": t.id, "how": how, "char": c }));
                    }
                }
            }
            if self.v.gm {
                if trap {
                    note(ui, "Hier liegt eine Falle.");
                    self.lock_items(ui, goal("falle"), "Falle", requests);
                } else if t.loot.as_ref().is_some_and(|l| l.state == "locked") {
                    self.lock_items(ui, goal("kiste"), "Truhe", requests);
                } else if t.loot.is_none() && item(ui, false, "Als Falle einrichten …") {
                    requests.push(Request::Lock(self.lock_edit(goal("falle"), true)));
                }
                if t.hidden && item(ui, false, "Probe: Wer entdeckt es? …") {
                    let ask = Ask { kind: "wahrnehmung".into(), what: "wahrnehmung".into(), tag: "falle".into(), reason: "Etwas entdecken".into(), goal: Some(goal("entdecken")), ..Ask::default() };
                    requests.push(Request::Check(ask));
                }
            }
        }
        if single && super::is_bag(t) {
            let hand = super::bag_hand(self.v, t);
            if self.v.gm {
                if let Some(loot) = t.loot.as_ref().filter(|l| !l.items.is_empty()) {
                    let mut chars: Vec<&Char> = self.v.state.chars.values().collect();
                    chars.sort_by_key(|c| (c.kind != "pc", c.name.to_lowercase()));
                    sub(ui, "Aufheben für …", |ui| {
                        for c in chars {
                            if item(ui, false, &c.name) {
                                out.extend(loot.items.keys().map(|i| json!({ "type": "loot.take", "scene": sc.id, "id": t.id, "item": i, "char": c.id })));
                            }
                        }
                    });
                }
            }
            if (self.v.gm || hand.is_some()) && item(ui, false, "Verschieben …") {
                let name = t.loot.as_ref().filter(|l| l.items.len() == 1).and_then(|l| l.items.values().next()).map_or_else(|| t.name.clone(), |i| i.name.clone());
                requests.push(Request::Items(Wish::Place(Placing { what: Put::Move { id: t.id.clone() }, name, art: t.art.clone() })));
            }
        }
        if let Some(loot) = t.loot.as_ref().filter(|_| single) {
            let near: Option<&Char> = self.own().into_iter().find(|(o, _)| Self::reaches(o, t)).map(|(_, c)| c);
            let ask = |kind: &str| json!({ "type": kind, "scene": sc.id, "id": t.id });
            if item(ui, false, "Hineinschauen …") {
                requests.push(Request::Chest { scene: sc.id.clone(), id: t.id.clone() });
            }
            // Hingelegtes ist einfach offen: nichts zu öffnen oder abzuschließen
            let bag = super::is_bag(t) && loot.state == "open";
            let may = self.v.gm || (near.is_some() && loot.state != "locked");
            if bag {
                if !self.v.gm && near.is_none() {
                    note(ui, "Zu weit weg zum Aufheben.");
                }
            } else if may {
                if loot.state == "open" {
                    if item(ui, false, "Schließen") {
                        out.push(ask("loot.close"));
                    }
                } else if item(ui, false, "Öffnen") {
                    out.push(ask("loot.open"));
                    requests.push(Request::Chest { scene: sc.id.clone(), id: t.id.clone() });
                }
            } else if loot.state == "locked" {
                note(ui, "Verschlossen.");
            } else {
                note(ui, "Zu weit weg, um sie zu öffnen.");
            }
            if let Some(c) = near.filter(|_| !self.v.gm && loot.state == "open" && !loot.items.is_empty()) {
                if item(ui, false, if super::is_bag(t) { "Aufheben" } else { "Alles nehmen" }) {
                    out.extend(loot.items.keys().map(|i| json!({ "type": "loot.take", "scene": sc.id, "id": t.id, "item": i, "char": c.id })));
                }
            }
            if self.v.gm {
                let locked = loot.state == "locked";
                if !bag && item(ui, locked, "Abgeschlossen") {
                    let state = if locked { "closed" } else { "locked" };
                    out.push(json!({ "type": "merge", "path": self.path(&t.id, &["loot"]), "value": { "state": state } }));
                }
                sub(ui, "Aus dem Pool hineinlegen", |ui| {
                    self.pool(ui, |i| out.push(json!({ "type": "item.grant", "scene": self.v.scene.id, "token": t.id, "item": item_value(i) })));
                });
                sub(ui, "Beute hineinwürfeln", |ui| {
                    for n in [1, 3, 5] {
                        if item(ui, false, format!("{n} Stück")) {
                            out.push(json!({ "type": "pool.loot", "scene": self.v.scene.id, "token": t.id, "count": n, "max": "selten" }));
                        }
                    }
                });
                if !bag && item(ui, false, "Keine Kiste mehr") {
                    out.push(json!({ "type": "del", "path": self.path(&t.id, &["loot"]) }));
                }
            }
        }
        let drawn_by = t.extra.get("by").and_then(Value::as_str);
        if !self.v.gm && single && drawn_by == Some(self.v.me) && item(ui, false, "Wieder wegnehmen") {
            out.push(json!({ "type": "sketch.del", "scene": sc.id, "id": t.id }));
        }
        if self.v.gm {
            if single && t.loot.is_none() && item(ui, false, "Zur Kiste machen") {
                out.push(json!({ "type": "set", "path": self.path(&t.id, &["loot"]), "value": { "state": "closed", "items": {} } }));
                requests.push(Request::Chest { scene: sc.id.clone(), id: t.id.clone() });
            }
            self.arrange(ui, t, tokens, requests, out);
        } else if !t.info.is_empty() {
            note(ui, &t.info);
        }
    }

    // ───────────── Händler ─────────────

    fn merchant(&self, ui: &mut Ui, c: &Char, requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        use pnp_core::shop::{self, CLOSED, NEAR, OPEN};
        let found = shop::get(self.v.state, &c.id);
        let open = |requests: &mut Vec<Request>| requests.push(Request::Shop { shop: c.id.clone() });
        match found {
            Some(x) if self.v.gm => {
                if item(ui, false, "Laden …") {
                    open(requests);
                }
                let on = x.mode == OPEN;
                if item(ui, on, "Laden für alle geöffnet") {
                    out.push(json!({ "type": "shop.set", "shop": c.id, "mode": if on { NEAR } else { OPEN } }));
                }
            }
            Some(x) => {
                if !x.buyers.is_empty() {
                    if item(ui, false, "Handeln …") {
                        open(requests);
                    }
                } else if x.mode == CLOSED {
                    note(ui, "Der Laden ist geschlossen.");
                } else {
                    note(ui, "Tritt näher, um zu handeln.");
                }
            }
            None if self.v.gm && c.kind == "npc" => sub(ui, "Laden einrichten", |ui| {
                for k in &pnp_rules::shop::KINDS {
                    if item(ui, false, k.name) {
                        out.push(json!({ "type": "shop.add", "char": c.id, "art": k.id }));
                        open(requests);
                    }
                }
            }),
            None => {}
        }
    }

    // ───────────── Leeres Feld ─────────────

    fn new_chest(&self, ui: &mut Ui, requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        sub(ui, "Kiste hinstellen", |ui| {
            for (name, art) in CHESTS {
                if art.starts_with("ui:") && !crate::design::has_picture(&art[3..]) {
                    continue;
                }
                if item(ui, false, name) {
                    let (x, y) = self.cell();
                    let t = Token { name: name.into(), art: art.into(), layer: "prop".into(), x, y, loot: Some(Default::default()), ..Token::new() };
                    requests.push(Request::Chest { scene: self.v.scene.id.clone(), id: t.id.clone() });
                    self.put_token(t, out);
                }
            }
        });
        sub(ui, "Aus dem Pool hierher legen", |ui| {
            self.pool(ui, |i| {
                let (x, y) = self.cell();
                out.push(json!({ "type": "item.grant", "scene": self.v.scene.id, "x": x, "y": y, "item": item_value(i) }));
            });
        });
        sub(ui, "Beute würfeln", |ui| {
            let (x, y) = self.cell();
            for n in [1, 3, 5] {
                if item(ui, false, format!("{n} Stück als Beutel")) {
                    out.push(json!({ "type": "pool.loot", "scene": self.v.scene.id, "x": x, "y": y, "count": n, "max": "selten" }));
                }
            }
        });
    }

    /// Spielleitung: Probe verlangen und Zielwerte hinterlegen.
    fn lock_items(&self, ui: &mut Ui, goal: Goal, what: &str, requests: &mut Vec<Request>) {
        let trap = goal.art == "falle";
        let (verb, tag) = if trap { ("entschärfen", "falle") } else { ("knacken", "schloss") };
        if item(ui, false, "Probe verlangen …") {
            let ask = Ask { kind: "fertigkeit".into(), what: "fingerfertigkeit".into(), tag: tag.into(), reason: format!("{what} {verb}"), goal: Some(goal.clone()), ..Ask::default() };
            requests.push(Request::Check(ask));
        }
        if item(ui, false, if trap { "Falle ändern …" } else { "Schwierigkeit festlegen …" }) {
            requests.push(Request::Lock(self.lock_edit(goal, trap)));
        }
    }

    fn lock_edit(&self, goal: Goal, trap: bool) -> LockEdit {
        let key = if goal.art == "tuer" { pnp_core::proben::door_key(&goal.scene, goal.x, goal.y) } else { goal.token.clone() };
        let known = pnp_core::proben::locks(self.v.state).get(&key).cloned();
        // Eine neue Falle ist verborgen und lässt einen Reflexwurf zu
        let new = !known.as_ref().is_some_and(|l| l.trap);
        let hide = new || self.v.scene.tokens.get(&goal.token).is_some_and(|t| t.hidden);
        let l = known.unwrap_or_default();
        let save = if new { "reflex".into() } else { l.save };
        LockEdit { scene: goal.scene, x: goal.x, y: goal.y, token: goal.token, trap, pick: l.pick, force: l.force, damage: l.damage, armed: !l.off, save, save_dc: l.save_dc, cond: l.cond, hide }
    }

    fn door(&self, ui: &mut Ui, requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let (x, y) = cell_of(self.w);
        let sc = self.v.scene;
        let ch = usize::try_from(y).ok().and_then(|y| sc.rows.get(y)).and_then(|r| usize::try_from(x).ok().and_then(|x| r.chars().nth(x)));
        let Some(door) = ch.and_then(|c| terrain().get(&c)).and_then(|t| t.door.as_deref()) else { return };
        let by = self.own().into_iter().find(|(t, _)| (t.x - (f64::from(x) + 0.5)).hypot(t.y - (f64::from(y) + 0.5)) <= 1.6).map(|(_, c)| c.id.clone());
        let near = self.v.gm || by.is_some();
        if !self.v.gm && !self.v.state.settings.doors {
            note(ui, "Türen öffnet hier die Spielleitung.");
        } else if !near {
            note(ui, "Die Tür ist zu weit weg.");
        } else if item(ui, false, if door == "open" { "Tür schließen" } else { "Tür öffnen" }) {
            out.push(json!({ "type": "door", "scene": sc.id, "x": x, "y": y }));
        }
        // Ob abgeschlossen ist, sieht man der Tür nicht an: beides steht jedem davor offen
        if door != "open" {
            if let Some(c) = by.filter(|_| !self.v.gm) {
                for (label, how) in [("Schloss knacken", "knacken"), ("Tür aufbrechen", "brechen")] {
                    if item(ui, false, label) {
                        out.push(json!({ "type": "probe.try", "scene": sc.id, "x": x, "y": y, "how": how, "char": c }));
                    }
                }
            }
        }
        if self.v.gm {
            let goal = Goal { art: "tuer".into(), scene: sc.id.clone(), x: x.into(), y: y.into(), ..Goal::default() };
            if door == "locked" {
                self.lock_items(ui, goal, "Verschlossene Tür", requests);
            }
            let (label, to) = if door == "locked" { ("Tür aufschließen", "D") } else { ("Tür abschließen", "Q") };
            if item(ui, false, label) {
                out.push(json!({ "type": "terrain.paint", "scene": sc.id, "ch": to, "cells": [x, y] }));
            }
        }
    }

    fn empty(&self, ui: &mut Ui, art: &mut Art, requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let sc = self.v.scene;
        let w = self.w;
        let (x, y) = self.cell();
        let active = sc.id == self.v.state.scene;
        self.door(ui, requests, out);
        if self.v.gm {
            sub(ui, "Händler hinstellen", |ui| {
                for k in &pnp_rules::shop::KINDS {
                    if item(ui, false, k.name) {
                        out.push(json!({ "type": "shop.add", "scene": sc.id, "x": x, "y": y, "art": k.id }));
                    }
                }
            });
        }
        let placed: std::collections::HashSet<&str> = sc.tokens.values().map(|t| t.char.as_str()).collect();
        let mut free: Vec<&Char> = self
            .v
            .state
            .chars
            .values()
            .filter(|c| !placed.contains(c.id.as_str()) && (self.v.gm || c.owners.get(self.v.me) == Some(&true)))
            .collect();
        free.sort_by_key(|c| (c.kind != "pc", c.name.to_lowercase()));
        if self.v.gm {
            if crate::design::has_picture("props/eiche") {
                ui.menu_button("Gegenstand hinstellen", |ui| {
                    ui.set_width(372.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        for (file, name) in crate::art::PROPS {
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(58.0, 58.0), egui::Sense::click());
                            let hot = crate::design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.14);
                            ui.painter().rect_filled(r, 2, theme::FIELD);
                            crate::design::corners(ui.painter(), r, 8.0, egui::Stroke::new(1.5, theme::LINE_2.lerp_to_gamma(theme::BRASS_HI, hot)));
                            art.picture(ui.painter(), &format!("ui:props/{file}"), r.shrink(6.0 - 3.0 * hot));
                            if resp.on_hover_text(name).clicked() {
                                self.put_token(Token { name: name.into(), art: format!("ui:props/{file}"), layer: "prop".into(), x, y, ..Token::new() }, out);
                                ui.close();
                            }
                        }
                    });
                });
            }
            self.new_chest(ui, requests, out);
            if !free.is_empty() {
                sub(ui, "Figur hierher stellen", |ui| {
                    for c in free.iter().take(60) {
                        if item(ui, false, &c.name) {
                            self.put_token(Token { name: c.name.clone(), art: c.art.clone(), color: c.color.clone(), char: c.id.clone(), x, y, ..Token::new() }, out);
                        }
                    }
                });
            }
            sub(ui, "Neu erschaffen", |ui| {
                for (label, monster) in [("Nebenfigur …", false), ("Monster …", true)] {
                    if item(ui, false, label) {
                        requests.push(Request::NewFigure { scene: sc.id.clone(), x, y, monster });
                    }
                }
            });
            let heroes: Vec<&Token> = sc.tokens.values().filter(|t| !t.locked && self.v.state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).collect();
            if !heroes.is_empty() && item(ui, false, "Gruppe hierher versetzen") {
                let moves: serde_json::Map<String, Value> = heroes
                    .iter()
                    .enumerate()
                    .map(|(n, t)| {
                        let (dx, dy) = ((n % 3) as f64, (n / 3) as f64);
                        (t.id.clone(), json!([(x + dx).min(sc.w as f64 - 0.5), (y + dy).min(sc.h as f64 - 0.5)]))
                    })
                    .collect();
                out.push(json!({ "type": "tokens.move", "scene": sc.id, "moves": moves }));
            }
            if sc.fog.mode != "off" {
                sub(ui, "Nebel hier", |ui| {
                    for (label, on, r) in [("Aufdecken (klein)", true, 1), ("Aufdecken (groß)", true, 4), ("Verdecken (klein)", false, 1), ("Verdecken (groß)", false, 4)] {
                        if item(ui, false, label) {
                            let (cx, cy) = cell_of(w);
                            let cells: Vec<i32> = (-r..=r).flat_map(|dy| (-r..=r).flat_map(move |dx| [cx + dx, cy + dy])).collect();
                            out.push(json!({ "type": "fog.paint", "scene": sc.id, "on": on, "cells": cells }));
                        }
                    }
                });
            }
            let (cx, cy) = cell_of(w);
            if let Some(c) = super::layers::cell(self.rows, cx, cy) {
                if let Some(t) = terrain().get(&c) {
                    if item(ui, false, format!("„{}“ aufnehmen und malen", t.name)) {
                        requests.push(Request::Terrain(c));
                    }
                }
            }
        } else {
            if let Some((t, _)) = self.own().first() {
                let may = !t.locked && !self.v.state.settings.locked && pnp_core::vision::can_walk(sc, (t.x, t.y), (x, y));
                if may && item(ui, false, format!("Hierhin gehen · {}", self.distance(t, &Token { x, y, ..Token::default() }))) {
                    out.push(json!({ "type": "token.move", "scene": sc.id, "id": t.id, "x": x, "y": y }));
                } else if !may {
                    note(ui, &format!("Abstand: {} – da kommst du nicht hin.", self.distance(t, &Token { x, y, ..Token::default() })));
                }
            }
            if active {
                for c in &free {
                    if item(ui, false, format!("{} auf die Karte", c.name)) {
                        out.push(json!({ "type": "token.place", "char": c.id }));
                    }
                }
            }
        }
    }

    fn drawings(&self, ui: &mut Ui, under: Option<String>, requests: &mut Vec<Request>, out: &mut Vec<Value>) {
        let sc = self.v.scene;
        ui.separator();
        if self.v.gm || self.v.state.settings.draw {
            if item(ui, false, "Hier etwas schreiben …") {
                requests.push(Request::Text { scene: sc.id.clone(), x: f64::from(self.w.x), y: f64::from(self.w.y) });
            }
            if item(ui, false, "Hier zeichnen") {
                requests.push(Request::Draw);
            }
        }
        if let Some(id) = under {
            if item(ui, false, "Diese Zeichnung entfernen") {
                out.push(json!({ "type": "draw.del", "scene": sc.id, "id": id }));
            }
        }
        let mine: Vec<&String> = sc.draws.values().filter(|d| self.v.gm || d.by == self.v.me).map(|d| &d.id).collect();
        if mine.len() > 1 && item(ui, false, if self.v.gm { "Alle Zeichnungen entfernen" } else { "Meine Zeichnungen entfernen" }) {
            out.extend(mine.iter().map(|id| json!({ "type": "draw.del", "scene": sc.id, "id": id })));
        }
    }
}

impl MapView {
    pub(super) fn context_menu(&mut self, resp: &Response, art: &mut Art, v: &View, out: &mut Vec<Value>) {
        if self.swallow_menu {
            // bis die rechte Taste wieder oben ist
            self.swallow_menu = !resp.secondary_clicked() && resp.ctx.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
            return;
        }
        let (w, hit) = self.context.clone();
        let mut requests = Vec::new();
        resp.context_menu(|ui| {
            ui.set_min_width(200.0);
            compact(ui);
            let height = (ui.ctx().content_rect().height() - 40.0).max(200.0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
            let sc = v.scene;
            let active = sc.id == v.state.scene;
            let menu = Menu { v, w, rows: &self.rows };
            if let Some(t) = hit.as_deref().and_then(|id| sc.tokens.get(id)) {
                let ids: Vec<String> = if v.gm && self.selection.contains(&t.id) { self.selection.iter().cloned().collect() } else { vec![t.id.clone()] };
                let tokens: Vec<&Token> = ids.iter().filter_map(|i| sc.tokens.get(i)).collect();
                let name = if tokens.len() > 1 { format!("{} ausgewählt", tokens.len()) } else if !t.name.is_empty() { t.name.clone() } else if t.layer == "prop" { "Gegenstand".into() } else { "Figur".into() };
                header(ui, &name);
                if tokens.len() == 1 {
                    let token = if v.owns(t) { String::new() } else { t.id.clone() };
                    menu.act(ui, token, None, &mut requests);
                }
                if t.layer == "prop" {
                    menu.prop(ui, t, &tokens, &mut requests, out);
                } else {
                    menu.figure(ui, art, t, &tokens, &mut requests, out);
                }
            } else {
                let (x, y) = cell_of(w);
                menu.act(ui, String::new(), Some((x.into(), y.into())), &mut requests);
                menu.empty(ui, art, &mut requests, out);
                menu.drawings(ui, self.drawing_at(v, w), &mut requests, out);
            }
            let clicked: Vec<&Token> = hit.as_deref().and_then(|id| sc.tokens.get(id)).map(|t| if v.gm && self.selection.contains(&t.id) { self.selection.iter().filter_map(|i| sc.tokens.get(i)).collect() } else { vec![t] }).unwrap_or_default();
            super::exits::menu(ui, v, w, &clicked, &mut requests, out);
            ui.separator();
            if v.gm && active && item(ui, false, "Alle hierhin blicken lassen") {
                out.push(json!({ "type": "focus", "x": w.x, "y": w.y }));
            }
            if active && item(ui, false, "Hierhin zeigen") {
                out.push(json!({ "type": "ping", "x": w.x, "y": w.y }));
            }
            });
        });
        for r in requests {
            match r {
                Request::Terrain(c) => {
                    self.opts.terrain = c;
                    self.opts.tool = Tool::Paint;
                }
                Request::Draw => {
                    self.opts.tool = Tool::Draw;
                    if self.opts.pen.pen == Pen::Erase {
                        self.opts.pen.pen = Pen::Free;
                    }
                }
                other => self.requests.push(other),
            }
        }
    }
}
