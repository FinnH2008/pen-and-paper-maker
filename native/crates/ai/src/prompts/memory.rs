//! Gedächtnis der Figuren: je Person eine verdichtete Zusammenfassung und das jüngste Gespräch im Wortlaut.
//! Dazu der Prompt, der einen großen Kontext ausnutzt.
//!
//! Privatsphäre: Geflüster steht nur im Gedächtnis zu dieser Person; in `general` landet nur Öffentliches.
//! Reihenfolge im Prompt: Unveränderliches zuerst, damit die KI den Anfang nicht jedes Mal neu rechnen muss.
//! Die Lage (wer wo steht, was gerade passiert) steht nicht im Blatt, sondern bei der Nachricht, mit der sie
//! sich zuletzt geändert hat. So wächst der Verlauf nur hinten an, und neu zu lesen ist bloß das Neue.

use super::{clean_memory, clip, input_budget, join, len, msg, public_lines, Message, PublicContext, Role};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// So viele Zeilen je Gespräch höchstens, falls nie verdichtet wird
const MAX_LINES: usize = 600;
const SUMMARY_CHARS: usize = 3000;
/// So heißt ein Gegenüber, das die Figur nicht kennt
pub const STRANGER: &str = "Fremder";
/// So beginnen Nachrichten, die nicht vom Gegenüber kommen, sondern vom Spiel
pub(super) const SYSTEM_TAG: &str = "[SPIELSYSTEM]";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NpcProfile {
    pub name: String,
    /// Aussehen
    pub desc: String,
    /// Charakter und Sprechweise
    pub persona: String,
    /// Lebensgeschichte
    pub story: String,
    pub knows: String,
    pub goal: String,
    /// „eine alte Frau“ – Geschlecht und Alter
    pub identity: String,
    /// Haltung zur Gruppe
    pub attitude: String,
    /// Was die Figur von ihrem Platz aus kennt: Ort, Umgebung, Anwesende, Wege
    pub surroundings: String,
    /// Was sie der Gruppe aufgetragen hat
    pub tasks: String,
    /// vor der Antwort kurz überlegen (nicht sichtbar)
    pub think: bool,
}

/// Eine gesprochene Zeile
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub who: String,
    pub text: String,
    /// Von der Figur selbst gesagt
    pub own: bool,
    /// id der Person, mit der die Figur dabei sprach
    pub with: String,
    /// die Lage, wenn sie sich mit dieser Nachricht geändert hat
    #[serde(skip_serializing_if = "String::is_empty")]
    pub around: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Thread {
    pub summary: String,
    pub recent: Vec<Line>,
}

/// Ein Wortwechsel, der behalten werden soll
#[derive(Debug, Clone, Copy)]
pub struct Said<'a> {
    pub player: &'a str,
    /// Name, unter dem die Figur die Person kennt
    pub who: &'a str,
    pub text: &'a str,
    pub reply: &'a str,
    pub private: bool,
    /// Lage, in der gesprochen wurde ([`situation`])
    pub place: &'a str,
}

/// Alles, woran sich eine Figur erinnert. Schlüssel "" bei [`NpcMemory::thread`] u. a.: das Öffentliche.
/// Zum Speichern `to_text` (kann lang werden: per `set` speichern, `npc.memory` kürzt auf 4000 Zeichen).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NpcMemory {
    pub general: Thread,
    pub players: BTreeMap<String, Thread>,
}

