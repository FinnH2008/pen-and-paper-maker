//! Freie Spieleraktion: Welche Probe, wie schwer, was folgt? Das Modell wählt nur aus den angebotenen
//! Namen; was davon gilt, prüft der Gastgeber. Anfang und Beispiele sind immer gleich, so muss ein
//! kleines Modell nur die neue Lage lesen.

use super::lines::{entries, norm, tidy};
use super::{clip, msg, Message, Role};

/// Die Lage für eine Anfrage
#[derive(Debug, Clone, Default)]
pub struct WishAsk {
    /// Namen aller Proben
    pub checks: Vec<String>,
    /// (Name, Erklärung) der möglichen Folgen
    pub effects: Vec<(String, String)>,
    /// Ort, Umgebung, Ziel – nur Sichtbares
    pub scene: String,
    pub hero: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawWish {
    pub check: String,
    pub difficulty: String,
    /// leer: Zeile fehlt; `["-"]`: ausdrücklich nichts
    pub success: Vec<String>,
    pub failure: Vec<String>,
    pub ok_text: String,
    pub fail_text: String,
}

/// (Lage mit Folgen, richtige Antwort)
const EXAMPLES: [(&str, &str); 3] = [
    (
        "FOLGEN:\ntruhe_auf = die Truhe geht auf\nalarm = der Lärm lockt andere an\nschaden_klein = Tilda verletzt sich leicht\nverliere_dietrich = Tilda verliert den Dietrich\n\
         LAGE:\nOrt: Weinkeller\nZiel: Truhe (verschlossen)\nFIGUR: Tilda\nTUT: Ich versuche leise das Schloss zu knacken.",
        "PROBE: Fingerfertigkeit\nSCHWIERIGKEIT: mittel\nERFOLG: truhe_auf\nFEHLSCHLAG: verliere_dietrich\n\
         GELINGT: Es klickt leise, und der Deckel hebt sich einen Spalt. Tilda hält den Atem an.\n\
         MISSLINGT: Mit einem trockenen Knacken bricht der Dietrich im Schloss ab.",
    ),
    (
        "FOLGEN:\nziel_abgelenkt = Korbin ist abgelenkt und geht beiseite\nziel_misstrauisch = Korbin wird misstrauisch\nziel_feindlich = Korbin wird feindlich\nalarm = der Lärm lockt andere an\n\
         LAGE:\nOrt: Stadttor bei Nacht\nZiel: Korbin (ein müder Torwächter)\nFIGUR: Bruno\nTUT: Ich werfe einen Stein hinter den Karren, damit der Wächter nachsehen geht.",
        "PROBE: Heimlichkeit\nSCHWIERIGKEIT: leicht\nERFOLG: ziel_abgelenkt\nFEHLSCHLAG: ziel_misstrauisch\n\
         GELINGT: Der Stein poltert gegen ein Fass. Korbin brummt und schlurft hinüber, um nachzusehen.\n\
         MISSLINGT: Korbin sieht den Stein fliegen und dreht sich langsam zu Bruno um.",
    ),
    (
        "FOLGEN:\nverstecken = Ylva verschwindet außer Sicht\nliegend = Ylva liegt am Boden\n\
         LAGE:\nOrt: Gaststube\nZiel: nichts Bestimmtes\nFIGUR: Ylva\nTUT: Ich setze mich ans Feuer und wärme meine Hände.",
        "PROBE: keine\nSCHWIERIGKEIT: -\nERFOLG: -\nFEHLSCHLAG: -\n\
         GELINGT: Ylva rückt an die Flammen. Die Wärme kriecht langsam in ihre steifen Finger.\n\
         MISSLINGT: -",
    ),
];

/// Wofür eine Probe da ist – sonst rät ein kleines Modell am Namen vorbei.
fn used_for(check: &str) -> &'static str {
    match check {
        "Athletik" => "Kraft: Türen eintreten, klettern, springen, stoßen, heben, ringen",
        "Akrobatik" => "balancieren, abrollen, ausweichen",
        "Fingerfertigkeit" => "Schlösser knacken, stehlen, Knoten",
        "Heimlichkeit" => "schleichen, verstecken",
        "Täuschung" => "lügen, ablenken, verkleiden",
        "Diplomatie" => "überreden, handeln, beschwichtigen",
        "Einschüchtern" => "drohen",
        "Wahrnehmung" => "suchen, lauschen, spähen",
        "Auftritt" => "singen, tanzen, unterhalten",
        "Heilkunde" => "Wunden versorgen",
        "Naturkunde" => "Tiere und Pflanzen",
        "Überleben" => "Spuren lesen, Wildnis",
        "Arkankunde" => "Magie verstehen",
        _ => "",
    }
}

