//! Wirkungen der Talente und Fähigkeiten: Bausteine, die die App selbst anwendet. Mitgelieferte stehen in
//! `data/wirkungen.json` (Schlüssel = Talent-id bzw. `merkmal-<klasse>-<name>`), eigene Talente tragen sie selbst.
//! Verwendet werden sie in `character::derive` (feste Boni), `probe` (Proben) und `fight` (Angriffe, Aktionen,
//! Auslöser, `talent.use`).
use crate::catalog::{slug, Catalog};
use crate::character::{Draft, PlayState};
use crate::model::Effect;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

fn no(b: &bool) -> bool {
    !*b
}
fn zi(v: &i32) -> bool {
    *v == 0
}
fn zu(v: &u8) -> bool {
    *v == 0
}
fn e(s: &str) -> bool {
    s.is_empty()
}

/// Ein Schritt einer nutzbaren Fähigkeit. `wer`: "selbst" | "ziel" | "nahe" (Verbündete) | "feinde".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Tat {
    /// Waffenangriff; `nahe` trifft alle Gegner in Reichweite (höchstens `anzahl`)
    Hieb {
        #[serde(default, skip_serializing_if = "zu")]
        mal: u8,
        /// zusätzliche Waffenwürfel
        #[serde(default, skip_serializing_if = "zu")]
        wuerfel: u8,
        #[serde(default, skip_serializing_if = "zi")]
        w: i32,
        #[serde(default, skip_serializing_if = "no")]
        nahe: bool,
        #[serde(default, skip_serializing_if = "zu")]
        anzahl: u8,
        /// nur mit Nahkampfwaffe bzw. Fernwaffe
        #[serde(default, skip_serializing_if = "no")]
        nah: bool,
        #[serde(default, skip_serializing_if = "no")]
        fern: bool,
        #[serde(default, skip_serializing_if = "e")]
        zustand: String,
        #[serde(default, skip_serializing_if = "zu")]
        stufe: u8,
        #[serde(default, skip_serializing_if = "no")]
        ohneabzug: bool,
        /// Schaden in Prozent (0 = 100)
        #[serde(default, skip_serializing_if = "zi")]
        fach: i32,
        /// Zusatzschaden nur gegen wehrlose Ziele
        #[serde(default, skip_serializing_if = "no")]
        nurwehrlos: bool,
    },
    Schaden {
        w: String,
        #[serde(default, skip_serializing_if = "e")]
        art: String,
        /// "zaeh" | "reflex" | "wille"
        #[serde(default, skip_serializing_if = "e")]
        rettung: String,
        #[serde(default, skip_serializing_if = "e")]
        wer: String,
        #[serde(default, skip_serializing_if = "zu")]
        radius: u8,
        #[serde(default, skip_serializing_if = "e")]
        zustand: String,
        /// Mitte des Umkreises: "" = man selbst, "ziel" = das Ziel
        #[serde(default, skip_serializing_if = "e")]
        um: String,
    },
    Zustand {
        id: String,
        #[serde(default, skip_serializing_if = "e")]
        wer: String,
        #[serde(default, skip_serializing_if = "zu")]
        stufe: u8,
        #[serde(default, skip_serializing_if = "e")]
        rettung: String,
        #[serde(default, skip_serializing_if = "zu")]
        radius: u8,
        #[serde(default, skip_serializing_if = "zu")]
        anzahl: u8,
    },
    /// Zustände entfernen (mit Komma getrennt)
    Weg {
        id: String,
        #[serde(default, skip_serializing_if = "e")]
        wer: String,
        #[serde(default, skip_serializing_if = "zu")]
        radius: u8,
    },
    Heilen {
        w: String,
        #[serde(default, skip_serializing_if = "e")]
        wer: String,
        #[serde(default, skip_serializing_if = "zu")]
        radius: u8,
    },
    /// vorläufige Lebenspunkte
    Schutz {
        w: String,
        #[serde(default, skip_serializing_if = "e")]
        wer: String,
    },
    /// Bonus auf Zeit. `z`: rk, angriff, schaden, zaeh, reflex, wille, rettung, wahrnehmung, tempo, wurf (nächster
    /// Wurf), resist (Schaden mindern), markiert, zorn, stand, dornen, zauberweite, zauberflaeche.
    /// `bis`: "zug" (bis zum nächsten eigenen Zug) | "wurf" | "kampf"
    Buff {
        z: String,
        /// Zahl oder Formel mit @stufe
        #[serde(default)]
        w: Amount,
        #[serde(default, skip_serializing_if = "e")]
        wuerfel: String,
        #[serde(default, skip_serializing_if = "e")]
        wer: String,
        #[serde(default, skip_serializing_if = "e")]
        bis: String,
        #[serde(default, skip_serializing_if = "zu")]
        radius: u8,
        #[serde(default, skip_serializing_if = "zu")]
        anzahl: u8,
    },
    /// zusätzliche Bewegung ("schritt") oder Versetzen an einen Punkt ("sprung")
    Bewegen {
        felder: u8,
        #[serde(default, skip_serializing_if = "e")]
        art: String,
    },
    Aktion {
        n: u8,
    },
    /// Begleiter herbeirufen (Eintrag im Bestiarium)
    Wesen {
        id: String,
    },
    Licht {
        felder: u8,
    },
    /// Zauberkraft zurückgewinnen
    Platz {
        n: u8,
    },
    Schild,
    Wetter,
    /// rein erzählerisch: steht im Protokoll, die Spielleitung entscheidet
    Ansage {
        text: String,
    },
}

