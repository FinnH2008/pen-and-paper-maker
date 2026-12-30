//! Geschlecht und grobes Alter einer Figur aus Name, Aussehen und Art – damit die Stimme zu dem passt, was
//! am Tisch zu sehen ist. Bewusst vorsichtig: ohne klares Wort bleibt es offen.

/// Wörter für Männer (klein). Zusammensetzungen auf „…mann“ und Frauen auf „…in“ werden mit erkannt.
const MALE: &[&str] = &[
    "mann", "kerl", "bursche", "knabe", "herr", "greis", "vater", "sohn", "bruder", "opa", "großvater", "onkel",
    "witwer", "mönch", "könig", "prinz", "ritter", "wirt", "gastwirt", "schmied", "händler", "krämer", "fischer",
    "jäger", "bauer", "müller", "bäcker", "wächter", "priester", "magier", "zauberer", "söldner", "gelehrter",
    "zwerg", "hexer", "barde", "räuber", "krieger", "soldat", "meister", "lehrling", "bettler", "kapitän", "koch",
    "diener", "knecht", "hirte", "förster", "heiler", "schreiber", "arzt", "kaufmann", "wanderer", "büttel",
    "gardist", "holzfäller", "bergmann", "matrose", "gaukler", "einsiedler", "druide",
];
const FEMALE: &[&str] = &[
    "frau", "dame", "mädchen", "magd", "hexe", "nonne", "mutter", "tochter", "schwester", "oma", "großmutter",
    "tante", "witwe", "greisin", "amme", "maid", "weib",
];
/// Steht so ein Wort kurz davor, ist meist jemand anderes gemeint („ihren Vater“, „mit einer Frau“).
const OTHERS: &[&str] = &[
    "sein", "seine", "seinen", "seinem", "seiner", "ihr", "ihre", "ihren", "ihrem", "ihrer", "den", "dem", "des",
    "einen", "einem", "eines", "einer", "vom", "zum", "zur", "beim", "mit", "von", "für", "nach", "ohne", "gegen",
    "um", "bei",
];

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphabetic() && c != '-').filter(|w| !w.is_empty()).collect()
}

fn capital(word: &str) -> bool {
    word.chars().next().is_some_and(char::is_uppercase)
}

fn plain(word: &str) -> String {
    word.replace('ä', "a").replace('ö', "o").replace('ü', "u")
}

/// "f", "m" oder "" für ein einzelnes Wort
fn noun(word: &str, next: Option<&str>) -> &'static str {
    if !capital(word) {
        return "";
    }
    // „ein Junge“, aber nicht „Junge Frau“
    if word == "Junge" {
        return if next.is_some_and(capital) { "" } else { "m" };
    }
    let w = word.to_lowercase();
    let w = w.rsplit('-').next().unwrap_or_default();
    if FEMALE.contains(&w) || (w.ends_with("frau") && w.len() > 4) || (w.ends_with("erin") && w.len() > 5) {
        return "f";
    }
    if let Some(stem) = w.strip_suffix("in") {
        let stem = plain(stem);
        if MALE.iter().any(|m| plain(m) == stem || plain(m).strip_suffix('e') == Some(&stem)) {
            return "f";
        }
    }
    if MALE.contains(&w) || (w.ends_with("mann") && w.len() > 4) {
        return "m";
    }
    ""
}

/// Sucht in den Texten nacheinander (Wichtigstes zuerst) nach dem ersten klaren Hinweis.
pub fn guess_gender(texts: &[&str]) -> &'static str {
    for text in texts {
        let list = words(text);
        for (i, w) in list.iter().enumerate() {
            let near_other = list[i.saturating_sub(2)..i].iter().any(|p| OTHERS.contains(&p.to_lowercase().as_str()));
            let found = noun(w, list.get(i + 1).copied());
            if !found.is_empty() && !near_other {
                return found;
            }
        }
        // „Er …“ / „Sie trägt …“ am Satzanfang
        for sentence in text.split(['.', '!', '?', '\n']) {
            let list = words(sentence);
            match list.first() {
                Some(&"Er") => return "m",
                Some(&"Sie") if list.get(1).is_some_and(|v| v.ends_with('t')) => return "f",
                _ => {}
            }
        }
    }
    ""
}

