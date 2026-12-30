//! Fenster einer Kiste: Inhalt ansehen und nehmen; die Spielleitung befüllt sie live.
use super::gegenstand::{self as item};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme;
use pnp_core::state::{Item, Token};
use pnp_core::util::uid;
use pnp_core::{Campaign, Scene};
use serde_json::{json, Value};

/// Die Figur von `me`, die nah genug an `t` steht (Reichweite wie in pnp-core).
pub fn near_char(state: &Campaign, me: &str, sc: &Scene, t: &Token) -> Option<String> {
    let extra = |t: &Token| (t.size.max(1.0) - 1.0) / 2.0;
    sc.tokens
        .values()
        .filter(|o| state.chars.get(&o.char).is_some_and(|c| c.owners.get(me) == Some(&true)))
        .find(|o| (o.x - t.x).hypot(o.y - t.y) <= 1.6 + extra(t) + extra(o) + 1e-9)
        .map(|o| o.char.clone())
}

pub struct Kiste {
    pub scene: String,
    pub id: String,
    pick: String,
    quick: String,
}

impl Kiste {
    pub fn new(scene: &str, id: &str) -> Kiste {
        Kiste { scene: scene.into(), id: id.into(), pick: String::new(), quick: String::new() }
    }

    /// false = schließen
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) -> bool {
        let Some(sc) = s.state.scenes.get(&self.scene) else { return false };
        let Some((t, loot)) = sc.tokens.get(&self.id).and_then(|t| Some((t, t.loot.as_ref()?))) else { return false };
        let gm = s.is_gm();
        let near = near_char(&s.state, s.me(), sc, t);
        let title = if t.name.is_empty() { "Kiste" } else { &t.name };
        let mut close = false;
        let path = |rest: &[&str]| {
            let mut p = vec!["scenes", self.scene.as_str(), "tokens", self.id.as_str(), "loot"];
            p.extend(rest);
            json!(p)
        };
        let (pick, quick) = (&mut self.pick, &mut self.quick);
        let open = widgets::window(ctx, "kiste", 420.0, title, |ui| {
            let height = (ctx.content_rect().height() - 190.0).max(200.0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                if gm {
                    let mut state = loot.state.clone();
                    let modes = [("closed", "Zu"), ("open", "Offen"), ("locked", "Verschlossen")];
                    let mut n = modes.iter().position(|m| m.0 == state).unwrap_or(0);
                    if widgets::segmented(ui, &mut n, &[(0, "Zu"), (1, "Offen"), (2, "Verschlossen")]) {
                        state = modes[n].0.to_string();
                        out.push(json!({ "type": "merge", "path": path(&[]), "value": { "state": state } }));
                    }
                } else if loot.state != "open" {
                    let text = if loot.state == "locked" { "Verschlossen." } else { "Der Deckel ist zu." };
                    widgets::hint(ui, text);
                    if loot.state == "closed" && near.is_some() && btn("Öffnen").icon("open-book").primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "loot.open", "scene": self.scene, "id": self.id }));
                    }
                }
                let visible = gm || loot.state == "open";
                if visible && loot.items.is_empty() {
                    widgets::hint(ui, "Leer.");
                }
                for (iid, it) in loot.items.iter().filter(|_| visible) {
                    widgets::card(ui, iid, it.props.as_ref().map_or(theme::LINE_2, |p| item::rarity_color(&p.rarity)), false, |ui| {
                        item::row(ui, shell, it);
                        ui.horizontal(|ui| {
                            if gm {
                                let mut qty = it.qty;
                                widgets::label(ui, "Anzahl");
                                if ui.add(egui::DragValue::new(&mut qty).range(1.0..=999.0)).changed() {
                                    out.push(json!({ "type": "set", "path": path(&["items", iid, "qty"]), "value": qty }));
                                }
                                if btn("Herausnehmen").small().danger().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "del", "path": path(&["items", iid]) }));
                                }
                            } else if let Some(c) = &near {
                                if btn("Nehmen").small().primary().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "loot.take", "scene": self.scene, "id": self.id, "item": iid, "char": c }));
                                }
                                if it.qty > 1.0 && btn("Eins nehmen").small().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "loot.take", "scene": self.scene, "id": self.id, "item": iid, "char": c, "qty": 1 }));
                                }
                            }
                        });
                    });
                }
                if gm {
                    widgets::section(ui, "Hineinlegen");
                    if !s.state.library.is_empty() {
                        let name = s.state.library.get(pick.as_str()).map_or("Aus dem Vorrat …", |i| i.name.as_str()).to_string();
                        ui.horizontal(|ui| {
                            widgets::combo(ui, "vorrat", 260.0, &name, |ui| {
                                for (id, i) in &s.state.library {
                                    ui.selectable_value(pick, id.clone(), &i.name);
                                }
                            });
                            if let Some(it) = s.state.library.get(pick.as_str()) {
                                if btn("Hinein").small().primary().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "set", "path": path(&["items", &uid("i", 10)]), "value": item::value(it) }));
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        widgets::field(ui, widgets::input(quick, "Schnell: z. B. 20 Silberlinge").desired_width(260.0).char_limit(120));
                        if btn("Neu").small().enabled(!quick.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                            let it = Item { name: quick.trim().to_string(), art: "gi:knapsack".into(), ..Item::default() };
                            out.push(json!({ "type": "set", "path": path(&["items", &uid("i", 10)]), "value": item::value(&it) }));
                            quick.clear();
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if !gm && loot.state == "open" {
                        if let Some(c) = &near {
                            if !loot.items.is_empty() && btn("Alles nehmen").primary().show(ui, &mut shell.art).clicked() {
                                out.extend(loot.items.keys().map(|i| json!({ "type": "loot.take", "scene": self.scene, "id": self.id, "item": i, "char": c })));
                            }
                            if btn("Deckel zu").show(ui, &mut shell.art).clicked() {
                                out.push(json!({ "type": "loot.close", "scene": self.scene, "id": self.id }));
                                close = true;
                            }
                        } else {
                            widgets::hint(ui, "Tritt näher heran, um etwas zu nehmen.");
                        }
                    }
                    close |= btn("Schließen").show(ui, &mut shell.art).clicked();
                });
            });
        });
        open && !close
    }
}
