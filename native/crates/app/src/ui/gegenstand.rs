//! Ein Gegenstand als Formular und Karte: Werte, Wirkung, Seltenheit, Beschreibung, Bild.
//! Die Einschätzung („passt zur Stufe?“) rechnet pnp-rules.
use super::bild::Picker;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::theme::{self, body, bold};
use egui::{Color32, Ui};
use pnp_core::state::{Item, ItemEffect, ItemProps, Power};
use pnp_rules::approval::{assess, weaken, Assessment, Content, Verdict};
use pnp_rules::model::{Attr, CustomItem, Effect, Rarity};
use pnp_rules::Catalog;
use serde_json::Value;
use std::sync::OnceLock;

pub const KINDS: [(&str, &str); 5] = [("gegenstand", "Gegenstand"), ("waffe", "Waffe"), ("ruestung", "Rüstung"), ("trank", "Trank"), ("wunder", "Wunder")];
pub const RARITIES: [(&str, &str); 4] = [("gewoehnlich", "Gewöhnlich"), ("ungewoehnlich", "Ungewöhnlich"), ("selten", "Selten"), ("einzigartig", "Einzigartig")];
/// Ziele der Wirkung (Kennungen wie in pnp-rules)
pub const TARGETS: [(&str, &str); 11] = [
    ("rk", "Rüstungsklasse"),
    ("angriff", "Angriff"),
    ("schaden", "Schaden"),
    ("lp", "Lebenspunkte"),
    ("zaeh", "Zähigkeit"),
    ("reflex", "Reflex"),
    ("wille", "Wille"),
    ("wahrnehmung", "Wahrnehmung"),
    ("zauber", "Zauberkraft"),
    ("tempo", "Tempo"),
    ("alles", "Alle Proben"),
];
pub const ICONS: [&str; 20] = [
    "broadsword", "battle-axe", "bow-arrow", "plain-dagger", "wizard-staff", "shield", "leather-armor", "visored-helm", "boots", "ring",
    "gem-pendant", "potion-ball", "scroll-unfurled", "spell-book", "key", "torch", "knapsack", "bread", "coins", "crown",
];

fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(Catalog::builtin)
}

const CURES: [(&str, &str); 4] = [("vergiftet", "Gift"), ("blutend", "Blutung"), ("benommen", "Benommenheit"), ("betaeubt", "Betäubung")];

fn toggle(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|x| x == id) {
        Some(n) => {
            list.remove(n);
        }
        None => list.push(id.to_string()),
    }
}

