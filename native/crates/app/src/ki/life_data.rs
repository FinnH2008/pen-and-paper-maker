//! Was die lebendige Welt je Figur und Kampagne speichert: Zurufe, Tagesablauf, Verhalten bei Gefahr,
//! Geheimnis und Vertrauen je Person. Alles liegt in den freien Feldern des Spielstands (`extra`), die nie in
//! Spielersichten gelangen; alte Spielstände haben dort einfach nichts.
use pnp_core::util::{cut, hash_str};
use pnp_core::{Campaign, Char};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// `Char.extra`: [`NpcLife`]
pub const KEY: &str = "leben";
/// `Char.extra`: Person → [`Trust`]
pub const TRUST: &str = "vertrauen";
/// `Settings.extra`: [`Rules`]
pub const RULES: &str = "leben";

/// Ab diesem Vertrauen verrät eine Figur ihr Geheimnis von selbst.
pub const SECRET_AT: i32 = 60;

pub const TIMES: [(&str, &str); 4] = [("morgen", "Morgens"), ("tag", "Tagsüber"), ("abend", "Abends"), ("nacht", "Nachts")];
/// Wahl „Bei Gefahr“
pub const DANGER: [(&str, &str); 5] = [("", "nach Art der Figur"), ("flucht", "flieht"), ("verstecken", "versteckt sich"), ("wache", "ruft die Wache"), ("standhaft", "bleibt und spricht")];

/// Schalter der Spielleitung für die ganze Runde
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub aus: bool,
    pub pause: bool,
    /// "" = wie das Licht der Szene, sonst eine der [`TIMES`]
    pub zeit: String,
}

pub fn rules(state: &Campaign) -> Rules {
    state.settings.extra.get(RULES).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn set_rules(rules: &Rules) -> Value {
    json!({ "type": "set", "path": ["settings", RULES], "value": rules })
}

/// Tageszeit als Nummer in [`TIMES`]
pub fn time_of_day(state: &Campaign) -> usize {
    let chosen = rules(state).zeit;
    if let Some(i) = TIMES.iter().position(|t| t.0 == chosen) {
        return i;
    }
    match state.scenes.get(&state.scene).map(|s| s.tint.as_str()) {
        Some("night") => 3,
        Some("dusk") => 2,
        _ => 1,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub scene: String,
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NpcLife {
    /// die Figur lebt nicht von selbst
    pub aus: bool,
    /// eine der [`DANGER`]
    pub gefahr: String,
    /// Zurufe an Vorbeikommende
    pub rufe: Vec<String>,
    /// Zurufe an Vertraute; `{name}` wird ersetzt
    pub freund: Vec<String>,
    /// Tätigkeit je Tageszeit, Reihenfolge wie [`TIMES`]
    pub tun: Vec<String>,
    pub waffe: String,
    pub dieb: String,
    pub kampf: String,
    pub wunde: String,
    /// erst ab Vertrauen oder gelungener Probe
    pub geheim: String,
    /// Stammplatz
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heim: Option<Home>,
}

pub fn npc(ch: &Char) -> NpcLife {
    ch.extra.get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn set_npc(cid: &str, life: &NpcLife) -> Value {
    json!({ "type": "set", "path": ["chars", cid, KEY], "value": life })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trust {
    /// 0 … 100
    pub w: i32,
    /// durch eine gelungene Probe oder die Spielleitung freigegeben
    pub offen: bool,
}

impl Trust {
    pub fn secret(self) -> bool {
        self.offen || self.w >= SECRET_AT
    }

    pub fn level(self) -> usize {
        match self.w {
            ..25 => 0,
            25..50 => 1,
            50..75 => 2,
            _ => 3,
        }
    }

    /// So steht es in der Anfrage ans Modell. Wer sich kaum kennt, redet wie bisher.
    pub fn hint(self) -> &'static str {
        [
            "Du misstraust deinem Gegenüber: antworte knapp und abweisend.",
            "",
            "Du vertraust deinem Gegenüber: sprich offen und freundlich.",
            "Dein Gegenüber ist dir ans Herz gewachsen: sprich herzlich und hilf, wo du kannst.",
        ][self.level()]
    }
}

/// So steht es bei der Person, um die es geht (`level`: [`Trust::level`]).
pub fn level_text(level: usize) -> &'static str {
    ["misstraut dir", "kennt dich noch kaum", "vertraut dir", "hält zu dir"][level.min(3)]
}

/// Womit eine Person anfängt, hängt an der Haltung der Figur.
pub fn start_trust(ch: &Char) -> Trust {
    let w = match ch.ai.as_ref().map_or("", |a| a.attitude.as_str()) {
        "freundlich" => 55,
        "misstrauisch" => 20,
        "feindlich" => 5,
        _ => 35,
    };
    Trust { w, offen: false }
}

/// `person`: Spieler-id, "gm" oder "gm:<Heldenfigur>" (wie beim Gedächtnis)
pub fn trust(ch: &Char, person: &str) -> Trust {
    ch.extra.get(TRUST).and_then(|m| m.get(person)).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_else(|| start_trust(ch))
}

/// Alle Personen, zu denen die Figur schon eine Meinung hat
pub fn trusted(ch: &Char) -> Vec<(String, Trust)> {
    ch.extra.get(TRUST).and_then(Value::as_object).into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), serde_json::from_value(v.clone()).ok()?))).collect()
}

