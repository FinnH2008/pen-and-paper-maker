//! Nachschlagewerk zu pnp-rules: Zustände, Aktionen, Zauber, Talente, Ausrüstung, Grundregeln und (nur für die
//! Spielleitung) Gegner. Alles stammt aus den mitgelieferten Regeldaten.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::theme::{self, body, bold};
use egui::{Color32, RichText, Ui};
use pnp_rules::{forge, monsters, Catalog, Effect};
use std::sync::LazyLock;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    #[default]
    All,
    Basics,
    Condition,
    Action,
    Spell,
    Feat,
    Gear,
    Monster,
}

const KINDS: [(Kind, &str); 8] = [
    (Kind::All, "Alles"),
    (Kind::Basics, "Grundregeln"),
    (Kind::Condition, "Zustände"),
    (Kind::Action, "Aktionen"),
    (Kind::Spell, "Zauber"),
    (Kind::Feat, "Talente"),
    (Kind::Gear, "Ausrüstung"),
    (Kind::Monster, "Gegner"),
];

struct Entry {
    kind: Kind,
    name: String,
    /// kurze Einordnung unter dem Namen
    sub: String,
    text: String,
    color: String,
    /// Suchtext in Kleinbuchstaben
    hay: String,
}

fn entry(kind: Kind, name: &str, sub: String, text: String, color: &str) -> Entry {
    let hay = format!("{name}\n{sub}\n{text}").to_lowercase();
    Entry { kind, name: name.to_string(), sub, text, color: color.to_string(), hay }
}

fn cost(c: &str) -> &str {
    match c {
        "1" => "1 Aktion",
        "2" => "2 Aktionen",
        "3" => "3 Aktionen",
        "R" => "Reaktion",
        "F" => "freie Aktion",
        _ => "passiv",
    }
}

fn effects(list: &[Effect], valued: bool) -> String {
    let each = if valued { " je Stufe" } else { "" };
    let parts: Vec<String> = list
        .iter()
        .map(|e| {
            let target = match e.target.as_str() {
                "alles" => "alle Würfe und Werte".to_string(),
                "rk" => "Rüstungsklasse".into(),
                "angriff" => "Angriff".into(),
                "schaden" => "Schaden".into(),
                "tempo" => "Tempo".into(),
                "aktionen" => "Aktionen".into(),
                "zaeh" => "Zähigkeit".into(),
                "reflex" => "Reflex".into(),
                "wille" => "Wille".into(),
                "wahrnehmung" => "Wahrnehmung".into(),
                "initiative" => "Initiative".into(),
                "lp" | "lp_stufe" => "Lebenspunkte".into(),
                other => match other.split_once(':') {
                    Some(("attr", a)) => format!("Würfe mit {}", a.to_uppercase()),
                    Some(("resistenz", el)) => format!("Resistenz {el}"),
                    _ => return String::new(),
                },
            };
            format!("{:+} {target}{each}", e.value)
        })
        .filter(|p| !p.is_empty())
        .collect();
    parts.join(", ")
}

const BASICS: [(&str, &str); 8] = [
    ("Die drei Aktionen", "In deinem Zug hast du drei Aktionen und dazu eine Reaktion. Schreiten, Zuschlagen oder Gegenstand ziehen kosten eine Aktion, viele Zauber zwei."),
    ("Proben und Erfolgsgrade", "W20 + Bonus gegen den Schwierigkeitsgrad. Erreicht: Erfolg. 10 oder mehr darüber: kritischer Erfolg. 10 oder mehr darunter: kritischer Fehlschlag. Eine gewürfelte 20 hebt den Grad um eins, eine 1 senkt ihn."),
    ("Mehrfachangriffsabzug", "Der zweite Angriff im selben Zug erhält −5, jeder weitere −10. Mit wendigen Waffen nur −4 und −8."),
    ("Rettungswürfe", "Zähigkeit, Reflex und Wille. Bei Schaden gilt meist: kritischer Erfolg nichts, Erfolg die Hälfte, Fehlschlag voll, kritischer Fehlschlag doppelt."),
    ("Bewusstlos und sterbend", "Bei 0 Lebenspunkten beginnt das Sterben. Zu Beginn deines Zuges legst du einen Erholungswurf ab; erreicht „sterbend“ die 4, ist die Figur tot."),
    ("Initiative", "Zu Kampfbeginn würfeln alle Wahrnehmung (oder die Fertigkeit, die passt). Der höchste Wert beginnt."),
    ("Übungsgrade", "Ungeübt, Geübt, Experte, Meister, Legende. Ab „Geübt“ zählt deine Stufe zum Wurf, jeder Grad bringt 2 weitere Punkte."),
    ("Schild heben", "Eine Aktion: Der Schild zählt bis zu deinem nächsten Zug zur Rüstungsklasse."),
];

