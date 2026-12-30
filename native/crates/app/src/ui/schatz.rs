//! Reiter „Schatz“: Vorrat und Vorschläge (Spielleitung), Inventar und eigene Ideen (Mitspieler).
use super::gegenstand::{self as item, Form};
use super::handel::{Handel, Trade};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{vec2, Ui};
use pnp_core::state::{Item, Proposal, Token};
use pnp_core::util::uid;
use pnp_core::{Char, FieldValue};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub struct Schatz {
    page: usize,
    /// Gegenstand im Vorrat, der gerade bearbeitet wird
    edit: Option<(String, Form)>,
    /// Spielleitung ändert einen Vorschlag
    change: Option<(String, Form)>,
    /// Vorschlag eines Mitspielers
    idea: Option<Form>,
    note: String,
    comments: HashMap<String, String>,
    char: String,
    target: String,
    /// (Figur, Gegenstand), bei dem „Wegwerfen“ gerade nachfragt
    discard: Option<(String, String)>,
    filter: String,
    /// Filter im Pool: Gruppe (0 = alle) und Seltenheit (0 = alle)
    group: usize,
    rarity: usize,
    /// wohin „Geben/Hinlegen“ und die gewürfelte Beute gehen: "c:Figur", "t:Kiste" oder "neu"
    dest: String,
    loot_count: u32,
    loot_max: Option<usize>,
    /// Gegenstand einer Figur, den die Spielleitung gerade ändert (Figur, Gegenstand)
    item_edit: Option<(String, String, Form)>,
    silver: u32,
    /// gewünschter Handel (holt sich die Tischansicht ab)
    pub trade: Option<Trade>,
}

/// Ziele für Pool und Beute: Figuren, Kisten auf der Karte, neuer Beutel.
fn destinations(s: &Session, view: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = chars(s, false).iter().map(|c| (format!("c:{}", c.id), format!("Inventar: {}", c.name))).collect();
    if let Some(sc) = s.state.scenes.get(view) {
        for t in sc.tokens.values().filter(|t| t.loot.is_some()) {
            let name = if t.name.is_empty() { "Kiste" } else { &t.name };
            out.push((format!("t:{}", t.id), format!("In: {name} ({}, {})", t.x.floor(), t.y.floor())));
        }
        out.push(("neu".into(), "Neuer Beutel auf der Karte".into()));
    }
    out
}

/// Wo ein neuer Beutel landet: neben der ersten Heldenfigur, sonst in der Mitte.
fn spot(s: &Session, view: &str) -> (f64, f64) {
    let Some(sc) = s.state.scenes.get(view) else { return (0.5, 0.5) };
    let hero = sc.tokens.values().find(|t| s.state.chars.get(&t.char).is_some_and(|c| c.kind == "pc"));
    hero.map_or((sc.w as f64 / 2.0, sc.h as f64 / 2.0), |t| ((t.x + 1.0).min(sc.w as f64 - 0.5), t.y))
}

/// Die Aktion, die einen Gegenstand ans Ziel legt.
fn place(s: &Session, view: &str, dest: &str, it: &Item) -> Option<Value> {
    if let Some(cid) = dest.strip_prefix("c:") {
        return Some(json!({ "type": "char.set", "id": cid, "path": ["items", uid("i", 10)], "value": item::value(it) }));
    }
    let id = uid("i", 10);
    let stored = Item { id: id.clone(), ..it.clone() };
    if let Some(token) = dest.strip_prefix("t:") {
        return Some(json!({ "type": "set", "path": ["scenes", view, "tokens", token, "loot", "items", id], "value": stored }));
    }
    let (x, y) = spot(s, view);
    let art = if it.art.is_empty() { "gi:knapsack".to_string() } else { it.art.clone() };
    let mut t = Token { name: it.name.clone(), art, color: "#b08d57".into(), layer: "prop".into(), x, y, size: 0.6, ..Token::new() };
    t.extra.insert("bag".into(), true.into());
    let loot = t.loot.insert(Default::default());
    loot.state = "open".into();
    loot.items.insert(id, stored);
    Some(json!({ "type": "set", "path": ["scenes", view, "tokens", t.id.clone()], "value": t }))
}

