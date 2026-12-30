//! Ganze Storys in Schritten: erst der Plan (Knoten und Wege), dann jeder Knoten einzeln.
//! Die App macht daraus `Node`s, Figuren und Handouts; Nummern werden dabei zu ids.

use super::lines::{entries, fields, list, norm, npc, numbers, plain, tidy};
use super::{clean_text, clip, msg, Message, NpcDraft, Role};
use std::collections::{HashMap, HashSet};

pub const MIN_NODES: usize = 3;
pub const MAX_NODES: usize = 12;

#[derive(Debug, Clone, Default)]
pub struct AdventureRequest {
    pub topic: String,
    /// Gewünschte Zahl der Knoten
    pub nodes: usize,
    /// z. B. aus `gm_context`
    pub context: String,
    /// Mögliche Proben des Regelwerks: (Name, Würfelformel)
    pub skills: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckDraft {
    /// Name der Probe
    pub skill: String,
    /// Würfelformel wie im Spielstand
    pub formula: String,
    pub dc: u32,
    /// Ziel bei Misserfolg (Knotennummer); `None`: man bleibt
    pub fail: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChoiceDraft {
    pub text: String,
    /// Knotennummer, ab 1
    pub to: usize,
    pub check: Option<CheckDraft>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HandoutDraft {
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeDraft {
    /// Nummer ab 1; 1 ist der Start
    pub key: usize,
    /// "scene", "choice", "fight", "secret" oder "end"
    pub kind: &'static str,
    pub title: String,
    /// Kurzfassung aus dem Plan
    pub summary: String,
    pub text: String,
    /// Geheimnisse für die Spielleitung
    pub gm: String,
    pub choices: Vec<ChoiceDraft>,
    /// Figuren, die hier neu auftreten
    pub npcs: Vec<NpcDraft>,
    pub handouts: Vec<HandoutDraft>,
    /// Beute
    pub items: Vec<String>,
    /// Wunsch für eine passende Karte (für `write_scene`); leer: keine nötig
    pub place: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Adventure {
    pub title: String,
    pub nodes: Vec<NodeDraft>,
}

/// Ein Knoten des Plans
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub kind: &'static str,
    pub title: String,
    pub summary: String,
    /// Folgeknoten (Nummern ab 1)
    pub next: Vec<usize>,
}

fn kind(s: &str) -> Option<&'static str> {
    Some(match norm(s).as_str() {
        "scene" | "szene" => "scene",
        "choice" | "entscheidung" => "choice",
        "fight" | "kampf" => "fight",
        "secret" | "geheimnis" => "secret",
        "end" | "ende" | "finale" => "end",
        _ => return None,
    })
}

fn count(req: &AdventureRequest) -> usize {
    req.nodes.clamp(MIN_NODES, MAX_NODES)
}

pub fn outline_messages(req: &AdventureRequest) -> Vec<Message> {
    let n = count(req);
    let system = "Du planst ein verzweigtes Pen-&-Paper-Abenteuer auf Deutsch. Antworte nur in diesem Format, eine Zeile je Knoten:\n\
        TITEL: Name des Abenteuers\n\
        1 | scene | Titel | was passiert, 1 Satz | weiter: 2, 3\n\
        2 | fight | Titel | was passiert | weiter: 4\n\
        Arten: scene, choice, fight, secret, end. Knoten 1 ist der Anfang. Es gibt echte Verzweigungen, \
        jeder Knoten ist erreichbar, und nur end-Knoten haben kein \"weiter\".";
    let topic = if req.topic.trim().is_empty() { "ein neues Abenteuer".into() } else { clip(&req.topic, 600) };
    let user = format!("{}\n\nPlane {n} Knoten zum Thema: {topic}", clip(&req.context, 1500));
    vec![msg(Role::System, system), msg(Role::User, user.trim().to_string())]
}

/// Liest den Plan und repariert die Wege: alle Knoten erreichbar, mindestens ein Ende,
/// keine Sackgassen. Rückgabe: (Titel des Abenteuers, Knoten).
pub fn parse_outline(text: &str, max: usize) -> (String, Vec<Plan>) {
    let mut title = String::new();
    // (Nummer laut Modell, Knoten)
    let mut found: Vec<(usize, Plan)> = Vec::new();
    for raw in clean_text(text).lines() {
        let line = plain(raw);
        if let Some((head, rest)) = line.split_once(':') {
            if matches!(norm(head).as_str(), "titel" | "abenteuer") && !rest.contains('|') && title.is_empty() {
                title = clip(&tidy(rest), 120);
                continue;
            }
        }
        if !line.contains('|') {
            continue;
        }
        let mut parts: Vec<String> = line.split('|').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
        if parts.is_empty() {
            continue;
        }
        // erstes Feld: „1“, „KNOTEN 1“, „1. Titel“ oder „1: Titel“
        let first = parts.remove(0);
        let lower = norm(&first);
        let head = ["knoten", "szene"].iter().find_map(|p| lower.strip_prefix(p)).unwrap_or(&lower);
        let digits = head.chars().take_while(char::is_ascii_digit).count();
        let Ok(number) = head[..digits].parse::<usize>() else { continue };
        let after = first.find(|c: char| c.is_ascii_digit()).map_or("", |at| &first[at..]);
        let after = after.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(['.', ':', ')', ' ']);
        if !after.is_empty() {
            parts.insert(0, after.to_string());
        }
        let mut node = Plan { kind: "scene", title: String::new(), summary: String::new(), next: Vec::new() };
        for part in parts {
            let low = part.to_lowercase();
            let arrow = low.starts_with("weiter") || low.starts_with("->") || low.starts_with('→');
            let only_numbers = part.chars().all(|c| c.is_ascii_digit() || " ,;".contains(c));
            if arrow || only_numbers {
                node.next.extend(numbers(&part));
            } else if let Some(k) = kind(&part) {
                node.kind = k;
            } else if node.title.is_empty() {
                node.title = clip(&tidy(&part), 120);
            } else if node.summary.is_empty() {
                node.summary = clip(&tidy(&part), 400);
            }
        }
        if !node.title.is_empty() && found.len() < max && found.iter().all(|(n, _)| *n != number) {
            found.push((number, node));
        }
    }
    let keys: HashMap<usize, usize> = found.iter().enumerate().map(|(i, (n, _))| (*n, i + 1)).collect();
    let mut plan: Vec<Plan> = found.into_iter().map(|(_, p)| p).collect();
    for (i, p) in plan.iter_mut().enumerate() {
        let mut seen = HashSet::new();
        p.next = p.next.iter().filter_map(|n| keys.get(n).copied()).filter(|&k| k != i + 1 && seen.insert(k)).collect();
        p.next.truncate(4);
    }
    repair_graph(&mut plan);
    (title, plan)
}

fn repair_graph(plan: &mut [Plan]) {
    let len = plan.len();
    if len == 0 {
        return;
    }
    if !plan.iter().any(|p| p.kind == "end") {
        plan[len - 1].kind = "end";
    }
    // Der Start ist nie schon das Ende
    if len > 1 && plan[0].kind == "end" {
        plan[0].kind = "scene";
        plan[len - 1].kind = "end";
    }
    for i in 0..len {
        if plan[i].kind == "end" {
            plan[i].next.clear();
        } else if plan[i].next.is_empty() {
            let to = if i + 1 < len { i + 2 } else { plan.iter().position(|p| p.kind == "end").map_or(1, |e| e + 1) };
            plan[i].next.push(to);
        }
    }
    loop {
        let mut reached = vec![false; len];
        let mut todo = vec![0];
        while let Some(i) = todo.pop() {
            if !std::mem::replace(&mut reached[i], true) {
                todo.extend(plan[i].next.iter().map(|k| k - 1));
            }
        }
        let Some(lost) = reached.iter().position(|r| !r) else { break };
        // an den nächsten erreichbaren Vorgänger hängen, der kein Ende ist
        let open = |i: &usize| reached[*i] && plan[*i].kind != "end";
        let from = (0..lost).rev().find(open).or_else(|| (0..len).find(open)).unwrap_or(0);
        plan[from].next.push(lost + 1);
    }
}

const NODE_KEYS: &[(&str, &str)] = &[
    ("text", "text"),
    ("vorlesetext", "text"),
    ("geheim", "gm"),
    ("notiz", "gm"),
    ("entscheidung", "choice"),
    ("wahl", "choice"),
    ("option", "choice"),
    ("npc", "npc"),
    ("figur", "npc"),
    ("handout", "handout"),
    ("beute", "item"),
    ("fund", "item"),
    ("karte", "place"),
    ("ort", "place"),
];

/// Prompt für den Knoten `at` (Index in `plan`). `known`: schon vorgestellte Figuren.
pub fn node_messages(req: &AdventureRequest, title: &str, plan: &[Plan], at: usize, known: &[String]) -> Vec<Message> {
    let p = &plan[at];
    let skills: Vec<&str> = req.skills.iter().map(|s| s.0.as_str()).take(20).collect();
    let skills = if skills.is_empty() { "Stärke, Geschick, Wissen, Charisma".into() } else { skills.join(", ") };
    let system = format!(
        "Du schreibst eine Szene eines Pen-&-Paper-Abenteuers auf Deutsch. Antworte nur in diesem Format:\n\
         TEXT: was die Gruppe erlebt, 3-5 Sätze zum Vorlesen\n\
         GEHEIM: Geheimnis oder Tipp für die Spielleitung\n\
         ENTSCHEIDUNG: was die Gruppe tun kann -> Nummer des Ziels\n\
         ENTSCHEIDUNG: riskante Tat -> Nummer | Probe: Name 12 | sonst: Nummer\n\
         NPC: Name | Aussehen | Persönlichkeit | was die Figur weiß | was sie will | w, m oder d\n\
         HANDOUT: Titel | Text eines Briefs, Zettels oder einer Karte\n\
         BEUTE: Gegenstände, durch Kommas getrennt\n\
         KARTE: kurzer Wunsch für die Spielkarte dieses Ortes\n\
         NPC, HANDOUT, BEUTE, KARTE und Probe nur, wenn es passt. Proben: {skills}."
    );
    let mut user = format!("Abenteuer: {title}\nThema: {}\n", clip(&req.topic, 300));
    let all: Vec<String> = plan.iter().enumerate().map(|(i, p)| format!("{} {}", i + 1, p.title)).collect();
    user.push_str(&format!("Alle Szenen: {}\n\n", clip(&all.join("; "), 600)));
    user.push_str(&format!("Jetzt Szene {} „{}“ ({}): {}\n", at + 1, p.title, p.kind, p.summary));
    if !known.is_empty() {
        user.push_str(&format!("Bekannte Figuren (nicht neu vorstellen): {}\n", clip(&known.join(", "), 300)));
    }
    if p.next.is_empty() {
        user.push_str("Hier endet das Abenteuer: keine ENTSCHEIDUNG.");
    } else {
        let to: Vec<String> = p.next.iter().map(|&k| format!("{k} „{}“", plan[k - 1].title)).collect();
        user.push_str(&format!("Je eine ENTSCHEIDUNG führt nach: {}", to.join(", ")));
    }
    let context = clip(&req.context, 800);
    vec![msg(Role::System, system), msg(Role::User, format!("{context}\n\n{user}").trim().to_string())]
}

fn formula(req: &AdventureRequest, skill: &str) -> (String, String) {
    let wanted = norm(skill);
    let hit = req.skills.iter().find(|(n, _)| {
        let n = norm(n);
        !wanted.is_empty() && (n == wanted || n.contains(&wanted) || wanted.contains(&n))
    });
    match hit {
        Some((n, f)) => (n.clone(), f.clone()),
        None => (clip(skill, 60), "1d20".into()),
    }
}

/// „Die Tür aufbrechen -> 3 | Probe: Stärke 12 | sonst: 4“
fn choice(req: &AdventureRequest, value: &str, next: &[usize]) -> ChoiceDraft {
    let f = fields(&value.replace('→', "->"));
    let (text, target) = f.first().map_or(("", ""), |s| s.split_once("->").unwrap_or((s, "")));
    let mut to = numbers(target).first().copied();
    let mut check: Option<CheckDraft> = None;
    let mut fail = None;
    for part in f.iter().skip(1) {
        let low = norm(part);
        if low.starts_with("sonst") || low.starts_with("fehlschlag") || low.starts_with("beimisserfolg") {
            fail = numbers(part).first().copied();
        } else if low.starts_with("probe") {
            let rest = part.split_once(':').map_or(&part[..], |(_, r)| r);
            let skill: String = rest.chars().filter(|c| c.is_alphabetic() || " -".contains(*c)).collect();
            let dc = numbers(rest).last().map_or(12, |&n| n.clamp(1, 100) as u32);
            let skill = skill.replace("gegen", "");
            let (skill, formula) = formula(req, skill.trim().trim_matches('-').trim());
            check = Some(CheckDraft { skill, formula, dc, fail: None });
        } else if to.is_none() {
            to = numbers(part).first().copied();
        }
    }
    if let Some(c) = &mut check {
        c.fail = fail.filter(|k| next.contains(k));
    }
    let to = to.filter(|k| next.contains(k)).unwrap_or(0);
    ChoiceDraft { text: clip(&tidy(text), 200), to, check }
}

/// Liest die Antwort zu einem Knoten. Entscheidungen zeigen danach genau auf die Wege des Plans.
pub fn parse_node(req: &AdventureRequest, text: &str, plan: &[Plan], at: usize) -> NodeDraft {
    let p = &plan[at];
    let mut node = NodeDraft {
        key: at + 1,
        kind: p.kind,
        title: p.title.clone(),
        summary: p.summary.clone(),
        ..NodeDraft::default()
    };
    for (key, value) in entries(text, NODE_KEYS, &["text", "gm", "handout"]) {
        match key {
            "text" if node.text.is_empty() => node.text = clip(&value, 2000),
            "gm" if node.gm.is_empty() => node.gm = clip(&tidy(&value), 1500),
            "choice" if !p.next.is_empty() && node.choices.len() < 6 => node.choices.push(choice(req, &value, &p.next)),
            "npc" if node.npcs.len() < 3 => node.npcs.extend(npc(&value)),
            "handout" if node.handouts.len() < 2 => {
                let (title, body) = value.split_once('|').unwrap_or(("", &value));
                let (title, body) = (tidy(title), tidy(body));
                if !body.is_empty() {
                    let title = if title.is_empty() { p.title.clone() } else { title };
                    node.handouts.push(HandoutDraft { title: clip(&title, 120), text: clip(&body, 1500) });
                }
            }
            "item" => node.items.extend(list(&value).iter().map(|i| clip(i, 120))),
            "place" if node.place.is_empty() => node.place = clip(&tidy(&value), 300),
            _ => {}
        }
    }
    node.items.truncate(6);
    if node.text.is_empty() {
        node.text = p.summary.clone();
    }
    // Ziellose Entscheidungen bekommen die noch freien Wege, überzählige fallen weg
    let mut free: Vec<usize> = p.next.iter().copied().filter(|k| node.choices.iter().all(|c| c.to != *k)).collect();
    node.choices.retain_mut(|c| {
        if c.to == 0 && !free.is_empty() {
            c.to = free.remove(0);
        }
        c.to != 0 && !c.text.is_empty()
    });
    for &to in &p.next {
        let covered = node.choices.iter().any(|c| c.to == to || c.check.as_ref().is_some_and(|k| k.fail == Some(to)));
        if !covered {
            node.choices.push(ChoiceDraft { text: format!("Weiter: {}", plan[to - 1].title), to, check: None });
        }
    }
    node
}

/// Schreibt das ganze Abenteuer. `ask(nachrichten, max_tokens)` ruft das Modell;
/// `progress(schritt, von, was)` gibt `false` zurück, um abzubrechen.
pub fn write_adventure(
    req: &AdventureRequest,
    mut ask: impl FnMut(Vec<Message>, u32) -> Result<String, String>,
    mut progress: impl FnMut(usize, usize, &str) -> bool,
) -> Result<Adventure, String> {
    let aborted = || "Abgebrochen.".to_string();
    let n = count(req);
    if !progress(0, n, "Plan") {
        return Err(aborted());
    }
    let mut outline = (String::new(), Vec::new());
    for _ in 0..2 {
        outline = parse_outline(&ask(outline_messages(req), 100 + n as u32 * 90)?, n);
        if outline.1.len() >= 2 || !progress(0, n, "Plan (neuer Versuch)") {
            break;
        }
    }
    let (title, plan) = outline;
    if plan.len() < 2 {
        return Err("Das Modell hat keinen brauchbaren Plan geliefert. Bitte erneut versuchen.".into());
    }
    let title = if title.is_empty() { plan[0].title.clone() } else { title };
    let mut known: Vec<String> = Vec::new();
    let mut nodes = Vec::new();
    for at in 0..plan.len() {
        if !progress(at + 1, plan.len(), &plan[at].title) {
            return Err(aborted());
        }
        let prompt = node_messages(req, &title, &plan, at, &known);
        let mut answer = ask(prompt.clone(), 550)?;
        if !answer.to_uppercase().contains("TEXT") {
            answer = ask(prompt, 550)?;
        }
        let mut node = parse_node(req, &answer, &plan, at);
        node.npcs.retain(|p| {
            let new = known.iter().all(|k| norm(k) != norm(&p.name));
            if new {
                known.push(p.name.clone());
            }
            new
        });
        nodes.push(node);
    }
    Ok(Adventure { title, nodes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> AdventureRequest {
        let skills = vec![("Stärke".into(), "1d20+@kraft".into())];
        AdventureRequest { topic: "Turm".into(), nodes: 4, context: String::new(), skills }
    }

    const PLAN: &str = "Klar!\n**TITEL:** Der Turm\n1 | scene | Ankunft | Alle kommen an. | weiter: 2, 3, 9\n\
        KNOTEN 2: Wache | kampf | Ein Kampf. | -> 1\n3. Keller | Geheimnis | Dunkel.\n4 | end | Gipfel | Sieg.";

    #[test]
    fn repairs_the_plan() {
        let (title, plan) = parse_outline(PLAN, 8);
        assert_eq!(title, "Der Turm");
        let got: Vec<_> = plan.iter().map(|p| (p.title.as_str(), p.kind, p.next.clone())).collect();
        assert_eq!(
            got,
            [("Ankunft", "scene", vec![2, 3]), ("Wache", "fight", vec![1]), ("Keller", "secret", vec![4]), ("Gipfel", "end", vec![])]
        );
        // unerreichbare Knoten und fehlendes Ende
        let (_, plan) = parse_outline("1 | A | a | 2\n2 | B | b | 1\n3 | C | c", 8);
        assert_eq!((plan[1].next.clone(), plan[2].kind), (vec![1, 3], "end"));
    }

    #[test]
    fn reads_a_node_and_fixes_targets() {
        let (_, plan) = parse_outline(PLAN, 8);
        let text = "TEXT: Vor euch steht der Turm.\nEr ist alt.\nGEHEIM: keine\n\
            ENTSCHEIDUNG: Tor aufbrechen -> 2 | Probe: staerke 14 | sonst: 3\nENTSCHEIDUNG: Herumschleichen -> 7\n\
            NPC: Alma | Bettlerin | schlau | kennt den Turm | Geld | w\nHANDOUT: Brief | Komm nicht.\nHelft mir.\nBEUTE: Seil, Fackel\nKARTE: Turmtor im Wald";
        let n = parse_node(&req(), text, &plan, 0);
        assert_eq!(n.text, "Vor euch steht der Turm. Er ist alt.");
        assert_eq!((n.gm.as_str(), n.npcs[0].name.as_str(), n.place.as_str()), ("", "Alma", "Turmtor im Wald"));
        assert_eq!(n.handouts, [HandoutDraft { title: "Brief".into(), text: "Komm nicht. Helft mir.".into() }]);
        assert_eq!(n.items, ["Seil", "Fackel"]);
        let check = CheckDraft { skill: "Stärke".into(), formula: "1d20+@kraft".into(), dc: 14, fail: Some(3) };
        assert_eq!(n.choices[0], ChoiceDraft { text: "Tor aufbrechen".into(), to: 2, check: Some(check) });
        assert_eq!((n.choices[1].text.as_str(), n.choices[1].to), ("Herumschleichen", 3));
        // ohne brauchbare Antwort: Kurzfassung und Weiter-Wege
        let n = parse_node(&req(), "", &plan, 0);
        assert_eq!(n.text, "Alle kommen an.");
        assert_eq!(n.choices.iter().map(|c| c.to).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn writes_step_by_step() {
        let mut asked = 0;
        let a = write_adventure(
            &req(),
            |m, _| {
                asked += 1;
                Ok(if asked == 1 {
                    PLAN.into()
                } else {
                    assert!(m[1].content.contains("Jetzt Szene"));
                    "TEXT: Los.\nNPC: Alma | alt | nett".into()
                })
            },
            |_, _, _| true,
        )
        .unwrap();
        assert_eq!((a.title.as_str(), a.nodes.len(), asked), ("Der Turm", 4, 5));
        assert_eq!(a.nodes.iter().map(|n| n.npcs.len()).sum::<usize>(), 1);
        assert!(a.nodes[3].choices.is_empty());
        assert!(write_adventure(&req(), |_, _| Ok("nein".into()), |_, _, _| true).is_err());
        assert!(write_adventure(&req(), |_, _| Err("aus".into()), |_, _, _| true).is_err());
    }
}