static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let cat = Catalog::builtin();
    let mut list: Vec<Entry> = BASICS.iter().map(|(n, t)| entry(Kind::Basics, n, "Grundregel".into(), t.to_string(), "#c9a55a")).collect();
    for c in cat.conditions.values() {
        let fx = effects(&c.effects, c.valued);
        let mut sub = vec!["Zustand"];
        if c.valued {
            sub.push("mit Stufe");
        }
        if c.decays {
            sub.push("lässt am Zugende nach");
        }
        let text = if fx.is_empty() { c.text.clone() } else { format!("{}\n{fx}", c.text) };
        list.push(entry(Kind::Condition, &c.name, sub.join(" · "), text, &c.color));
    }
    for a in cat.actions.values() {
        let skill = cat.skills.get(&a.skill).map_or(if a.skill == "wahrnehmung" { "Wahrnehmung" } else { "" }, |s| &s.name);
        let sub = [cost(&a.cost), skill].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        list.push(entry(Kind::Action, &a.name, sub, a.text.clone(), "#5b9bd5"));
    }
    for spec in cat.spells.values() {
        let s = forge(spec, &cat);
        let tradition = match spec.tradition.as_str() {
            "arkan" => "Arkan",
            "heilig" => "Heilig",
            "seele" => "Seele",
            "natur" => "Natur",
            other => other,
        };
        let element = cat.elements.get(&spec.element).map_or("", |e| &e.name);
        let rank = if s.rank == 0 { "Kniff".to_string() } else { format!("Rang {}", s.rank) };
        list.push(entry(Kind::Spell, &spec.name, format!("{rank} · {tradition} · {element}"), format!("{}\n{}", spec.flavor, s.description), &s.color));
    }
    for f in cat.feats.values() {
        let owner = cat.classes.get(&f.owner).map(|c| c.name.as_str()).or_else(|| cat.ancestries.get(&f.owner).map(|a| a.name.as_str())).or_else(|| cat.skills.get(&f.owner).map(|s| s.name.as_str()));
        let act = if f.actions.is_empty() { "" } else { cost(&f.actions) };
        let level = format!("ab Stufe {}", f.level.max(1));
        let sub = [owner.unwrap_or("Allgemein"), &level, act].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        list.push(entry(Kind::Feat, &f.name, sub, f.text.clone(), "#9b6fc4"));
    }
    for w in cat.weapons.values() {
        let range = if w.range > 0 { format!("Reichweite {} Felder", w.range) } else { "Nahkampf".into() };
        let traits = if w.traits.is_empty() { String::new() } else { format!("\nMerkmale: {}", w.traits.join(", ")) };
        let text = format!("Schaden {} {} · {range} · {} Hand · {} Silber{traits}", w.damage, w.damage_type, w.hands, w.price);
        list.push(entry(Kind::Gear, &w.name, "Waffe".into(), text, "#b07a4a"));
    }
    for a in cat.armors.values() {
        let text = format!("Rüstungsklasse +{} · {} Silber\n{}", a.ac, a.price, a.text);
        list.push(entry(Kind::Gear, &a.name, format!("Rüstung · {}", a.category), text, "#8a8f98"));
    }
    for g in cat.gear.values() {
        list.push(entry(Kind::Gear, &g.name, "Gegenstand".into(), format!("{}\n{} Silber", g.text, g.price), "#7d9a5a"));
    }
    for m in monsters::builtin() {
        let attacks: Vec<String> = m.attacks.iter().map(|a| format!("{} {:+} ({} {})", a.name, a.bonus, a.damage, a.dtype)).collect();
        let text = format!(
            "{}\nLP {} · RK {} · Zäh {:+} · Ref {:+} · Wil {:+} · Wahrnehmung {:+} · Tempo {}\n{}",
            m.text, m.hp, m.ac, m.fort, m.reflex, m.will, m.perception, m.speed, attacks.join("\n")
        );
        list.push(entry(Kind::Monster, &m.name, format!("Gegner · Stufe {}", m.level), text, &m.color));
    }
    list
});

