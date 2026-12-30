//! Zufallsnamen und kleine Lebensgeschichten aus eigenen Versatzstücken.
use pnp_rules::rng::Rng;
use pnp_rules::{Catalog, Draft};

const FIRST: [&str; 40] = [
    "Alrik", "Brenna", "Corvin", "Dela", "Eskil", "Fenja", "Gorm", "Hedda", "Ivo", "Jorunn", "Kaspar", "Liv", "Mirko", "Nele", "Oda", "Perrin", "Quill", "Runa", "Sverre", "Tjark", "Ulla", "Veit",
    "Wenke", "Yara", "Aveline", "Borin", "Cyra", "Dorn", "Elwin", "Frida", "Grim", "Halla", "Ilva", "Joren", "Kira", "Lorin", "Mathis", "Nyra", "Ragna", "Thessa",
];
const LAST: [&str; 24] = [
    "Eisenhut", "vom Fluss", "Rabenfeder", "Dornbusch", "Kupferhand", "Moosbart", "Sturmkind", "Aschenpfad", "Silberzunge", "Nachtigall", "Steinbrecher", "Windlauf", "Glutherz", "Nebelweg", "Fuchsauge",
    "Krähenruf", "Sommerfeld", "Tannengrund", "Wolkenbruch", "Schattenkorn", "Feuerbrand", "Hagebutt", "Lichtfang", "Zinnober",
];
const GOALS: [&str; 16] = [
    "sucht eine verschollene Schwester", "will den Namen der Familie reinwaschen", "jagt das Wesen, das das Heimatdorf heimsuchte", "schuldet einem Händler ein Vermögen", "hat eine Karte ohne Ort geerbt",
    "will die beste Geschichte der Welt erleben", "trägt ein Siegel, das niemand lesen darf", "läuft vor einem Eid davon", "sammelt Lieder, die sonst vergessen würden", "will ein Gasthaus mit eigenem Namen eröffnen",
    "sucht den Meister, der nie zurückkam", "hat im Traum eine Stadt unter dem Moor gesehen", "möchte endlich einmal Heldin oder Held sein", "spürt, dass die eigene Magie etwas kostet", "bringt eine Botschaft, die zu spät kommt",
    "will verstehen, warum die Glocken nachts läuten",
];
const LOOKS: [&str; 12] = [
    "Trägt stets einen viel zu großen Mantel.", "Eine Narbe über der Augenbraue, über die niemand reden darf.", "Lacht laut und schläft leicht.", "Riecht nach Kräutern und Rauch.", "Die Stiefel sind geflickt, aber blank geputzt.",
    "Spielt beim Nachdenken mit einer alten Münze.", "Spricht leise und hört genau zu.", "Sammelt Federn an einem Lederband.", "Hat tintenfleckige Finger.", "Summt, wenn es gefährlich wird.",
    "Verbeugt sich vor Türen, bevor sie sich öffnen.", "Kennt von jedem Wirtshaus den besten Platz.",
];
const TURNS: [&str; 10] = [
    "Bis eines Nachts die Ställe brannten.", "Dann kam ein Brief ohne Absender.", "Eine verlorene Wette änderte alles.", "Ein Fremder ließ eine Truhe zurück und kehrte nie wieder.", "Der Winter brachte Wölfe, die zu klug waren.",
    "Im Traum rief jemand beim Namen.", "Die alte Lehrmeisterin flüsterte ein Geheimnis und verstummte.", "Ein Schwur, im Zorn gesprochen, ließ sich nicht zurücknehmen.", "Die Heimatbrücke stürzte ein und mit ihr der alte Alltag.",
    "Jemand bot Gold, und das Gold war verflucht.",
];

pub fn name(rng: &mut Rng) -> String {
    let first = *rng.pick(&FIRST).unwrap_or(&"Alrik");
    let last = *rng.pick(&LAST).unwrap_or(&"Eisenhut");
    format!("{first} {last}")
}

/// (Name, Idee, Aussehen, Geschichte)
pub fn roll(rng: &mut Rng, cat: &Catalog, d: &Draft) -> (String, String, String, String) {
    let who = name(rng);
    let goal = *rng.pick(&GOALS).unwrap_or(&GOALS[0]);
    let ancestry = cat.ancestries.get(&d.ancestry).map_or("Wanderer", |a| a.name.as_str());
    let class = cat.classes.get(&d.class).map_or("Abenteurer", |c| c.name.as_str());
    let home = cat.backgrounds.get(&d.background).map_or("unbekannt", |b| b.name.as_str());
    let concept = format!("{ancestry} ({class}), {goal}");
    let looks = (*rng.pick(&LOOKS).unwrap_or(&LOOKS[0])).to_string();
    let turn = *rng.pick(&TURNS).unwrap_or(&TURNS[0]);
    let first = who.split(' ').next().unwrap_or(&who);
    let tale = format!("{first} wuchs auf zwischen allem, was zu „{home}“ gehört, und lernte früh, sich durchzuschlagen. {turn} Seither ist {first} unterwegs und {goal}.");
    (who, concept, looks, tale)
}