/// „Wer darf es benutzen?“: Klassen, Völker, Mindeststufe und Mindestattribut.
fn need_ui(ui: &mut Ui, shell: &mut Shell, p: &mut ItemProps) {
    let mut n = p.need.clone().unwrap_or_default();
    let title = if p.need.is_some() { "Wer darf es benutzen? (eingeschränkt)" } else { "Wer darf es benutzen? (alle)" };
    egui::CollapsingHeader::new(title).id_salt("bedingung").show(ui, |ui| {
        widgets::label(ui, "Nur diese Klassen (nichts gewählt = alle)");
        ui.horizontal_wrapped(|ui| {
            for (id, c) in &catalog().classes {
                if btn(&c.name).small().on(n.classes.contains(id)).show(ui, &mut shell.art).clicked() {
                    toggle(&mut n.classes, id);
                }
            }
        });
        widgets::label(ui, "Nur diese Völker (nichts gewählt = alle)");
        ui.horizontal_wrapped(|ui| {
            for (id, a) in &catalog().ancestries {
                if btn(&a.name).small().on(n.ancestries.contains(id)).show(ui, &mut shell.art).clicked() {
                    toggle(&mut n.ancestries, id);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            widgets::label(ui, "ab Stufe");
            ui.add(egui::DragValue::new(&mut n.level).range(0..=20));
            widgets::label(ui, "Attribut");
            let name = Attr::ALL.iter().find(|a| a.key() == n.attr).map_or("keins", |a| a.name());
            widgets::combo(ui, "bedingung-attribut", 130.0, name, |ui| {
                ui.selectable_value(&mut n.attr, String::new(), "keins");
                for a in Attr::ALL {
                    ui.selectable_value(&mut n.attr, a.key().to_string(), a.name());
                }
            });
            if !n.attr.is_empty() {
                widgets::label(ui, "mindestens");
                ui.add(egui::DragValue::new(&mut n.min).range(-5..=10));
            }
        });
    });
    let empty = n.classes.is_empty() && n.ancestries.is_empty() && n.level <= 1 && n.attr.is_empty();
    // eine halb eingestellte Stufe nicht gleich wieder verwerfen
    p.need = (!empty || n.level > 0 || n.min != 0).then_some(n);
}

fn name_of<'a>(list: &[(&'a str, &'a str)], id: &str) -> &'a str {
    list.iter().find(|x| x.0 == id).or_else(|| list.first()).map_or("", |x| x.1)
}

pub fn rarity_color(rarity: &str) -> Color32 {
    match rarity {
        "ungewoehnlich" => Color32::from_rgb(0x5f, 0xb8, 0x6a),
        "selten" => Color32::from_rgb(0x55, 0x9c, 0xe6),
        "einzigartig" => Color32::from_rgb(0xe0, 0x8a, 0x2e),
        _ => theme::BRASS,
    }
}

/// Eine Zeile, was der Gegenstand kann.
pub fn summary(i: &Item) -> String {
    let mut parts = Vec::new();
    if let Some(p) = &i.props {
        parts.push(format!("{} · {}", name_of(&KINDS, &p.kind), name_of(&RARITIES, &p.rarity)));
        if p.level > 0 {
            parts.push(format!("Stufe {}", p.level));
        }
        for e in &p.effects {
            parts.push(format!("{} {:+}", TARGETS.iter().find(|t| t.0 == e.z).map_or(e.z.as_str(), |t| t.1), e.w));
        }
        if p.price > 0 {
            parts.push(format!("{} Silber", p.price));
        }
        // eigene Maße zeigen, damit die Spielleitung sie beim Genehmigen sieht
        if let Some(kg) = p.weight {
            parts.push(format!("{} kg", super::gepaeck::short(kg)));
        }
        if let Some(n) = p.slots {
            parts.push(format!("Plätze {n}"));
        }
        if p.stack > 0 {
            parts.push(format!("{} je Stapel", p.stack));
        }
        if p.bag > 0 {
            parts.push(format!("Tasche +{}", p.bag));
        }
    }
    if !i.roll.is_empty() {
        parts.push(format!("Wurf {}", i.roll));
    }
    parts.extend(pnp_rules::usable::describe(i, catalog()));
    parts.extend(i.powers().iter().map(|p| power_text(i, p)));
    parts.join(" · ")
}

/// Worauf ein Bonus zählen kann: Attribute, Kampfwerte, Fertigkeiten.
fn bonus_targets() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Attr::ALL.iter().map(|a| (format!("attr:{}", a.key()), a.name().to_string())).collect();
    out.extend(TARGETS.iter().filter(|t| !matches!(t.0, "lp" | "zauber")).map(|t| (t.0.to_string(), t.1.to_string())));
    out.extend(catalog().skills.iter().map(|(id, k)| (id.clone(), k.name.clone())));
    out
}

fn condition_name(id: &str) -> String {
    catalog().conditions.get(id).map_or_else(|| id.to_string(), |c| c.name.clone())
}

/// „Beim Essen: Vergiftet (5 Runden), Zähigkeit 15 · geheim“
pub fn power_text(i: &Item, p: &Power) -> String {
    let when = match (p.when.as_str(), i.verb()) {
        ("anlegen", _) => "Angelegt",
        ("tragen", _) => "Getragen",
        (_, "essen") => "Beim Essen",
        (_, "trinken") => "Beim Trinken",
        _ => "Beim Benutzen",
    };
    let what = match p.art.as_str() {
        "zustand" => condition_name(&p.target),
        "entfernen" => format!("hebt {} auf", condition_name(&p.target)),
        "heilen" => format!("heilt {}", p.formula),
        "schaden" => format!("{} Schaden", p.formula),
        _ => format!("{} {:+}", pnp_rules::power::target_name(&p.target), p.value),
    };
    let mut out = format!("{when}: {what}");
    if p.rounds > 0 {
        out.push_str(&format!(" ({} Runden)", p.rounds));
    }
    if !p.save.is_empty() {
        let save = match p.save.as_str() {
            "zaeh" => "Zähigkeit",
            "reflex" => "Reflex",
            _ => "Wille",
        };
        out.push_str(&format!(", {save} {} dagegen", p.dc));
    }
    if p.secret {
        out.push_str(" [geheim]");
    }
    out
}

/// Editor der Wirkungen: wann, was, wie lange, Rettungswurf, geheim.
fn powers_ui(ui: &mut Ui, shell: &mut Shell, p: &mut ItemProps) {
    widgets::section(ui, "Wirkungen");
    ui.horizontal_wrapped(|ui| {
        widgets::label(ui, "Man kann es");
        for (id, name) in [("", "benutzen"), ("essen", "essen"), ("trinken", "trinken")] {
            if btn(name).small().on(p.use_as == id).show(ui, &mut shell.art).clicked() {
                p.use_as = id.into();
                // Gegessenes und Getrunkenes ist in der Regel weg
                p.once |= !id.is_empty();
            }
        }
    });
    ui.checkbox(&mut p.once, "verbraucht sich beim Benutzen");
    let conditions: Vec<(String, String)> = catalog().conditions.iter().map(|(id, c)| (id.clone(), c.name.clone())).collect();
    let bonuses = bonus_targets();
    let mut drop = None;
    for (n, w) in p.powers.iter_mut().enumerate() {
        widgets::card(ui, ("wirkung", n), theme::LINE_2, false, |ui| {
            let combo = |ui: &mut Ui, key: &str, width: f32, value: &mut String, list: &[(&str, &str)]| {
                let name = list.iter().find(|x| x.0 == value).map_or("–", |x| x.1);
                widgets::combo(ui, &format!("{key}{n}"), width, name, |ui| {
                    for (id, name) in list {
                        ui.selectable_value(value, id.to_string(), *name);
                    }
                });
            };
            ui.horizontal_wrapped(|ui| {
                combo(ui, "wann", 150.0, &mut w.when, &[("nutzen", "beim Benutzen"), ("anlegen", "angelegt"), ("tragen", "bei sich getragen")]);
                let before = w.art.clone();
                combo(ui, "was", 160.0, &mut w.art, &[("zustand", "Zustand setzen"), ("entfernen", "Zustand aufheben"), ("heilen", "Heilen"), ("schaden", "Schaden"), ("bonus", "Bonus / Malus")]);
                if before != w.art {
                    w.target = match w.art.as_str() {
                        "zustand" | "entfernen" => "vergiftet".into(),
                        "bonus" => "attr:kra".into(),
                        _ => String::new(),
                    };
                    w.formula = if matches!(w.art.as_str(), "heilen" | "schaden") { "1d6".into() } else { String::new() };
                }
                if btn(" × ").small().ghost().tip("Wirkung entfernen").show(ui, &mut shell.art).clicked() {
                    drop = Some(n);
                }
            });
            ui.horizontal_wrapped(|ui| match w.art.as_str() {
                "zustand" | "entfernen" => {
                    let list: Vec<(&str, &str)> = conditions.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
                    combo(ui, "zustand", 170.0, &mut w.target, &list);
                    if w.art == "zustand" {
                        widgets::label(ui, "Stufe");
                        ui.add(egui::DragValue::new(&mut w.value).range(1..=4));
                    }
                }
                "heilen" | "schaden" => {
                    widgets::label(ui, "Würfel");
                    widgets::field(ui, widgets::input(&mut w.formula, "z. B. 1d6+2").desired_width(110.0).char_limit(40));
                }
                _ => {
                    let list: Vec<(&str, &str)> = bonuses.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
                    combo(ui, "bonus", 170.0, &mut w.target, &list);
                    ui.add(egui::DragValue::new(&mut w.value).range(-20..=20));
                }
            });
            if let Some(e) = (!w.formula.trim().is_empty()).then(|| pnp_core::dice::check(&w.formula)).flatten() {
                ui.colored_label(theme::EMBER, e);
            }
            ui.horizontal_wrapped(|ui| {
                if matches!(w.art.as_str(), "zustand" | "bonus") {
                    widgets::label(ui, "Runden (0 = bleibt)");
                    ui.add(egui::DragValue::new(&mut w.rounds).range(0..=1000));
                }
                widgets::label(ui, "Rettungswurf");
                combo(ui, "rettung", 110.0, &mut w.save, &[("", "keiner"), ("zaeh", "Zähigkeit"), ("reflex", "Reflex"), ("wille", "Wille")]);
                if !w.save.is_empty() {
                    widgets::label(ui, "gegen");
                    w.dc = if w.dc == 0 { 15 } else { w.dc };
                    ui.add(egui::DragValue::new(&mut w.dc).range(5..=40));
                }
            });
            ui.checkbox(&mut w.secret, "geheim (bis benutzt oder enthüllt)");
        });
    }
    if let Some(n) = drop {
        p.powers.remove(n);
    }
    if p.powers.len() < 8 && btn("Wirkung hinzufügen").small().icon("magic-swirl").show(ui, &mut shell.art).clicked() {
        p.powers.push(Power { when: "nutzen".into(), art: "zustand".into(), target: "vergiftet".into(), value: 1, ..Power::default() });
    }
}

fn custom(i: &Item) -> CustomItem {
    let p = i.props.clone().unwrap_or_default();
    CustomItem {
        name: i.name.clone(),
        kind: p.kind,
        rarity: match p.rarity.as_str() {
            "ungewoehnlich" => Rarity::Ungewoehnlich,
            "selten" => Rarity::Selten,
            "einzigartig" => Rarity::Einzigartig,
            _ => Rarity::Gewoehnlich,
        },
        level: p.level.min(20) as u8,
        price: p.price,
        text: i.text.clone(),
        damage: i.roll.clone(),
        effects: p.effects.iter().map(|e| Effect::new(&e.z, e.w)).collect(),
        image: i.art.clone(),
        icon: String::new(),
    }
}

/// Wie stark ist das für eine Figur dieser Stufe?
pub fn judge(i: &Item, level: u8) -> Assessment {
    assess(&Content::Item(custom(i)), level, catalog())
}

/// So weit abgeschwächt, dass es zur Stufe passt.
pub fn weakened(i: &Item, level: u8) -> Item {
    let mut out = i.clone();
    if let Content::Item(c) = weaken(&Content::Item(custom(i)), level, catalog()) {
        out.roll = c.damage;
        let p = out.props.get_or_insert_default();
        p.level = u32::from(c.level);
        p.effects = c.effects.into_iter().map(|e| ItemEffect { z: e.target, w: e.value }).collect();
    }
    out
}

pub fn verdict_color(v: Verdict) -> Color32 {
    match v {
        Verdict::Schwach => theme::INK_2,
        Verdict::Passend => theme::MOSS,
        Verdict::Stark => theme::BRASS_HI,
        Verdict::ZuStark => theme::EMBER,
    }
}

/// Die Angaben für `value` in `set`, `char.set` oder `prop.submit`.
pub fn value(i: &Item) -> Value {
    let mut v = serde_json::to_value(i).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("id");
        o.remove("n");
    }
    v
}