/// Zahl oder Formel (z. B. "@stufe").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Amount {
    Fix(i32),
    Formula(String),
}

impl Default for Amount {
    fn default() -> Self {
        Amount::Fix(0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "a", rename_all = "lowercase")]
pub enum Wirkung {
    /// fester Bonus (Ziele wie bei `Effect`, dazu faust, reichweite_nah, reichweite_prozent, rk_ohne_ruestung,
    /// heilbonus, vorrat)
    Bonus { z: String, w: i32 },
    /// auf Proben. `art`: "" (Bonus `w`), "vorteil", "hoch" (Erfolg wird kritisch), "netz" (kein kritischer
    /// Fehlschlag), "neu" (misslungenen Wurf wiederholen). `bei`: nur in dieser Lage.
    Probe {
        auf: Vec<String>,
        #[serde(default, skip_serializing_if = "e")]
        art: String,
        #[serde(default, skip_serializing_if = "zi")]
        w: i32,
        #[serde(default, skip_serializing_if = "e")]
        bei: String,
        /// "" (immer) | "kampf" | "tag"
        #[serde(default, skip_serializing_if = "e")]
        pro: String,
        #[serde(default, skip_serializing_if = "zu")]
        mal: u8,
    },
    /// bei jedem passenden Angriff. `wenn`: "" | "wehrlos" | "fern" | "angeschlagen" | "zorn" | "markiert"
    Angriff {
        #[serde(default, skip_serializing_if = "zi")]
        w: i32,
        #[serde(default, skip_serializing_if = "e")]
        schaden: String,
        #[serde(default, skip_serializing_if = "e")]
        wenn: String,
    },
    /// anklickbare Fähigkeit; Kosten wie beim Talent, `weite` in Feldern (0 = Waffenreichweite bzw. 6)
    Nutzen {
        tun: Vec<Tat>,
        #[serde(default, skip_serializing_if = "e")]
        pro: String,
        #[serde(default, skip_serializing_if = "zu")]
        mal: u8,
        #[serde(default, skip_serializing_if = "e")]
        kosten: String,
        #[serde(default, skip_serializing_if = "zu")]
        weite: u8,
    },
    /// löst selbst aus: "kampfbeginn" | "zugbeginn" | "getroffen" | "krit" | "null"
    Wenn {
        wann: String,
        tun: Vec<Tat>,
        #[serde(default, skip_serializing_if = "e")]
        pro: String,
        #[serde(default, skip_serializing_if = "zu")]
        mal: u8,
    },
}

/// Ein laufender Bonus auf einer Figur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Buff {
    pub z: String,
    pub w: i32,
    pub wuerfel: String,
    pub bis: String,
    /// Figur, von der er kommt
    pub von: String,
    pub name: String,
}

/// Verbrauchte Anwendungen und laufende Boni; steht im Spielstand des Bogens (`play.talente`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TalentState {
    pub kampf: IndexMap<String, u8>,
    pub tag: IndexMap<String, u8>,
    pub buffs: Vec<Buff>,
}