/// Treffer für Art und Suchwörter (alle müssen vorkommen); Namenstreffer zuerst. Gegner nur für die Spielleitung.
fn find(kind: Kind, search: &str, gm: bool) -> Vec<&'static Entry> {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(String::from).collect();
    let mut hits: Vec<&Entry> = ENTRIES
        .iter()
        .filter(|e| (gm || e.kind != Kind::Monster) && (kind == Kind::All || e.kind == kind))
        .filter(|e| words.iter().all(|w| e.hay.contains(w)))
        .collect();
    if let Some(first) = words.first() {
        hits.sort_by_key(|e| !e.hay.starts_with(first));
    }
    hits
}

/// Mehr Karten je Bild würden die Liste zäh machen.
const SHOWN: usize = 60;

#[derive(Default)]
pub struct Regeln {
    search: String,
    kind: Kind,
    open: String,
}

impl Regeln {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, gm: bool) {
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::field(ui, widgets::input(&mut self.search, "Nachschlagen: Liegend, Feuer, Schild …").char_limit(60));
            ui.horizontal_wrapped(|ui| {
                for (k, name) in KINDS {
                    if (gm || k != Kind::Monster) && btn(name).small().on(self.kind == k).show(ui, &mut shell.art).clicked() {
                        self.kind = k;
                    }
                }
            });
            let hits = find(self.kind, &self.search, gm);
            widgets::hint(ui, format!("{} Einträge", hits.len()));
            egui::ScrollArea::vertical().id_salt(("regeln", self.kind as u8)).auto_shrink(false).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // wenige Treffer stehen gleich offen
                let all_open = hits.len() <= 4;
                for e in hits.iter().take(SHOWN) {
                    let key = format!("{:?}/{}", e.kind, e.name);
                    let open = all_open || self.open == key;
                    let color = if e.color.is_empty() { theme::BRASS } else { theme::hex(&e.color) };
                    let clicked = widgets::card(ui, &key, color, open, |ui| {
                        let head = ui.add(egui::Label::new(RichText::new(&e.name).font(bold(15.0)).color(theme::INK)).wrap().sense(egui::Sense::click()));
                        let sub = ui.add(egui::Label::new(RichText::new(&e.sub).font(body(12.0)).color(Color32::from_gray(150))).sense(egui::Sense::click()));
                        if open {
                            ui.add(egui::Label::new(RichText::new(e.text.trim()).font(body(14.0)).color(theme::INK_2)).wrap());
                        }
                        head.clicked() || sub.clicked()
                    });
                    if clicked {
                        self.open = if self.open == key { String::new() } else { key };
                    }
                }
                if hits.len() > SHOWN {
                    widgets::hint(ui, "Mehr zeigt die Suche.");
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alles_ist_auffindbar_und_gegner_bleiben_geheim() {
        for (k, _) in KINDS.iter().skip(1) {
            assert!(!find(*k, "", true).is_empty(), "{k:?}");
        }
        assert!(find(Kind::Monster, "", false).is_empty());
        assert!(find(Kind::All, "", false).iter().all(|e| e.kind != Kind::Monster));
        assert_eq!(find(Kind::Spell, "glutfinger", false)[0].name, "Glutfinger");
        assert!(!find(Kind::Condition, "stufe", false).is_empty());
    }
}
