//! Rechtsklick-Menü der Karte.
use super::{cell_of, MapView, View};
use crate::art::Art;
use egui::{Response, Ui};
use pnp_core::data::terrain;
use pnp_core::Token;
use serde_json::{json, Value};

fn item(ui: &mut Ui, on: bool, text: impl Into<String>) -> bool {
    let text = text.into();
    let hit = ui.add(egui::Button::selectable(on, text)).clicked();
    if hit {
        ui.close();
    }
    hit
}

impl MapView {
    pub(super) fn context_menu(&mut self, resp: &Response, art: &mut Art, v: &View, out: &mut Vec<Value>) {
        let (w, hit) = self.context.clone();
        resp.context_menu(|ui| {
            ui.set_min_width(190.0);
            let sc = v.scene;
            let active = sc.id == v.state.scene;
            let path = |id: &str, extra: &[&str]| {
                let mut p = vec!["scenes", sc.id.as_str(), "tokens", id];
                p.extend(extra);
                json!(p)
            };
            if let Some(t) = hit.as_deref().and_then(|id| sc.tokens.get(id)) {
                let ids: Vec<String> = if self.selection.contains(&t.id) { self.selection.iter().cloned().collect() } else { vec![t.id.clone()] };
                let tokens: Vec<&Token> = ids.iter().filter_map(|i| sc.tokens.get(i)).collect();
                let name = if tokens.len() > 1 { format!("{} ausgewählt", tokens.len()) } else if t.name.is_empty() { "Figur".into() } else { t.name.clone() };
                ui.label(egui::RichText::new(name).font(crate::theme::head(17.0)).color(crate::theme::BRASS));
                let batch = |actions: Vec<Value>| json!({ "type": "batch", "actions": actions });
                let merge = |value: Value| batch(tokens.iter().map(|t| json!({ "type": "merge", "path": path(&t.id, &[]), "value": value })).collect());
                if v.gm {
                    if item(ui, t.hidden, "Versteckt") {
                        out.push(merge(json!({ "hidden": !t.hidden })));
                    }
                    if item(ui, t.locked, "Festgesetzt") {
                        out.push(merge(json!({ "locked": !t.locked })));
                    }
                    ui.menu_button("Zustände", |ui| {
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for c in &v.state.system.conditions {
                                let on = tokens.iter().all(|t| t.conds.get(&c.id) == Some(&true));
                                ui.horizontal(|ui| {
                                    art.show(ui, &c.icon, 18.0, crate::theme::hex(&c.color));
                                    if item(ui, on, &c.name) {
                                        out.push(batch(
                                            tokens
                                                .iter()
                                                .map(|t| {
                                                    if on {
                                                        json!({ "type": "del", "path": path(&t.id, &["conds", &c.id]) })
                                                    } else {
                                                        let mut value = serde_json::Map::new();
                                                        value.insert(c.id.clone(), true.into());
                                                        json!({ "type": "merge", "path": path(&t.id, &["conds"]), "value": value })
                                                    }
                                                })
                                                .collect(),
                                        ));
                                    }
                                });
                            }
                        });
                    });
                    ui.menu_button("Größe", |ui| {
                        for (label, size) in [("Winzig", 0.5), ("Normal", 1.0), ("Groß", 2.0), ("Riesig", 3.0), ("Gewaltig", 4.0)] {
                            if item(ui, t.size == size, label) {
                                out.push(merge(json!({ "size": size })));
                            }
                        }
                    });
                    for (title, key, value) in [("Lichtschein", "light", t.light), ("Sichtweite", "vision", t.vision)] {
                        ui.menu_button(title, |ui| {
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
                    if item(ui, false, "Verdoppeln") {
                        out.push(batch(
                            tokens
                                .iter()
                                .map(|o| {
                                    let mut n = (*o).clone();
                                    n.id = pnp_core::util::uid("t", 10);
                                    n.x = (n.x + 1.0).min(sc.w as f64 - 0.5);
                                    json!({ "type": "set", "path": path(&n.id, &[]), "value": n })
                                })
                                .collect(),
                        ));
                    }
                    ui.separator();
                    if item(ui, false, "Löschen") {
                        out.push(json!({ "type": "tokens.del", "scene": sc.id, "ids": ids }));
                    }
                }
            } else {
                let (x, y) = cell_of(w);
                let door = super::layers::cell(&self.rows, x, y).and_then(|c| terrain().get(&c)).and_then(|t| t.door.as_deref());
                if let Some(door) = door.filter(|_| v.gm || v.state.settings.doors) {
                    if item(ui, false, if door == "open" { "Tür schließen" } else { "Tür öffnen" }) {
                        out.push(json!({ "type": "door", "scene": sc.id, "x": x, "y": y }));
                    }
                }
                let placed: std::collections::HashSet<&str> = sc.tokens.values().map(|t| t.char.as_str()).collect();
                let mut free: Vec<&pnp_core::Char> = v
                    .state
                    .chars
                    .values()
                    .filter(|c| !placed.contains(c.id.as_str()) && (v.gm || c.owners.get(v.me) == Some(&true)))
                    .collect();
                free.sort_by_key(|c| (c.kind != "pc", c.name.to_lowercase()));
                if v.gm && crate::design::has_picture("props/eiche") {
                    ui.menu_button("Gegenstand hinstellen", |ui| {
                        ui.set_width(372.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            for (file, name) in crate::art::PROPS {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(58.0, 58.0), egui::Sense::click());
                                let hot = crate::design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.14);
                                ui.painter().rect_filled(r, 2, crate::theme::FIELD);
                                crate::design::corners(ui.painter(), r, 8.0, egui::Stroke::new(1.5, crate::theme::LINE_2.lerp_to_gamma(crate::theme::BRASS_HI, hot)));
                                art.picture(ui.painter(), &format!("ui:props/{file}"), r.shrink(6.0 - 3.0 * hot));
                                if resp.on_hover_text(name).clicked() {
                                    let t = Token { name: name.into(), art: format!("ui:props/{file}"), layer: "prop".into(), x: f64::from(x) + 0.5, y: f64::from(y) + 0.5, ..Token::new() };
                                    out.push(json!({ "type": "set", "path": path(&t.id, &[]), "value": t }));
                                    ui.close();
                                }
                            }
                        });
                    });
                }
                if v.gm && !free.is_empty() {
                    ui.menu_button("Figur hierher stellen", |ui| {
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for c in free.iter().take(40) {
                                if item(ui, false, &c.name) {
                                    let t = Token {
                                        name: c.name.clone(),
                                        art: c.art.clone(),
                                        color: c.color.clone(),
                                        char: c.id.clone(),
                                        x: f64::from(x) + 0.5,
                                        y: f64::from(y) + 0.5,
                                        ..Token::new()
                                    };
                                    out.push(json!({ "type": "set", "path": path(&t.id, &[]), "value": t }));
                                }
                            }
                        });
                    });
                } else if active {
                    for c in &free {
                        if item(ui, false, format!("{} auf die Karte", c.name)) {
                            out.push(json!({ "type": "token.place", "char": c.id }));
                        }
                    }
                }
                if v.gm && active && item(ui, false, "Alle hierhin blicken lassen") {
                    out.push(json!({ "type": "focus", "x": w.x, "y": w.y }));
                }
            }
            if active && item(ui, false, "Hierhin zeigen") {
                out.push(json!({ "type": "ping", "x": w.x, "y": w.y }));
            }
        });
    }
}
