//! Echte Inferenz mit einer GGUF-Datei:
//! `PNPM_TEST_GGUF=/pfad/modell.gguf cargo test --release --test inference -- --ignored --nocapture`

use pnp_ai::chat::{Message, Role};
use pnp_ai::engine::{model_file, Engine, Request};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn msg(role: Role, content: &str) -> Message {
    Message { role, content: content.into() }
}
fn request(messages: Vec<Message>, max_tokens: u32, temperature: f32) -> Request {
    Request { messages, max_tokens, temperature, followup: false }
}

#[test]
#[ignore = "braucht PNPM_TEST_GGUF"]
fn talks() {
    let path = std::env::var("PNPM_TEST_GGUF").expect("PNPM_TEST_GGUF fehlt");
    let engine = Engine::default();
    assert!(engine.generate("x", request(vec![msg(Role::User, "Hi")], 5, 0.0), |_| {}).is_err());
    assert!(engine.load(model_file("/gibt/es/nicht.gguf".as_ref(), 2048)).is_err());

    let start = Instant::now();
    let info = engine.load(model_file(path.as_ref(), 2048)).unwrap();
    println!("geladen in {:?}: {info:?}", start.elapsed());
    assert_eq!(info.ctx, 2048);
    assert_eq!(engine.status(), (Some("test".into()), false));

    let system = msg(
        Role::System,
        "Du bist Grimmbart, ein mürrischer Zwergenwirt. Antworte auf Deutsch in höchstens drei Sätzen.",
    );
    let ask = vec![system.clone(), msg(Role::User, "Ich hätte gern ein Bier und Neuigkeiten über den Drachen.")];

    // Gestreamte Stücke ergeben den ganzen Text; ein zweiter Lauf mit Cache liefert dasselbe
    let run = |messages: Vec<Message>, max, temp| {
        let parts = Arc::new(Mutex::new(String::new()));
        let sink = parts.clone();
        let start = Instant::now();
        let text =
            engine.generate("a", request(messages, max, temp), move |t| sink.lock().unwrap().push_str(t)).unwrap();
        assert_eq!(parts.lock().unwrap().trim_end(), text);
        println!("[{:?}] {text}\n", start.elapsed());
        text
    };
    let first = run(ask.clone(), 120, 0.0);
    assert!(!first.is_empty() && !first.contains("<|") && !first.contains("|>"));
    assert_eq!(run(ask.clone(), 120, 0.0), first);
    let mut more = ask.clone();
    more.extend([msg(Role::Assistant, &first), msg(Role::User, "Und wo finde ich ihn?")]);
    run(more, 120, 1.0);

    // Ein anderes Gespräch dazwischen: Der gemeinsame Anfang (hier länger als das Fenster mancher Modelle) kommt
    // aus dem Speicher zurück, mit derselben Antwort wie frisch gerechnet
    let lore = "Du führst eine Taverne am Fluss. Draußen regnet es, drinnen riecht es nach Eintopf. ".repeat(40);
    let inn = |q: &str| vec![msg(Role::System, &format!("{lore}Antworte kurz auf Deutsch.")), msg(Role::User, q)];
    let smithy = vec![msg(Role::System, &lore.replace("Taverne", "Schmiede")), msg(Role::User, "Was schmiedest du?")];
    let timed = |m: Vec<Message>| {
        let start = Instant::now();
        (run(m, 20, 0.0), start.elapsed())
    };
    let (_, slow) = timed(inn("Was kochst du?"));
    timed(smithy);
    let (warm, fast) = timed(inn("Wie ist das Wetter?"));
    println!("neu {slow:?}, mit Zwischenstand {fast:?}");
    assert!(fast < slow / 2);
    engine.unload().unwrap();
    engine.load(model_file(path.as_ref(), 2048)).unwrap();
    assert_eq!(timed(inn("Wie ist das Wetter?")).0, warm);
    let a = inn("Was kochst du?");

    // Ein schon gestellter Abbruch-Schalter geht nicht verloren
    let halt = Arc::new(std::sync::atomic::AtomicBool::new(true));
    assert_eq!(engine.generate_with("c", request(a, 50, 0.0), halt, |_| {}).unwrap(), "");

    // Viel zu langer Verlauf wird gekürzt statt zu scheitern
    let mut long = vec![system];
    for i in 0..200 {
        long.push(msg(Role::User, &format!("Runde {i}: Wir gehen weiter durch den dunklen Wald und suchen Spuren.")));
        long.push(msg(Role::Assistant, "Der Wald knarrt, und ein Käuzchen ruft."));
    }
    long.push(msg(Role::User, "Fasse in einem Satz zusammen, was wir gerade tun."));
    assert!(!run(long, 60, 0.7).is_empty());

    // Abbruch und „eine Anfrage zur Zeit“
    let other = engine.clone();
    let story = ask.clone();
    let task = std::thread::spawn(move || other.generate("lang", request(story, 1000, 1.0), |_| {}));
    std::thread::sleep(Duration::from_millis(300));
    assert!(engine.status().1);
    assert!(engine.generate("b", request(ask, 5, 0.0), |_| {}).is_err());
    engine.stop("falsche-id");
    let start = Instant::now();
    engine.stop("lang");
    assert!(task.join().unwrap().is_ok());
    println!("abgebrochen nach {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(5));

    engine.unload().unwrap();
    assert_eq!(engine.status(), (None, false));
}
