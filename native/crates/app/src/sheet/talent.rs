//! Talente auf dem Bogen: was sie bewirken, Knöpfe zum Einsetzen und der Baukasten für eigene Wirkungen.
use super::paper;
use crate::design;
use egui::Ui;
use pnp_rules::talent::{self, Ability, Tat, Wirkung};
use pnp_rules::{Attr, Catalog, Effect};
use serde_json::{json, Value};

/// Wirkungszeile und Knöpfe unter einem Talent.
#[allow(clippy::too_many_arguments)]
pub fn extras(ui: &mut Ui, cat: &Catalog, cid: &str, scene: &str, id: &str, effects: &[Effect], wirkungen: &[Wirkung], abilities: &[Ability], out: &mut Vec<Value>) {
    let what = talent::summary(effects, wirkungen, cat);
    if !what.is_empty() {
        paper::hint(ui, format!("Wirkt: {what}"));
    }
    let prefix = format!("{id}#");
    ui.horizontal_wrapped(|ui| {
        for a in abilities.iter().filter(|a| a.key.starts_with(&prefix)) {
            let uses = a.left.map_or_else(String::new, |n| format!(" ({n} von {})", a.max));
            if a.target || a.point {
                paper::hint(ui, format!("Auf der Karte einsetzen (Reiter Kampf){uses}"));
            } else if paper::chip(ui, false, &format!("Benutzen{uses}")).clicked() && a.left != Some(0) {
                out.push(json!({ "type": "talent.use", "who": cid, "scene": scene, "talent": a.key }));
            }
        }
        for (i, w) in wirkungen.iter().enumerate() {
            let Wirkung::Probe { auf, art, bei, .. } = w else { continue };
            let Some(target) = auf.first().filter(|a| *a != "*") else { continue };
            if art == "neu" {
                continue;
            }
            let (kind, what) = match target.as_str() {
                "wahrnehmung" => ("wahrnehmung", "wahrnehmung"),
                "rettung" => ("rettung", "wille"),
                t @ ("zaeh" | "reflex" | "wille") => ("rettung", t),
                t if Attr::ALL.iter().any(|a| a.key() == t) => ("attribut", t),
                t => ("fertigkeit", t),
            };
            let situation = if bei.is_empty() { String::new() } else { format!(" {}", talent::situation(bei)) };
            let label = format!("Probe: {}{situation}", talent::target_name(what, cat));
            if paper::chip(ui, false, &label).clicked() {
                out.push(json!({ "type": "probe.self", "char": cid, "kind": kind, "what": what, "tag": bei, "use": [format!("{id}#{i}")] }));
            }
        }
    });
}

const BLOCKS: [&str; 7] = ["Bonus", "Vorteil auf Probe", "Zusatzschaden", "Heilen", "Schaden", "Zustand", "Schutz"];
const BONUS: [&str; 10] = ["rk", "angriff", "schaden", "zaeh", "reflex", "wille", "wahrnehmung", "initiative", "tempo", "lp"];
const USES: [(&str, &str); 3] = [("kampf", "1× je Kampf"), ("tag", "1× am Tag"), ("", "beliebig oft")];

/// Baukasten: aus diesen Steinen bestehen selbst erfundene Talente.
pub struct Blocks {
    pub list: Vec<Wirkung>,
    block: usize,
    target: String,
    value: i32,
    formula: String,
    condition: String,
    uses: usize,
}

impl Default for Blocks {
    fn default() -> Self {
        Blocks { list: Vec::new(), block: 0, target: "rk".into(), value: 1, formula: "1d8".into(), condition: "furcht".into(), uses: 0 }
    }
}

impl Blocks {
    fn build(&self) -> Wirkung {
        let (per, w) = (USES[self.uses].0.to_string(), self.formula.trim().to_string());
        let use_it = |t: Tat| Wirkung::Nutzen { tun: vec![t], pro: per.clone(), mal: 1, kosten: "1".into(), weite: 6 };
        match self.block {
            0 => Wirkung::Bonus { z: self.target.clone(), w: self.value },
            1 => Wirkung::Probe { auf: vec![self.target.clone()], art: "vorteil".into(), w: 0, bei: String::new(), pro: per.clone(), mal: 1 },
            2 => Wirkung::Angriff { w: 0, schaden: w, wenn: String::new() },
            3 => use_it(Tat::Heilen { w, wer: "ziel".into(), radius: 0 }),
            4 => use_it(Tat::Schaden { w, art: String::new(), rettung: "reflex".into(), wer: "ziel".into(), radius: 0, zustand: String::new(), um: String::new() }),
            5 => use_it(Tat::Zustand { id: self.condition.clone(), wer: "ziel".into(), stufe: 1, rettung: "wille".into(), radius: 0, anzahl: 1 }),
            _ => use_it(Tat::Schutz { w, wer: "ziel".into() }),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, cat: &Catalog) {
        paper::hint(ui, "Was soll es bewirken? Baustein wählen und hinzufügen.");
        ui.horizontal_wrapped(|ui| {
            for (i, name) in BLOCKS.iter().enumerate() {
                if paper::chip(ui, self.block == i, name).clicked() {
                    self.block = i;
                    if i == 0 {
                        self.target = "rk".into();
                    } else if i == 1 {
                        self.target = "athletik".into();
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            match self.block {
                0 => {
                    let options = BONUS.iter().map(|b| b.to_string()).chain(cat.skills.keys().cloned());
                    design::combo(ui, "talent_ziel", 190.0, &talent::target_name(&self.target, cat), |ui| {
                        for o in options {
                            if ui.selectable_label(self.target == o, talent::target_name(&o, cat)).clicked() {
                                self.target = o;
                            }
                        }
                    });
                    paper::stepper(ui, "Bonus", &mut self.value, -5..=10);
                }
                1 => {
                    let options = ["wahrnehmung", "zaeh", "reflex", "wille"].iter().map(|b| b.to_string()).chain(cat.skills.keys().cloned());
                    design::combo(ui, "talent_probe", 190.0, &talent::target_name(&self.target, cat), |ui| {
                        for o in options {
                            if ui.selectable_label(self.target == o, talent::target_name(&o, cat)).clicked() {
                                self.target = o;
                            }
                        }
                    });
                }
                5 => {
                    let now = cat.conditions.get(&self.condition).map_or("?", |c| c.name.as_str());
                    design::combo(ui, "talent_zustand", 190.0, now, |ui| {
                        for c in cat.conditions.values() {
                            if ui.selectable_label(self.condition == c.id, &c.name).clicked() {
                                self.condition = c.id.clone();
                            }
                        }
                    });
                }
                _ => {
                    paper::hint(ui, "Würfel:");
                    ui.add(egui::TextEdit::singleline(&mut self.formula).desired_width(90.0).char_limit(30));
                }
            }
            if self.block != 0 && self.block != 2 {
                for (i, (_, name)) in USES.iter().enumerate() {
                    if paper::chip(ui, self.uses == i, name).clicked() {
                        self.uses = i;
                    }
                }
            }
        });
        let next = self.build();
        let problem = talent::check(std::slice::from_ref(&next), cat);
        ui.horizontal_wrapped(|ui| {
            if paper::chip(ui, false, "+ Baustein hinzufügen").clicked() && problem.is_none() && self.list.len() < 8 {
                self.list.push(next.clone());
            }
            if let Some(p) = &problem {
                paper::warn(ui, p);
            }
        });
        let mut remove = None;
        for (i, w) in self.list.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                paper::text(ui, format!("• {}", talent::describe(w, cat)));
                if paper::chip(ui, false, "weg").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.list.remove(i);
        }
    }
}