impl TalentState {
    pub fn is_default(&self) -> bool {
        *self == TalentState::default()
    }

    pub fn used(&self, key: &str, per: &str) -> u8 {
        let map = if per == "tag" { &self.tag } else { &self.kampf };
        map.get(key).copied().unwrap_or(0)
    }

    /// Ein neuer Bonus ersetzt denselben aus derselben Quelle.
    pub fn add(&mut self, b: Buff) {
        self.buffs.retain(|x| x.z != b.z || x.name != b.name);
        self.buffs.push(b);
        let extra = self.buffs.len().saturating_sub(40);
        self.buffs.drain(..extra);
    }
}

/// Schlüssel der Fähigkeiten von Klassenmerkmalen.
pub fn feature_id(class: &str, name: &str) -> String {
    format!("merkmal-{class}-{}", slug(name))
}

/// Die mitgelieferten Wirkungen.
pub(crate) fn builtin() -> IndexMap<String, Vec<Wirkung>> {
    serde_json::from_str(include_str!("../data/wirkungen.json")).unwrap_or_else(|e| panic!("wirkungen: {e}"))
}

/// Was eine Figur kann: Klassenmerkmale und Talente.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Owned {
    pub id: String,
    pub name: String,
    pub text: String,
    /// Kosten: "" | "1" | "2" | "3" | "R" | "F"
    pub actions: String,
    pub effects: Vec<Effect>,
    pub wirkungen: Vec<Wirkung>,
}

pub fn owned(d: &Draft, cat: &Catalog, play: &PlayState) -> Vec<Owned> {
    let level = d.level.clamp(1, 20);
    let mut out: Vec<Owned> = Vec::new();
    if let Some(c) = cat.classes.get(&d.class) {
        out.extend(c.features.iter().filter(|f| f.level <= level).map(|f| Owned {
            id: feature_id(&c.id, &f.name),
            name: f.name.clone(),
            text: f.text.clone(),
            actions: String::new(),
            effects: Vec::new(),
            wirkungen: f.wirkungen.clone(),
        }));
    }
    let feats = d.feat_ids(cat, level);
    for f in feats.iter().filter_map(|id| cat.feats.get(id)).chain(&play.granted_feats) {
        if !out.iter().any(|o| o.id == f.id) {
            out.push(Owned {
                id: f.id.clone(),
                name: f.name.clone(),
                text: f.text.clone(),
                actions: f.actions.clone(),
                effects: f.effects.clone(),
                wirkungen: f.wirkungen.clone(),
            });
        }
    }
    out
}

/// Eine anklickbare Fähigkeit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ability {
    /// `talent-id#nr`
    pub key: String,
    pub name: String,
    pub cost: String,
    pub desc: String,
    /// "" | "kampf" | "tag"
    pub per: String,
    /// 0 = beliebig oft
    pub max: u8,
    pub left: Option<u8>,
    /// braucht ein Ziel bzw. einen Punkt auf der Karte
    pub target: bool,
    pub point: bool,
    pub range: u16,
    pub tun: Vec<Tat>,
}

pub fn abilities(d: &Draft, cat: &Catalog, play: &PlayState) -> Vec<Ability> {
    let list = owned(d, cat, play);
    let extra = list.iter().flat_map(|o| &o.wirkungen).any(|w| matches!(w, Wirkung::Bonus { z, .. } if z == "vorrat"));
    let mut out = Vec::new();
    for o in &list {
        for (i, w) in o.wirkungen.iter().enumerate() {
            let Wirkung::Nutzen { tun, pro, mal, kosten, weite } = w else { continue };
            let key = format!("{}#{i}", o.id);
            let cost = [kosten.as_str(), o.actions.as_str()].into_iter().find(|c| !c.is_empty()).unwrap_or("F").to_string();
            let mut max = if pro.is_empty() { 0 } else { (*mal).max(1) };
            if extra && o.id == "merkmal-tueftler-werkbank" {
                max = max.saturating_mul(2);
            }
            let used = play.talente.used(&key, pro);
            let target = tun.iter().any(needs_target);
            let point = tun.iter().any(|t| matches!(t, Tat::Bewegen { art, .. } if art == "sprung"));
            out.push(Ability {
                key,
                name: o.name.clone(),
                desc: tun.iter().map(|t| step_text(t, cat)).collect::<Vec<_>>().join(", "),
                cost,
                per: pro.clone(),
                max,
                left: (max > 0).then(|| max.saturating_sub(used)),
                target,
                point,
                range: u16::from(*weite),
                tun: tun.clone(),
            });
        }
    }
    out
}

