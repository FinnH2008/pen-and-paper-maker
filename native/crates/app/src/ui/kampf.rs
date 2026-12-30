//! Reiter „Kampf“: Reihenfolge, Züge, Angriffe und Zauber, Korrekturen der Spielleitung und Gegner zum
//! Hinstellen. Gerechnet wird beim Gastgeber (`pnp_rules::fight`); hier wird nur gefragt und gezeigt.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::map::effects::Aim;
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use egui::{vec2, Color32, RichText, Ui};
use pnp_core::{turn_order, Campaign, Combatant};
use pnp_rules::fight::{self, area_of, Area, Fighter, Power};
use pnp_rules::monsters::{Monster, MonsterAttack};
use serde_json::{json, Value};

pub struct Kampf {
    /// gewählter Angriff oder Zauber; der Tisch reicht ihn an die Karte weiter
    pub aim: Option<Aim>,
    /// gewählte Figur (Kennung)
    selected: String,
    /// zuletzt auf der Karte Angeklicktes
    clicked: String,
    search: String,
    crazy: String,
    cond: String,
    hidden_spawn: bool,
    form: Option<Box<Monster>>,
}

impl Default for Kampf {
    fn default() -> Self {
        Kampf { aim: None, selected: String::new(), clicked: String::new(), search: String::new(), crazy: String::new(), cond: "veraengstigt".into(), hidden_spawn: false, form: None }
    }
}

/// Ein Porträt in der Leiste.
struct Face<'a> {
    cid: &'a str,
    art: &'a str,
    color: &'a str,
    name: &'a str,
    turn: bool,
    init: Option<f64>,
}

const GOLD: Color32 = Color32::from_rgb(0xff, 0xd2, 0x6a);

fn cost_text(cost: &str) -> &str {
    match cost {
        "1" => "1 Aktion",
        "2" => "2 Aktionen",
        "3" => "3 Aktionen",
        "R" => "Reaktion",
        "ritual" => "Ritual",
        _ => cost,
    }
}

fn pretty(formula: &str, level: i32) -> String {
    let f = formula.replace("(floor((@stufe+1)/2))", &((level.max(1) + 1) / 2).to_string());
    pnp_core::dice::pretty(&f)
}

/// Werte eines Gegners nach Stufe, als Ausgangspunkt für eigene.
fn suggest(m: &mut Monster) {
    let l = m.level.clamp(-1, 20);
    (m.hp, m.ac) = ((14 + l * 15).max(8), 15 + l * 3 / 2);
    (m.fort, m.reflex, m.will) = (6 + l * 3 / 2, 6 + l * 3 / 2, 5 + l * 3 / 2);
    (m.perception, m.speed) = (5 + l * 3 / 2, 6);
    let dice = 1 + (l.max(0) / 5);
    if let Some(a) = m.attacks.first_mut() {
        (a.bonus, a.damage) = (8 + l * 3 / 2, format!("{dice}d8+{}", (2 + l / 2).max(1)));
    }
}

/// Drei Rauten für Aktionen, ein Kreis für die Reaktion.
fn buff_text(b: &pnp_rules::talent::Buff, cat: &pnp_rules::Catalog) -> String {
    let what = pnp_rules::talent::target_name(&b.z, cat);
    let value = if b.wuerfel.is_empty() { format!("{:+}", b.w) } else { format!("+{}", b.wuerfel) };
    let plain = matches!(b.z.as_str(), "stand" | "zorn" | "zauberweite" | "zauberflaeche" | "markiert");
    if plain || (b.w == 0 && b.wuerfel.is_empty()) { what } else { format!("{what} {value}") }
}