pub fn set_trust(cid: &str, person: &str, t: Trust) -> Value {
    json!({ "type": "set", "path": ["chars", cid, TRUST, person], "value": Trust { w: t.w.clamp(0, 100), ..t } })
}

/// Die Person hinter einer Heldenfigur
pub fn person_of(state: &Campaign, hero: &str) -> String {
    let owner = state.chars.get(hero).and_then(|c| c.owners.iter().find(|o| *o.1).map(|o| o.0.clone()));
    owner.unwrap_or_else(|| format!("gm:{hero}"))
}

/// Trennt das Wissen in Offenes und Geheimes (Zeilen, die mit „Geheim:“ beginnen).
pub fn split_knows(knows: &str) -> (String, String) {
    let (mut open, mut secret) = (Vec::new(), Vec::new());
    for line in knows.lines() {
        let low = line.trim_start().to_lowercase();
        match ["geheimnis:", "geheim:"].iter().find(|p| low.starts_with(*p)) {
            Some(p) => secret.push(line.trim_start().chars().skip(p.chars().count()).collect::<String>().trim().to_string()),
            None => open.push(line),
        }
    }
    (open.join("\n"), secret.join("\n"))
}

/* ───── Art der Figur ───── */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Innkeeper,
    Merchant,
    Guard,
    Smith,
    Fisher,
    Miller,
    Priest,
    Mage,
    Healer,
    Child,
    Elder,
    Beggar,
    Ghost,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temper {
    Guard,
    Brave,
    Timid,
    Civil,
}

/// Wörter, die am Anfang eines Wortes stehen müssen
const ROLES: [(Role, &[&str]); 13] = [
    (Role::Ghost, &["geist", "gespenst", "untot", "wiedergänger", "erscheinung"]),
    (Role::Child, &["kind", "mädchen", "junge", "bub", "knabe", "neunjähr"]),
    (Role::Guard, &["wache", "wächter", "wachmann", "soldat", "gardist", "büttel", "ritter", "hauptmann", "torwächter", "torwache", "stadtwache"]),
    (Role::Innkeeper, &["wirt", "schankmaid", "gastwirt", "herbergs"]),
    (Role::Merchant, &["händler", "krämer", "kaufmann", "kauffrau", "marktfrau", "hehler"]),
    (Role::Smith, &["schmied"]),
    (Role::Fisher, &["fischer", "fähr", "matrose", "seemann", "kapitän"]),
    (Role::Miller, &["müller", "bauer", "bäuerin", "knecht", "magd", "hirt", "holzfäll", "bäcker"]),
    (Role::Priest, &["priester", "mönch", "nonne", "prediger", "tempel", "totengräber"]),
    (Role::Mage, &["magier", "zauber", "hexe", "hexer", "gelehrt", "alchem", "druide"]),
    (Role::Healer, &["heiler", "arzt", "ärztin", "kräuterfrau", "hebamme"]),
    (Role::Beggar, &["bettler", "lump", "landstreicher", "vagabund"]),
    (Role::Elder, &["alte", "alter", "uralt", "greis", "großmutter", "großvater"]),
];

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn role_in(text: &str) -> Option<Role> {
    let list = words(text);
    ROLES.iter().find(|r| list.iter().any(|w| r.1.iter().any(|k| w.starts_with(k)))).map(|r| r.0)
}