fn needs_target(t: &Tat) -> bool {
    match t {
        Tat::Hieb { nahe, .. } => !nahe,
        Tat::Schaden { wer, um, .. } => wer == "ziel" || um == "ziel",
        Tat::Zustand { wer, .. } => wer.is_empty() || wer == "ziel",
        Tat::Buff { wer, .. } | Tat::Schutz { wer, .. } | Tat::Weg { wer, .. } => wer == "ziel",
        // Heilen ohne Ziel trifft einen selbst
        _ => false,
    }
}

/// Eine Fähigkeit, die bei einer Probe zählt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CheckMod {
    /// `talent-id#nr`
    pub key: String,
    pub name: String,
    pub art: String,
    pub w: i32,
    pub bei: String,
    /// gilt von selbst; sonst zum Anklicken
    pub auto: bool,
    pub per: String,
    pub left: Option<u8>,
}

/// Passt eine der Angaben in `auf` zur Probe?
fn applies(auf: &[String], kind: &str, what: &str) -> bool {
    auf.iter().any(|a| a == "*" || a == what || (a == "rettung" && kind == "rettung"))
}

/// Alles, was für diese Probe in Frage kommt. Mit Lage `tag` nur passende Fähigkeiten, ohne Lage stehen die
/// lageabhängigen zum Anklicken bereit.
pub fn check_mods(d: &Draft, cat: &Catalog, play: &PlayState, kind: &str, what: &str, tag: &str) -> Vec<CheckMod> {
    let mut out = Vec::new();
    for o in owned(d, cat, play) {
        for (i, w) in o.wirkungen.iter().enumerate() {
            let Wirkung::Probe { auf, art, w, bei, pro, mal } = w else { continue };
            if !applies(auf, kind, what) || (!tag.is_empty() && !bei.is_empty() && bei != tag) {
                continue;
            }
            let key = format!("{}#{i}", o.id);
            let left = (!pro.is_empty()).then(|| (*mal).max(1).saturating_sub(play.talente.used(&key, pro)));
            // Begrenztes und Wiederholungen setzt man bewusst ein
            let auto = left.is_none() && art != "neu" && (bei.is_empty() || bei == tag);
            out.push(CheckMod { key, name: o.name.clone(), art: art.clone(), w: *w, bei: bei.clone(), auto, per: pro.clone(), left });
        }
    }
    out
}

pub const SITUATIONS: [(&str, &str); 40] = [
    ("klettern", "beim Klettern"), ("springen", "beim Springen"), ("balancieren", "beim Balancieren"), ("sturz", "bei Stürzen"),
    ("wasser", "am und im Wasser"), ("schleichen", "beim Schleichen"), ("verstecken", "beim Verstecken"), ("hinterhalt", "im Hinterhalt"),
    ("schloss", "an Schlössern"), ("falle", "bei Fallen"), ("aufbrechen", "beim Aufbrechen"), ("ringen", "beim Ringen"), ("taschendiebstahl", "bei Taschenspielen"),
    ("spuren", "beim Spurenlesen"), ("reise", "auf Reisen"), ("natur", "in der Natur"), ("tiere", "bei Tieren"), ("magie", "bei Magie"),
    ("wissen", "bei Wissensfragen"), ("geschichte", "bei alten Geschichten"), ("untote", "bei Untoten"), ("geister", "bei Geistern"),
    ("fluch", "gegen Flüche"), ("gift", "gegen Gift"), ("furcht", "gegen Furcht"), ("bezauberung", "gegen Verzauberung"),
    ("luege", "beim Lügen"), ("handel", "beim Handeln"), ("menge", "vor Publikum"), ("stadt", "in der Stadt"),
    ("wunden", "bei Wunden"), ("fertigen", "beim Fertigen"), ("reparieren", "beim Reparieren"), ("ohne-werkzeug", "ohne Werkzeug"),
    ("gespraech", "im Gespräch"), ("streit", "im Streit"), ("schrift", "bei Schriften"), ("mauerwerk", "bei Mauerwerk"),
    ("druck", "unter Druck"), ("erschoepfung", "gegen Erschöpfung"),
];

