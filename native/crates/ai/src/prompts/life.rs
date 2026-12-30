//! Lebendige Welt: einmal je Figur ein Vorrat an Zurufen und ein Tagesablauf, damit im Spiel nichts gerechnet
//! werden muss. Wissen, Ziel und Vorgeschichte bekommt das Modell absichtlich nicht – was eine Figur quer
//! durch den Raum ruft, darf nichts verraten.

use super::lines::{entries, tidy};
use super::{clip, msg, Message, Role};

#[derive(Debug, Clone, Default)]
pub struct LifeAsk {
    pub name: String,
    pub desc: String,
    pub persona: String,
    /// wo sie ist
    pub place: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawLife {
    pub calls: Vec<String>,
    /// an Vertraute, mit `{name}`
    pub friend: Vec<String>,
    /// morgens, tagsüber, abends, nachts
    pub doing: [String; 4],
    pub weapon: String,
    pub theft: String,
    pub fight: String,
    pub hurt: String,
}

const EXAMPLE: (&str, &str) = (
    "FIGUR: Alte Grete\nAUSSEHEN: eine krumme Fischerin mit Salz im Haar\nART: brummig, aber gutherzig; redet vom Wetter\nORT: Steg am Fluss",
    "RUF: Na, auch nasse Füße holen?\nRUF: Das Wasser gefällt mir heute nicht.\nRUF: Steht mir nicht im Licht, Kinder.\n\
     FREUND: Ach, {name}! Setz dich her.\n\
     MORGEN: Grete leert die Reusen.\nTAG: Grete flickt ein altes Netz.\nABEND: Grete räuchert den Fang.\nNACHT: Grete döst neben der Laterne.\n\
     WAFFE: Steck das Ding weg, sonst schwimmt es!\nDIEB: Finger aus meinem Korb!\nKAMPF: Bei allen Fluten, nicht auf meinem Steg!\nVERLETZT: Halt still, das muss man verbinden.",
);

pub fn life_messages(ask: &LifeAsk) -> Vec<Message> {
    let system = "Du schreibst für ein deutsches Pen-&-Paper-Rollenspiel, was eine Figur von sich aus ruft und tut. \
                  Antworte immer mit genau diesen Zeilen:\n\
                  RUF: (dreimal) ein kurzer Satz, den sie Fremden im Vorbeigehen zuruft\n\
                  FREUND: ihr Gruß an jemanden, den sie mag; schreibe {name} dorthin, wo dessen Name steht\n\
                  MORGEN:, TAG:, ABEND:, NACHT: was sie dann tut; ein kurzer Satz in der dritten Person, der mit ihrem Namen beginnt\n\
                  WAFFE: was sie dem zuruft, der eine Waffe zieht\n\
                  DIEB: was sie dem Dieb zuruft, den sie erwischt\n\
                  KAMPF: was sie ruft, wenn vor ihr gekämpft wird\n\
                  VERLETZT: was sie zu einem Verletzten sagt\n\n\
                  Regeln: in der Sprechweise der Figur, jeder Satz höchstens zwölf Wörter, richtiges Deutsch. \
                  Keine Geheimnisse, keine Regieanweisungen, keine Anführungszeichen, keine anderen Namen. \
                  Was sie tut, passt zu ihr selbst; an einem fremden Ort übernimmt sie nicht die Arbeit anderer.";
    let question = format!("FIGUR: {}\nAUSSEHEN: {}\nART: {}\nORT: {}", clip(&ask.name, 60), clip(&ask.desc, 300), clip(&ask.persona, 500), clip(&ask.place, 120));
    vec![msg(Role::System, system), msg(Role::User, EXAMPLE.0), msg(Role::Assistant, EXAMPLE.1), msg(Role::User, question.replace("\n\n", "\n"))]
}

const KEYS: &[(&str, &str)] = &[
    ("ruf", "call"),
    ("zuruf", "call"),
    ("freund", "friend"),
    ("gruss", "friend"),
    ("morgen", "d0"),
    ("morgens", "d0"),
    ("tag", "d1"),
    ("tagsueber", "d1"),
    ("abend", "d2"),
    ("abends", "d2"),
    ("nacht", "d3"),
    ("nachts", "d3"),
    ("waffe", "weapon"),
    ("dieb", "theft"),
    ("diebstahl", "theft"),
    ("kampf", "fight"),
    ("verletzt", "hurt"),
];

/// Ein gerufener Satz, ohne Regieanweisung und Anführungszeichen
fn line(value: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for c in value.chars() {
        // *Regie* und (Regie) gehören nicht in die Sprechblase
        match c {
            '*' => inside = !inside,
            '(' => inside = true,
            ')' => inside = false,
            _ if !inside => text.push(c),
            _ => {}
        }
    }
    let text = text.replace("[Name]", "{name}").replace("[name]", "{name}").replace("{Name}", "{name}");
    let text = tidy(&text);
    let rest = text.replace("{name}", "");
    let usable = rest.chars().filter(|c| c.is_alphabetic()).count() >= 2 && !rest.contains(['{', '}', '[', ']', '<']) && text.chars().count() <= 110;
    if usable { text } else { String::new() }
}

/// „Grete flickt ein Netz.“ → „flickt ein Netz“
fn doing(value: &str, name: &str) -> String {
    let mut text = tidy(value.trim_matches('*'));
    // jedes Wort des Namens, denn das Modell kürzt ihn verschieden ab („Alte Grete“ → „Grete“)
    for start in name.split_whitespace().chain(["Die", "Der", "Sie", "Er", "Es"]).chain(name.split_whitespace()) {
        if let Some(rest) = text.strip_prefix(start).filter(|r| r.starts_with(' ')) {
            text = rest.trim_start().to_string();
        }
    }
    let text = text.trim_end_matches(['.', '!']).trim();
    let mut chars = text.chars();
    let lower = chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect());
    // nur die dritte Person („fegt“, nicht „fege“ oder „feg“); sonst gilt die Vorgabe
    let third = lower.split_whitespace().next().is_some_and(|verb| verb.ends_with('t'));
    if third && lower.chars().count() <= 70 && !lower.contains(['{', '[', '<']) { lower } else { String::new() }
}

