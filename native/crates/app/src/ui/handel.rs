//! Weitergeben und Tauschen: das Angebot zusammenstellen, eingehende Angebote annehmen oder ablehnen.
use super::gegenstand as item;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body};
use egui::Ui;
use pnp_core::state::{Deal, DealSide};
use pnp_core::Char;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// Was eine Ansicht beim Handel anfordert.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trade {
    pub from: String,
    /// leer = im Fenster wählen
    pub to: String,
    /// schon angehakter Gegenstand
    pub item: String,
}

#[derive(Default)]
struct Compose {
    /// Antwort auf dieses Angebot (id, Stand)
    answers: Option<(String, u32)>,
    trade: Trade,
    qty: HashMap<String, u32>,
    silver: u32,
}

#[derive(Default)]
pub struct Handel {
    compose: Option<Compose>,
    /// „Später“: diese Angebote nicht mehr von selbst zeigen
    later: HashSet<(String, u32)>,
}

fn mine(s: &Session, cid: &str) -> bool {
    s.state.chars.get(cid).is_some_and(|c| c.owners.get(s.me()) == Some(&true))
}

fn name<'a>(s: &'a Session, cid: &str) -> &'a str {
    s.state.chars.get(cid).map_or("?", |c| c.name.as_str())
}

/// Helden, denen man etwas anbieten kann.
pub fn partners<'a>(s: &'a Session, from: &str) -> Vec<&'a Char> {
    let mut list: Vec<&Char> = s.state.chars.values().filter(|c| c.kind == "pc" && c.id != from).collect();
    list.sort_by_key(|c| c.name.to_lowercase());
    list
}

fn offered(ui: &mut Ui, shell: &mut Shell, title: String, side: &DealSide) {
    widgets::label(ui, &title);
    for i in &side.items {
        item::row(ui, shell, i);
    }
    if side.silver > 0 {
        ui.label(egui::RichText::new(format!("{} Silber", side.silver)).font(body(15.0)).color(theme::INK));
    }
    if side.items.is_empty() && side.silver == 0 {
        widgets::hint(ui, "noch nichts");
    }
}

impl Handel {
    pub fn open(&mut self, trade: Trade) {
        let qty = if trade.item.is_empty() { HashMap::new() } else { HashMap::from([(trade.item.clone(), 1)]) };
        self.compose = Some(Compose { answers: None, trade, qty, silver: 0 });
    }

    pub fn busy(&self) -> bool {
        self.compose.is_some()
    }

