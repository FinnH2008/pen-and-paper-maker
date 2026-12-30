//! Regiehilfe für die Spielleitung: drei Vorschläge („Was passiert jetzt?“), ein Zwischenfall, ein Gespräch zwischen
//! zwei Figuren. Jede Anfrage ist klein und kurz, Ausführbares steht als Liste da – das Modell wählt nur einen Namen
//! daraus. Anfang und Beispiele sind immer gleich, so muss ein kleines Modell nur die neue Lage lesen.

use super::lines::{entries, fields, norm, plain, tidy};
use super::{clean_text, clip, msg, Message, Role};

/// Reihenfolge der drei Arten
pub const KINDS: [&str; 3] = ["KOMPLIKATION", "FIGUR", "ENTDECKUNG"];

/// Lage und Möglichkeiten je Art als (Name, Erklärung)
#[derive(Debug, Clone, Default)]
pub struct SuggestAsk {
    pub scene: String,
    pub options: [Vec<(String, String)>; 3],
}

/// Eine Zeile der Antwort, ungeprüft
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawIdea {
    /// Stelle in [`KINDS`]
    pub kind: usize,
    pub choice: String,
    pub text: String,
    /// nur bei Figuren: was sie dabei sagt
    pub says: String,
}

const EXAMPLE: (&str, &str) = (
    "LAGE:\nOrt: Fischerhafen (in der Dämmerung)\nHelden: Bruno, Ylva\nAnwesende: Grete (alte Fischerin, freundlich); Korbin (Torwächter, mürrisch)\n\
     Zuletzt geschehen: Die Helden fragen Grete nach dem verschwundenen Boot.\n\
     KOMPLIKATION:\nnebel = Nebel zieht auf\ntor_zu = die Tür fällt ins Schloss\nnur_erzaehlen = etwas anderes Unerwartetes\n\
     FIGUR:\ngrete_geht_zu_bruno = Grete geht zu Bruno\nkorbin_misstrauisch = Korbin wird misstrauisch\nwortmeldung = jemand meldet sich zu Wort\n\
     ENTDECKUNG:\nfund_brief = Die Gruppe findet: Zerrissener Brief\nwahrnehmung = Wahrnehmungsprobe: etwas fällt auf",
    "KOMPLIKATION: nebel | Vom Wasser kriecht dichter Nebel über die Planken. Die Laternen am Steg sind kaum noch zu sehen.\n\
     FIGUR: grete_geht_zu_bruno | Grete legt ihr Netz beiseite und tritt dicht an Bruno heran. | Das Boot kam heute Nacht zurück, leer.\n\
     ENTDECKUNG: fund_brief | Zwischen zwei Fässern klemmt ein nasser Fetzen Papier mit eurem Namen darauf.",
);

pub fn suggest_messages(ask: &SuggestAsk) -> Vec<Message> {
    let system = "Du hilfst der Spielleitung eines deutschen Pen-&-Paper-Abends. Sie fragt: Was passiert jetzt? \
                  Mach drei verschiedene Vorschläge, jede Art genau einmal. Antworte nur mit genau diesen drei Zeilen:\n\
                  KOMPLIKATION: Name aus der Liste KOMPLIKATION | ein oder zwei Sätze zum Vorlesen\n\
                  FIGUR: Name aus der Liste FIGUR | ein oder zwei Sätze zum Vorlesen | was die Figur dabei sagt, oder -\n\
                  ENTDECKUNG: Name aus der Liste ENTDECKUNG | ein oder zwei Sätze zum Vorlesen\n\
                  Regeln: richtiges Deutsch, Gegenwart, die Helden mit „ihr“ ansprechen. Passend zum Ort, zum Abschnitt und zum zuletzt \
                  Geschehenen. Nicht für die Helden handeln oder sprechen, Hintergrundwissen nicht verraten, keine Anführungszeichen.";
    let mut question = format!("LAGE:\n{}", clip(&ask.scene, 1300));
    for (kind, options) in KINDS.iter().zip(&ask.options) {
        let list: Vec<String> = options.iter().take(8).map(|(k, l)| format!("{k} = {}", clip(l, 80))).collect();
        question.push_str(&format!("\n{kind}:\n{}", list.join("\n")));
    }
    vec![msg(Role::System, system), msg(Role::User, EXAMPLE.0), msg(Role::Assistant, EXAMPLE.1), msg(Role::User, question)]
}

const KEYS: &[(&str, &str)] = &[("komplikation", "0"), ("figur", "1"), ("figurenzug", "1"), ("entdeckung", "2"), ("fund", "2")];

/// Ein Satz zum Vorlesen, ohne Regiezeichen
fn spoken(value: &str, max: usize) -> String {
    let text = value.replace(['*', '„', '“', '”', '"'], "");
    clip(&tidy(&text.split_whitespace().collect::<Vec<_>>().join(" ")), max)
}