pub fn wish_messages(ask: &WishAsk) -> Vec<Message> {
    let checks: Vec<String> = ask
        .checks
        .iter()
        .map(|c| match used_for(c) {
            "" => c.clone(),
            u => format!("{c} ({u})"),
        })
        .collect();
    let system = format!(
        "Du hilfst der Spielleitung in einem Pen-&-Paper-Rollenspiel. Eine Person sagt, was ihre Figur tut. Du schlägst vor, \
         welche Würfelprobe das braucht und was bei Erfolg oder Fehlschlag geschieht. Antworte immer mit genau diesen sechs Zeilen:\n\
         PROBE: eine aus der Liste oder keine\n\
         SCHWIERIGKEIT: sehr leicht, leicht, mittel, schwer oder sehr schwer\n\
         ERFOLG: ein bis zwei Namen aus FOLGEN, oder -\n\
         FEHLSCHLAG: ein bis zwei Namen aus FOLGEN, oder -\n\
         GELINGT: ein kurzer Satz, was man dann sieht und hört\n\
         MISSLINGT: ein kurzer Satz\n\n\
         Regeln:\n\
         - Die Probe muss zur Tätigkeit passen.\n\
         - Kann nichts schiefgehen (sich setzen, essen, sich wärmen, plaudern), dann PROBE: keine.\n\
         - Nur Folgen, die wirklich aus der Handlung entstehen. Schaden nur, wenn man sich dabei verletzen kann.\n\
         - Verrücktes oder kaum Mögliches ist sehr schwer.\n\
         - Die Sätze passen zu den gewählten Folgen, stehen in der Gegenwart und nennen die Figur beim Namen. Erfinde keine Beute und keine Personen.\n\n\
         Proben: {}",
        checks.join("; ")
    );
    let mut out = vec![msg(Role::System, system)];
    for (question, answer) in EXAMPLES {
        out.push(msg(Role::User, question));
        out.push(msg(Role::Assistant, answer));
    }
    let effects: Vec<String> = ask.effects.iter().take(24).map(|(k, l)| format!("{k} = {}", clip(l, 90))).collect();
    let question = format!(
        "FOLGEN:\n{}\nLAGE:\n{}\nFIGUR: {}\nTUT: {}",
        effects.join("\n"),
        clip(&ask.scene, 900),
        clip(&ask.hero, 80),
        clip(&ask.text, 300).replace('\n', " ")
    );
    out.push(msg(Role::User, question));
    out
}

const KEYS: &[(&str, &str)] = &[
    ("probe", "check"),
    ("schwierigkeit", "difficulty"),
    ("erfolg", "success"),
    ("fehlschlag", "failure"),
    ("misserfolg", "failure"),
    ("gelingt", "ok"),
    ("wenngelingt", "ok"),
    ("wennesgelingt", "ok"),
    ("misslingt", "fail"),
    ("wennmisslingt", "fail"),
    ("wennesmisslingt", "fail"),
];

/// Namen einer Folgenzeile
fn names(value: &str) -> Vec<String> {
    let value = value.replace(" und ", ",").replace([';', '+', '|'], ",");
    let out: Vec<String> = value.split(',').map(|s| clip(&tidy(s.split(['(', '=']).next().unwrap_or("")), 60)).filter(|s| !norm(s).is_empty()).take(6).collect();
    match out.is_empty() {
        true => vec!["-".into()],
        false => out,
    }
}

/// `None`: nichts Brauchbares dabei
pub fn parse_wish(text: &str) -> Option<RawWish> {
    let mut out = RawWish::default();
    for (key, value) in entries(text, KEYS, &["ok", "fail"]) {
        match key {
            "check" if out.check.is_empty() => out.check = clip(value.split(['|', '(', ',']).next().unwrap_or("").trim(), 40),
            "difficulty" if out.difficulty.is_empty() => out.difficulty = clip(&tidy(&value), 20),
            "success" if out.success.is_empty() => out.success = names(&value),
            "failure" if out.failure.is_empty() => out.failure = names(&value),
            "ok" if out.ok_text.is_empty() => out.ok_text = clip(&tidy(&value), 300),
            "fail" if out.fail_text.is_empty() => out.fail_text = clip(&tidy(&value), 300),
            _ => {}
        }
    }
    let useful = !out.check.is_empty() || !out.success.is_empty() || !out.ok_text.is_empty();
    useful.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liest_die_antwort_auch_unsauber() {
        let w = parse_wish("Klar!\n**PROBE:** Athletik (Kraft)\nSchwierigkeit: schwer\n- ERFOLG: tür_auf und alarm (laut)\nFEHLSCHLAG: -\nGELINGT: Die Tür\nkracht auf.\nHINWEIS: egal").unwrap();
        assert_eq!((w.check.as_str(), w.difficulty.as_str()), ("Athletik", "schwer"));
        assert_eq!(w.success, ["tür_auf", "alarm"]);
        assert_eq!(w.failure, ["-"]);
        assert_eq!(w.ok_text, "Die Tür kracht auf.");
        assert!(parse_wish("Ich weiß nicht.").is_none() && parse_wish(&"x".repeat(50_000)).is_none());
    }

    #[test]
    fn die_beispiele_passen_zur_form() {
        for (question, answer) in EXAMPLES {
            let w = parse_wish(answer).unwrap();
            assert!(w.success.iter().chain(&w.failure).all(|k| k == "-" || question.contains(&format!("{k} = "))), "{answer}");
        }
        let ask = WishAsk { checks: vec!["Athletik".into()], effects: vec![("alarm".into(), "Lärm".into())], scene: "Keller".into(), hero: "Mira".into(), text: "Ich rufe".into() };
        let m = wish_messages(&ask);
        assert_eq!(m.len(), 8);
        assert!(m[7].content.contains("alarm = Lärm") && m[7].content.ends_with("TUT: Ich rufe"));
    }
}