/// Bild, Name und Werte nebeneinander; in `card` benutzen.
pub fn row(ui: &mut Ui, shell: &mut Shell, i: &Item) {
    let color = i.props.as_ref().map_or(theme::BRASS, |p| rarity_color(&p.rarity));
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 3, theme::FIELD);
        widgets::corners(ui.painter(), r, 8.0, egui::Stroke::new(1.5, color));
        let art = if i.art.is_empty() { "gi:knapsack" } else { &i.art };
        shell.art.paint(ui.painter(), art, r.shrink(4.0), if art.starts_with("up:") { Color32::WHITE } else { color });
        ui.vertical(|ui| {
            let count = if i.qty == 1.0 { String::new() } else { format!("{}× ", pnp_core::util::fmt_num(i.qty)) };
            ui.add(egui::Label::new(egui::RichText::new(format!("{count}{}", i.name)).font(bold(15.0)).color(theme::INK)).wrap());
            let s = summary(i);
            if !s.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(s).font(body(12.5)).color(theme::INK_2)).wrap());
            }
        });
    });
    if !i.text.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(&i.text).font(body(13.0)).color(theme::INK_2)).wrap());
    }
}

/// Bearbeiteter Gegenstand samt Bildwahl.
pub struct Form {
    pub item: Item,
    qty: u32,
    picker: Picker,
}

