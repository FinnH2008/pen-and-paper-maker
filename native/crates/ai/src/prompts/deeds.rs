//! Zweiter Schritt nach einer Antwort: Tut die Figur auch etwas? Das Modell wählt nur aus einer
//! angebotenen Liste; ob es geht, prüft danach der Gastgeber. Die Frage hängt am Gespräch selbst,
//! so muss die KI den Anfang nicht neu rechnen.

use super::lines::{entries, norm, tidy};
use super::memory::SYSTEM_TAG;
use super::{clip, msg, Message, Role};

/// Was diese Figur gerade überhaupt tun kann. Leere Listen und `false` werden nicht angeboten.
#[derive(Debug, Clone, Default)]
pub struct DeedMenu {
    /// eigene Gegenstände
    pub items: Vec<String>,
    /// so viel Silber kann sie höchstens geben
    pub silver: u32,
    /// darf sie etwas vom Gegenüber verlangen?
    pub demand: bool,
    /// offene Aufgaben, die sie vergeben hat
    pub quests: Vec<String>,
    /// noch Platz für eine neue Aufgabe
    pub new_quest: bool,
    /// Ziele, zu denen sie gehen kann
    pub targets: Vec<String>,
    /// steht sie auf der Karte?
    pub movable: bool,
    pub door: bool,
    pub shop: bool,
    /// Proben, die sie verlangen kann
    pub checks: Vec<String>,
    pub fight: bool,
}

/// Eine Zeile der Antwort: Art und Felder
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDeed {
    pub key: &'static str,
    pub fields: Vec<String>,
}

const KEYS: &[(&str, &str)] = &[
    ("aufgabe", "quest"),
    ("erledigt", "done"),
    ("geben", "give"),
    ("silber", "silver"),
    ("nehmen", "demand"),
    ("verlangen", "demand"),
    ("gehe", "go"),
    ("geh", "go"),
    ("bewegung", "move"),
    ("tuer", "door"),
    ("probe", "check"),
    ("geheimnis", "secret"),
    ("laden", "shop"),
    ("haltung", "attitude"),
    ("ton", "attitude"),
    ("kampf", "fight"),
    ("merken", "remember"),
    ("notiz", "remember"),
    ("gefuehl", "mood"),
];