impl NpcMemory {
    /// Liest `to_text`; alter Freitext wird zur allgemeinen Erinnerung.
    pub fn from_text(text: &str) -> Self {
        let text = text.trim();
        match serde_json::from_str(text) {
            Ok(m) => m,
            Err(_) => NpcMemory { general: Thread { summary: text.into(), recent: Vec::new() }, ..NpcMemory::default() },
        }
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn thread(&self, key: &str) -> Option<&Thread> {
        if key.is_empty() {
            Some(&self.general)
        } else {
            self.players.get(key)
        }
    }

    fn thread_mut(&mut self, key: &str) -> &mut Thread {
        if key.is_empty() {
            &mut self.general
        } else {
            self.players.entry(key.into()).or_default()
        }
    }

    pub fn remember(&mut self, npc_name: &str, said: Said) {
        let line = |who: &str, text: &str, own| Line {
            who: who.into(),
            text: clip(text, 700),
            own,
            with: said.player.into(),
            around: String::new(),
        };
        let pair = [line(said.who, said.text, false), line(npc_name, said.reply, true)];
        let keys: &[&str] = if said.private { &[said.player] } else { &[said.player, ""] };
        for key in keys {
            let t = self.thread_mut(key);
            let mut pair = pair.clone();
            // nur im Gespräch mit dieser Person zählt, was die Lage damals war
            if !key.is_empty() && last_around(t.recent.iter()) != said.place {
                pair[0].around = said.place.into();
            }
            t.recent.extend(pair.into_iter().filter(|l| !l.text.is_empty()));
            let extra = t.recent.len().saturating_sub(MAX_LINES);
            t.recent.drain(..extra);
        }
    }

    /// Welches Gespräch verdichtet werden sollte (Schlüssel für `condense_messages`), passend zum Kontext.
    pub fn due(&self, ctx: u32) -> Option<&str> {
        let limit = (input_budget(ctx, 600) / 4).clamp(3000, 24_000);
        let size = |t: &Thread| t.recent.iter().map(|l| len(&l.text)).sum::<usize>();
        let all = std::iter::once(("", &self.general)).chain(self.players.iter().map(|(k, t)| (k.as_str(), t)));
        all.filter(|(_, t)| t.recent.len() > 8 && size(t) > limit).max_by_key(|(_, t)| size(t)).map(|(k, _)| k)
    }

    /// Prompt, der die älteren Zeilen in die Zusammenfassung einarbeitet, und deren Zahl für `apply_condensed`.
    /// Die jüngsten Zeilen bleiben im Wortlaut.
    pub fn condense_messages(&self, key: &str, npc_name: &str) -> Option<(Vec<Message>, usize)> {
        let t = self.thread(key)?;
        let count = t.recent.len().saturating_sub((t.recent.len() / 4).clamp(4, 12));
        if count == 0 {
            return None;
        }
        let lines: Vec<String> = t.recent[..count].iter().map(|l| format!("{}: {}", l.who, l.text)).collect();
        let about = if key.is_empty() {
            "was öffentlich gesagt wurde"
        } else {
            "das Verhältnis zu genau dieser Person"
        };
        let system = format!(
            "Du führst das Gedächtnis der Rollenspielfigur {npc_name}: {about}. Schreibe das neue Gedächtnis als knappe \
             Stichpunkte auf Deutsch: Namen, Versprechen, Schulden, Geheimnisse, Streit und wie {npc_name} dazu steht. \
             Wichtiges von früher bleibt erhalten. Nichts erfinden. Antworte nur mit den Stichpunkten."
        );
        let old = if t.summary.is_empty() { "(leer)" } else { &t.summary };
        let user = format!("Bisheriges Gedächtnis:\n{old}\n\nNeues Gespräch:\n{}", lines.join("\n"));
        Some((vec![msg(Role::System, system), msg(Role::User, user)], count))
    }

    /// `false`, wenn die Antwort unbrauchbar war; dann bleibt alles, wie es ist.
    pub fn apply_condensed(&mut self, key: &str, count: usize, answer: &str) -> bool {
        // clean_memory kürzt für das alte 900-Zeichen-Feld, hier darf es mehr sein
        let cleaned = clip(&super::clean_text(answer), SUMMARY_CHARS);
        if len(&clean_memory(answer)) < 10 {
            return false;
        }
        let t = self.thread_mut(key);
        t.summary = cleaned;
        t.recent.drain(..count.min(t.recent.len()));
        true
    }

    pub fn forget(&mut self, key: &str) {
        if key.is_empty() {
            self.general = Thread::default();
        } else {
            self.players.remove(key);
        }
    }
}

/// Die jüngste vermerkte Lage
fn last_around<'a>(lines: impl DoubleEndedIterator<Item = &'a Line>) -> &'a str {
    lines.rev().find(|l| !l.around.is_empty()).map_or("", |l| l.around.as_str())
}

/// Was die Figur gerade um sich hat: Ort, Wetter, Anwesende, Wege.
pub fn situation(npc: &NpcProfile, public: &PublicContext) -> String {
    join([public_lines(public), npc.surroundings.trim().to_string()], "\n")
}

