//! Die Ladenansicht: kaufen, verkaufen, feilschen; die Spielleitung richtet Sortiment, Preise und Kasse ein.
//! Gerechnet wird beim Gastgeber (`pnp_rules::shop`).
use super::gegenstand::{self as item, rarity_color};
use super::{gepaeck, Shell};
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use egui::{vec2, Align2, Context, Id, Order, Rect, RichText, Ui};
use pnp_core::proben;
use pnp_core::shop::{self, Shop, CLOSED, NEAR, OPEN};
use pnp_core::state::Item;
use pnp_core::Char;
use pnp_rules::shop::{buy_price, kind, sell_price, sellable, KINDS};
use pnp_rules::trade::silver;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Buy,
    Sell,
    Setup,
}

struct Window {
    shop: String,
    tab: Tab,
    /// handelnde Figur
    buyer: String,
    pick: String,
    name: String,
    sure_restock: bool,
    sure_delete: bool,
}

#[derive(Default)]
pub struct Laden {
    window: Option<Window>,
    /// für alle geöffnete Läden, die schon einmal aufgegangen sind
    opened: HashSet<String>,
}

/// Figuren, mit denen ich hier handeln kann.
fn buyers<'a>(s: &'a Session, merchant: &str, shop: &Shop) -> Vec<&'a Char> {
    let mine = |c: &&Char| {
        if s.is_gm() {
            c.kind == "pc" && !c.sheet.is_empty()
        } else {
            c.owners.get(s.me()) == Some(&true) && shop::may_enter(&s.state, shop, merchant, &c.id)
        }
    };
    s.state.chars.values().filter(mine).collect()
}

fn coins(ui: &mut Ui, text: impl Into<String>, size: f32, color: egui::Color32) {
    ui.label(RichText::new(text).font(bold(size)).color(color));
}

/// Gegenstand ohne seinen Grundpreis: hier zählt der Preis des Händlers.
fn ware(shell: &mut Shell, ui: &mut Ui, i: &Item) {
    let mut shown = i.clone();
    if let Some(p) = &mut shown.props {
        p.price = 0;
    }
    item::row(ui, shell, &shown);
}

fn accent(i: &Item) -> egui::Color32 {
    i.props.as_ref().map_or(theme::LINE_2, |p| rarity_color(&p.rarity))
}

impl Laden {
    pub fn open(&mut self, shop: &str) {
        self.window = Some(Window { shop: shop.into(), tab: Tab::Buy, buyer: String::new(), pick: String::new(), name: String::new(), sure_restock: false, sure_delete: false });
    }

    pub fn busy(&self) -> bool {
        self.window.is_some()
    }

    /// Von der Spielleitung geöffnete Läden gehen bei den Mitspielern von selbst auf; wer nur daneben
    /// steht, bekommt einen Knopf auf der Karte.
    pub fn hint(&mut self, ctx: &Context, shell: &mut Shell, s: &Session, map: Rect) {
        if s.is_gm() {
            return;
        }
        let shops = shop::list(&s.state);
        let open: HashSet<String> = shops.iter().filter(|(_, x)| x.mode == OPEN && !x.buyers.is_empty()).map(|(k, _)| k.clone()).collect();
        self.opened.retain(|id| open.contains(id));
        if let Some(id) = open.iter().find(|id| !self.opened.contains(*id)) {
            self.opened.insert(id.clone());
            if self.window.is_none() {
                self.open(id);
            }
        }
        if self.window.is_some() || map.width() < 50.0 {
            return;
        }
        let near: Vec<(&String, &Shop)> = shops.iter().filter(|(_, x)| !x.buyers.is_empty()).take(3).collect();
        if near.is_empty() {
            return;
        }
        egui::Area::new(Id::unique("ladenknopf")).order(Order::Middle).pivot(Align2::RIGHT_BOTTOM).fixed_pos(map.right_bottom() + vec2(-10.0, -68.0)).show(ctx, |ui| {
            for (id, x) in near {
                if btn(&x.name).icon("knapsack").small().primary().show(ui, &mut shell.art).clicked() {
                    self.open(id);
                }
            }
        });
    }

