//! Aus tests/unit/ai.test.mjs übernommen

use super::*;

/// Kleines Protokoll, das so füllt wie die Aktionen der Web-Version
#[derive(Default)]
struct Log(Vec<LogEntry>);

impl Log {
    fn push(&mut self, entry: LogEntry) -> u64 {
        let n = self.0.len() as u64 + 1;
        self.0.push(LogEntry { n, ..entry });
        n
    }
    fn chat(&mut self, from: &str, text: &str, to: Option<&str>) -> u64 {
        let name = if from == "p1" { "Ada" } else { "Ben" };
        let to = to.map(|p| vec![p.to_string()]);
        self.push(LogEntry { from: from.into(), name: name.into(), text: text.into(), to, ..LogEntry::default() })
    }
    /// npc.say
    fn say(&mut self, from: &str, text: &str, private: bool) -> u64 {
        let n = self.chat(from, text, private.then_some(from));
        self.0.last_mut().unwrap().to_npc = Some("w".into());
        n
    }
    /// npc.reply
    fn reply(&mut self, text: &str, to: Option<&str>) {
        self.chat("gm", text, to);
        let e = self.0.last_mut().unwrap();
        e.name = "Wirtin".into();
        e.as_npc = Some("w".into());
    }
}

fn wirtin() -> Npc {
    Npc {
        id: "w".into(),
        name: "Wirtin".into(),
        desc: "Schürze".into(),
        persona: "MARKE-persona".into(),
        knows: "MARKE-wissen".into(),
        goal: "MARKE-ziel".into(),
        memory: "MARKE-gedaechtnis".into(),
    }
}

fn borin() -> Vec<Hero> {
    vec![Hero { name: "Borin".into(), owners: vec!["p1".into()], in_scene: false }]
}

fn public() -> PublicContext {
    PublicContext {
        scene: Some(PublicScene { name: "Schenke".into(), tint: "night".into(), weather: "rain".into() }),
        heroes: vec!["Borin".into()],
        card: Some(("Markt".into(), "Es ist laut.".into())),
    }
}

