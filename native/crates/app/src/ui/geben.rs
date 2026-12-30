//! Gegenstände vergeben: „Geben …“ wählt die Empfängerin (Figur, Kiste, Händler), „Hinlegen“ wählt
//! die Stelle auf der Karte (siehe `map::place`).
use super::gegenstand::{self as item};
use super::gepaeck::short;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::map::place::{Placing, Put};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{vec2, Sense, Ui};
use pnp_core::carry::{self, Mode};
use pnp_core::state::{Char, Item};
use serde_json::{json, Value};

/// Was vergeben wird.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// aus dem Gepäck einer Figur
    Own { from: String, item: String },
    /// neu aus Pool oder Vorrat (Spielleitung)
    Pool(Box<Item>),
    /// gewürfelte Beute (Spielleitung)
    Loot { count: u32, max: String },
}

/// Was eine Seite vom Tisch möchte.
#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Give(What),
    Place(Placing),
}

/// Platzier-Wunsch für diese Sache.
pub fn place_wish(s: &Session, what: &What) -> Option<Wish> {
    let p = match what {
        What::Own { from, item } => {
            let it = s.state.chars.get(from)?.items.get(item)?;
            Placing { what: Put::Drop { char: from.clone(), item: item.clone(), qty: 1.0 }, name: it.name.clone(), art: it.art.clone() }
        }
        What::Pool(it) => Placing { what: Put::Grant { item: item::value(it) }, name: it.name.clone(), art: it.art.clone() },
        What::Loot { count, max } => Placing { what: Put::Loot { count: *count, max: max.clone() }, name: "Beute".into(), art: "gi:knapsack".into() },
    };
    Some(Wish::Place(p))
}

struct Row {
    /// Figur bzw. Kiste
    id: String,
    chest: bool,
    name: String,
    sub: String,
    art: String,
    color: String,
    /// warum es gerade nicht geht
    blocked: Option<String>,
    button: &'static str,
}

fn space(s: &Session, c: &Char) -> Option<String> {
    // von fremden Figuren kennen Mitspieler das Gepäck nicht
    if c.partial {
        return None;
    }
    let (used, max) = carry::usage(&s.state, &c.id)?;
    let free = max - used;
    Some(match carry::mode(&s.state) {
        Mode::Slots => format!("frei: {} von {} Plätzen", short(free.max(0.0)), short(max)),
        _ => format!("frei: {} kg von {}", short(free.max(0.0)), short(max)),
    })
}

fn owners(s: &Session, c: &Char) -> String {
    let names: Vec<&str> = c
        .owners
        .iter()
        .filter(|o| *o.1)
        .map(|o| if o.0 == "gm" { "Spielleitung" } else { s.state.players.get(o.0).map_or("?", |p| p.name.as_str()) })
        .collect();
    if names.is_empty() {
        if c.kind == "pc" { "noch ohne Spieler".into() } else { "Nebenfigur".into() }
    } else {
        format!("gespielt von {}", names.join(", "))
    }
}

/// Alle, die etwas bekommen können: Figuren, dann Händler und Kisten.
fn rows(s: &Session, view: &str, what: &What) -> (Vec<Row>, Vec<Row>) {
    let gm = s.is_gm();
    let from = match what {
        What::Own { from, .. } => from.as_str(),
        _ => "",
    };
    let shops = pnp_core::shop::list(&s.state);
    let mut chars: Vec<&Char> = s.state.chars.values().filter(|c| c.id != from && (gm || c.kind == "pc" || c.shared || c.owners.get(s.me()) == Some(&true))).collect();
    chars.sort_by_key(|c| (c.kind != "pc", c.name.to_lowercase()));
    let (mut people, mut places) = (Vec::new(), Vec::new());
    for c in chars {
        let merchant = shops.contains_key(&c.id);
        // Beute kommt nicht in Läden, die bestücken sich selbst
        if merchant && matches!(what, What::Loot { .. }) {
            continue;
        }
        let near = gm || pnp_core::together(&s.state, from, &c.id);
        let mine = c.owners.get(s.me()) == Some(&true);
        let mut sub = vec![if merchant { "Händler – landet im Laden".to_string() } else { owners(s, c) }];
        if !merchant {
            sub.extend(space(s, c));
        }
        let row = Row {
            id: c.id.clone(),
            chest: false,
            name: c.name.clone(),
            sub: sub.join(" · "),
            art: c.art.clone(),
            color: c.color.clone(),
            blocked: (!near).then(|| "steht zu weit weg".to_string()),
            button: if !gm && !mine && c.owners.iter().any(|o| *o.1) { "Anbieten" } else { "Geben" },
        };
        if merchant {
            places.push(row);
        } else {
            people.push(row);
        }
    }
    if let Some(sc) = s.state.scenes.get(view) {
        for t in sc.tokens.values() {
            let Some(loot) = t.loot.as_ref() else { continue };
            let blocked = if gm {
                None
            } else if t.hidden {
                continue;
            } else {
                let reach = s.state.chars.get(from).is_some() && sc.tokens.values().any(|o| o.char == from && (o.x - t.x).hypot(o.y - t.y) <= 1.6 + (o.size.max(1.0) - 1.0) / 2.0 + (t.size.max(1.0) - 1.0) / 2.0);
                if !reach {
                    continue;
                }
                (loot.state != "open").then(|| "erst öffnen".to_string())
            };
            let state = match loot.state.as_str() {
                "open" => "offen",
                "locked" => "verschlossen",
                _ => "zu",
            };
            places.push(Row {
                id: t.id.clone(),
                chest: true,
                name: if t.name.is_empty() { "Kiste".into() } else { t.name.clone() },
                sub: format!("Feld {}/{} · {state}", t.x.floor() + 1.0, t.y.floor() + 1.0),
                art: t.art.clone(),
                color: t.color.clone(),
                blocked,
                button: "Hineinlegen",
            });
        }
    }
    (people, places)
}