/// "kind", "jung", "alt" oder "" (erwachsen/unklar)
pub fn guess_age(texts: &[&str]) -> &'static str {
    for text in texts {
        let list = words(text);
        for (i, word) in list.iter().enumerate() {
            let next = list.get(i + 1).copied();
            if list[i.saturating_sub(2)..i].iter().any(|p| OTHERS.contains(&p.to_lowercase().as_str())) {
                continue;
            }
            if *word == "Junge" && !next.is_some_and(capital) {
                return "kind";
            }
            match word.to_lowercase().as_str() {
                "kind" | "mädchen" | "knabe" | "bub" => return "kind",
                "alt" | "alte" | "alter" | "ältere" | "älterer" | "betagt" | "betagte" | "betagter" | "uralt" | "uralte"
                | "uralter" | "greis" | "greisin" | "grauhaarig" | "grauhaarige" | "grauhaariger" | "ergraut"
                | "weißhaarig" | "großmutter" | "großvater" | "oma" | "opa" => return "alt",
                "jung" | "junge" | "junger" | "jugendlich" | "jugendliche" | "jugendlicher" => return "jung",
                _ => {}
            }
        }
    }
    ""
}

/// Antwort eines Modells oder Auswahl → "f", "m" oder "": Das sichtbare Aussehen geht vor.
pub fn resolve_gender(said: &str, name: &str, desc: &str, persona: &str) -> &'static str {
    let seen = guess_gender(&[name, desc]);
    if !seen.is_empty() {
        return seen;
    }
    match said {
        "f" => "f",
        "m" => "m",
        _ => guess_gender(&[persona]),
    }
}

/// Dieselbe Stimme des anderen Geschlechts: "f3-tief@1.10" → "m3-tief@1.10". Sonst unverändert.
pub fn voice_for(voice: &str, gender: &str) -> String {
    let mut chars = voice.chars();
    match (chars.next(), chars.next()) {
        (Some('f' | 'm'), Some(n)) if n.is_ascii_digit() && (gender == "f" || gender == "m") => format!("{gender}{}", &voice[1..]),
        _ => voice.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erkennt_das_aussehen() {
        for (text, want) in [
            ("Ein kräftiger Mann mit wettergegerbtem Gesicht", "m"),
            ("Eine alte Fährfrau, die jeden beim Namen kennt", "f"),
            ("Die junge Händlerin sucht ihren Vater", "f"),
            ("Junge Frau in Lumpen", "f"),
            ("Ein Junge mit schmutzigen Knien", "m"),
            ("Die Köchin der Burg", "f"),
            ("Ein hagerer Fischer, der seine Mutter vermisst", "m"),
            ("Eine gebeugte Gestalt. Er schweigt.", "m"),
            ("Eine Gestalt in einem Mantel", ""),
        ] {
            assert_eq!(guess_gender(&[text]), want, "{text}");
        }
        assert_eq!(guess_gender(&["Theron", "Wirtin der Schenke"]), "f");
        assert_eq!(resolve_gender("f", "Theron", "ein breiter Kerl", ""), "m");
        assert_eq!(resolve_gender("f", "Theron", "trägt Grau", ""), "f");
        assert_eq!((guess_age(&["Eine alte Frau"]), guess_age(&["ein Kind"]), guess_age(&["ein Mann"])), ("alt", "kind", ""));
    }

    #[test]
    fn tauscht_die_stimme() {
        assert_eq!(voice_for("f3-tief@1.10", "m"), "m3-tief@1.10");
        assert_eq!(voice_for("m1", "m"), "m1");
        assert_eq!(voice_for("m1", ""), "m1");
        assert_eq!(voice_for("quatsch", "f"), "quatsch");
    }
}