/// Figuren, die man wählen kann: Helden zuerst.
pub fn chars(s: &Session, own_only: bool) -> Vec<&Char> {
    let me = s.me();
    let mut list: Vec<&Char> = s.state.chars.values().filter(|c| !own_only || c.owners.get(me) == Some(&true)).collect();
    list.sort_by_key(|c| (c.kind != "pc", c.name.to_lowercase()));
    list
}

fn pick(ui: &mut Ui, id: &str, width: f32, current: &mut String, list: &[&Char]) {
    if !list.iter().any(|c| c.id == *current) {
        *current = list.first().map_or(String::new(), |c| c.id.clone());
    }
    let name = list.iter().find(|c| c.id == *current).map_or("–", |c| c.name.as_str()).to_string();
    widgets::combo(ui, id, width, &name, |ui| {
        for c in list {
            ui.selectable_value(current, c.id.clone(), &c.name);
        }
    });
}

fn level_of(s: &Session, cid: &str) -> u8 {
    match pnp_core::field_value(&s.state, cid, "stufe") {
        Some(FieldValue::Num(n)) => n.clamp(1.0, 20.0) as u8,
        _ => 1,
    }
}

fn status_text(p: &Proposal) -> (&'static str, egui::Color32) {
    match p.status.as_str() {
        "ok" => ("Genehmigt", theme::MOSS),
        "changed" => ("Geändert genehmigt", theme::BRASS_HI),
        "no" => ("Abgelehnt", theme::EMBER),
        _ => ("Wartet auf die Spielleitung", theme::INK_2),
    }
}