pub fn situation(tag: &str) -> &str {
    match SITUATIONS.iter().find(|s| s.0 == tag) {
        Some(s) => s.1,
        None => match tag {
            "sprache" => "bei Sprachen",
            "wappen" => "bei Wappen und Namen",
            "gesetz" => "bei Recht und Gesetz",
            "ritus" => "bei Riten",
            "schaetzen" | "schaetze" => "bei Wertsachen",
            "lager" => "im Lager",
            "wetter" => "beim Wetter",
            "traum" => "bei Träumen",
            "verkleiden" => "bei Verkleidungen",
            "faelschung" => "bei Fälschungen",
            "herzen" => "bei Herzensdingen",
            "gedraenge" => "im Gedränge",
            "greifen" => "beim Greifen",
            "stand" => "gegen Umstoßen",
            "auge" => "mit fremden Augen",
            "pflanzen" => "bei Pflanzen",
            "dunkel" => "im Dunkeln",
            "gedanken" => "bei Gedanken",
            "patron" => "im Namen des Patrons",
            "eigen" => "wenn es zu dir passt",
            _ => "in besonderer Lage",
        },
    }
}

/// Lesbarer Name eines Bonus-Ziels.
pub fn target_name(z: &str, cat: &Catalog) -> String {
    if let Some(s) = z.strip_prefix("ueben:") {
        return format!("Übung in {}", target_name(s, cat));
    }
    if let Some(s) = z.strip_prefix("resistenz:") {
        return format!("Widerstand {}", cat.elements.get(s).map_or(s, |e| e.name.as_str()));
    }
    if let Some(s) = z.strip_prefix("attr:") {
        return target_name(s, cat);
    }
    let fixed = match z {
        "lp" => "Lebenspunkte",
        "lp_stufe" => "LP je Stufe",
        "tempo" => "Tempo",
        "rk" => "Rüstungsklasse",
        "rk_ohne_ruestung" => "Rüstungsklasse ohne Rüstung",
        "angriff" => "Angriff",
        "schaden" => "Schaden",
        "zaeh" => "Zähigkeit",
        "reflex" => "Reflex",
        "wille" => "Wille",
        "rettung" => "alle Rettungswürfe",
        "wahrnehmung" => "Wahrnehmung",
        "initiative" => "Initiative",
        "zauber" => "Zauber",
        "wahlfertigkeit" => "zusätzliche Fertigkeit",
        "faust" => "Fausthiebe (W6, flink)",
        "reichweite_nah" => "Reichweite im Nahkampf",
        "reichweite_prozent" => "Prozent Schussweite",
        "heilbonus" => "auf deine Heilung",
        "vorrat" => "doppelter Vorrat",
        "wurf" => "den nächsten Wurf",
        "resist" => "Schadensminderung",
        "markiert" => "Angriffe auf das markierte Ziel",
        "dornen" => "Dornenschaden an Angreifern",
        "stand" => "Standfestigkeit (nicht verschiebbar)",
        "zorn" => "Zorn",
        "zauberweite" => "doppelte Reichweite für den nächsten Zauber",
        "zauberflaeche" => "größere Fläche für den nächsten Zauber",
        "kra" => "Kraft",
        "ges" => "Geschick",
        "zae" => "Zähigkeit",
        "ver" => "Verstand",
        "gsp" => "Gespür",
        "aus" => "Ausstrahlung",
        "*" => "jede Probe",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    cat.skills.get(z).map_or_else(|| z.to_string(), |s| s.name.clone())
}

fn cond_name<'a>(id: &'a str, cat: &'a Catalog) -> &'a str {
    cat.conditions.get(id).map_or(id, |c| c.name.as_str())
}

fn whom(wer: &str, radius: u8) -> String {
    match wer {
        "ziel" => " (Ziel)".into(),
        "nahe" => format!(" (Verbündete im Umkreis {})", radius.max(3)),
        "feinde" => format!(" (Gegner im Umkreis {})", radius.max(1)),
        _ => String::new(),
    }
}

fn dice_text(f: &str) -> String {
    let f = f
        .replace("(floor((@stufe+1)/2)+2)", "(halbe Stufe+2)")
        .replace("(floor((@stufe+1)/2))", "(halbe Stufe)")
        .replace("(1+floor((@stufe-1)/6))", "1 je 6 Stufen ")
        .replace("(1+floor(@stufe/6))", "1 je 6 Stufen ")
        .replace("floor(@stufe/2)", "halbe Stufe")
        .replace("@stufe", "Stufe");
    f.replace('d', "W")
}

fn save_name(r: &str) -> &str {
    match r {
        "zaeh" => "Zähigkeit",
        "reflex" => "Reflex",
        _ => "Wille",
    }
}

fn step_text(t: &Tat, cat: &Catalog) -> String {
    match t {
        Tat::Hieb { mal, wuerfel, w, nahe, anzahl, fern, zustand, ohneabzug, fach, nurwehrlos, .. } => {
            let mut s = if *nahe {
                if *anzahl > 0 { format!("Angriff auf bis zu {anzahl} Gegner in Reichweite") } else { "Angriff auf alle Gegner in Reichweite".to_string() }
            } else if *mal > 1 {
                format!("{mal} Angriffe")
            } else if *fern {
                "Schuss".into()
            } else {
                "Angriff".into()
            };
            if *w != 0 {
                s += &format!(" mit {w:+}");
            }
            if *wuerfel > 0 {
                s += &format!(", +{wuerfel} Schadenswürfel");
            }
            if *fach == 200 {
                s += if *nurwehrlos { ", doppelter Schaden gegen Wehrlose" } else { ", doppelter Schaden" };
            }
            if !zustand.is_empty() {
                s += &format!(", bei Treffer {}", cond_name(zustand, cat));
            }
            if *ohneabzug {
                s += " ohne Mehrfachabzug";
            }
            s
        }
        Tat::Schaden { w, art, rettung, wer, radius, zustand, .. } => {
            let mut s = format!("{} {art}schaden{}", dice_text(w), whom(wer, *radius));
            if !rettung.is_empty() {
                s += &format!(", {} hilft", save_name(rettung));
            }
            if !zustand.is_empty() {
                s += &format!(", sonst {}", cond_name(zustand, cat));
            }
            s
        }
        Tat::Zustand { id, wer, stufe, rettung, radius, .. } => {
            let level = if *stufe > 1 { format!(" {stufe}") } else { String::new() };
            let save = if rettung.is_empty() { String::new() } else { format!(", {} wehrt ab", save_name(rettung)) };
            format!("{}{level}{}{save}", cond_name(id, cat), whom(wer, *radius))
        }
        Tat::Weg { id, wer, radius } => {
            let names: Vec<&str> = id.split(',').map(|i| cond_name(i, cat)).collect();
            format!("entfernt {}{}", names.join(", "), whom(wer, *radius))
        }
        Tat::Heilen { w, wer, radius } => format!("heilt {}{}", dice_text(w), whom(wer, *radius)),
        Tat::Schutz { w, wer } => format!("{} vorläufige Lebenspunkte{}", dice_text(w), whom(wer, 0)),
        Tat::Buff { z, w, wuerfel, wer, bis, radius, .. } => {
            let what = target_name(z, cat);
            let value = match w {
                Amount::Formula(f) => format!("{} ", dice_text(f)),
                Amount::Fix(_) if !wuerfel.is_empty() => format!("+{} ", dice_text(wuerfel)),
                Amount::Fix(n) if matches!(z.as_str(), "stand" | "zorn" | "zauberweite" | "zauberflaeche") => {
                    let _ = n;
                    String::new()
                }
                Amount::Fix(n) => format!("{n:+} "),
            };
            let until = match bis.as_str() {
                "kampf" => " bis Kampfende",
                "wurf" => " einmalig",
                _ => " bis zum nächsten Zug",
            };
            format!("{value}{what}{}{until}", whom(wer, *radius))
        }
        Tat::Bewegen { felder, art } if art == "sprung" => format!("versetzt dich bis zu {felder} Felder"),
        Tat::Bewegen { felder, .. } => format!("{felder} Felder Bewegung"),
        Tat::Aktion { n } => format!("{n} zusätzliche Aktion"),
        Tat::Wesen { id } => format!("ruft einen Begleiter ({})", id.replace("wichtel", "kleines Wesen").replace("grauwolf", "Wolf")),
        Tat::Licht { felder } => format!("Lichtschein {felder} Felder"),
        Tat::Platz { n } => format!("{n} Zauberplatz zurück"),
        Tat::Schild => "hebt den Schild".into(),
        Tat::Wetter => "lässt das Wetter umschlagen".into(),
        Tat::Ansage { text } => text.clone(),
    }
}

/// Eine Wirkung in Worten (für Bogen, Kampfreiter und Genehmigung).
pub fn describe(w: &Wirkung, cat: &Catalog) -> String {
    let per = |pro: &str, mal: u8| match pro {
        "kampf" => format!(" ({}× je Kampf)", mal.max(1)),
        "tag" => format!(" ({}× am Tag)", mal.max(1)),
        _ => String::new(),
    };
    match w {
        Wirkung::Bonus { z, w } if matches!(z.as_str(), "faust" | "vorrat") => {
            let _ = w;
            target_name(z, cat)
        }
        Wirkung::Bonus { z, w } => format!("{w:+} {}", target_name(z, cat)),
        Wirkung::Probe { auf, art, w, bei, pro, mal } => {
            let on: Vec<String> = auf.iter().map(|a| target_name(a, cat)).collect();
            let head = match art.as_str() {
                "vorteil" => "Vorteil (zweimal würfeln)".to_string(),
                "hoch" => "Erfolg wird kritisch".into(),
                "netz" => "kein kritischer Fehlschlag".into(),
                "neu" => "misslungenen Wurf wiederholen".into(),
                _ => format!("{w:+}"),
            };
            let when = if bei.is_empty() { String::new() } else { format!(" {}", situation(bei)) };
            format!("{head} auf {}{when}{}", on.join(", "), per(pro, *mal))
        }
        Wirkung::Angriff { w, schaden, wenn } => {
            let mut parts = Vec::new();
            if *w != 0 {
                parts.push(format!("{w:+} Angriff"));
            }
            if !schaden.is_empty() {
                parts.push(format!("+{} Schaden", dice_text(schaden)));
            }
            let when = match wenn.as_str() {
                "wehrlos" => " gegen wehrlose Ziele",
                "fern" => " im Fernkampf",
                "angeschlagen" => " gegen angeschlagene Ziele",
                "zorn" => " im Zorn",
                "markiert" => " gegen markierte Ziele",
                _ => "",
            };
            format!("{}{when}", parts.join(", "))
        }
        Wirkung::Nutzen { tun, pro, mal, .. } => {
            let steps: Vec<String> = tun.iter().map(|t| step_text(t, cat)).collect();
            format!("Benutzen: {}{}", steps.join(", "), per(pro, *mal))
        }
        Wirkung::Wenn { wann, tun, pro, mal } => {
            let when = match wann.as_str() {
                "kampfbeginn" => "Zu Kampfbeginn",
                "zugbeginn" => "Zu Beginn deines Zuges",
                "getroffen" => "Wenn du getroffen wirst",
                "krit" => "Nach einem kritischen Treffer",
                "null" => "Wenn du auf 0 fällst",
                _ => "Von selbst",
            };
            let steps: Vec<String> = tun.iter().map(|t| step_text(t, cat)).collect();
            format!("{when}: {}{}", steps.join(", "), per(pro, *mal))
        }
    }
}

/// Alle Wirkungen eines Talents in Worten (auch die festen Boni).
pub fn summary(effects: &[Effect], wirkungen: &[Wirkung], cat: &Catalog) -> String {
    let flat = effects.iter().map(|e| {
        if e.target.starts_with("ueben:") || e.target == "wahlfertigkeit" {
            target_name(&e.target, cat)
        } else {
            format!("{:+} {}", e.value, target_name(&e.target, cat))
        }
    });
    flat.chain(wirkungen.iter().map(|w| describe(w, cat))).collect::<Vec<_>>().join(" · ")
}

/// Prüft Wirkungen (auch von Mitspielern vorgeschlagene) auf Unsinn; None = in Ordnung.
pub fn check(wirkungen: &[Wirkung], cat: &Catalog) -> Option<String> {
    if wirkungen.len() > 8 {
        return Some("Höchstens acht Wirkungen.".into());
    }
    let dice = |f: &str| {
        let ok = f.len() <= 60 && pnp_core::dice::roll(f, &mut |_| 1.0, &mut || 0.999).is_ok_and(|r| r.total.abs() <= 2000.0);
        (!ok).then(|| format!("Die Formel „{f}“ geht nicht."))
    };
    let cond = |c: &str| (!c.is_empty() && !cat.conditions.contains_key(c)).then(|| format!("Unbekannter Zustand „{c}“."));
    let small = |n: i32| (n.abs() > 100).then(|| "Die Zahl ist zu groß.".to_string());
    for w in wirkungen {
        let steps: &[Tat] = match w {
            Wirkung::Bonus { w, .. } => {
                if let Some(e) = small(*w) {
                    return Some(e);
                }
                &[]
            }
            Wirkung::Probe { auf, w, .. } => {
                if auf.is_empty() || auf.len() > 20 {
                    return Some("Bei der Probe fehlt, worauf sie wirkt.".into());
                }
                if let Some(e) = small(*w) {
                    return Some(e);
                }
                &[]
            }
            Wirkung::Angriff { w, schaden, .. } => {
                if let Some(e) = small(*w).or_else(|| if schaden.is_empty() { None } else { dice(schaden) }) {
                    return Some(e);
                }
                &[]
            }
            Wirkung::Nutzen { tun, .. } | Wirkung::Wenn { tun, .. } => {
                if tun.len() > 6 {
                    return Some("Zu viele Schritte.".into());
                }
                tun
            }
        };
        for t in steps {
            let bad = match t {
                Tat::Hieb { mal, wuerfel, w, zustand, fach, .. } => (*mal > 4 || *wuerfel > 8 || *fach > 300).then(|| "Dieser Angriff ist zu viel.".to_string()).or_else(|| small(*w)).or_else(|| cond(zustand)),
                Tat::Schaden { w, zustand, .. } => dice(w).or_else(|| cond(zustand)),
                Tat::Zustand { id, .. } => cond(id).or_else(|| id.is_empty().then(|| "Welcher Zustand?".to_string())),
                Tat::Heilen { w, .. } | Tat::Schutz { w, .. } => dice(w),
                Tat::Buff { w, wuerfel, .. } => match w {
                    Amount::Fix(n) => small(*n),
                    Amount::Formula(f) => dice(f),
                }
                .or_else(|| if wuerfel.is_empty() { None } else { dice(wuerfel) }),
                Tat::Ansage { text } => (text.chars().count() > 200).then(|| "Die Ansage ist zu lang.".to_string()),
                _ => None,
            };
            if bad.is_some() {
                return bad;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kein_talent_ohne_wirkung() {
        let cat = Catalog::builtin();
        let mut ids: Vec<String> = Vec::new();
        for f in cat.feats.values() {
            assert!(!f.effects.is_empty() || !f.wirkungen.is_empty(), "{} hat keine Wirkung", f.id);
            assert_eq!(check(&f.wirkungen, &cat), None, "{}", f.id);
            assert!(!summary(&f.effects, &f.wirkungen, &cat).is_empty(), "{}", f.id);
            ids.push(f.id.clone());
        }
        for c in cat.classes.values() {
            for f in &c.features {
                let id = feature_id(&c.id, &f.name);
                assert!(!f.wirkungen.is_empty(), "{id} hat keine Wirkung");
                assert_eq!(check(&f.wirkungen, &cat), None, "{id}");
                ids.push(id);
            }
        }
        // keine verwaisten Einträge in wirkungen.json, keine unbekannten Ziele
        for (id, list) in builtin() {
            assert!(ids.contains(&id), "{id} gibt es nicht");
            for w in &list {
                if let Wirkung::Probe { auf, bei, .. } = w {
                    for a in auf {
                        assert_ne!(target_name(a, &cat), *a, "{id}: {a}");
                    }
                    assert!(bei.is_empty() || situation(bei) != "in besonderer Lage", "{id}: {bei}");
                }
                if let Wirkung::Nutzen { tun, .. } | Wirkung::Wenn { tun, .. } = w {
                    for t in tun {
                        if let Tat::Wesen { id: m } = t {
                            assert!(crate::monsters::builtin().iter().any(|x| &x.id == m), "{id}: {m}");
                        }
                        if let Tat::Weg { id: c, .. } = t {
                            // gelaehmt gibt es nicht als eigenen Zustand
                            assert!(c.split(',').any(|c| cat.conditions.contains_key(c)), "{id}: {c}");
                        }
                    }
                }
            }
        }
    }
}