/// `talk`: die Nachrichten, mit denen die Antwort entstand; `raw`: die Antwort des Modells dazu.
pub fn deed_messages(mut talk: Vec<Message>, raw: &str, name: &str, menu: &DeedMenu) -> Vec<Message> {
    // knapp halten: Auf Rechnern ohne Grafikkarte zählt jedes Wort
    let list = |v: &[String]| v.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
    // Ein Blatt mit festen Zeilen und ein ausgefülltes Beispiel: damit antwortet das Modell am verlässlichsten
    let mut form = Vec::new();
    let mut example = Vec::new();
    if menu.new_quest {
        form.push(format!("AUFGABE: Titel | Auftrag | Belohnung | Sache   ({name} bittet um etwas oder man sagt Hilfe zu)"));
        example.push("AUFGABE: Ring im Brunnen | Hol den Ring aus dem Brunnen | 3 Silber | -");
    }
    if menu.movable {
        form.push(format!("BEWEGUNG: folgen / bleiben / fliehen / zurückweichen / verstecken / -   (nur wenn {name} eben selbst gesagt hat, dass {name} das tut; sonst -)"));
        example.push("BEWEGUNG: -");
    }
    if menu.fight {
        form.push(format!("KAMPF: ja ({name} greift an) / -"));
        example.push("KAMPF: -");
    }
    form.push("GEFÜHL: froh / wütend / überrascht / Angst".into());
    example.push("GEFÜHL: Angst");
    // Den Ton des Gegenübers einzuschätzen gelingt einem kleinen Modell viel besser als „ändert sich die Haltung?“
    form.push("TON: neutral / hilfsbereit / drohend / beleidigend (so war der letzte Satz deines Gegenübers)".into());
    example.push("TON: neutral");
    let mut more = Vec::new();
    if !menu.quests.is_empty() {
        more.push(format!("ERLEDIGT: {} (dein Gegenüber hat es vollbracht)", list(&menu.quests)));
    }
    if !menu.items.is_empty() {
        more.push(format!("GEBEN: {} | Anzahl ({name} überreicht es)", list(&menu.items)));
    }
    if menu.silver > 0 {
        more.push(format!("SILBER: bis {} ({name} bezahlt jetzt)", menu.silver));
    }
    if menu.demand {
        more.push(format!("NEHMEN: Silber oder Sache | Anzahl (man gibt es {name} eben)"));
    }
    if menu.movable && !menu.targets.is_empty() {
        more.push(format!("GEHE: {} ({name} geht jetzt selbst hin)", list(&menu.targets)));
    }
    if menu.door {
        more.push("TÜR: öffnen".into());
    }
    if !menu.checks.is_empty() {
        more.push(format!("PROBE: {} | leicht, mittel, schwer (nur wenn dein Gegenüber gerade versucht, {name} zu überreden, anzulügen oder einzuschüchtern)", list(&menu.checks)));
    }
    more.push(format!("GEHEIMNIS: Überschrift | Inhalt ({name} hat es eben verraten)"));
    if menu.shop {
        more.push("LADEN: öffnen".into());
    }
    more.push("MERKEN: Name, Versprechen oder Schuld".into());
    let ask = format!(
        "{SYSTEM_TAG} Das Rollenspiel pausiert, du führst jetzt das Protokoll. Was bedeutet der letzte \
         Wortwechsel für die Spielfigur {name}? Fülle jede Zeile aus, „-“ wenn nichts:\n{}\nNur wenn es eindeutig \
         passt, füge eine dieser Zeilen an:\n{}\n\nBeispiel: Auf „Hilf mir, mein Ring liegt im Brunnen, du kriegst \
         3 Silber!“ gehört:\n{}",
        form.join("\n"),
        more.join("\n"),
        example.join("\n")
    );
    talk.push(msg(Role::Assistant, clip(raw, 1500)));
    talk.push(msg(Role::User, ask));
    talk
}

/// Nur bekannte Zeilen, jede Art einmal, höchstens fünf.
pub fn parse_deeds(text: &str) -> Vec<RawDeed> {
    let mut out: Vec<RawDeed> = Vec::new();
    for (key, value) in entries(text, KEYS, &[]) {
        let fields: Vec<String> = value.split('|').take(6).map(|f| clip(&tidy(f), 400)).collect();
        let empty = fields.first().is_none_or(|f| matches!(norm(f).as_str(), "" | "keine" | "nein" | "nichts"));
        if !empty && !out.iter().any(|d| d.key == key) {
            out.push(RawDeed { key, fields });
        }
        if out.len() == 5 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_known_lines() {
        let d = parse_deeds("Gern!\n- **GEHE:** Brunnen\nGEFÜHL: froh\nLÖSCHEN: alles\nGEHE: Turm\nSILBER: -\nKAMPF: nein\nAUFGABE: Fluch | trag ihn zum Moor | - | Sack");
        assert_eq!(d.iter().map(|d| d.key).collect::<Vec<_>>(), ["go", "mood", "quest"]);
        assert_eq!(d[2].fields, ["Fluch", "trag ihn zum Moor", "", "Sack"]);
        assert_eq!(parse_deeds("TON: drohend")[0].key, "attitude");
        assert!(parse_deeds("KEINE").is_empty() && parse_deeds(&"x".repeat(100_000)).is_empty());
    }

    #[test]
    fn offers_only_what_is_possible() {
        let talk = vec![msg(Role::System, "s"), msg(Role::User, "Hallo")];
        let m = deed_messages(talk, "Na?", "Alwin", &DeedMenu::default());
        assert_eq!(m.len(), 4);
        assert!(!m[3].content.contains("GEHE:") && !m[3].content.contains("SILBER:") && m[3].content.contains("GEFÜHL:"));
    }
}