/// Die Aktion, die `qty` Stück an dieses Ziel bringt.
fn action(what: &What, view: &str, id: &str, chest: bool, qty: u32) -> Value {
    match what {
        What::Own { from, item } if chest => json!({ "type": "item.stash", "from": from, "item": item, "scene": view, "token": id, "qty": qty }),
        What::Own { from, item } => json!({ "type": "item.give", "from": from, "to": id, "item": item, "qty": qty }),
        What::Pool(it) => {
            let value = item::value(&Item { qty: f64::from(qty), ..(**it).clone() });
            if chest {
                json!({ "type": "item.grant", "item": value, "scene": view, "token": id })
            } else {
                json!({ "type": "item.grant", "item": value, "to": id })
            }
        }
        What::Loot { count, max } if chest => json!({ "type": "pool.loot", "count": count, "max": max, "scene": view, "token": id }),
        What::Loot { count, max } => json!({ "type": "pool.loot", "count": count, "max": max, "char": id }),
    }
}

pub struct Geben {
    what: What,
    qty: u32,
}

impl Geben {
    pub fn new(what: What) -> Geben {
        Geben { what, qty: 1 }
    }

    /// Some(false) = schließen; ein zurückgegebener Wunsch ersetzt das Fenster.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) -> (bool, Option<Wish>) {
        let (title, max, it) = match &self.what {
            What::Own { from, item } => {
                let Some(it) = s.state.chars.get(from).and_then(|c| c.items.get(item)) else { return (false, None) };
                (format!("„{}“ geben", it.name), (it.qty.floor() as u32).max(1), Some(it.clone()))
            }
            What::Pool(it) => (format!("„{}“ geben", it.name), 99, Some((**it).clone())),
            What::Loot { count, .. } => (format!("{count}× Beute geben"), 1, None),
        };
        self.qty = self.qty.clamp(1, max);
        let (people, places) = rows(s, view, &self.what);
        let mut chosen: Option<(String, bool)> = None;
        let (mut cancel, mut place) = (false, false);
        let what = &self.what;
        let qty = &mut self.qty;
        let open = widgets::window(ctx, "geben", (ctx.content_rect().width() - 56.0).min(460.0), &title, |ui| {
            if let Some(it) = &it {
                item::row(ui, shell, it);
            }
            if max > 1 {
                ui.horizontal(|ui| {
                    widgets::label(ui, "Anzahl");
                    ui.add(egui::DragValue::new(qty).range(1..=max));
                    if matches!(what, What::Own { .. }) && btn("Alle").small().show(ui, &mut shell.art).clicked() {
                        *qty = max;
                    }
                });
            }
            let height = (ctx.content_rect().height() - 330.0).max(160.0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                if people.is_empty() && places.is_empty() {
                    widgets::hint(ui, "Gerade ist niemand da, der es nehmen könnte.");
                }
                for (heading, list) in [("Figuren", &people), ("Kisten und Händler", &places)] {
                    if list.is_empty() {
                        continue;
                    }
                    widgets::section(ui, heading);
                    for r in list {
                        row(ui, shell, r, &mut chosen);
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                place = btn("Stattdessen hinlegen").icon("treasure-map").show(ui, &mut shell.art).clicked();
                cancel = btn("Abbrechen").show(ui, &mut shell.art).clicked();
            });
        });
        if let Some((id, chest)) = chosen {
            out.push(action(&self.what, view, &id, chest, self.qty));
            return (false, None);
        }
        if place {
            let mut wish = place_wish(s, &self.what);
            if let Some(Wish::Place(p)) = &mut wish {
                p.set_qty(self.qty);
            }
            return (false, wish);
        }
        (open && !cancel, None)
    }
}

fn row(ui: &mut Ui, shell: &mut Shell, r: &Row, chosen: &mut Option<(String, bool)>) {
    widgets::card(ui, (&r.id, "geben"), theme::LINE_2, false, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
            if r.chest {
                shell.art.paint(ui.painter(), &r.art, rect.shrink(4.0), theme::BRASS_HI);
            } else {
                widgets::portrait(ui, &mut shell.art, &r.art, &r.color, &r.name, rect);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn(r.button).small().primary().enabled(r.blocked.is_none()).show(ui, &mut shell.art).clicked() {
                    *chosen = Some((r.id.clone(), r.chest));
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&r.name).font(bold(15.0)).color(theme::INK)).truncate());
                    let sub = match &r.blocked {
                        Some(why) => format!("{} · {why}", r.sub),
                        None => r.sub.clone(),
                    };
                    ui.add(egui::Label::new(egui::RichText::new(sub).font(body(12.5)).color(theme::INK_2)).wrap());
                });
            });
        });
    });
}