impl Form {
    pub fn new(item: Item) -> Form {
        let mut item = item;
        item.props.get_or_insert_with(|| ItemProps { kind: "gegenstand".into(), rarity: "gewoehnlich".into(), level: 1, ..ItemProps::default() });
        let qty = item.qty.clamp(1.0, 99.0) as u32;
        Form { item, qty, picker: Picker::default() }
    }

    pub fn empty() -> Form {
        Form::new(Item { art: "gi:knapsack".into(), ..Item::default() })
    }

    pub fn valid(&self) -> bool {
        !self.item.name.trim().is_empty()
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        // Vorgaben für Gewicht und Platz, ohne die eigenen Angaben
        let mut plain = self.item.clone();
        if let Some(p) = &mut plain.props {
            (p.weight, p.slots, p.stack) = (None, None, 0);
        }
        let usual = pnp_core::carry::size_of(&plain);
        let i = &mut self.item;
        widgets::label(ui, "Name");
        widgets::field(ui, widgets::input(&mut i.name, "z. B. Sturmklinge").char_limit(120));
        let p = i.props.get_or_insert_default();
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            widgets::combo(ui, "art", half, name_of(&KINDS, &p.kind), |ui| {
                for (id, name) in KINDS {
                    ui.selectable_value(&mut p.kind, id.to_string(), name);
                }
            });
            widgets::combo(ui, "seltenheit", half, name_of(&RARITIES, &p.rarity), |ui| {
                for (id, name) in RARITIES {
                    ui.selectable_value(&mut p.rarity, id.to_string(), name);
                }
            });
        });
        ui.horizontal(|ui| {
            widgets::label(ui, "Stufe");
            ui.add(egui::DragValue::new(&mut p.level).range(0..=20));
            widgets::label(ui, "Silber");
            ui.add(egui::DragValue::new(&mut p.price).range(0..=1_000_000));
            widgets::label(ui, "Anzahl");
            ui.add(egui::DragValue::new(&mut self.qty).range(1..=99));
        });
        i.qty = f64::from(self.qty);
        ui.horizontal_wrapped(|ui| {
            widgets::label(ui, "kg je Stück");
            let mut kg = p.weight.unwrap_or(usual.weight);
            if ui.add(egui::DragValue::new(&mut kg).range(0.0..=1000.0).speed(0.1).max_decimals(2)).changed() {
                p.weight = Some(kg);
            }
            widgets::label(ui, "Plätze");
            let mut slots = p.slots.unwrap_or(usual.slots);
            if ui.add(egui::DragValue::new(&mut slots).range(0..=100)).changed() {
                p.slots = Some(slots);
            }
            widgets::label(ui, "Stück je Stapel");
            let mut stack = if p.stack > 0 { p.stack } else { usual.stack };
            if ui.add(egui::DragValue::new(&mut stack).range(1..=1000)).changed() {
                p.stack = stack;
            }
            widgets::label(ui, "Tasche: +Plätze");
            ui.add(egui::DragValue::new(&mut p.bag).range(0..=20));
        });
        widgets::label(ui, "Würfelformel (Schaden oder Heilung, darf leer sein)");
        widgets::field(ui, widgets::input(&mut i.roll, "z. B. 1d8+2").char_limit(100));
        if let Some(e) = (!i.roll.trim().is_empty()).then(|| pnp_core::dice::check(&i.roll)).flatten() {
            ui.colored_label(theme::EMBER, e);
        }
        widgets::label(ui, "Dauerbonus, solange angelegt");
        let mut drop = None;
        for (n, e) in p.effects.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let label = TARGETS.iter().find(|t| t.0 == e.z).map_or(e.z.clone(), |t| t.1.to_string());
                widgets::combo(ui, &format!("ziel{n}"), 170.0, &label, |ui| {
                    for (id, name) in TARGETS {
                        ui.selectable_value(&mut e.z, id.to_string(), name);
                    }
                });
                ui.add(egui::DragValue::new(&mut e.w).range(-20..=20));
                if btn(" × ").small().ghost().tip("Wirkung entfernen").show(ui, &mut shell.art).clicked() {
                    drop = Some(n);
                }
            });
        }
        if let Some(n) = drop {
            p.effects.remove(n);
        }
        if p.effects.len() < 8 && btn("Bonus hinzufügen").small().show(ui, &mut shell.art).clicked() {
            p.effects.push(ItemEffect { z: "angriff".into(), w: 1 });
        }
        ui.checkbox(&mut p.heal, "der Wurf heilt");
        ui.horizontal_wrapped(|ui| {
            widgets::label(ui, "hebt auf:");
            for (id, name) in CURES {
                let on = p.cures.iter().any(|c| c == id);
                if btn(name).small().on(on).show(ui, &mut shell.art).clicked() {
                    toggle(&mut p.cures, id);
                }
            }
        });
        powers_ui(ui, shell, p);
        need_ui(ui, shell, p);
        widgets::label(ui, "Beschreibung");
        widgets::field(ui, egui::TextEdit::multiline(&mut i.text).desired_rows(3).desired_width(f32::INFINITY).char_limit(2000));
        widgets::label(ui, "Bild");
        self.picker.ui(ui, shell, &mut i.art, &ICONS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbole_gibt_es_und_abschwaechen_hilft() {
        for name in ICONS {
            assert!(crate::icons::render(&format!("gi:{name}"), "#fff", 16).is_some(), "{name}");
        }
        for e in pnp_rules::pool::entries() {
            assert!(crate::icons::render(&format!("gi:{}", e.icon), "#fff", 16).is_some(), "{}: {}", e.name, e.icon);
        }
        let mut f = Form::empty();
        assert!(!f.valid());
        f.item.name = "Götterklinge".into();
        f.item.roll = "12d12".into();
        f.item.props = Some(ItemProps { kind: "waffe".into(), effects: vec![ItemEffect { z: "angriff".into(), w: 9 }], ..ItemProps::default() });
        assert_eq!(judge(&f.item, 1).verdict, Verdict::ZuStark);
        let w = weakened(&f.item, 1);
        assert!(judge(&w, 1).verdict <= Verdict::Passend);
        assert_eq!((w.name.as_str(), w.props.unwrap().kind.as_str()), ("Götterklinge", "waffe"));
    }
}