/// Name und Aussehen zählen vor der Charakterbeschreibung (dort ist oft von anderen die Rede).
pub fn role(ch: &Char) -> Role {
    if ch.ai.as_ref().is_some_and(|a| a.age == "kind") {
        return Role::Child;
    }
    let first_sentence = |t: &str| t.split(['.', '!', '?']).next().unwrap_or("").to_string();
    let persona = ch.ai.as_ref().map_or_else(String::new, |a| first_sentence(&a.persona));
    role_in(&format!("{} {}", ch.name, ch.desc)).or_else(|| role_in(&persona)).unwrap_or(Role::Other)
}

pub fn temper(ch: &Char) -> Temper {
    let text = format!("{} {} {}", ch.name, ch.desc, ch.ai.as_ref().map_or("", |a| a.persona.as_str()));
    let list = words(&text);
    let has = |keys: &[&str]| list.iter().any(|w| keys.iter().any(|k| w.starts_with(k)));
    let role = role(ch);
    if role == Role::Guard {
        Temper::Guard
    } else if matches!(role, Role::Child | Role::Beggar) || has(&["ängstlich", "scheu", "schüchtern", "feige", "furchtsam", "nervös"]) {
        Temper::Timid
    } else if matches!(role, Role::Ghost | Role::Smith) || has(&["mutig", "furchtlos", "söldner", "krieger", "kämpfer", "tapfer", "grimmig"]) {
        Temper::Brave
    } else {
        Temper::Civil
    }
}

/* ───── Vorgaben ohne Modell ───── */