fn all(m: &[Message]) -> String {
    m.iter().map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn npc_prompt_only_ai_fields_and_public() {
    let mut log = Log::default();
    log.chat("p1", "GEHEIM-gefluester", Some("p2"));
    log.say("p2", "GEHEIM-privat von Ben", true);
    log.say("p1", "Ein Bier, bitte.", false);
    let ask = |from, private| {
        let opts = TalkOptions { from, private, ..TalkOptions::default() };
        all(&npc_messages(&wirtin(), &public(), &borin(), &log.0, opts))
    };
    let text = ask("p1", false);
    for m in ["persona", "wissen", "ziel", "gedaechtnis"] {
        assert!(text.contains(&format!("MARKE-{m}")), "{m}");
    }
    assert!(text.contains("Borin: Ein Bier") && text.contains("Es ist laut."));
    assert!(text.contains("Ort: Schenke, in der Nacht, es regnet."));
    assert!(!text.contains("GEHEIM"), "{text}");
    assert!(ask("p2", true).contains("GEHEIM-privat"));
}

#[test]
fn npc_prompt_fits_small_windows_and_ends_with_the_open_question() {
    let mut log = Log::default();
    let mut first = 0;
    for i in 0..40 {
        let n = log.say("p1", &format!("Frage {i} {}", "x ".repeat(300)), false);
        if i == 0 {
            first = n;
        }
        log.reply(&format!("Antwort {i}"), None);
    }
    let npc = Npc { knows: "wort ".repeat(5000), ..wirtin() };
    let pending = [first];
    let opts = TalkOptions { pending: &pending, ..TalkOptions::default() };
    let m = npc_messages(&npc, &public(), &borin(), &log.0, opts);
    assert!(m.iter().map(|m| len(&m.content)).sum::<usize>() < 9000);
    assert_eq!((m[0].role, m[1].role), (Role::System, Role::User));
    assert!(m.last().unwrap().content.contains("Frage 0"));
    assert!(m.windows(2).all(|w| w[0].role != w[1].role));
}

#[test]
fn open_talks_keep_private_and_public_apart() {
    let mut log = Log::default();
    log.say("p1", "laut", false);
    log.say("p2", "leise", true);
    let keys = |log: &Log| open_talks(&log.0, &HashMap::new()).into_iter().map(|t| t.key).collect::<Vec<_>>();
    assert_eq!(keys(&log), ["w|", "w|p2"]);
    log.reply("Ja?", Some("p2"));
    assert_eq!(keys(&log), ["w|"]);
    log.reply("Ja!", None);
    assert!(keys(&log).is_empty());
}

#[test]
fn log_without_whispers_in_chunks() {
    let mut log = Log::default();
    log.chat("p1", "offen", None);
    log.chat("p1", "GEHEIM", Some("p2"));
    let (lines, until) = log_lines(&log.0, 0, &borin(), |_| None);
    assert_eq!((lines, until), (vec!["Ada: offen".to_string()], 2));
    assert!(log_lines(&log.0, until, &borin(), |_| None).0.is_empty());

    log.say("p1", "Bier!", false);
    let roll = Roll { label: "Stärke".into(), total: 12, ok: Some(false) };
    log.push(LogEntry { kind: LogKind::Roll, name: "Ada".into(), roll: Some(roll), ..LogEntry::default() });
    let (lines, _) = log_lines(&log.0, until, &borin(), |_| Some("Wirtin"));
    assert_eq!(lines, ["Borin zu Wirtin: Bier!", "Ada würfelt Stärke: 12 (misslungen)"]);

    let chunks = chunk_lines(&vec!["a".repeat(100); 10], 350);
    assert_eq!(chunks.concat().len(), 10);
    assert!(chunks.iter().all(|c| c.join("\n").len() <= 350));
}

#[test]
fn cleans_replies() {
    assert_eq!(clean_reply("<think>hm</think>**Wirtin:** „Setz dich.“", "Wirtin", &[]), "Setz dich.");
    assert_eq!(clean_reply("Na gut.\nAda: danke", "Wirtin", &["Ada"]), "Na gut.");
    assert_eq!(clean_reply("Komm nur herein. Und dann", "W", &[]), "Komm nur herein.");
    assert_eq!(clean_reply("GEDANKE: er will helfen\nREDE: *nickt* Zum Brunnen. (leise) Schnell!", "Alte Marta", &[]), "Zum Brunnen. Schnell!");
    assert_eq!(clean_reply("Alte: Ja.\nSpielleitung: Und dann?", "Alte Marta", &["Theron"]), "Ja.");
    assert_eq!(spoken_text("*lacht* Ha! (leise) Komm 🍺 ."), "Ha! Komm.");
    assert_eq!(clean_memory("Neues Gedächtnis: - Bier"), "- Bier");
    assert_eq!(clip("eins zwei drei vier", 12), "eins zwei…");
}

#[test]
fn json_from_model_replies() {
    let raw = "```json\n{\"figuren\":[{\"name\":\"Alda\",\"Persönlichkeit\":\"sagt \"na\" oft\",\n\"beschreibung\":\"klein\nund rund\",\"geschlecht\":\"w\",},\n{\"name\":\"Bert\",\"persoenlichkeit\":[\"still\",\"treu\"]},\n{\"name\":\"Cora\",\"persoenl";
    let list = parse_ensemble(raw, 8);
    assert_eq!(list.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Alda", "Bert"]);
    assert_eq!(list[0].persona, "sagt \"na\" oft");
    assert_eq!(list[0].gender, "f");
    assert_eq!(list[1].persona, "still, treu");
    assert!(parse_ensemble("Leider nein.", 8).is_empty());
    let story = parse_story(
        r#"Hier: {"szenen":[{"titel":"Tor","art":"quatsch","text":"Zu.","optionen":["klopfen",{"text":"warten"}]}]} fertig"#,
        8,
    );
    let choices = vec!["klopfen".to_string(), "warten".to_string()];
    let want = StoryDraft { title: "Tor".into(), text: "Zu.".into(), kind: "scene", gm: String::new(), choices };
    assert_eq!(story, [want]);
}