/// Höchstens eine Zeile je Art
pub fn parse_suggest(text: &str) -> Vec<RawIdea> {
    let mut out: Vec<RawIdea> = Vec::new();
    for (key, value) in entries(text, KEYS, &[]) {
        let kind = key.parse().unwrap_or(0);
        let f = fields(&value);
        let at = |i: usize, max: usize| f.get(i).map_or_else(String::new, |s| spoken(s, max));
        let says = at(2, 160);
        let says = if says == "-" { String::new() } else { says };
        let idea = RawIdea { kind, choice: clip(f.first().map_or("", String::as_str), 60), text: at(1, 320), says };
        if !idea.text.is_empty() && !out.iter().any(|o| o.kind == kind) {
            out.push(idea);
        }
    }
    out
}

const INCIDENT: (&str, &str) = (
    "Ort: Fischerhafen (in der Nacht)\nZwischenfall: Die Tür fällt ins Schloss",
    "Mit einem dumpfen Schlag kracht die schwere Tür hinter euch zu. Von draußen hört ihr, wie jemand hastig den Riegel vorschiebt.",
);

pub fn incident_messages(scene: &str, event: &str) -> Vec<Message> {
    let system = "Du erzählst in einem deutschen Pen-&-Paper-Rollenspiel einen unerwarteten Zwischenfall. Schreibe genau zwei kurze Sätze \
                  zum Vorlesen, in der Gegenwart, an die Gruppe gerichtet („ihr“). Erzähle nur diesen Zwischenfall, ohne ihn aufzulösen. \
                  Keine Anführungszeichen, keine Überschrift.";
    let question = format!("{}\nZwischenfall: {}", clip(scene, 700), clip(event, 200));
    vec![msg(Role::System, system), msg(Role::User, INCIDENT.0), msg(Role::Assistant, INCIDENT.1), msg(Role::User, question)]
}

/// Höchstens drei ganze Sätze, ohne Vorsatz wie „Zwischenfall:“
pub fn clean_telling(text: &str) -> String {
    let lines: Vec<String> = clean_text(text).lines().map(plain).filter(|l| !l.is_empty()).collect();
    let mut joined = lines.join(" ");
    for head in ["Zwischenfall:", "Vorlesen:", "Erzählung:"] {
        if let Some(rest) = joined.strip_prefix(head) {
            joined = rest.to_string();
        }
    }
    let joined = spoken(&joined, 600);
    let mut ends = joined.char_indices().filter(|(_, c)| ".!?…".contains(*c)).map(|(i, c)| i + c.len_utf8());
    match ends.nth(2).or_else(|| joined.char_indices().rfind(|(_, c)| ".!?…".contains(*c)).map(|(i, c)| i + c.len_utf8())) {
        Some(end) => joined[..end].to_string(),
        None => joined,
    }
}

/// Eine Gesprächsfigur: Name und was man von ihr weiß (nur Öffentliches)
#[derive(Debug, Clone, Default)]
pub struct Speaker {
    pub name: String,
    pub about: String,
}

#[derive(Debug, Clone, Default)]
pub struct DialogAsk {
    pub a: Speaker,
    pub b: Speaker,
    pub scene: String,
    pub topic: String,
}

const DIALOG: (&str, &str) = (
    "LAGE:\nOrt: Fischerhafen (in der Nacht)\nGRETE: alte Fischerin, brummig, redet gern vom Wetter\nKORBIN: müder Torwächter, mag Bier\nTHEMA: der Nebel\n\
     Gespräch zwischen Grete und Korbin:",
    "Grete: Hast du den Nebel gesehen? So dick war er seit Jahren nicht.\n\
     Korbin: Nebel ist Nebel. Ich sehe nur mein Bett, und das ist weit.\n\
     Grete: Du lachst noch. Heute Nacht hat er ein ganzes Boot verschluckt.\n\
     Korbin: Welches Boot? Davon hat mir niemand etwas gesagt.\n\
     Grete: Dann geh zum Steg und zähle selbst.",
);

pub fn dialog_messages(ask: &DialogAsk) -> Vec<Message> {
    let system = "Du schreibst ein kurzes Gespräch zwischen zwei Figuren in einem deutschen Pen-&-Paper-Rollenspiel, das die Helden mit anhören. \
                  Vier bis sechs Zeilen, abwechselnd, jede Zeile genau „Name: Satz“. Kurze natürliche Sätze, jede Figur in ihrer Art. \
                  Keine Regieanweisungen, keine Anführungszeichen, keine Geheimnisse verraten, nicht über die Helden bestimmen.";
    let topic = if ask.topic.trim().is_empty() { "etwas, das gerade naheliegt".to_string() } else { clip(&ask.topic, 160) };
    let question = format!(
        "LAGE:\n{}\n{}: {}\n{}: {}\nTHEMA: {topic}\nGespräch zwischen {} und {}:",
        clip(&ask.scene, 600),
        ask.a.name.to_uppercase(),
        clip(&ask.a.about, 300),
        ask.b.name.to_uppercase(),
        clip(&ask.b.about, 300),
        ask.a.name,
        ask.b.name
    );
    vec![msg(Role::System, system), msg(Role::User, DIALOG.0), msg(Role::Assistant, DIALOG.1), msg(Role::User, question)]
}