    /// Ein Angebot als Karte mit den Knöpfen, die gerade passen. true = „Später“ gedrückt.
    fn deal(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, d: &Deal, popup: bool, out: &mut Vec<Value>) -> bool {
        let my_turn = mine(s, &d.turn) || s.is_gm();
        // „du“ ist, wer gerade zustimmt oder wartet
        let me = if mine(s, &d.b.char) { &d.b } else { &d.a };
        let other = if me.char == d.a.char { &d.b } else { &d.a };
        offered(ui, shell, format!("{} gibt", name(s, &other.char)), other);
        ui.add_space(4.0);
        offered(ui, shell, format!("{} gibt", name(s, &me.char)), me);
        ui.add_space(6.0);
        if !my_turn {
            widgets::hint(ui, format!("Wartet auf {}.", name(s, &d.turn)));
        }
        let mut postpone = false;
        ui.horizontal_wrapped(|ui| {
            if my_turn {
                if btn("Annehmen").small().primary().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "deal.accept", "id": d.id, "rev": d.rev }));
                }
                if mine(s, &d.turn) && btn("Etwas dazulegen").small().tip("Tauschen: deine Seite zusammenstellen und zurückschicken").show(ui, &mut shell.art).clicked() {
                    let to = if d.turn == d.a.char { d.b.char.clone() } else { d.a.char.clone() };
                    let side = if d.turn == d.a.char { &d.a } else { &d.b };
                    self.compose = Some(Compose {
                        answers: Some((d.id.clone(), d.rev)),
                        trade: Trade { from: d.turn.clone(), to, item: String::new() },
                        qty: side.items.iter().map(|i| (i.id.clone(), i.qty as u32)).collect(),
                        silver: side.silver,
                    });
                }
            }
            if btn(if my_turn { "Ablehnen" } else { "Zurückziehen" }).small().danger().show(ui, &mut shell.art).clicked() {
                out.push(json!({ "type": "deal.decline", "id": d.id }));
            }
            if popup && btn("Später").small().ghost().tip("Bleibt im Reiter „Schatz“ liegen").show(ui, &mut shell.art).clicked() {
                postpone = true;
            }
        });
        postpone
    }

    /// Die offenen Angebote einer Figur, für den Reiter „Schatz“.
    pub fn list(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, cid: &str, out: &mut Vec<Value>) {
        for d in s.state.deals.values().filter(|d| d.a.char == cid || d.b.char == cid) {
            widgets::card(ui, &d.id, theme::BRASS_HI, mine(s, &d.turn), |ui| {
                self.deal(ui, shell, s, d, false, out);
            });
        }
    }

    /// Das Fenster zum Zusammenstellen, sonst von selbst das nächste Angebot an mich.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if let Some(c) = self.compose.take() {
            self.compose_window(ctx, shell, s, c, out);
            return;
        }
        if s.is_gm() {
            return;
        }
        let next = s.state.deals.values().find(|d| mine(s, &d.turn) && !self.later.contains(&(d.id.clone(), d.rev))).cloned();
        let Some(d) = next else { return };
        let mut postpone = false;
        let open = widgets::window(ctx, "angebot", 380.0, "Ein Angebot", |ui| {
            egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() - 220.0).show(ui, |ui| {
                postpone = self.deal(ui, shell, s, &d, true, out);
            });
        });
        if postpone || !open {
            self.later.insert((d.id.clone(), d.rev));
        }
    }

    fn compose_window(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, mut c: Compose, out: &mut Vec<Value>) {
        let Some(from) = s.state.chars.get(&c.trade.from) else { return };
        let partners = partners(s, &c.trade.from);
        if !partners.iter().any(|p| p.id == c.trade.to) && s.state.chars.get(&c.trade.to).is_none() {
            c.trade.to = partners.first().map_or(String::new(), |p| p.id.clone());
        }
        let (mut send, mut cancel) = (false, false);
        let title = if c.answers.is_some() { "Tauschen" } else { "Weitergeben" };
        let open = widgets::window(ctx, "handel", 420.0, title, |ui| {
            if c.answers.is_none() {
                widgets::label(ui, &format!("{} gibt an", from.name));
                let chosen = name(s, &c.trade.to).to_string();
                widgets::combo(ui, "handel-an", ui.available_width(), &chosen, |ui| {
                    for p in &partners {
                        ui.selectable_value(&mut c.trade.to, p.id.clone(), &p.name);
                    }
                });
            } else {
                widgets::hint(ui, format!("Deine Seite des Tauschs mit {}.", name(s, &c.trade.to)));
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() - 360.0).show(ui, |ui| {
                for (id, i) in from.items.iter().filter(|(_, i)| i.cat != "skill" && i.qty >= 1.0) {
                    let max = i.qty as u32;
                    ui.horizontal(|ui| {
                        let mut on = c.qty.contains_key(id);
                        if ui.checkbox(&mut on, egui::RichText::new(&i.name).font(body(15.0)).color(theme::INK)).changed() {
                            if on {
                                c.qty.insert(id.clone(), 1);
                            } else {
                                c.qty.remove(id);
                            }
                        }
                        if let Some(n) = c.qty.get_mut(id).filter(|_| max > 1) {
                            ui.add(egui::DragValue::new(n).range(1..=max).suffix(format!(" von {max}")));
                        }
                    });
                }
            });
            let purse = pnp_rules::trade::silver(from);
            if purse > 0 {
                ui.horizontal(|ui| {
                    widgets::label(ui, "Silber");
                    ui.add(egui::DragValue::new(&mut c.silver).range(0..=purse).suffix(format!(" von {purse}")));
                });
            }
            ui.add_space(8.0);
            let ready = !c.trade.to.is_empty() && (c.answers.is_some() || !c.qty.is_empty() || c.silver > 0);
            ui.horizontal(|ui| {
                send = btn(if c.answers.is_some() { "Zurückschicken" } else { "Anbieten" }).primary().enabled(ready).show(ui, &mut shell.art).clicked();
                cancel = btn("Abbrechen").show(ui, &mut shell.art).clicked();
            });
        });
        if send {
            let items: Vec<Value> = from.items.keys().filter_map(|id| c.qty.get(id).map(|n| json!({ "item": id, "qty": n }))).collect();
            out.push(match &c.answers {
                Some((id, rev)) => json!({ "type": "deal.counter", "id": id, "rev": rev, "items": items, "silver": c.silver }),
                None => json!({ "type": "deal.offer", "from": c.trade.from, "to": c.trade.to, "items": items, "silver": c.silver }),
            });
        } else if open && !cancel {
            self.compose = Some(c);
        }
    }
}