struct Set {
    calls: [&'static str; 4],
    friend: [&'static str; 2],
    /// je Tageszeit
    doing: [&'static str; 4],
}

fn set_of(role: Role) -> Set {
    match role {
        Role::Innkeeper => Set {
            calls: ["Kommt rein, der Kessel ist noch heiß!", "Durstig? Setzt euch nur.", "Stiefel abtreten, bitte!", "Ihr seht aus, als bräuchtet ihr ein Bett."],
            friend: ["{name}! Dein Platz am Feuer ist noch frei.", "Schön, dich wiederzusehen, {name}."],
            doing: ["fegt den Boden", "wischt den Tisch ab", "füllt am Fass die Krüge", "räumt leise die Krüge weg"],
        },
        Role::Merchant => Set {
            calls: ["Frische Ware! Schaut her!", "Nur gucken kostet nichts.", "Für euch mache ich einen guten Preis.", "Seil, Fackeln, Proviant – alles da!"],
            friend: ["{name}! Ich habe etwas für dich zurückgelegt.", "Meine beste Kundschaft ist wieder da."],
            doing: ["sortiert die Auslage", "preist die Ware an", "zählt die Münzen", "verschließt die Kisten"],
        },
        Role::Guard => Set {
            calls: ["Halt. Wohin des Wegs?", "Keinen Ärger, verstanden?", "Ich habe euch im Blick.", "Die Waffen bleiben stecken."],
            friend: ["{name}. Alles ruhig – bis jetzt.", "Gut, dich zu sehen, {name}."],
            doing: ["dreht eine Runde", "steht Wache", "mustert die Vorbeigehenden", "leuchtet in die dunklen Ecken"],
        },
        Role::Smith => Set {
            calls: ["Stumpfe Klinge? Her damit.", "Vorsicht, das Eisen ist heiß!", "Gute Arbeit braucht Zeit.", "Was wollt ihr beschlagen haben?"],
            friend: ["{name}! Hält die Klinge noch?", "Für dich heize ich gern nach, {name}."],
            doing: ["schürt das Feuer", "hämmert auf dem Amboss", "schleift eine Klinge", "deckt die Glut ab"],
        },
        Role::Fisher => Set {
            calls: ["Das Wasser ist heute unruhig.", "Braucht ihr über den Fluss?", "Passt auf, der Steg ist glatt.", "Kein guter Tag zum Fischen."],
            friend: ["{name}! Du bringst mir Glück.", "Setz dich, {name}, ich habe Zeit."],
            doing: ["flickt ein Netz", "schaut aufs Wasser", "teert das Boot", "summt ein altes Lied"],
        },
        Role::Miller => Set {
            calls: ["Grüß euch! Viel zu tun heute.", "Fremde Gesichter hier, sieh an.", "Passt auf, wo ihr hintretet.", "Das Wetter schlägt um, sage ich euch."],
            friend: ["{name}! Na, wie steht's?", "Dich sehe ich gern, {name}."],
            doing: ["schleppt Säcke", "arbeitet vor sich hin", "streckt den Rücken", "legt sich müde hin"],
        },
        Role::Priest => Set {
            calls: ["Geht mit Bedacht.", "Ein Licht für die Reise?", "Nicht alles Tote ruht.", "Man sieht euch an, dass ihr Sorgen habt."],
            friend: ["{name}. Ich habe an dich gedacht.", "Friede mit dir, {name}."],
            doing: ["murmelt ein Gebet", "zündet eine Kerze an", "liest in einem alten Buch", "wacht in der Stille"],
        },
        Role::Mage => Set {
            calls: ["Nicht anfassen. Wirklich nicht.", "Interessant … ihr riecht nach Ärger.", "Die Zeichen stehen seltsam heute.", "Fragt nur, aber fragt klug."],
            friend: ["{name}! Du kommst wie gerufen.", "Ah, {name}. Ich ahnte es."],
            doing: ["sortiert Kräuter", "blättert in einem Folianten", "rührt in einem Kessel", "starrt in eine Kerze"],
        },
        Role::Healer => Set {
            calls: ["Ihr seht blass aus.", "Tut euch etwas weh?", "Zeigt her, wenn es blutet.", "Ein Tee würde euch guttun."],
            friend: ["{name}! Heilt alles gut?", "Pass auf dich auf, {name}."],
            doing: ["hängt Kräuter auf", "zerreibt Wurzeln im Mörser", "wickelt Verbände", "trinkt leise einen Tee"],
        },
        Role::Child => Set {
            calls: ["Seid ihr echte Abenteurer?", "Darf ich mal dein Schwert sehen?", "Ich weiß ein Geheimnis!", "Spielt ihr mit?"],
            friend: ["{name}! {name}! Schau mal!", "Du bist mein liebster Besuch, {name}."],
            doing: ["hüpft herum", "malt mit einem Stock in den Staub", "versteckt sich und kichert", "gähnt"],
        },
        Role::Elder => Set {
            calls: ["Früher war es hier ruhiger.", "Setzt euch, ich erzähle euch was.", "Meine Knochen sagen: Regen.", "Junge Leute, immer in Eile."],
            friend: ["{name}, mein Lieblingsbesuch.", "Na, {name}? Noch alle Finger dran?"],
            doing: ["döst ein wenig", "stopft eine Pfeife", "brummt vor sich hin", "schnarcht leise"],
        },
        Role::Beggar => Set {
            calls: ["Eine Münze, bitte?", "Ich sehe mehr, als ihr denkt.", "Habt ihr ein Stück Brot?", "Für ein Kupferstück weiß ich was."],
            friend: ["{name}! Du vergisst mich nie.", "Bist ein gutes Herz, {name}."],
            doing: ["hält die Hand auf", "schlurft umher", "zählt ein paar Kupferstücke", "rollt sich zusammen"],
        },
        Role::Ghost => Set {
            calls: ["… hört ihr es auch?", "… kalt … so kalt …", "… wer seid ihr …", "… ihr solltet nicht hier sein …"],
            friend: ["… {name} … du bist zurück …", "… {name} … vergiss mich nicht …"],
            doing: ["gleitet lautlos umher", "lauscht in die Stille", "seufzt leise", "singt ohne Stimme"],
        },
        Role::Other => Set {
            calls: ["He, ihr da!", "Euch habe ich hier noch nie gesehen.", "Habt ihr kurz Zeit?", "Schon das Neueste gehört?"],
            friend: ["{name}! Schön, dich zu sehen.", "Da bist du ja wieder, {name}."],
            doing: ["sieht sich um", "geht einer Arbeit nach", "setzt sich einen Augenblick", "gähnt herzhaft"],
        },
    }
}

const WARY: [&str; 4] = ["Was wollt ihr?", "Euch kenne ich nicht.", "Haltet ein wenig Abstand.", "Ich sag nichts."];
const HOSTILE: [&str; 4] = ["Verschwindet!", "Euch will hier keiner.", "Noch ein Schritt …", "Ihr schon wieder."];

/// Anlass einer Bemerkung
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cause {
    Weapon,
    Theft,
    Fight,
    FightOver,
    Hurt,
    Aid,
}

fn from_list(list: &[String], n: u32) -> Option<String> {
    let list: Vec<&String> = list.iter().filter(|l| !l.trim().is_empty()).collect();
    (!list.is_empty()).then(|| cut(list[n as usize % list.len()].trim(), 120))
}

/// Reihum ein Zuruf, passend zum Vertrauen; `name`: wie die Figur ihr Gegenüber kennt.
pub fn call(ch: &Char, t: Option<(Trust, &str)>, n: u32) -> String {
    let life = npc(ch);
    let n = n.wrapping_add(hash_str(&ch.id) % 97);
    let base = set_of(role(ch));
    let attitude = ch.ai.as_ref().map_or("", |a| a.attitude.as_str());
    let level = t.map_or(1, |t| t.0.level());
    if level >= 2 {
        if let Some((_, name)) = t.filter(|t| !t.1.is_empty()) {
            let text = from_list(&life.freund, n).unwrap_or_else(|| base.friend[n as usize % 2].into());
            return text.replace("{name}", name.split_whitespace().next().unwrap_or(name));
        }
    }
    if attitude == "feindlich" || t.is_some_and(|t| t.0.w < 10) {
        return HOSTILE[n as usize % 4].into();
    }
    if attitude == "misstrauisch" && level == 0 {
        return WARY[n as usize % 4].into();
    }
    from_list(&life.rufe, n).unwrap_or_else(|| base.calls[n as usize % 4].into())
}

/// Was die Figur um diese Tageszeit tut
pub fn doing(ch: &Char, time: usize) -> String {
    let own = npc(ch).tun.get(time).map(|t| t.trim().trim_matches('*').to_string()).filter(|t| !t.is_empty());
    own.unwrap_or_else(|| set_of(role(ch)).doing[time.min(3)].into())
}

/// Was die Figur sagt, wenn etwas geschieht
pub fn remark(ch: &Char, cause: Cause, n: u32) -> String {
    let life = npc(ch);
    let own = match cause {
        Cause::Weapon => &life.waffe,
        Cause::Theft => &life.dieb,
        Cause::Fight => &life.kampf,
        Cause::Hurt => &life.wunde,
        _ => "",
    };
    if !own.trim().is_empty() {
        return cut(own.trim(), 120);
    }
    let guard = temper(ch) == Temper::Guard;
    let timid = temper(ch) == Temper::Timid;
    let list: [&str; 2] = match cause {
        Cause::Weapon if guard => ["Waffe weg! Sofort!", "Steck das wieder ein!"],
        Cause::Weapon if timid => ["Bitte, tut mir nichts!", "Hilfe, eine Klinge!"],
        Cause::Weapon => ["He, nicht hier!", "Steckt das weg, bitte."],
        Cause::Theft if guard => ["Halt, im Namen der Wache!", "Finger weg, Dieb!"],
        Cause::Theft => ["Dieb! Haltet ihn!", "He! Das gehört euch nicht!"],
        Cause::Fight if guard => ["Waffen nieder!", "Auseinander, alle!"],
        Cause::Fight if timid => ["Hilfe! Hilfe!", "Nicht schon wieder!"],
        Cause::Fight => ["Sie kämpfen!", "Bringt euch in Sicherheit!"],
        Cause::FightOver if timid => ["Ist es … vorbei?", "Sind sie weg?"],
        Cause::FightOver => ["Das war knapp.", "Was für ein Durcheinander."],
        Cause::Hurt if guard => ["Was ist hier passiert?", "Zurück, lasst Platz!"],
        Cause::Hurt if timid => ["Oh nein … Blut!", "Ich kann nicht hinsehen."],
        Cause::Hurt => ["Braucht ihr Hilfe?", "Das sieht böse aus."],
        Cause::Aid => ["Wache! Hierher!", "Zu Hilfe! Wache!"],
    };
    list[(n as usize).wrapping_add(hash_str(&ch.id) as usize) % 2].into()
}

/* ───── Gehörtes deuten ───── */

fn any(text: &str, list: &[&str]) -> bool {
    list.iter().any(|k| text.contains(k))
}

/// Zieht da jemand eine Waffe?
pub fn draws_weapon(text: &str) -> bool {
    let t = text.to_lowercase();
    let list = words(&t);
    let verb = list.iter().any(|w| ["zieh", "zück", "zog", "erheb", "richte", "schwing", "hebe"].iter().any(|v| w.starts_with(v)) || w == "ziehe");
    let thing = list.iter().any(|w| ["schwert", "dolch", "messer", "waffe", "axt", "klinge", "speer", "säbel", "keule", "armbrust", "kriegshammer", "bogen"].iter().any(|v| w.ends_with(v) || w.ends_with(&format!("{v}er")) || w.ends_with(&format!("{v}e"))));
    verb && thing && !any(&t, &["weg", "ein.", "zurück", "nicht", "kein"])
}

/// Wie wirkt das Gesagte: positiv oder negativ, 0 = gewöhnlich
pub fn tone(text: &str) -> i32 {
    let t = text.to_lowercase();
    if draws_weapon(&t) || any(&t, &["ich töte", "bring dich um", "bringe dich um", "erschlag", "aufschlitz", "sonst setzt es", "du wirst sterben", "dir die knochen"]) {
        -10
    } else if any(&t, &["idiot", "dummkopf", "du narr", "lügner", "du lügst", "halt den mund", "halt's maul", "halts maul", "verschwinde", "hau ab", "abschaum", "trottel", "drecks", "feigling", "scheiß"]) {
        -8
    } else if any(&t, &["danke", "vielen dank", "bitte", "guten tag", "guten morgen", "guten abend", "grüß", "entschuldig", "verzeih", "freut mich", "schön dich", "ich helfe", "wir helfen", "kann ich helfen", "können wir helfen", "tut mir leid"]) {
        3
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(name: &str, desc: &str, persona: &str) -> Char {
        Char { id: "n".into(), name: name.into(), kind: "npc".into(), desc: desc.into(), ai: Some(pnp_core::Ai { persona: persona.into(), ..Default::default() }), ..Char::default() }
    }

    #[test]
    fn erkennt_art_und_mut() {
        assert_eq!(role(&figure("Hedda", "Wirtin des Schiefen Krugs.", "")), Role::Innkeeper);
        assert_eq!(role(&figure("Anselm", "Der Totengräber. Alt und krumm.", "")), Role::Priest);
        assert_eq!(role(&figure("Jost", "mürrischer Torwächter", "")), Role::Guard);
        assert_eq!(role(&figure("Lene", "Neun Jahre alt.", "Du bist Lene, ein neunjähriges Mädchen.")), Role::Child);
        assert_eq!(temper(&figure("Jost", "Torwache", "")), Temper::Guard);
        assert_eq!(temper(&figure("Pim", "ein scheuer Schreiber", "")), Temper::Timid);
        assert_eq!(temper(&figure("Bea", "Marktfrau", "")), Temper::Civil);
    }

    #[test]
    fn zurufe_passen_zum_vertrauen_und_wechseln() {
        let mut ch = figure("Hedda", "Wirtin", "");
        assert_ne!(call(&ch, None, 0), call(&ch, None, 1));
        let friend = call(&ch, Some((Trust { w: 80, offen: false }, "Mira Nachtigall")), 0);
        assert!(friend.contains("Mira") && !friend.contains('{'), "{friend}");
        ch.ai.as_mut().unwrap().attitude = "feindlich".into();
        assert!(HOSTILE.contains(&call(&ch, None, 0).as_str()));
        ch.ai.as_mut().unwrap().attitude.clear();
        ch.extra.insert(KEY.into(), json!({ "rufe": ["Kindchen, komm!"], "tun": ["", "schrubbt"] }));
        assert_eq!(call(&ch, None, 5), "Kindchen, komm!");
        assert_eq!((doing(&ch, 1).as_str(), doing(&ch, 3).as_str()), ("schrubbt", "räumt leise die Krüge weg"));
    }

    #[test]
    fn deutet_gesagtes() {
        assert!(draws_weapon("Ich ziehe mein Schwert") && draws_weapon("Mira zückt zwei Dolche") && draws_weapon("ziehe das Messer"));
        assert!(!draws_weapon("Ich stecke mein Schwert weg") && !draws_weapon("Ich ziehe meine Stiefel an"));
        assert!(tone("Vielen Dank!") > 1 && tone("Du Idiot!") < 0 && tone("Sonst setzt es was") < -8 && tone("Wo ist der Brunnen?") == 1);
    }

    #[test]
    fn trennt_geheimes_und_vertrauen_bleibt_in_grenzen() {
        let (open, secret) = split_knows("Der Brunnen ist tief.\nGeheim: Der Müller lügt.\n  geheimnis: Gold im Keller.");
        assert_eq!((open.as_str(), secret.as_str()), ("Der Brunnen ist tief.", "Der Müller lügt.\nGold im Keller."));
        let ch = figure("A", "", "");
        assert_eq!(trust(&ch, "p1").w, 35);
        assert!(!trust(&ch, "p1").secret() && Trust { w: 10, offen: true }.secret() && Trust { w: 60, offen: false }.secret());
        assert_eq!(set_trust("n", "p1", Trust { w: 400, offen: false })["value"]["w"], 100);
    }

    #[test]
    fn alte_staende_und_neue_felder_ueberleben_das_laden() {
        let mut c = pnp_core::data::demo_campaign();
        let id = c.chars.values().find(|x| x.kind == "npc").unwrap().id.clone();
        assert_eq!(npc(&c.chars[&id]), NpcLife::default());
        assert_eq!(rules(&c), Rules::default());
        c.chars[&id].extra.insert(KEY.into(), json!({ "rufe": ["Hallo"], "geheim": "x" }));
        c.chars[&id].extra.insert(TRUST.into(), json!({ "gm:rika": { "w": 70 } }));
        c.settings.extra.insert(RULES.into(), json!({ "pause": true, "zeit": "nacht" }));
        let loaded = pnp_core::migrate(&serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(npc(&loaded.chars[&id]).rufe, ["Hallo"]);
        assert_eq!(trust(&loaded.chars[&id], "gm:rika").w, 70);
        assert!(rules(&loaded).pause && time_of_day(&loaded) == 3);
        // Spieler bekommen nichts davon
        let view = pnp_core::view_for(&loaded, "p1");
        assert!(view.chars.values().all(|x| !x.extra.contains_key(KEY) && !x.extra.contains_key(TRUST)));
        assert!(!view.settings.extra.contains_key(RULES));
    }
}