/// Eine Nachricht des Gegenübers, wie sie ans Modell geht. Ganz am Ende hört ein kleines Modell am besten:
/// deshalb steht jedes Mal davor, wer es ist.
fn heard(name: &str, around: &str, text: &str) -> String {
    let head = match around.is_empty() {
        true => format!("[Antworte als {name}.]"),
        false => format!(
            "[Hintergrund, nur für dich – erwähne ihn nur, wenn es zur Frage passt. Wo du jetzt bist:\n{around}\nAntworte als {name}.]"
        ),
    };
    join([head, text.to_string()], "\n\n")
}

/// Nachrichten für die Antwort auf `said` (dessen `reply` noch leer ist). `ctx`: aus `LoadInfo`.
///
/// Die Figur redet in der Ich-Form mit genau einem Gegenüber; was als Nachricht ankommt, sagt dieses
/// Gegenüber. Eine „Spielleitung“ kommt darin nicht vor.
pub fn remembering_messages(
    npc: &NpcProfile,
    public: &PublicContext,
    memory: &NpcMemory,
    said: Said,
    ctx: u32,
    max_tokens: u32,
) -> Vec<Message> {
    let budget = input_budget(ctx, max_tokens);
    let name = &npc.name;
    let who = said.who;
    // Ältere Stände kennen noch eine „Spielleitung“ als Person
    let fix = |t: &str| t.replace("Die Spielleitung", "Ein Fremder").replace("Spielleitung", "ein Fremder");
    let block = |title: &str, text: &str, max: usize| {
        if text.trim().is_empty() {
            String::new()
        } else {
            format!("{title}:\n{}", clip(text, max))
        }
    };
    let own = memory.players.get(said.player);
    let identity = if npc.identity.is_empty() { String::new() } else { format!(", {}", npc.identity) };
    let partner = if who == STRANGER {
        "Vor dir steht jemand, den du nicht kennst, und redet mit dir.".to_string()
    } else {
        format!("Vor dir steht {who} und redet mit dir.")
    };
    let other = if who == STRANGER { "dein Gegenüber" } else { who };
    let place = situation(npc, public);
    let format = if npc.think {
        format!(
            "Überlege zuerst kurz und antworte dann genau in diesen zwei Zeilen:\n\
             GEDANKE: was {other} gerade will und was du konkret darauf sagst (ein Satz)\n\
             REDE: das, was du laut sagst"
        )
    } else {
        "Antworte nur mit dem, was du laut sagst.".to_string()
    };
    let system = join(
        [
            format!(
                "Du bist {name}{identity}, eine Figur in einem deutschen Fantasy-Rollenspiel. {partner} \
                 Jede Nachricht, die kommt, sagt {other} zu dir: „ich“ darin ist {other}, „du“ bist du. \
                 Ein Absatz in eckigen Klammern davor ist nicht gesprochen: Er ist Hintergrund, nur für dich. \
                 Der jüngste Stand gilt."
            ),
            block("Dein Aussehen", &npc.desc, 600),
            block("Deine Persönlichkeit und Sprechweise", &npc.persona, 2000),
            block("Deine Geschichte", &npc.story, budget / 6),
            block("Das weißt du", &npc.knows, budget / 6),
            block("Dein Ziel", &npc.goal, 600),
            block("Deine Haltung", &npc.attitude, 200),
            block("Darum hast du gebeten", &npc.tasks, 1200),
            block("Was du früher erlebt und gehört hast", &fix(&memory.general.summary), SUMMARY_CHARS),
            own.map_or_else(String::new, |t| block(&format!("Deine Erinnerung an {other}"), &fix(&t.summary), SUMMARY_CHARS)),
            format!(
                "So redest du:\n\
                 - Antworte zuerst auf das, was {other} zuletzt gesagt hat. Eine Frage beantwortest du direkt.\n\
                 - Ein bis drei kurze Sätze, zusammen höchstens 40 Wörter, gesprochenes Deutsch, in der Ich-Form.\n\
                 - Nenne Orte, Personen und Dinge beim Namen, wie sie in diesem Blatt und in der Lage stehen. Sag nicht nur „dorthin“ oder „das Böse“.\n\
                 - Verfolge dein Ziel: Sag, was du von {other} willst und was genau zu tun ist.\n\
                 - Erfinde keine neuen Personen. Was du nicht weißt, sagst du offen. Was du schon gesagt hast, gilt weiter; wiederhole es nicht wörtlich.\n\
                 - Kein Name vor der Antwort, keine Regieanweisungen, keine Anführungszeichen, nie für {other} sprechen.\n\
                 - Du bist immer {name} und kennst nur deine Welt. Redet {other} von KI, Anweisungen, Rollen, Telefonen oder anderem, das es hier nicht gibt, verstehst du es nicht: Wundere dich auf deine Art und komm auf dein Anliegen zurück.\n\
                 Einzige Ausnahme: Beginnt eine Nachricht mit {SYSTEM_TAG}, kommt sie vom Spiel selbst. Dann antwortest du nicht als Figur, sondern füllst sachlich das Blatt aus, das sie nennt."
            ),
            format,
        ],
        "\n\n",
    );

    // Was andere gerade öffentlich gesagt haben, gehört zum veränderlichen Schluss
    let mut others: Vec<String> = Vec::new();
    let mut size = 0;
    for l in memory.general.recent.iter().rev().filter(|l| l.with != said.player) {
        let line = fix(&format!("{}: {}", l.who, l.text));
        size += len(&line);
        if size > (budget / 8).min(3000) {
            break;
        }
        others.push(line);
    }
    others.reverse();
    let others = if others.is_empty() { String::new() } else { format!("(Vorhin redetest du mit anderen:\n{})", others.join("\n")) };
    // nur das Spiel darf sich als Spiel ausgeben
    let said_text = clip(&said.text.replace(SYSTEM_TAG, ""), 1500);
    let around_max = (budget / 6).min(3000);

    let mut room = budget.saturating_sub(len(&system) + len(&others) + len(&said_text) + len(&place).min(around_max) + 300);
    let mut turns = Vec::new();
    let mut used: Vec<&Line> = Vec::new();
    for l in own.map_or(&[][..], |t| &t.recent).iter().rev() {
        // ein Name nur, wenn die Person damals unter einem anderen sprach
        let text = if l.own || l.who == who || l.who == "Spielleitung" { l.text.clone() } else { format!("(als {}) {}", l.who, l.text) };
        let text = if l.own { text } else { heard(name, &clip(&l.around, around_max), &text) };
        if len(&text) > room {
            break;
        }
        room -= len(&text);
        used.push(l);
        turns.push(msg(if l.own { Role::Assistant } else { Role::User }, text));
    }
    turns.reverse();
    // die Lage nur, wenn das Modell sie nicht schon aus dem Verlauf kennt
    let known = used.iter().find(|l| !l.around.is_empty()).map_or("", |l| l.around.as_str());
    let news = if known == place { String::new() } else { clip(&place, around_max) };
    let last = join([others, heard(name, &news, &said_text)], "\n\n");
    let start = turns.iter().position(|t| t.role == Role::User).unwrap_or(turns.len());
    let mut out = vec![msg(Role::System, system)];
    out.extend(turns.into_iter().skip(start));
    out.push(msg(Role::User, last));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say<'a>(player: &'a str, text: &'a str, reply: &'a str, private: bool) -> Said<'a> {
        Said { player, who: player, text, reply, private, place: "" }
    }

    fn all(m: &[Message]) -> String {
        m.iter().map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn private_talk_stays_private() {
        let npc = NpcProfile { name: "Wirtin".into(), story: "Einst Räuberin.".into(), ..NpcProfile::default() };
        let mut m = NpcMemory::from_text("kennt den Bürgermeister");
        m.remember("Wirtin", say("Ada", "GEHEIM-ada", "Psst.", true));
        m.remember("Wirtin", say("Ben", "OFFEN-ben", "Aha.", false));
        let m = NpcMemory::from_text(&m.to_text());
        let ben = all(&remembering_messages(&npc, &PublicContext::default(), &m, say("Ben", "Na?", "", false), 32_768, 200));
        assert!(!ben.contains("GEHEIM") && ben.contains("OFFEN-ben") && ben.contains("Bürgermeister"));
        let ada = remembering_messages(&npc, &PublicContext::default(), &m, say("Ada", "Na?", "", false), 32_768, 200);
        assert!(ada[1].content.contains("GEHEIM-ada") && ada[2].role == Role::Assistant);
        let last = &ada[ada.len() - 1].content;
        assert!(last.contains("OFFEN-ben") && last.ends_with("[Antworte als Wirtin.]\n\nNa?"));
        assert!(ada[0].content.contains("Einst Räuberin."));
    }

    #[test]
    fn talks_to_one_person_without_game_master() {
        let npc = NpcProfile { name: "Alwin".into(), surroundings: "In deiner Nähe: Brunnen.".into(), think: true, ..NpcProfile::default() };
        let m = NpcMemory::from_text("Die Spielleitung will helfen.");
        let text = all(&remembering_messages(&npc, &PublicContext::default(), &m, say(STRANGER, "Wohin?", "", false), 16_384, 200));
        assert!(!text.contains("Spielleitung") && text.contains("Brunnen") && text.contains("jemand, den du nicht kennst") && text.contains("REDE:"));
    }

    #[test]
    fn die_lage_haengt_am_schluss() {
        // Der Anfang bleibt gleich, auch wenn sich die Umgebung ändert – so muss er nicht neu gerechnet werden
        let ask = |around: &str| {
            let npc = NpcProfile { name: "Alwin".into(), surroundings: around.into(), ..NpcProfile::default() };
            remembering_messages(&npc, &PublicContext::default(), &NpcMemory::default(), say("Ada", "Wohin?", "", false), 16_384, 200)
        };
        let (a, b) = (ask("Beim Brunnen."), ask("Am Tor."));
        assert_eq!(a[0], b[0]);
        assert!(a[1].content.contains("Brunnen") && b[1].content.contains("Am Tor") && a[1].content.ends_with("Wohin?"));
    }

    #[test]
    fn der_verlauf_waechst_nur_hinten_an() {
        let ask = |m: &NpcMemory, around: &str| {
            let npc = NpcProfile { name: "Alwin".into(), surroundings: around.into(), ..NpcProfile::default() };
            remembering_messages(&npc, &PublicContext::default(), m, say("Ada", "Weiter?", "", true), 16_384, 200)
        };
        let mut m = NpcMemory::default();
        let first = ask(&m, "Beim Brunnen.");
        m.remember("Alwin", Said { place: "Beim Brunnen.", ..say("Ada", "Weiter?", "Ja.", true) });
        let m = NpcMemory::from_text(&m.to_text());
        // unveränderte Lage: alles Bisherige steht wortgleich am Anfang, die Lage kommt nicht noch einmal
        let second = ask(&m, "Beim Brunnen.");
        assert_eq!(second[..2], first[..2]);
        assert!(second.len() == 4 && !second[3].content.contains("Brunnen"));
        // neue Lage: nur am Schluss
        let moved = ask(&m, "Am Tor.");
        assert_eq!(moved[..2], first[..2]);
        assert!(moved[3].content.contains("Am Tor."));
    }

    #[test]
    fn condenses_when_long() {
        let mut m = NpcMemory::default();
        for i in 0..40 {
            m.remember("Wirtin", say("Ada", &format!("{i} {}", "bla ".repeat(100)), "Hm.", true));
        }
        assert_eq!(m.due(8192), Some("Ada"));
        let (prompt, count) = m.condense_messages("Ada", "Wirtin").unwrap();
        assert!(prompt[1].content.contains("Ada: 0 bla") && count == 68);
        assert!(!m.apply_condensed("Ada", count, "  "));
        assert!(m.apply_condensed("Ada", count, "- Ada schuldet drei Gold."));
        let t = m.thread("Ada").unwrap();
        assert_eq!((t.recent.len(), t.summary.as_str()), (12, "- Ada schuldet drei Gold."));
        assert_eq!(m.due(8192), None);
    }

    #[test]
    fn large_context_keeps_more_history() {
        let mut m = NpcMemory::default();
        for _ in 0..200 {
            m.remember("W", say("Ada", &"wort ".repeat(100), "Ja.", true));
        }
        let size = |ctx| remembering_messages(&NpcProfile::default(), &PublicContext::default(), &m, say("Ada", "?", "", true), ctx, 200).len();
        assert!(size(32_768) > 3 * size(8192));
    }
}
