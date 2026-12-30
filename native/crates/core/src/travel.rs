//! `exit.use`: Figuren durch einen Ausgang auf die Zielkarte schicken. Untermodul von `actions`;
//! alles von Spielern gilt als feindlich.
use super::*;
use crate::world::{arrival, at_exit, distance_to, GATHER};

const MAX_MOVED: usize = 200;

pub(super) fn travel(s: &mut Campaign, c: &mut Ctx, exit: &str, tokens: Option<&[String]>) -> R {
    let gm = c.gm();
    let gone = "Diesen Weg gibt es nicht.";
    let Some(e) = s.world.exits.get(exit).cloned() else { return fail(gone) };
    if !gm && (e.hidden || e.from != s.scene) {
        return fail(gone);
    }
    if !gm && !e.open {
        return fail("Hier führt euch nur die Spielleitung hindurch.");
    }
    let from = scene_by(s, &e.from)?;
    let Some(to) = s.scenes.get(&e.to) else { return fail("Dieser Weg führt noch nirgendwohin.") };
    if e.to == e.from && tokens.is_none() && gm {
        return fail("Ziel und Start sind dieselbe Karte.");
    }
    let hero = |t: &Token| s.chars.get(&t.char).is_some_and(|c| c.kind == "pc");
    let ids: Vec<String> = if gm {
        match tokens {
            Some(list) if list.len() > MAX_MOVED => return fail("Die Liste ist zu lang."),
            Some(list) => list.iter().filter(|id| from.tokens.contains_key(*id)).cloned().collect(),
            None => from.tokens.values().filter(|t| hero(t)).map(|t| t.id.clone()).collect(),
        }
    } else {
        if s.combat.on {
            return fail("Nicht mitten im Kampf.");
        }
        if s.settings.locked {
            return fail("Die Spielleitung hat die Bewegung gerade gesperrt.");
        }
        let mine = |t: &Token| !t.hidden && !t.char.is_empty() && can_control(s, c.actor, &t.char);
        if !from.tokens.values().any(|t| mine(t) && at_exit(t, &e)) {
            return fail("Deine Figur muss direkt am Weg stehen.");
        }
        // Niemand, der gerade mitspielt, wird von weither mitgezogen oder zurückgelassen.
        let online = |t: &Token| s.chars.get(&t.char).is_some_and(|c| c.owners.iter().any(|(p, on)| *on && s.players.get(p).is_some_and(|p| p.online)));
        let heroes: Vec<&Token> = from.tokens.values().filter(|t| !t.hidden && hero(t)).collect();
        if let Some(t) = heroes.iter().find(|t| online(t) && !mine(t) && distance_to(t, &e) > GATHER) {
            return fail(&format!("Erst müssen alle beim Weg sein – {} fehlt noch.", t.name));
        }
        if heroes.iter().any(|t| t.locked && online(t)) {
            return fail("Jemand aus der Gruppe ist gerade festgesetzt.");
        }
        heroes.iter().map(|t| t.id.clone()).collect()
    };
    if ids.is_empty() {
        return fail("Hier ist niemand, der gehen könnte.");
    }
    // Wer der Gruppe folgt, kommt mit, sobald ein Held geht
    let mut ids = ids;
    if ids.iter().any(|id| from.tokens.get(id).is_some_and(hero)) {
        let follows = |t: &Token| s.chars.get(&t.char).is_some_and(|c| c.kind != "pc" && c.ai.as_ref().is_some_and(|a| a.follow));
        let more: Vec<String> = from.tokens.values().filter(|t| follows(t) && !ids.contains(&t.id)).map(|t| t.id.clone()).collect();
        ids.extend(more);
    }
    // Wer am Ziel schon steht (vom Generator aufgestellt), wird nicht verdoppelt.
    let chars: Vec<&str> = ids.iter().filter_map(|id| from.tokens.get(id)).map(|t| t.char.as_str()).filter(|c| s.chars.get(*c).is_some_and(|c| c.kind == "pc")).collect();
    let double = |t: &Token| chars.contains(&t.char.as_str()) && !(e.to == e.from && ids.contains(&t.id));
    let taken: std::collections::HashSet<(i64, i64)> =
        to.tokens.values().filter(|t| !double(t) && !ids.contains(&t.id) && t.layer != "prop").map(|t| (t.x.floor() as i64, t.y.floor() as i64)).collect();
    let spots = arrival(to, e.tx, e.ty, ids.len(), &taken);
    let doubles: Vec<String> = to.tokens.values().filter(|t| double(t)).map(|t| t.id.clone()).collect();
    let (name, target) = (e.name.clone(), to.name.clone());

    let sc = scene_mut(s, &e.from)?;
    let moved: Vec<Token> = ids.iter().filter_map(|id| sc.tokens.shift_remove(id)).collect();
    let sc = s.scenes.get_mut(&e.to).ok_or(gone)?;
    for id in doubles {
        sc.tokens.shift_remove(&id);
    }
    let mut names = Vec::new();
    for (mut t, (x, y)) in moved.into_iter().zip(spots) {
        if sc.tokens.contains_key(&t.id) {
            t.id = uid("t", 10);
        }
        (t.x, t.y) = (x, y);
        if s.chars.get(&t.char).is_some_and(|c| c.kind == "pc") {
            names.push(t.name.clone());
        }
        sc.tokens.insert(t.id.clone(), t);
    }
    if names.is_empty() {
        return Ok(());
    }
    s.world.visited.insert(e.from.clone(), true);
    s.world.visited.insert(e.to.clone(), true);
    // Ist kein Held mehr zurück, zieht der Blick der Gruppe mit.
    let left_behind = s.scenes.get(&e.from).is_some_and(|sc| sc.tokens.values().any(|t| s.chars.get(&t.char).is_some_and(|c| c.kind == "pc" && c.owners.values().any(|o| *o))));
    if e.from == s.scene && !left_behind {
        s.scene = e.to.clone();
        c.event("all", EventKind::Focus { x: e.tx, y: e.ty });
    }
    let way = if name.is_empty() { String::new() } else { format!(" ({name})") };
    let verb = if names.len() == 1 { "zieht" } else { "ziehen" };
    let text = format!("{} {verb} weiter nach {target}{way}.", names.join(", "));
    // Ziehen Einzelne unbemerkt voraus, erfährt es nur die Spielleitung.
    let hidden = gm && left_behind;
    add_log(s, LogEntry { kind: "sys".into(), from: if hidden { "gm".into() } else { String::new() }, text, hidden, ..LogEntry::default() }, c.env.now);
    Ok(())
}