fn pips(ui: &mut Ui, e: &Combatant) {
    let n = e.actions.max(3);
    let (r, resp) = ui.allocate_exact_size(vec2(f32::from(n) * 17.0 + 22.0, 16.0), egui::Sense::hover());
    let p = ui.painter();
    for i in 0..n {
        let c = r.left_center() + vec2(8.0 + f32::from(i) * 17.0, 0.0);
        let on = widgets::soft(ui.ctx(), resp.id.with(("aktion", i)), i < e.actions, 0.25);
        let dim = Color32::from_rgb(0x2b, 0x33, 0x33);
        widgets::diamond(p, c, 8.0, Color32::BLACK);
        widgets::diamond(p, c, 6.5, dim.lerp_to_gamma(GOLD, on));
    }
    let c = r.right_center() - vec2(8.0, 0.0);
    p.circle(c, 6.0, if e.reaction { Color32::from_rgb(0x7f, 0xc8, 0xe8) } else { Color32::from_rgb(0x2b, 0x33, 0x33) }, egui::Stroke::new(1.5, Color32::BLACK));
    widgets::tip(resp, &format!("{} Aktion(en) · Reaktion {}", e.actions, if e.reaction { "bereit" } else { "verbraucht" }));
}

fn line(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).font(body(13.5)).color(theme::INK_2));
}