    /// Liefert die Kennung des Händlers, wenn man ihn ansprechen will.
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) -> Option<String> {
        let mut w = self.window.take()?;
        let shops = shop::list(&s.state);
        let Some(x) = shops.get(&w.shop) else {
            // ein eben eingerichteter Laden steht erst im nächsten Bild im Stand
            if out.iter().any(|a| a.to_string().contains("shop.add")) {
                self.window = Some(w);
            }
            return None;
        };
        let gm = s.is_gm();
        let merchant = s.state.chars.get(&w.shop)?;
        let who = buyers(s, &w.shop, x);
        if !gm && who.is_empty() {
            // weggegangen oder geschlossen
            shell.toasts.info(format!("{} ist nicht mehr zu erreichen.", x.name));
            return None;
        }
        if !who.iter().any(|c| c.id == w.buyer) {
            w.buyer = who.first().map_or_else(String::new, |c| c.id.clone());
        }
        if !gm && w.tab == Tab::Setup {
            w.tab = Tab::Buy;
        }
        let mut close = false;
        let mut talk = None;
        let id = w.shop.clone();
        let width = (ctx.content_rect().width() - 80.0).min(640.0);
        let open = widgets::window(ctx, "laden", width, &x.name, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
                widgets::portrait(ui, &mut shell.art, &merchant.art, &merchant.color, &merchant.name, r);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&merchant.name).font(head(20.0)).color(theme::INK));
                    ui.label(RichText::new(kind(&x.art).name).font(body(14.0)).color(theme::INK_2));
                    coins(ui, format!("Kasse: {} Silber", x.cash), 14.0, theme::BRASS);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if (gm || merchant.talk) && btn("Ansprechen").icon("conversation").small().show(ui, &mut shell.art).clicked() {
                        talk = Some(id.clone());
                    }
                });
            });
            ui.add_space(4.0);
            let mut tabs = vec![(Tab::Buy, "Kaufen", "knapsack", 0), (Tab::Sell, "Verkaufen", "return-arrow", 0)];
            if gm {
                tabs.push((Tab::Setup, "Einrichten", "cog", 0));
            }
            widgets::tabs(ui, &mut shell.art, &mut w.tab, &tabs);
            if w.tab != Tab::Setup {
                customer(ui, shell, s, x, &mut w, &who, out);
            }
            let height = (ctx.content_rect().height() - 380.0).max(160.0);
            egui::ScrollArea::vertical().id_salt(("ladenliste", w.tab as u8)).max_height(height).min_scrolled_height(height).show(ui, |ui| match w.tab {
                Tab::Buy => buy(ui, shell, s, x, &w, out),
                Tab::Sell => sell(ui, shell, s, x, &w, out),
                Tab::Setup => close |= setup(ui, shell, s, x, &mut w, out),
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| close |= btn("Schließen").show(ui, &mut shell.art).clicked());
        });
        if open && !close && talk.is_none() {
            self.window = Some(w);
        }
        talk
    }
}

/// Wer handelt: Figur, Silber, Gepäck und Feilschen.
fn customer(ui: &mut Ui, shell: &mut Shell, s: &Session, x: &Shop, w: &mut Window, who: &[&Char], out: &mut Vec<Value>) {
    let Some(ch) = s.state.chars.get(&w.buyer) else {
        widgets::hint(ui, "Keine Heldin und kein Held mit Bogen am Tisch.");
        return;
    };
    ui.horizontal(|ui| {
        if who.len() > 1 {
            widgets::combo(ui, "kundschaft", 200.0, &ch.name, |ui| {
                for c in who {
                    ui.selectable_value(&mut w.buyer, c.id.clone(), &c.name);
                }
            });
        } else {
            ui.label(RichText::new(&ch.name).font(bold(15.0)).color(theme::INK));
        }
        coins(ui, format!("{} Silber", silver(ch)), 16.0, theme::BRASS_HI);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match x.haggle.get(&w.buyer) {
            Some(h) => {
                let p = shop::discount(&s.state, x, &w.buyer);
                let (text, color) = match p {
                    p if p > 0 => (format!("Gut gefeilscht: {p} % besser"), theme::MOSS),
                    p if p < 0 => (format!("Verärgert: {} % schlechter", -p), theme::EMBER),
                    _ => ("Kein Nachlass".to_string(), theme::INK_2),
                };
                let roll = proben::list(&s.state).into_iter().find(|q| q.id == h.probe).and_then(|q| q.results.get(&w.buyer).filter(|o| o.die > 0).map(|o| format!(" ({} + {} = {})", o.die, o.bonus, o.total)));
                ui.label(RichText::new(format!("{text}{}", roll.unwrap_or_default())).font(bold(14.0)).color(color));
            }
            None => {
                if btn("Feilschen").icon("dice-twenty-faces-twenty").small().tip("Probe auf Diplomatie, einmal je Laden").show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "shop.haggle", "shop": w.shop, "char": w.buyer }));
                }
            }
        });
    });
    gepaeck::meter(ui, &s.state, &w.buyer, theme::INK);
    ui.add_space(4.0);
}