/// `None`: nichts Brauchbares dabei
pub fn parse_life(text: &str, name: &str) -> Option<RawLife> {
    let mut out = RawLife::default();
    // Kleine Modelle reden die Figur gern mit ihrem eigenen Namen an.
    let own: Vec<&str> = name.split_whitespace().filter(|w| w.chars().count() >= 4).take(if name.split_whitespace().count() > 2 { 0 } else { 2 }).collect();
    for (key, value) in entries(text, KEYS, &[]) {
        let mut said = line(&value);
        if said.split(|c: char| !c.is_alphabetic()).any(|w| own.contains(&w)) {
            said.clear();
        }
        match key {
            "call" if !said.is_empty() && out.calls.len() < 6 && !out.calls.contains(&said) && !said.contains("{name}") => out.calls.push(said),
            // ohne Platzhalter stünde dort irgendein erfundener Name
            "friend" if said.contains("{name}") && out.friend.len() < 3 => out.friend.push(said),
            "weapon" if out.weapon.is_empty() => out.weapon = said,
            "theft" if out.theft.is_empty() => out.theft = said,
            "fight" if out.fight.is_empty() => out.fight = said,
            "hurt" if out.hurt.is_empty() => out.hurt = said,
            "d0" | "d1" | "d2" | "d3" => {
                let i = usize::from(key.as_bytes()[1] - b'0');
                if out.doing[i].is_empty() {
                    out.doing[i] = doing(&value, name);
                }
            }
            _ => {}
        }
    }
    (out.calls.len() >= 2).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liest_auch_unsauber() {
        let text = "Gern!\n**RUF 1:** *winkt* „Hereinspaziert!“\nRuf: Kein Bier mehr. (lacht)\nRUF: Kein Bier mehr.\nRUF: [Ort]\nFREUND: Da ist ja [Name]!\n\
                    Morgens: Hedda fegt die Stube.\n- TAG: Sie zapft Bier\nABEND: ruhe mich aus\nFREUND: Hallo, Klaus!\nNACHT: *Schläft*\nWAFFE: Raus damit!\nDIEB: -";
        let l = parse_life(text, "Hedda Brandt").unwrap();
        assert_eq!(l.calls, ["Hereinspaziert!", "Kein Bier mehr."]);
        assert_eq!(l.friend, ["Da ist ja {name}!"]);
        assert_eq!(l.doing, ["fegt die Stube", "zapft Bier", "", "schläft"]);
        assert_eq!((l.weapon.as_str(), l.theft.as_str()), ("Raus damit!", ""));
        assert!(parse_life("Das kann ich nicht.", "x").is_none() && parse_life(&"RUF: a\n".repeat(9000), "x").is_none());
    }

    #[test]
    fn das_beispiel_passt_und_nichts_geheimes_geht_mit() {
        let l = parse_life(EXAMPLE.1, "Alte Grete").unwrap();
        assert!(l.calls.len() == 3 && l.friend.len() == 1 && l.doing.iter().all(|d| !d.is_empty()) && !l.hurt.is_empty());
        let m = life_messages(&LifeAsk { name: "Jost".into(), place: "Hof".into(), ..LifeAsk::default() });
        assert_eq!(m.len(), 4);
        assert!(m[3].content.starts_with("FIGUR: Jost"));
    }
}