/// Passt die Zeilenüberschrift zu diesem Namen (ganz oder ein Teil davon, etwa der Vorname)?
fn is_name(head: &str, name: &str) -> bool {
    let head = norm(head.split(['(', '[']).next().unwrap_or(""));
    head.len() >= 2 && (head == norm(name) || name.split_whitespace().any(|w| w.len() >= 3 && norm(w) == head))
}

/// (spricht B?, Satz); `None`, wenn nicht beide zu Wort kommen
pub fn parse_dialog(text: &str, a: &str, b: &str) -> Option<Vec<(bool, String)>> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for line in clean_text(text).lines() {
        let line = plain(line);
        let Some((head, said)) = line.split_once(':') else { continue };
        let second = match (is_name(head, a), is_name(head, b)) {
            (true, _) => false,
            (_, true) => true,
            _ => continue,
        };
        let mut said = said.to_string();
        // *Regie* und (Regie) gehören nicht in die Sprechblase
        for (open, close) in [('*', '*'), ('(', ')'), ('[', ']')] {
            while let Some(from) = said.find(open) {
                let Some(len) = said[from + 1..].find(close) else { break };
                said.replace_range(from..=from + 1 + len, "");
            }
        }
        let said = spoken(&said, 180);
        if said.chars().any(char::is_alphabetic) && out.len() < 8 {
            out.push((second, said));
        }
    }
    (out.len() >= 2 && out.iter().any(|l| l.0) && out.iter().any(|l| !l.0)).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn die_beispiele_passen_zur_form() {
        let ideas = parse_suggest(EXAMPLE.1);
        assert_eq!(ideas.len(), 3);
        for idea in &ideas {
            assert!(EXAMPLE.0.contains(&format!("{} = ", idea.choice)), "{idea:?}");
        }
        assert_eq!(ideas[1].says, "Das Boot kam heute Nacht zurück, leer.");
        assert_eq!(parse_dialog(DIALOG.1, "Grete", "Korbin").unwrap().len(), 5);
        assert_eq!(clean_telling(INCIDENT.1), INCIDENT.1);
    }

    #[test]
    fn liest_auch_unsauber() {
        let ideas = parse_suggest("Klar!\n**KOMPLIKATION:** regen | „Es regnet.“\n- FIGUR: jost_geht | Jost kommt näher. | -\nENTDECKUNG: ohne Satz\nKOMPLIKATION: nochmal | zweite Zeile");
        assert_eq!(ideas.iter().map(|i| (i.kind, i.choice.as_str())).collect::<Vec<_>>(), [(0, "regen"), (1, "jost_geht")]);
        assert_eq!((ideas[0].text.as_str(), ideas[1].says.as_str()), ("Es regnet.", ""));
        assert!(parse_suggest("Ich weiß nicht.").is_empty() && parse_suggest(&"x".repeat(50_000)).is_empty());

        let talk = "Hier das Gespräch:\nHedda (leise): *wischt* Hast du das gehört?\nJost: „Nein.“ (gähnt)\nFremder: Ich auch!\nHedda Brandt: Dann eben nicht.";
        let lines = parse_dialog(talk, "Hedda Brandt", "Jost").unwrap();
        assert_eq!(lines, [(false, "Hast du das gehört?".to_string()), (true, "Nein.".into()), (false, "Dann eben nicht.".into())]);
        assert!(parse_dialog("Hedda: Allein.\nHedda: Immer noch.", "Hedda", "Jost").is_none());

        assert_eq!(clean_telling("Zwischenfall: Eins. Zwei! Drei? Vier. Und noch"), "Eins. Zwei! Drei?");
    }

    #[test]
    fn anfragen_bleiben_klein() {
        let many: Vec<(String, String)> = (0..40).map(|i| (format!("k{i}"), "x".repeat(300))).collect();
        let ask = SuggestAsk { scene: "s".repeat(9000), options: [many.clone(), many.clone(), many] };
        let m = suggest_messages(&ask);
        assert!(m.iter().map(|m| m.content.chars().count()).sum::<usize>() < 6000);
        let d = dialog_messages(&DialogAsk { a: Speaker { name: "Ada".into(), about: "a".repeat(5000) }, b: Speaker { name: "Bo".into(), about: String::new() }, ..DialogAsk::default() });
        assert!(d.iter().map(|m| m.content.chars().count()).sum::<usize>() < 3000);
        assert!(incident_messages(&"o".repeat(5000), "Lärm").last().unwrap().content.chars().count() < 1000);
    }
}