fn buy(ui: &mut Ui, shell: &mut Shell, s: &Session, x: &Shop, w: &Window, out: &mut Vec<Value>) {
    if x.stock.is_empty() {
        widgets::hint(ui, "Die Regale sind leer.");
    }
    let percent = shop::discount(&s.state, x, &w.buyer);
    let money = s.state.chars.get(&w.buyer).map_or(0, silver);
    let mut list: Vec<(&String, &Item)> = x.stock.iter().collect();
    list.sort_by(|a, b| a.1.n.total_cmp(&b.1.n));
    for (iid, it) in list {
        let price = buy_price(x, iid, it, percent);
        widgets::card(ui, iid, accent(it), false, |ui| {
            ware(shell, ui, it);
            ui.horizontal(|ui| {
                coins(ui, format!("{price} Silber"), 15.0, if price <= money { theme::BRASS_HI } else { theme::EMBER });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can = !w.buyer.is_empty() && price <= money;
                    let tip = if can { "Kaufen" } else { "Dafür reicht das Silber nicht." };
                    if btn("Kaufen").small().primary().enabled(can).tip(tip).show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "shop.buy", "shop": w.shop, "char": w.buyer, "item": iid, "qty": 1, "price": price }));
                    }
                });
            });
        });
    }
}

fn sell(ui: &mut Ui, shell: &mut Shell, s: &Session, x: &Shop, w: &Window, out: &mut Vec<Value>) {
    let Some(ch) = s.state.chars.get(&w.buyer) else { return };
    let percent = shop::discount(&s.state, x, &w.buyer);
    let list: Vec<(&String, &Item)> = ch.items.iter().filter(|(_, i)| sellable(i)).collect();
    if list.is_empty() {
        widgets::hint(ui, "Nichts zu verkaufen.");
    }
    for (iid, it) in list {
        let price = sell_price(x, it, percent);
        widgets::card(ui, iid, accent(it), false, |ui| {
            ware(shell, ui, it);
            ui.horizontal(|ui| {
                coins(ui, format!("bringt {price} Silber"), 15.0, theme::BRASS_HI);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can = price <= x.cash && it.qty >= 1.0;
                    let tip = if can { "Ein Stück verkaufen" } else { "So viel ist nicht in der Kasse." };
                    if btn("Verkaufen").small().enabled(can).tip(tip).show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "shop.sell", "shop": w.shop, "char": w.buyer, "item": iid, "qty": 1, "price": price }));
                    }
                });
            });
        });
    }
}

