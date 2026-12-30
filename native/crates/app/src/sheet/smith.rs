//! Zauberschmiede auf dem Papyrus: zusammenstellen, sofort Rang, Wurf und Beschreibung sehen.
use super::paper;
use crate::art::Art;
use crate::design::{btn, combo};
use crate::theme;
use egui::Ui;
use pnp_rules::forge::{suggest_name, ACTIONS, COMPONENTS, DURATIONS, MAX_AREA, MAX_STRENGTH, RANGES, SAVES, SIDE_EFFECTS, TRADITIONS};
use pnp_rules::{forge, random_spec, Catalog, SpellEffect, SpellSpec};

fn pick(ui: &mut Ui, label: &str, value: &mut String, list: &[(&str, &str)]) {
    paper::heading(ui, label);
    ui.horizontal_wrapped(|ui| {
        for (id, name) in list {
            if paper::chip(ui, value == id, if name.is_empty() { "keine" } else { name }).clicked() {
                *value = (*id).to_string();
            }
        }
    });
}

fn several(ui: &mut Ui, label: &str, chosen: &mut Vec<String>, list: &[(&str, &str, u32)]) {
    paper::heading(ui, label);
    ui.horizontal_wrapped(|ui| {
        for (id, name, discount) in list {
            let on = chosen.iter().any(|c| c == id);
            let r = paper::chip(ui, on, name.trim_end_matches('.'));
            let r = if *discount > 0 { crate::design::tip(r, &format!("macht den Zauber {discount} % günstiger")) } else { r };
            if r.clicked() {
                if on {
                    chosen.retain(|c| c != id);
                } else {
                    chosen.push((*id).to_string());
                }
            }
        }
    });
}

pub fn fresh(cat: &Catalog, tradition: &str) -> SpellSpec {
    let mut s = SpellSpec { tradition: tradition.into(), element: "feuer".into(), form: "strahl".into(), ..SpellSpec::default() };
    if !cat.elements.contains_key(&s.element) {
        s.element = cat.elements.keys().next().cloned().unwrap_or_default();
    }
    s.effects.push(SpellEffect { kind: "schaden".into(), strength: 2 });
    forge(&s, cat).spec
}

/// Die Schmiede. `max_rank` begrenzt nur den Würfelknopf und die Warnung.
pub fn ui(ui: &mut Ui, art: &mut Art, spec: &mut SpellSpec, cat: &Catalog, max_rank: u8, seed: &mut u64) {
    let spell = forge(spec, cat);
    // Vorschau oben, damit man die Wirkung beim Basteln sieht
    let color = theme::hex(&spell.color);
    egui::Frame::new().fill(egui::Color32::from_rgba_unmultiplied(255, 246, 220, 120)).stroke(egui::Stroke::new(1.5, color)).corner_radius(8).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
            crate::design::gem(ui, r.center(), 9.0, color, 1.0);
            paper::title(ui, &spell.name, 21.0);
            paper::hint(ui, if spell.rank == 0 { "Kniff".to_string() } else { format!("Rang {}", spell.rank) });
        });
        if !spell.formula.is_empty() {
            let all: Vec<String> = spell.formulas.iter().map(|(n, f)| format!("{n} {}", f.replace("(floor((@stufe+1)/2))d4", "1W4 je zwei Stufen"))).collect();
            paper::text(ui, all.join(" · "));
        }
        paper::text(ui, &spell.description);
        for h in &spell.hints {
            paper::hint(ui, h);
        }
        if spell.overloaded || spell.rank > max_rank {
            paper::warn(ui, format!("Zu mächtig: auf deiner Stufe geht höchstens Rang {max_rank}."));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if btn("Würfeln").icon("crystal-ball").small().show(ui, art).clicked() {
            *seed = seed.wrapping_add(0x9e37_79b9);
            *spec = random_spec(cat, *seed, max_rank, Some(spec.tradition.as_str()));
        }
        if btn("Name vorschlagen").small().show(ui, art).clicked() {
            *seed = seed.wrapping_add(1);
            spec.name = suggest_name(spec, cat, *seed);
        }
    });
    paper::heading(ui, "Name");
    paper::write(ui, &mut spec.name, "leer = Vorschlag", 60);
    pick(ui, "Tradition", &mut spec.tradition, &TRADITIONS);
    paper::heading(ui, "Element");
    ui.horizontal_wrapped(|ui| {
        for e in cat.elements.values() {
            if paper::chip_colored(ui, spec.element == e.id, &e.name, Some(theme::hex(&e.color))).clicked() {
                spec.element = e.id.clone();
            }
        }
    });
    paper::heading(ui, "Form");
    ui.horizontal_wrapped(|ui| {
        for f in cat.forms.values() {
            if crate::design::tip(paper::chip(ui, spec.form == f.id, &f.name), &f.text).clicked() {
                spec.form = f.id.clone();
            }
        }
    });
    paper::heading(ui, "Wirkungen (bis zu 4)");
    let mut remove = None;
    for (i, e) in spec.effects.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let name = cat.effects.get(&e.kind).map_or(e.kind.as_str(), |k| k.name.as_str()).to_string();
            combo(ui, &format!("wirkung{i}"), 190.0, &name, |ui| {
                for k in cat.effects.values() {
                    if ui.selectable_label(e.kind == k.id, &k.name).clicked() {
                        e.kind = k.id.clone();
                    }
                }
            });
            let mut s = i32::from(e.strength);
            if paper::stepper(ui, "Stärke", &mut s, 0..=i32::from(MAX_STRENGTH)) {
                e.strength = s as u8;
            }
            if paper::chip(ui, false, "×").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        spec.effects.remove(i);
    }
    if spec.effects.len() < 4 && paper::chip(ui, false, "+ Wirkung").clicked() {
        spec.effects.push(SpellEffect { kind: "schutz".into(), strength: 1 });
    }
    if spec.effects.iter().any(|e| e.kind == "verhexen") {
        if spec.voice.is_empty() {
            spec.voice = "hex".into();
        }
        pick(ui, "So klingt das Ziel danach im Sprach-Chat", &mut spec.voice, &pnp_rules::VOICES);
    }
    let ranges: Vec<(&str, &str)> = RANGES.iter().map(|r| (r.0, r.1)).collect();
    pick(ui, "Reichweite", &mut spec.range, &ranges);
    if cat.forms.get(&spec.form).is_some_and(|f| f.area) {
        let mut a = i32::from(spec.area);
        if paper::stepper(ui, "Größe der Fläche (Felder)", &mut a, 1..=i32::from(MAX_AREA)) {
            spec.area = a as u8;
        }
    }
    let durations: Vec<(&str, &str)> = DURATIONS.iter().map(|r| (r.0, r.1)).collect();
    pick(ui, "Dauer", &mut spec.duration, &durations);
    let actions: Vec<(&str, &str)> = ACTIONS.iter().map(|r| (r.0, r.1)).collect();
    pick(ui, "Aufwand", &mut spec.actions, &actions);
    pick(ui, "Rettungswurf", &mut spec.save, &SAVES);
    several(ui, "Zutaten", &mut spec.components, &COMPONENTS);
    several(ui, "Nebenwirkungen", &mut spec.side_effects, &SIDE_EFFECTS);
    paper::heading(ui, "Wie sieht er aus?");
    paper::write(ui, &mut spec.flavor, "z. B. blaue Funken, Geruch nach Regen", 200);
}