impl Schatz {
    pub fn open_proposals(s: &Session) -> usize {
        if s.is_gm() {
            s.state.proposals.values().filter(|p| p.status == "open").count()
        } else {
            0
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, handel: &mut Handel, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("schatz").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if s.is_gm() {
                    let open = Self::open_proposals(s);
                    let ideas = if open > 0 { format!("Vorschläge ({open})") } else { "Vorschläge".to_string() };
                    widgets::segmented(ui, &mut self.page, &[(0, "Pool"), (1, ideas.as_str()), (2, "Inventare")]);
                    ui.add_space(6.0);
                    match self.page {
                        0 => self.library(ui, shell, s, view, out),
                        1 => self.decisions(ui, shell, s, out),
                        _ => self.inventory(ui, shell, s, view, handel, out),
                    }
                } else {
                    self.page = self.page.min(1);
                    widgets::segmented(ui, &mut self.page, &[(0, "Inventar"), (1, "Vorschlagen")]);
                    ui.add_space(6.0);
                    if self.page == 0 {
                        self.inventory(ui, shell, s, view, handel, out);
                    } else {
                        self.ideas(ui, shell, s, out);
                    }
                }
            });
        });
    }

    fn library(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) {
        if let Some((id, form)) = &mut self.edit {
            widgets::section(ui, "Gegenstand");
            form.ui(ui, shell);
            ui.add_space(6.0);
            let (mut save, mut cancel) = (false, false);
            ui.horizontal(|ui| {
                save = btn("Speichern").icon("check-mark").primary().enabled(form.valid()).show(ui, &mut shell.art).clicked();
                cancel = btn("Abbrechen").show(ui, &mut shell.art).clicked();
            });
            if save {
                out.push(json!({ "type": "set", "path": ["library", id], "value": item::value(&form.item) }));
            }
            if save || cancel {
                self.edit = None;
            }
            return;
        }
        if btn("Neuer Gegenstand").icon("knapsack").primary().wide().show(ui, &mut shell.art).clicked() {
            self.edit = Some((uid("i", 10), Form::empty()));
        }
        let places = destinations(s, view);
        if !places.iter().any(|p| p.0 == self.dest) {
            self.dest = places.first().map_or(String::new(), |p| p.0.clone());
        }
        widgets::label(ui, "Ziel");
        let chosen = places.iter().find(|p| p.0 == self.dest).map_or("–", |p| p.1.as_str()).to_string();
        widgets::combo(ui, "pool-ziel", ui.available_width(), &chosen, |ui| {
            for (key, name) in &places {
                ui.selectable_value(&mut self.dest, key.clone(), name);
            }
        });

        ui.horizontal_wrapped(|ui| {
            self.loot_count = self.loot_count.clamp(1, 10);
            ui.add(egui::DragValue::new(&mut self.loot_count).range(1..=10).suffix(" Stück"));
            // ohne Wahl bis „selten“
            let mut max = self.loot_max.unwrap_or(2).min(item::RARITIES.len() - 1);
            widgets::combo(ui, "beute-max", 150.0, &format!("bis {}", item::RARITIES[max].1), |ui| {
                for (n, (_, name)) in item::RARITIES.iter().enumerate() {
                    ui.selectable_value(&mut max, n, *name);
                }
            });
            self.loot_max = Some(max);
            if btn("Beute würfeln").small().icon("dice-twenty-faces-twenty").enabled(!self.dest.is_empty()).show(ui, &mut shell.art).clicked() {
                let mut a = json!({ "type": "pool.loot", "count": self.loot_count, "max": item::RARITIES[max].0 });
                if let Some(cid) = self.dest.strip_prefix("c:") {
                    a["char"] = cid.into();
                } else {
                    let (x, y) = spot(s, view);
                    a["scene"] = view.into();
                    a["x"] = x.into();
                    a["y"] = y.into();
                    if let Some(t) = self.dest.strip_prefix("t:") {
                        a["token"] = t.into();
                    }
                }
                out.push(a);
                shell.toasts.info("Beute gewürfelt.");
            }
        });

        widgets::divider(ui);
        widgets::field(ui, widgets::input(&mut self.filter, "Suchen (Name oder Beschreibung)"));
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            let groups = pnp_rules::pool::GROUPS;
            self.group = self.group.min(groups.len());
            let group = self.group.checked_sub(1).map_or("Alle Arten", |n| groups[n]);
            widgets::combo(ui, "pool-art", half, group, |ui| {
                ui.selectable_value(&mut self.group, 0, "Alle Arten");
                for (n, name) in groups.iter().enumerate() {
                    ui.selectable_value(&mut self.group, n + 1, *name);
                }
            });
            self.rarity = self.rarity.min(item::RARITIES.len());
            let rarity = self.rarity.checked_sub(1).map_or("Jede Seltenheit", |n| item::RARITIES[n].1);
            widgets::combo(ui, "pool-selten", half, rarity, |ui| {
                ui.selectable_value(&mut self.rarity, 0, "Jede Seltenheit");
                for (n, (_, name)) in item::RARITIES.iter().enumerate() {
                    ui.selectable_value(&mut self.rarity, n + 1, *name);
                }
            });
        });
        let needle = self.filter.to_lowercase();
        let list: Vec<Item> = pnp_rules::pool::all(&s.state)
            .into_iter()
            .filter(|i| needle.is_empty() || i.name.to_lowercase().contains(&needle) || i.text.to_lowercase().contains(&needle))
            .filter(|i| self.group == 0 || pnp_rules::pool::group_of(i) == pnp_rules::pool::GROUPS[self.group - 1])
            .filter(|i| self.rarity == 0 || i.props.as_ref().map_or("gewoehnlich", |p| p.rarity.as_str()) == item::RARITIES[self.rarity - 1].0)
            .collect();
        widgets::hint(ui, format!("{} Gegenstände", list.len()));
        for it in &list {
            let own = s.state.library.contains_key(&it.id);
            widgets::card(ui, &it.id, it.props.as_ref().map_or(theme::BRASS, |p| item::rarity_color(&p.rarity)), false, |ui| {
                item::row(ui, shell, it);
                ui.horizontal_wrapped(|ui| {
                    if btn("Geben / Hinlegen").small().primary().enabled(!self.dest.is_empty()).show(ui, &mut shell.art).clicked() {
                        out.extend(place(s, view, &self.dest, it));
                        shell.toasts.info(format!("„{}“ verteilt.", it.name));
                    }
                    if btn("Ändern").small().tip(if own { "Deinen Gegenstand ändern" } else { "Ändern; die geänderte Fassung bleibt in deinem Vorrat" }).show(ui, &mut shell.art).clicked() {
                        let id = if own { it.id.clone() } else { uid("i", 10) };
                        self.edit = Some((id, Form::new(it.clone())));
                    }
                    if own {
                        if btn("Kopie").small().show(ui, &mut shell.art).clicked() {
                            let copy = Item { name: format!("{} (Kopie)", it.name), ..it.clone() };
                            out.push(json!({ "type": "set", "path": ["library", uid("i", 10)], "value": item::value(&copy) }));
                        }
                        if btn("Löschen").small().danger().show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "del", "path": ["library", it.id] }));
                        }
                    }
                });
            });
        }
    }

    fn decisions(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let mut list: Vec<&Proposal> = s.state.proposals.values().collect();
        list.sort_by(|a, b| (a.status != "open").cmp(&(b.status != "open")).then(b.n.total_cmp(&a.n)));
        if list.is_empty() {
            widgets::hint(ui, "Noch keine Vorschläge. Mitspieler reichen sie im Reiter „Schatz“ ein.");
        }
        for p in list {
            let who = s.state.players.get(&p.from).map_or("Jemand", |x| x.name.as_str());
            let hero = s.state.chars.get(&p.char).map_or("?", |c| c.name.as_str());
            let open = p.status == "open";
            widgets::card(ui, &p.id, status_text(p).1, open, |ui| {
                ui.label(egui::RichText::new(format!("{who} für {hero}")).font(body(12.5)).color(theme::INK_2));
                item::row(ui, shell, &p.item);
                if !p.note.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(format!("„{}“", p.note)).font(body(13.0)).color(theme::INK)).wrap());
                }
                if !open {
                    ui.colored_label(status_text(p).1, status_text(p).0);
                    if btn("Entfernen").small().ghost().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "prop.withdraw", "id": p.id }));
                    }
                    return;
                }
                let level = level_of(s, &p.char);
                let judged = item::judge(&p.item, level);
                for (n, hint) in judged.hints.iter().enumerate() {
                    let color = if n + 1 == judged.hints.len() { item::verdict_color(judged.verdict) } else { theme::INK_2 };
                    ui.add(egui::Label::new(egui::RichText::new(hint).font(body(12.5)).color(color)).wrap());
                }
                let comment = self.comments.entry(p.id.clone()).or_default();
                widgets::field(ui, widgets::input(comment, "Kommentar (optional)").char_limit(600));
                let mut decide = |verdict: &str, changed: Option<&Item>| {
                    let mut a = json!({ "type": "prop.decide", "id": p.id, "verdict": verdict, "comment": comment.trim() });
                    if let Some(i) = changed {
                        a["item"] = item::value(i);
                    }
                    out.push(a);
                };
                if let Some((id, form)) = self.change.as_mut().filter(|c| c.0 == p.id) {
                    widgets::divider(ui);
                    ui.push_id(id.as_str(), |ui| form.ui(ui, shell));
                    let now = item::judge(&form.item, level);
                    ui.colored_label(item::verdict_color(now.verdict), now.hints.last().cloned().unwrap_or_default());
                    let mut close = false;
                    ui.horizontal(|ui| {
                        if btn("So genehmigen").small().primary().enabled(form.valid()).show(ui, &mut shell.art).clicked() {
                            decide("changed", Some(&form.item));
                            close = true;
                        }
                        close |= btn("Abbrechen").small().show(ui, &mut shell.art).clicked();
                    });
                    if close {
                        self.change = None;
                    }
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if btn("Genehmigen").small().primary().show(ui, &mut shell.art).clicked() {
                        decide("ok", None);
                    }
                    if judged.verdict > pnp_rules::Verdict::Passend && btn("Abschwächen").small().tip("Vorschlag zur Stufe passend machen").show(ui, &mut shell.art).clicked() {
                        self.change = Some((p.id.clone(), Form::new(item::weakened(&p.item, level))));
                    }
                    if btn("Ändern").small().show(ui, &mut shell.art).clicked() {
                        self.change = Some((p.id.clone(), Form::new(p.item.clone())));
                    }
                    if btn("Ablehnen").small().danger().show(ui, &mut shell.art).clicked() {
                        decide("no", None);
                    }
                });
            });
        }
    }

    fn inventory(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, handel: &mut Handel, out: &mut Vec<Value>) {
        let gm = s.is_gm();
        if let Some((cid, iid, form)) = &mut self.item_edit {
            widgets::section(ui, "Gegenstand ändern");
            form.ui(ui, shell);
            let (mut save, mut cancel) = (false, false);
            ui.horizontal(|ui| {
                save = btn("Speichern").icon("check-mark").primary().enabled(form.valid()).show(ui, &mut shell.art).clicked();
                cancel = btn("Abbrechen").show(ui, &mut shell.art).clicked();
            });
            if save {
                out.push(json!({ "type": "set", "path": ["chars", cid, "items", iid], "value": Item { id: iid.clone(), ..form.item.clone() } }));
            }
            if save || cancel {
                self.item_edit = None;
            }
            return;
        }
        let own = chars(s, !gm);
        if own.is_empty() {
            widgets::hint(ui, "Du hast noch keine Figur.");
            return;
        }
        widgets::label(ui, "Figur");
        pick(ui, "inventar", ui.available_width(), &mut self.char, &own);
        let others: Vec<&Char> = chars(s, false).into_iter().filter(|c| c.id != self.char && (gm || c.kind == "pc" || c.owners.get(s.me()) == Some(&true))).collect();
        if !others.is_empty() {
            widgets::label(ui, if gm { "Geben an" } else { "Geben / anwenden bei (wer daneben steht)" });
            pick(ui, "weitergeben", ui.available_width(), &mut self.target, &others);
        }
        let Some(c) = s.state.chars.get(&self.char) else { return };
        handel.list(ui, shell, s, &c.id, out);
        let on_map = s.state.scenes.get(view).is_some_and(|sc| sc.tokens.values().any(|t| t.char == c.id));
        // Angriffe und Zauber legt der Bogen als „skill“ an: würfeln ja, weggeben nein
        let skill = |it: &Item| it.cat == "skill";
        super::gepaeck::meter(ui, &s.state, &c.id, theme::INK);
        let purse = pnp_rules::trade::silver(c);
        if !c.sheet.is_empty() {
            ui.horizontal_wrapped(|ui| {
                widgets::label(ui, &format!("{purse} Silber"));
                if purse > 0 && !others.is_empty() {
                    self.silver = self.silver.clamp(1, purse);
                    ui.add(egui::DragValue::new(&mut self.silver).range(1..=purse));
                    if btn("Silber geben").small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "deal.offer", "from": c.id, "to": self.target, "silver": self.silver }));
                    }
                }
            });
        }
        if !others.is_empty() && btn("Tauschen / mehreres geben …").small().show(ui, &mut shell.art).clicked() {
            self.trade = Some(Trade { from: c.id.clone(), to: self.target.clone(), item: String::new() });
        }
        if c.items.values().all(skill) {
            widgets::hint(ui, "Die Taschen sind leer.");
        }
        for (id, it) in c.items.iter().filter(|(_, i)| !skill(i)) {
            widgets::card(ui, id, it.props.as_ref().map_or(theme::LINE_2, |p| item::rarity_color(&p.rarity)), false, |ui| {
                item::row(ui, shell, it);
                let why = pnp_rules::usable::blocked(&s.state, c, it);
                let lacks = pnp_rules::usable::lacks(c, it);
                let allowed = pnp_rules::usable::excepted(c, &it.name);
                if let Some(text) = &why {
                    ui.add(egui::Label::new(egui::RichText::new(text).font(bold(13.0)).color(theme::EMBER)).wrap());
                } else if let Some(text) = &lacks {
                    widgets::hint(ui, if allowed { format!("Ausnahme erlaubt ({text})") } else { text.clone() });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    let drinks = it.props.as_ref().is_some_and(|p| p.kind == "trank") || it.name.to_lowercase().contains("trank") || it.name.to_lowercase().contains("gegengift");
                    let works = pnp_rules::consume::consumable(it).is_some();
                    if why.is_none() && (drinks || !it.roll.is_empty() || works) && btn(if drinks { "Trinken" } else { "Benutzen" }).small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "item.use", "char": c.id, "item": id }));
                    }
                    let hero = others.iter().find(|o| o.id == self.target && o.kind == "pc");
                    if let Some(o) = hero.filter(|_| works) {
                        if btn(&format!("Bei {} anwenden", o.name)).small().show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "item.use", "char": c.id, "item": id, "on": o.id }));
                        }
                    }
                    if !others.is_empty() && btn("Geben").small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "item.give", "from": c.id, "to": self.target, "item": id, "qty": it.qty.min(1.0) }));
                    }
                    if gm && btn("Ändern").small().show(ui, &mut shell.art).clicked() {
                        self.item_edit = Some((c.id.clone(), id.clone(), Form::new(it.clone())));
                    }
                    if gm && (lacks.is_some() || allowed) && btn(if allowed { "Ausnahme aufheben" } else { "Ausnahme erlauben" }).small().show(ui, &mut shell.art).clicked() {
                        let mut list: Vec<String> = c.extra.get(pnp_rules::usable::ALLOW_KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
                        if allowed {
                            list.retain(|n| n != &it.name);
                        } else {
                            list.push(it.name.clone());
                        }
                        out.push(json!({ "type": "set", "path": ["chars", c.id, pnp_rules::usable::ALLOW_KEY], "value": list }));
                    }
                    if on_map && btn("Ablegen").small().tip("Als Beutel neben die Figur legen").show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "item.drop", "scene": view, "char": c.id, "item": id }));
                    }
                    if gm && btn("In den Vorrat").small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "set", "path": ["library", uid("i", 10)], "value": item::value(it) }));
                    }
                    if self.discard.as_ref().is_some_and(|(a, b)| *a == c.id && b == id) {
                        if btn("Wirklich wegwerfen?").small().danger().show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "char.del", "id": c.id, "path": ["items", id] }));
                            self.discard = None;
                        }
                        if btn("Behalten").small().show(ui, &mut shell.art).clicked() {
                            self.discard = None;
                        }
                    } else if btn("Wegwerfen").small().danger().show(ui, &mut shell.art).clicked() {
                        self.discard = Some((c.id.clone(), id.clone()));
                    }
                });
            });
        }
        if c.items.values().any(|i| skill(i) && !i.roll.is_empty()) {
            widgets::section(ui, "Angriffe und Zauber");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (id, it) in c.items.iter().filter(|(_, i)| skill(i) && !i.roll.is_empty()) {
                    if btn(&it.name).small().tip(&it.roll).show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "item.use", "char": c.id, "item": id }));
                    }
                }
            });
        }
    }

    fn ideas(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let own = chars(s, true);
        if own.is_empty() {
            widgets::hint(ui, "Wähle zuerst eine Figur.");
            return;
        }
        if self.idea.is_none() && btn("Gegenstand vorschlagen").icon("scroll-quill").primary().wide().show(ui, &mut shell.art).clicked() {
            self.idea = Some(Form::empty());
        }
        if let Some(form) = &mut self.idea {
            widgets::label(ui, "Für");
            pick(ui, "vorschlag-figur", ui.available_width(), &mut self.char, &own);
            form.ui(ui, shell);
            widgets::label(ui, "Nachricht an die Spielleitung");
            widgets::field(ui, widgets::input(&mut self.note, "Warum du ihn haben willst").char_limit(600));
            let (mut send, mut cancel) = (false, false);
            ui.horizontal(|ui| {
                send = btn("Einreichen").icon("paper-plane").primary().enabled(form.valid()).show(ui, &mut shell.art).clicked();
                cancel = btn("Verwerfen").show(ui, &mut shell.art).clicked();
            });
            if send {
                out.push(json!({ "type": "prop.submit", "char": self.char, "item": item::value(&form.item), "note": self.note.trim() }));
                shell.toasts.info("Vorschlag eingereicht.");
                self.note.clear();
            }
            if send || cancel {
                self.idea = None;
            }
            widgets::divider(ui);
        }
        let mut list: Vec<&Proposal> = s.state.proposals.values().collect();
        list.sort_by(|a, b| b.n.total_cmp(&a.n));
        for p in list {
            let (text, color) = status_text(p);
            widgets::card(ui, &p.id, color, false, |ui| {
                ui.label(egui::RichText::new(text).font(bold(13.0)).color(color));
                item::row(ui, shell, &p.item);
                if !p.comment.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(format!("Spielleitung: {}", p.comment)).font(body(13.0)).color(theme::INK)).wrap());
                }
                if let Some(before) = &p.original {
                    widgets::hint(ui, format!("Dein Vorschlag war: {}", item::summary(before)));
                }
                let label = if p.status == "open" { "Zurückziehen" } else { "Entfernen" };
                if btn(label).small().ghost().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "prop.withdraw", "id": p.id }));
                }
            });
        }
    }
}