/// Werkzeuge der Spielleitung; true = Fenster schließen.
fn setup(ui: &mut Ui, shell: &mut Shell, s: &Session, x: &Shop, w: &mut Window, out: &mut Vec<Value>) -> bool {
    let id = w.shop.clone();
    let set = |key: &str, value: Value| {
        let mut a = json!({ "type": "shop.set", "shop": id });
        a[key] = value;
        a
    };
    widgets::label(ui, "Zutritt");
    let modes = [NEAR, OPEN, CLOSED];
    let mut mode = modes.iter().position(|m| *m == x.mode).unwrap_or(0);
    if widgets::segmented(ui, &mut mode, &[(0, "Wer daneben steht"), (1, "Für alle geöffnet"), (2, "Geschlossen")]) {
        out.push(set("mode", modes[mode].into()));
    }
    ui.add_space(4.0);
    widgets::label(ui, "Name des Ladens");
    let field = widgets::field(ui, widgets::input(&mut w.name, &x.name).char_limit(80));
    if field.lost_focus() && !w.name.trim().is_empty() {
        out.push(set("name", w.name.trim().into()));
        w.name.clear();
    }
    ui.horizontal(|ui| {
        widgets::label(ui, "Art");
        widgets::combo(ui, "ladenart", 180.0, kind(&x.art).name, |ui| {
            for k in &KINDS {
                if ui.selectable_label(x.art == k.id, k.name).clicked() {
                    out.push(set("art", k.id.into()));
                }
            }
        });
        widgets::label(ui, "Kasse");
        let mut cash = x.cash;
        if ui.add(egui::DragValue::new(&mut cash).range(0..=100_000).speed(2.0).suffix(" Silber")).changed() {
            out.push(set("cash", cash.into()));
        }
        widgets::label(ui, "Preise");
        let mut factor = x.factor;
        if ui.add(egui::DragValue::new(&mut factor).range(75..=300).suffix(" %")).changed() {
            out.push(set("factor", factor.into()));
        }
    });
    widgets::section(ui, "Sortiment");
    let pool = pnp_rules::pool::all(&s.state);
    let chosen = pool.iter().find(|i| i.id == w.pick);
    ui.horizontal(|ui| {
        widgets::combo(ui, "ladenpool", 260.0, chosen.map_or("Aus dem Pool …", |i| i.name.as_str()), |ui| {
            for i in &pool {
                ui.selectable_value(&mut w.pick, i.id.clone(), &i.name);
            }
        });
        if btn("Ins Regal").small().primary().enabled(chosen.is_some()).show(ui, &mut shell.art).clicked() {
            out.push(json!({ "type": "shop.stock", "shop": id, "pool": w.pick }));
        }
    });
    let mut list: Vec<(&String, &Item)> = x.stock.iter().collect();
    list.sort_by(|a, b| a.1.n.total_cmp(&b.1.n));
    for (iid, it) in list {
        widgets::card(ui, iid, accent(it), false, |ui| {
            ware(shell, ui, it);
            ui.horizontal(|ui| {
                widgets::label(ui, "Vorrat");
                let mut qty = it.qty as u32;
                if ui.add(egui::DragValue::new(&mut qty).range(1..=999)).changed() {
                    out.push(json!({ "type": "shop.stock", "shop": id, "item": iid, "qty": qty }));
                }
                widgets::label(ui, "Preis");
                let mut price = buy_price(x, iid, it, 0);
                if ui.add(egui::DragValue::new(&mut price).range(1..=100_000).suffix(" Silber")).changed() {
                    out.push(json!({ "type": "shop.stock", "shop": id, "item": iid, "price": price }));
                }
                if x.prices.contains_key(iid) && btn("Üblich").small().ghost().tip("Eigenen Preis vergessen").show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "shop.stock", "shop": id, "item": iid, "price": 0 }));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if btn("Entfernen").small().danger().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "shop.stock", "shop": id, "item": iid, "qty": 0 }));
                    }
                });
            });
        });
    }
    ui.add_space(6.0);
    let mut close = false;
    ui.horizontal_wrapped(|ui| {
        let again = if w.sure_restock { "Wirklich neu auswürfeln?" } else { "Neu auswürfeln" };
        if btn(again).icon("rolling-dices").small().show(ui, &mut shell.art).clicked() {
            if w.sure_restock {
                out.push(json!({ "type": "shop.restock", "shop": id }));
            }
            w.sure_restock = !w.sure_restock;
        }
        if !x.haggle.is_empty() && btn("Feilschen wieder erlauben").small().show(ui, &mut shell.art).clicked() {
            out.push(json!({ "type": "shop.reset", "shop": id }));
        }
        let gone = if w.sure_delete { "Wirklich auflösen?" } else { "Laden auflösen" };
        if btn(gone).small().danger().tip("Die Figur bleibt").show(ui, &mut shell.art).clicked() {
            if w.sure_delete {
                out.push(json!({ "type": "shop.del", "shop": id }));
                close = true;
            }
            w.sure_delete = !w.sure_delete;
        }
    });
    close
}