impl Kampf {
    /// Ein Klick auf eine Figur der Karte wählt sie auch hier.
    pub fn follow(&mut self, cid: &str) {
        if self.clicked != cid {
            self.clicked = cid.to_string();
            if !cid.is_empty() {
                self.selected = cid.to_string();
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("kampf").auto_shrink(false).show(ui, |ui| {
            let gm = s.is_gm();
            let state = &s.state;
            let me = s.me();
            let mine: Vec<&str> = state.chars.values().filter(|c| c.owners.get(me) == Some(&true)).map(|c| c.id.as_str()).collect();
            self.header(ui, shell, s, view, &mine, out);
            let cb = &state.combat;
            let current = cb.list.get(&cb.turn).map(|e| e.char.clone()).unwrap_or_default();
            if cb.on {
                let order: Vec<&Combatant> = turn_order(cb);
                let list: Vec<Face> = order.iter().map(|e| Face { cid: &e.char, art: &e.art, color: &e.color, name: &e.name, turn: e.id == cb.turn, init: e.init }).collect();
                self.strip(ui, shell, state, gm, &mine, &list);
            } else if gm {
                // ohne Kampf: alle Figuren der Karte, etwa zum Zaubern
                let tokens = state.scenes.get(view).into_iter().flat_map(|sc| sc.tokens.values());
                let list: Vec<Face> = tokens
                    .filter(|t| t.layer != "prop" && state.chars.contains_key(&t.char))
                    .map(|t| Face { cid: &t.char, art: &t.art, color: &t.color, name: &t.name, turn: t.char == self.selected, init: None })
                    .collect();
                if !list.is_empty() {
                    widgets::hint(ui, "Wer handelt?");
                    self.strip(ui, shell, state, gm, &mine, &list);
                }
            }
            // Wessen Möglichkeiten zeigen wir?
            let actor = if gm {
                let picked = state.chars.contains_key(&self.selected);
                if picked { self.selected.clone() } else { current.clone() }
            } else if mine.contains(&self.selected.as_str()) {
                self.selected.clone()
            } else {
                mine.iter().find(|c| **c == current).or(mine.first()).map_or_else(String::new, |c| c.to_string())
            };
            if !gm && mine.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for id in &mine {
                        let name = &state.chars[*id].name;
                        if btn(name).small().on(actor == *id).show(ui, &mut shell.art).clicked() {
                            self.selected = id.to_string();
                        }
                    }
                });
            }
            let list = |me: &mut Self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>| {
                widgets::section(ui, "Reihenfolge");
                for e in turn_order(cb) {
                    me.row(ui, shell, state, e, gm, mine.contains(&e.char.as_str()), out);
                }
            };
            if let Some(f) = crate::fight::fighter(state, &actor) {
                widgets::slide_in(ui, &actor, vec2(24.0, 0.0), |ui| self.actions(ui, shell, s, view, &actor, &f, out));
                if gm {
                    self.correct(ui, shell, state, &actor, &f, out);
                }
            } else if !gm {
                widgets::hint(ui, "Du hast noch keine Figur. Leg im Reiter „Figuren“ eine an.");
            }
            if cb.on {
                list(self, ui, shell, out);
            }
            if gm {
                self.bestiary(ui, shell, state, view, out);
            }
            ui.add_space(12.0);
        });
    }

    fn header(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, mine: &[&str], out: &mut Vec<Value>) {
        let gm = s.is_gm();
        let cb = &s.state.combat;
        if cb.on {
            let who = cb.list.get(&cb.turn).map_or("Jemand Verborgenes", |e| e.name.as_str());
            widgets::section(ui, &format!("Runde {}", cb.round));
            ui.label(RichText::new(format!("{who} ist am Zug")).font(head(19.0)).color(theme::BRASS_HI));
        } else {
            widgets::section(ui, "Kampf");
        }
        ui.horizontal_wrapped(|ui| {
            if gm && !cb.on {
                if btn("Kampf beginnen").icon("crossed-swords").primary().big().tip("Alle Figuren dieser Karte würfeln Initiative").show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.start", "scene": view }));
                }
            } else if gm {
                if btn("Zurück").small().ghost().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "combat.prev" }));
                }
                if btn("Nächster Zug").icon("hourglass").small().primary().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "combat.next" }));
                    self.selected.clear();
                }
                if cb.list.values().any(|e| e.init.is_none()) && btn("Alle würfeln").small().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.init_all" }));
                }
                if btn("Besiegte entfernen").small().ghost().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.cleanup" }));
                }
                if btn("Kampf beenden").small().danger().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "combat.end" }));
                }
            }
            if gm {
                let labels = fight::undo_labels(&s.state);
                if let Some(last) = labels.last() {
                    if btn("Rückgängig").icon("return-arrow").small().tip(last).show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "fight.undo" }));
                    }
                }
            }
        });
        if !cb.on {
            if !gm {
                widgets::hint(ui, "Gerade ist Frieden. Zaubern kannst du trotzdem.");
            }
            return;
        }
        if !gm {
            for cid in mine {
                let waiting = cb.list.values().find(|e| e.char == *cid);
                if waiting.is_none_or(|e| e.init.is_none()) && btn("Initiative würfeln!").icon("dice-twenty-faces-twenty").primary().big().wide().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "init.roll", "char": cid }));
                }
            }
        }
    }

    /// Die Reihenfolge auf einen Blick; Klick wählt die Figur.
    fn strip(&mut self, ui: &mut Ui, shell: &mut Shell, state: &Campaign, gm: bool, mine: &[&str], list: &[Face]) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for e in list {
                let size = if e.turn { 52.0 } else { 38.0 };
                let (r, resp) = ui.allocate_exact_size(vec2(size, 52.0), egui::Sense::click());
                let r = egui::Rect::from_center_size(r.center(), vec2(size, size));
                widgets::portrait(ui, &mut shell.art, e.art, e.color, e.name, r);
                if fight::health(state, e.cid).is_some_and(|h| h.0 <= 0 && h.1 > 0) {
                    ui.painter().rect_filled(r.shrink(size * 0.12), 2, Color32::from_black_alpha(190));
                    shell.art.paint(ui.painter(), "gi:skeleton", r.shrink(size * 0.22), Color32::WHITE);
                }
                if e.turn {
                    ui.painter().rect_stroke(r, 4, egui::Stroke::new(2.0, GOLD), egui::StrokeKind::Inside);
                }
                let tip = e.init.map_or_else(|| e.name.to_string(), |i| format!("{} · Initiative {i:.0}", e.name));
                if widgets::tip(resp, &tip).clicked() && (gm || mine.contains(&e.cid)) {
                    self.selected = e.cid.to_string();
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, ui: &mut Ui, shell: &mut Shell, state: &Campaign, e: &Combatant, gm: bool, mine: bool, out: &mut Vec<Value>) {
        let turn = e.id == state.combat.turn;
        let ch = state.chars.get(&e.char);
        let health = fight::health(state, &e.char);
        let down = health.is_some_and(|h| h.0 <= 0 && h.1 > 0);
        let accent = if turn { GOLD } else { theme::hex(&e.color) };
        let resp = ui.scope(|ui| {
            widgets::card(ui, &e.id, accent, turn, |ui| {
                ui.horizontal(|ui| {
                    let size = if turn { 52.0 } else { 38.0 };
                    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
                    widgets::portrait(ui, &mut shell.art, &e.art, &e.color, &e.name, rect);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            let init = e.init.map_or("–".into(), |i| format!("{i:.0}"));
                            ui.label(RichText::new(init).font(head(17.0)).color(GOLD));
                            let name = if down { format!("☠ {}", e.name) } else if e.hidden { format!("{} (verdeckt)", e.name) } else { e.name.clone() };
                            ui.add(egui::Label::new(RichText::new(name).font(bold(15.0)).color(if down { theme::INK_2 } else { theme::INK })).truncate());
                        });
                        // Werte fremder Gegner bleiben geheim
                        if let Some((cur, max, temp)) = health.filter(|h| h.1 > 0 && (gm || mine || ch.is_some_and(|c| c.kind == "pc"))) {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 15.0), egui::Sense::hover());
                            let text = if temp > 0 { format!("{cur} / {max}  (+{temp})") } else { format!("{cur} / {max}") };
                            widgets::bar(ui, egui::Id::unique(("kampf-lp", &e.id)), r, cur.max(0) as f32 / max as f32, &text);
                        }
                        ui.horizontal_wrapped(|ui| {
                            pips(ui, e);
                            if e.shield {
                                ui.label(RichText::new("Schild").font(bold(12.0)).color(Color32::from_rgb(0x8f, 0xc7, 0xff)));
                            }
                            let conds = ch.map(fight::conditions).unwrap_or_default();
                            for (id, stage) in &conds {
                                let def = state.system.conditions.iter().find(|c| &c.id == id).or_else(|| crate::fight::condition(id));
                                let name = def.map_or(id.as_str(), |d| d.name.as_str());
                                let text = if *stage > 1 { format!("{name} {stage}") } else { name.to_string() };
                                let color = def.map_or(theme::BRASS, |d| theme::hex(&d.color)).lerp_to_gamma(Color32::WHITE, 0.45);
                                ui.label(RichText::new(text).font(bold(12.0)).color(color));
                            }
                        });
                    });
                });
            });
        });
        let click = ui.interact(resp.response.rect, ui.scope_id().with(("zeile", &e.id)), egui::Sense::click());
        if click.clicked() && (gm || mine) {
            self.selected = e.char.clone();
        }
        if gm && click.secondary_clicked() {
            out.push(json!({ "type": "combat.del", "id": e.id }));
        }
    }

    /// Ein Angriff oder Zauber wird zum Zielen auf die Karte gelegt.
    #[allow(clippy::too_many_arguments)]
    fn take_aim(&mut self, shell: &mut Shell, s: &Session, view: &str, cid: &str, label: String, range: u16, area: Area, figure: bool, color: Color32, action: Value) {
        let from = s.state.scenes.get(view).and_then(|sc| sc.tokens.values().find(|t| t.char == cid)).map(|t| t.id.clone());
        match from {
            Some(from) => self.aim = Some(Aim { label, color, from, range, area, figure, action, repeat: false }),
            None => shell.toasts.error("Die Figur steht nicht auf dieser Karte."),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn actions(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, cid: &str, f: &Fighter, out: &mut Vec<Value>) {
        let state = &s.state;
        let cb = &state.combat;
        let entry = cb.list.values().find(|e| e.char == cid);
        let my_turn = entry.is_some_and(|e| e.id == cb.turn);
        let left = entry.filter(|_| cb.on).map(|e| e.actions);
        let allowed = s.is_gm() || !cb.on || my_turn;
        let name = state.chars.get(cid).map_or("", |c| c.name.as_str());
        widgets::divider(ui);
        ui.label(RichText::new(name).font(head(19.0)).color(theme::INK));
        line(ui, format!("RK {} · Zäh {:+} · Reflex {:+} · Wille {:+} · Tempo {}", f.armor(entry.is_some_and(|e| e.shield)), f.fort, f.reflex, f.will, f.speed));
        if !allowed {
            widgets::hint(ui, "Du bist gleich wieder dran.");
        }
        if let Some(e) = entry.filter(|e| cb.on && my_turn && e.speed > 0 && !s.is_gm()) {
            let left = (e.steps + f64::from(e.actions) * f64::from(e.speed)).floor();
            widgets::hint(ui, format!("Bewegung: noch {left} Felder in diesem Zug – zieh deine Figur auf der Karte."));
        }
        widgets::section(ui, "Angriffe");
        for (i, a) in f.attacks.iter().enumerate() {
            let can = allowed && left != Some(0);
            let penalty = entry.filter(|_| cb.on).map_or(0, |e| pnp_rules::play::multiple_attack_penalty(e.attacks, a.agile));
            let dist = if a.range > 1 { format!(" · {} Felder", a.range) } else { String::new() };
            let text = format!("{}  {:+}  ·  {} {}{dist}", a.name, a.bonus + penalty, pretty(&a.damage, f.level), a.dtype);
            let icon = if a.range > 1 { "bow-arrow" } else { "broadsword" };
            ui.horizontal(|ui| {
                let act = json!({ "type": "fight.attack", "who": cid, "scene": view, "attack": i });
                if btn(&text).icon(icon).small().enabled(can).show(ui, &mut shell.art).clicked() {
                    self.take_aim(shell, s, view, cid, a.name.clone(), a.range, Area::None, true, Color32::from_rgb(0xf2, 0xe6, 0xc4), act.clone());
                }
                if cb.on && !my_turn && entry.is_some_and(|e| e.reaction) && a.range <= 1 && btn("Reaktion").small().ghost().tip("Gelegenheitsschlag außerhalb des eigenen Zuges").show(ui, &mut shell.art).clicked() {
                    let mut act = act;
                    act["reaction"] = true.into();
                    self.take_aim(shell, s, view, cid, format!("{} (Reaktion)", a.name), a.range, Area::None, true, GOLD, act);
                }
            });
        }
        if !f.powers.is_empty() {
            widgets::section(ui, "Zauber");
            for (i, p) in f.powers.iter().enumerate() {
                self.spell_card(ui, shell, s, view, cid, f, i, p, allowed, left, out);
            }
        }
        self.abilities(ui, shell, s, view, cid, f, allowed, left, out);
        widgets::section(ui, "Weitere Aktionen");
        let can = allowed && left != Some(0);
        ui.horizontal_wrapped(|ui| {
            let mut act = |ui: &mut Ui, shell: &mut Shell, text: &str, icon: &str, what: &str, on: bool| {
                if btn(text).icon(icon).small().enabled(on).show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.act", "who": cid, "what": what }));
                }
            };
            if f.shield > 0 {
                act(ui, shell, "Schild heben", "shield", "schild", can && !entry.is_some_and(|e| e.shield));
            }
            act(ui, shell, "Schreiten", "footsteps", "schritt", can);
            if f.conds.contains_key("liegend") {
                act(ui, shell, "Aufstehen", "boots", "aufstehen", can);
            }
            act(ui, shell, "Deckung", "shield", "deckung", can);
        });
        ui.horizontal(|ui| {
            widgets::field(ui, widgets::input(&mut self.crazy, "Etwas Verrücktes …").desired_width(190.0).char_limit(120));
            if btn("Versuchen").small().enabled(can && !self.crazy.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                out.push(json!({ "type": "fight.act", "who": cid, "what": "frei", "cost": 2u8.min(left.unwrap_or(2).max(1)), "text": std::mem::take(&mut self.crazy) }));
            }
        });
        if !s.is_gm() && cb.on && my_turn && btn("Zug beenden").icon("hourglass").primary().wide().show(ui, &mut shell.art).clicked() {
            out.push(json!({ "type": "turn.end" }));
        }
    }

    /// Fähigkeiten aus Talenten und Klasse, samt dem, was gerade läuft.
    #[allow(clippy::too_many_arguments)]
    fn abilities(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, cid: &str, f: &Fighter, allowed: bool, left: Option<u8>, out: &mut Vec<Value>) {
        let Some((sheet, cat)) = s.state.chars.get(cid).and_then(|c| crate::fight::sheet_of(&s.state, c)) else { return };
        let list = pnp_rules::talent::abilities(&sheet.build, &cat, &sheet.play);
        if list.is_empty() {
            return;
        }
        widgets::section(ui, "Fähigkeiten");
        if !f.buffs.is_empty() {
            let running: Vec<String> = f.buffs.iter().map(|b| format!("{}: {}", b.name, buff_text(b, &cat))).collect();
            ui.label(RichText::new(running.join(" · ")).font(body(13.0)).color(theme::MOSS));
        }
        ui.horizontal_wrapped(|ui| {
            for a in &list {
                let price: u8 = a.cost.parse().unwrap_or(0);
                let can = (s.is_gm() || a.left != Some(0)) && allowed && left.is_none_or(|n| n >= price);
                let uses = a.left.map_or_else(String::new, |n| format!("  {n}/{}", a.max));
                let cost = if a.cost.is_empty() { String::new() } else { format!("{}  ", cost_text(&a.cost)) };
                let per = match a.per.as_str() {
                    "kampf" => "je Kampf",
                    "tag" => "je Tag",
                    _ => "beliebig oft",
                };
                let tip = format!("{} ({per})", a.desc);
                if btn(&format!("{cost}{}{uses}", a.name)).small().enabled(can).tip(&tip).show(ui, &mut shell.art).on_hover_text(&tip).clicked() {
                    let act = json!({ "type": "talent.use", "who": cid, "scene": view, "talent": a.key });
                    if a.target || a.point {
                        let range = pnp_rules::reach(a, f);
                        self.take_aim(shell, s, view, cid, a.name.clone(), range, Area::None, a.target, GOLD, act);
                    } else {
                        out.push(act);
                    }
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn spell_card(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, cid: &str, f: &Fighter, i: usize, p: &Power, allowed: bool, left: Option<u8>, out: &mut Vec<Value>) {
        let spec = &p.spell.spec;
        let color = theme::hex(&p.spell.color);
        let cost: u8 = spec.actions.parse().unwrap_or(1);
        let can = allowed && (s.is_gm() || (p.left != Some(0) && left.is_none_or(|l| l >= cost)));
        widgets::card(ui, (cid, i), color, false, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width((ui.available_width() - 92.0).max(120.0));
                    ui.add(egui::Label::new(RichText::new(&p.spell.name).font(bold(15.0)).color(color.lerp_to_gamma(Color32::WHITE, 0.35))).truncate());
                    let rank = if p.spell.rank == 0 { "Kniff".into() } else { format!("Rang {}", p.spell.rank) };
                    let rest = p.left.map_or(String::new(), |n| format!(" · noch {n}×"));
                    line(ui, format!("{rank} · {}{rest}", cost_text(&spec.actions)));
                    let dice: Vec<String> = p.effects.iter().filter(|e| !e.2.is_empty()).map(|e| pretty(&e.2, f.level)).collect();
                    if !dice.is_empty() {
                        line(ui, dice.join(" + "));
                    }
                });
                let resp = btn("Wirken").small().enabled(can).show(ui, &mut shell.art);
                if resp.clicked() {
                    let act = json!({ "type": "fight.cast", "who": cid, "scene": view, "spell": i });
                    let area = area_of(&spec.form, spec.area);
                    let teleport = p.effects.iter().find(|e| e.0 == "teleport");
                    if let Some(t) = teleport.filter(|_| spec.form == "selbst") {
                        self.take_aim(shell, s, view, cid, p.spell.name.clone(), u16::from(t.1.max(1)) * 4, Area::None, false, color, act);
                    } else if spec.form == "selbst" || spec.form == "aura" {
                        out.push(act);
                    } else {
                        let range = if spec.form == "beruehrung" { 1 } else { p.range };
                        let figure = area == Area::None && spec.form != "beschwoerung" && teleport.is_none();
                        self.take_aim(shell, s, view, cid, p.spell.name.clone(), range, area, figure, color, act);
                    }
                }
            });
        })
    }

    /// Korrekturen der Spielleitung an der gewählten Figur.
    fn correct(&mut self, ui: &mut Ui, shell: &mut Shell, state: &Campaign, cid: &str, f: &Fighter, out: &mut Vec<Value>) {
        widgets::section(ui, "Korrigieren");
        ui.horizontal_wrapped(|ui| {
            line(ui, format!("LP {} / {}", f.hp, f.hp_max));
            for d in [-10i32, -5, -1, 1, 5, 10] {
                if btn(&format!("{d:+}")).small().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.hp", "who": cid, "delta": d }));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let name = |id: &str| crate::fight::condition(id).map_or_else(|| id.to_string(), |c| c.name.clone());
            widgets::combo(ui, "kampf-zustand", 170.0, &name(&self.cond), |ui| {
                for c in pnp_rules::Catalog::builtin().conditions.values() {
                    ui.selectable_value(&mut self.cond, c.id.clone(), &c.name);
                }
            });
            let stage = f.conds.get(&self.cond).copied().unwrap_or(0);
            if btn("+").small().show(ui, &mut shell.art).clicked() {
                out.push(json!({ "type": "fight.cond", "who": cid, "cond": self.cond, "stage": stage + 1 }));
            }
            if btn("−").small().enabled(stage > 0).show(ui, &mut shell.art).clicked() {
                out.push(json!({ "type": "fight.cond", "who": cid, "cond": self.cond, "stage": stage - 1 }));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (id, stage) in &f.conds {
                let name = crate::fight::condition(id).map_or(id.as_str(), |c| c.name.as_str());
                if btn(&format!("{name} {stage} ✕")).small().ghost().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.cond", "who": cid, "cond": id, "stage": 0 }));
                }
            }
        });
        if let Some(e) = state.combat.list.values().find(|e| e.char == cid) {
            ui.horizontal_wrapped(|ui| {
                if btn("Aktion +1").small().enabled(e.actions < 4).show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.turn", "who": cid, "actions": e.actions + 1 }));
                }
                if btn("Reaktion zurück").small().enabled(!e.reaction).show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "fight.turn", "who": cid, "reaction": true }));
                }
                if btn("Initiative +1").small().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "combat.set", "id": e.id, "init": e.init.unwrap_or(0.0) + 1.0 }));
                }
                if btn("−1").small().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "combat.set", "id": e.id, "init": e.init.unwrap_or(0.0) - 1.0 }));
                }
                if btn("Aus dem Kampf").small().danger().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "combat.del", "id": e.id }));
                }
            });
        }
    }

    fn bestiary(&mut self, ui: &mut Ui, shell: &mut Shell, state: &Campaign, view: &str, out: &mut Vec<Value>) {
        widgets::divider(ui);
        widgets::section(ui, "Gegner hinstellen");
        widgets::field(ui, widgets::input(&mut self.search, "Suchen …"));
        widgets::toggle(ui, &mut self.hidden_spawn, "Verdeckt hinstellen");
        if btn(if self.form.is_some() { "Formular schließen" } else { "Eigenen Gegner bauen" }).icon("evil-minion").small().wide().show(ui, &mut shell.art).clicked() {
            self.form = match self.form {
                Some(_) => None,
                None => {
                    let attack = MonsterAttack { name: "Hieb".into(), dtype: "Hieb".into(), ..MonsterAttack::default() };
                    let mut m = Monster { level: 1, art: "gi:evil-minion".into(), color: "#a33b3b".into(), size: 1.0, attacks: vec![attack], ..Monster::default() };
                    suggest(&mut m);
                    Some(Box::new(m))
                }
            };
        }
        if self.form.is_some() {
            self.form_ui(ui, shell, out);
        }
        let want = self.search.trim().to_lowercase();
        for m in fight::bestiary(state).iter().filter(|m| m.name.to_lowercase().contains(&want)) {
            let own = fight::is_own_monster(state, &m.id);
            widgets::card(ui, &m.id, theme::hex(&m.color), false, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::hover());
                    widgets::portrait(ui, &mut shell.art, &m.art, &m.color, &m.name, rect);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width((ui.available_width() - 96.0).max(110.0));
                        ui.add(egui::Label::new(RichText::new(&m.name).font(bold(14.5)).color(theme::INK)).truncate());
                        line(ui, format!("Stufe {} · {} LP · RK {}", m.level, m.hp, m.ac));
                    });
                    ui.vertical(|ui| {
                        if btn("Stellen").small().tip(&m.text).show(ui, &mut shell.art).clicked() {
                            let action = json!({ "type": "fight.spawn", "scene": view, "monster": m.id, "hidden": self.hidden_spawn });
                            self.aim = Some(Aim { label: format!("{} hinstellen (mehrfach möglich)", m.name), color: theme::hex(&m.color), from: String::new(), range: 100, area: Area::None, figure: false, action, repeat: true });
                        }
                        if own {
                            ui.horizontal(|ui| {
                                if btn("").icon("pencil").small().ghost().tip("Ändern").show(ui, &mut shell.art).clicked() {
                                    self.form = Some(Box::new(m.clone()));
                                }
                                if btn("").icon("cross-mark").small().ghost().tip("Löschen").show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "fight.monster_del", "id": m.id }));
                                }
                            });
                        }
                    });
                });
            });
        }
    }

    fn form_ui(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let Some(m) = &mut self.form else { return };
        widgets::field(ui, widgets::input(&mut m.name, "Name des Gegners").char_limit(40));
        ui.horizontal_wrapped(|ui| {
            for art in ["gi:evil-minion", "gi:goblin-head", "gi:orc-head", "gi:skeleton", "gi:wolf-head", "gi:spider-alt", "gi:dragon-head", "gi:ghost", "gi:troll", "gi:bandit", "gi:witch-face", "gi:slime"] {
                if btn("").icon(&art[3..]).small().on(m.art == art).show(ui, &mut shell.art).clicked() {
                    m.art = art.into();
                }
            }
        });
        let number = |ui: &mut Ui, label: &str, v: &mut i32, lo: i32, hi: i32| {
            ui.horizontal(|ui| {
                ui.add_sized(vec2(100.0, 18.0), egui::Label::new(RichText::new(label).font(body(13.5)).color(theme::INK_2)));
                ui.add(egui::DragValue::new(v).range(lo..=hi).speed(0.2));
            });
        };
        let before = m.level;
        number(ui, "Stufe", &mut m.level, -1, 20);
        if m.level != before {
            suggest(m);
        }
        number(ui, "Lebenspunkte", &mut m.hp, 1, 5000);
        number(ui, "Rüstungsklasse", &mut m.ac, 5, 60);
        number(ui, "Zähigkeit", &mut m.fort, -5, 50);
        number(ui, "Reflex", &mut m.reflex, -5, 50);
        number(ui, "Wille", &mut m.will, -5, 50);
        number(ui, "Wahrnehmung", &mut m.perception, -5, 50);
        number(ui, "Tempo", &mut m.speed, 1, 40);
        if let Some(a) = m.attacks.first_mut() {
            widgets::field(ui, widgets::input(&mut a.name, "Name des Angriffs").char_limit(30));
            number(ui, "Angriffsbonus", &mut a.bonus, -5, 60);
            widgets::field(ui, widgets::input(&mut a.damage, "Schaden, z. B. 1d8+3").char_limit(40));
            let mut range = i32::from(a.range.max(1));
            number(ui, "Reichweite", &mut range, 1, 100);
            a.range = range as u16;
        }
        let mut size = m.size.max(1.0) as i32;
        number(ui, "Größe (Felder)", &mut size, 1, 4);
        m.size = f64::from(size);
        if btn("Speichern").icon("check-mark").primary().enabled(!m.name.trim().is_empty()).show(ui, &mut shell.art).clicked() {
            out.push(json!({ "type": "fight.monster_save", "monster": m.as_ref() }));
            self.form = None;
        }
    }
}
