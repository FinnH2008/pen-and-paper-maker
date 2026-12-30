//! Gegenstände in Spielerhand (geben, ablegen, benutzen), Vorschläge und eigene Zeichnungen auf der Karte.
//! Untermodul von `actions`; alles von Spielern gilt als feindlich.
use super::*;

/// offene Vorschläge je Person
const MAX_OPEN: usize = 20;
const MAX_PROPOSALS: usize = 200;
const MAX_BAGS: usize = 100;
/// Zeichnungen eines Spielers je Szene
const MAX_SKETCHES: usize = 30;

/// Liegen beide auf einem Stapel?
pub(super) fn same_item(a: &Item, b: &Item) -> bool {
    a.name == b.name && a.art == b.art && a.text == b.text && a.cat == b.cat && a.roll == b.roll && a.props == b.props
}

/// Eigenschaften aus Netzdaten: nur bekannte Werte in engen Grenzen.
fn props_input(v: Option<&Value>) -> R<Option<ItemProps>> {
    let Some(v) = present(v) else { return Ok(None) };
    let mut p = crate::migrate::fix_props(&Value::Object(object(Some(v))?.clone()));
    for e in &mut p.effects {
        e.z = one_line(&e.z, 40);
    }
    p.effects.retain(|e| !e.z.is_empty() && e.w != 0);
    Ok(Some(p))
}

/// Ein neuer Gegenstand mit Eigenschaften (für Vorschläge).
fn new_item(v: &Value) -> R<Item> {
    let id = uid("i", 10);
    let mut item: Item = serde_json::from_value(item_input(&id, Some(v), None)?).map_err(|_| "Die Angaben sind unvollständig.".to_string())?;
    item.name = item.name.trim().to_string();
    if item.name.is_empty() {
        return fail("Der Gegenstand braucht einen Namen.");
    }
    if item.art.starts_with("url:") {
        return fail("Bitte ein hochgeladenes Bild oder ein Symbol nehmen.");
    }
    item.qty = item.qty.clamp(1.0, 99.0).floor();
    item.cat = "item".into();
    item.n = 0.0;
    item.props = props_input(v.get("props"))?;
    Ok(item)
}

/// Legt `item` in den Bogen; Gleiches wird gestapelt.
pub fn put(ch: &mut Char, item: Item) -> R<()> {
    if let Some(i) = ch.items.values_mut().find(|i| same_item(i, &item)) {
        i.qty = (i.qty + item.qty).min(BIG);
        return Ok(());
    }
    if ch.items.len() >= MAX_ITEMS {
        return fail("Das Inventar ist voll.");
    }
    let key = if ch.items.contains_key(&item.id) || !safe_key(&item.id) { uid("i", 10) } else { item.id.clone() };
    ch.items.insert(key.clone(), Item { id: key, ..item });
    Ok(())
}

/// Nimmt `qty` (ohne Angabe: alles) von einem Eintrag weg und gibt das Genommene zurück.
pub fn take(ch: &mut Char, item: &str, qty: Option<f64>) -> R<Item> {
    let Some(found) = ch.items.get(item).cloned() else { return fail("Diesen Gegenstand gibt es nicht mehr.") };
    let want = match qty {
        Some(q) => finite(q)?,
        None => found.qty,
    };
    if want <= 0.0 && found.qty > 0.0 {
        return fail("Die Menge muss größer als null sein.");
    }
    let amount = want.min(found.qty);
    if amount < found.qty {
        if let Some(i) = ch.items.get_mut(item) {
            i.qty -= amount;
        }
    } else {
        ch.items.shift_remove(item);
    }
    Ok(Item { qty: amount, ..found })
}

fn counted(i: &Item) -> String {
    if i.qty == 1.0 {
        i.name.clone()
    } else {
        format!("{}× {}", fmt_num(i.qty), i.name)
    }
}

fn say(s: &mut Campaign, c: &Ctx, text: String, to: Option<&str>) {
    let to = to.map(|p| Flags::from([(p.to_string(), true)]));
    add_log(s, LogEntry { kind: "sys".into(), text, to, ..LogEntry::default() }, c.env.now);
}

pub(super) fn submit(s: &mut Campaign, c: &mut Ctx, cid: &str, item: &Value, note: &str) -> R<()> {
    if c.gm() {
        return fail("Die Spielleitung braucht keine Genehmigung.");
    }
    c.my_char(s, cid)?;
    let from = c.from();
    if s.proposals.values().filter(|p| p.from == from && p.status == "open").count() >= MAX_OPEN {
        return fail("Es warten schon viele Vorschläge von dir.");
    }
    let item = new_item(item)?;
    // was nicht mehr hineinpasst, braucht gar nicht erst beantragt zu werden
    if let Some(had) = s.chars.get(cid) {
        let mut then = had.clone();
        put(&mut then, item.clone())?;
        crate::carry::check(s, cid, had, &then)?;
    }
    while s.proposals.len() >= MAX_PROPOSALS {
        // Entschiedenes zuerst vergessen
        let Some(old) = s.proposals.values().filter(|p| p.status != "open").min_by(|a, b| a.n.total_cmp(&b.n)).map(|p| p.id.clone()) else {
            return fail("Die Spielleitung hat schon sehr viele Vorschläge vor sich.");
        };
        s.proposals.shift_remove(&old);
    }
    let n = s.proposals.values().map(|p| p.n).fold(0.0, f64::max) + 1.0;
    let id = uid("v", 10);
    c.result = Some(id.clone().into());
    let p = Proposal { id: id.clone(), from, char: cid.into(), item, note: cut(note.trim(), 600), status: "open".into(), comment: String::new(), original: None, n };
    s.proposals.insert(id, p);
    Ok(())
}

pub(super) fn withdraw(s: &mut Campaign, c: &mut Ctx, id: &str) -> R<()> {
    if !s.proposals.get(id).is_some_and(|p| c.gm() || p.from == c.actor.key()) {
        return fail("Diesen Vorschlag gibt es nicht.");
    }
    s.proposals.shift_remove(id);
    Ok(())
}

pub(super) fn decide(s: &mut Campaign, c: &mut Ctx, id: &str, verdict: &str, item: Option<&Value>, comment: &str) -> R<()> {
    let Some(mut p) = s.proposals.get(id).cloned() else { return fail("Diesen Vorschlag gibt es nicht.") };
    if p.status != "open" {
        return fail("Über diesen Vorschlag wurde schon entschieden.");
    }
    let changed = match verdict {
        "ok" | "no" => false,
        "changed" => true,
        _ => return fail("Unbekannte Entscheidung."),
    };
    p.comment = cut(comment.trim(), 600);
    p.status = verdict.into();
    if changed {
        let next = new_item(item.ok_or("Die geänderte Fassung fehlt.")?)?;
        p.original = Some(std::mem::replace(&mut p.item, next));
    }
    if verdict != "no" {
        let Some(mut ch) = s.chars.get(&p.char).cloned() else { return fail("Diese Figur gibt es nicht mehr.") };
        put(&mut ch, p.item.clone())?;
        s.chars.insert(p.char.clone(), ch);
        // die Spielleitung darf über die Grenze, die Figur ist dann überladen
        if crate::carry::overloaded(s, &p.char) {
            let name = s.chars.get(&p.char).map(|c| c.name.clone()).unwrap_or_default();
            say(s, c, format!("{name} ist jetzt überladen."), None);
        }
    }
    let how = match verdict {
        "ok" => "genehmigt",
        "changed" => "geändert genehmigt",
        _ => "abgelehnt",
    };
    let note = if p.comment.is_empty() { String::new() } else { format!(" – „{}“", p.comment) };
    say(s, c, format!("Vorschlag „{}“ {how}{note}", p.item.name), Some(&p.from));
    s.proposals.insert(id.to_string(), p);
    Ok(())
}

/// Steht eine Figur von `a` in Reichweite einer Figur von `b` (aktive Szene)?
fn near(s: &Campaign, a: &str, b: &str) -> bool {
    let Some(sc) = s.scenes.get(&s.scene) else { return false };
    let of = |id: &str| sc.tokens.values().filter(|t| t.char == id && !t.hidden).map(|t| (t.x, t.y, (t.size.max(1.0) - 1.0) / 2.0)).collect::<Vec<_>>();
    let theirs = of(b);
    of(a).iter().any(|p| theirs.iter().any(|q| hypot(p.0 - q.0, p.1 - q.1) <= DOOR_REACH + p.2 + q.2 + 1e-9))
}

/// Sind die beiden beieinander? Auf der Karte heißt das benachbart; außerhalb des Kampfes auch dann,
/// wenn keine von beiden auf der Karte steht (es wird nur erzählt).
pub fn together(s: &Campaign, a: &str, b: &str) -> bool {
    let placed = |id: &str| s.scenes.get(&s.scene).is_some_and(|sc| sc.tokens.values().any(|t| t.char == id && !t.hidden));
    near(s, a, b) || (!s.combat.on && !placed(a) && !placed(b))
}

/// Im Kampf kostet Hantieren mit Gegenständen eine Aktion im eigenen Zug. Liefert die Kennung des
/// Zugs, in dem bezahlt wurde (leer = es kostete nichts).
pub fn spend_action(s: &mut Campaign, cid: &str) -> R<String> {
    if !s.combat.on {
        return Ok(String::new());
    }
    let turn = s.combat.turn.clone();
    let Some(e) = s.combat.list.values_mut().find(|e| e.char == cid) else { return Ok(String::new()) };
    if e.id != turn {
        return fail("Im Kampf geht das nur, wenn du am Zug bist.");
    }
    if e.actions == 0 {
        return fail("Dafür hast du in diesem Zug keine Aktion mehr.");
    }
    e.actions -= 1;
    Ok(format!("{turn}/{}", s.combat.round))
}

/// Gibt die bezahlte Aktion zurück, solange derselbe Zug noch läuft.
pub fn refund_action(s: &mut Campaign, cid: &str, paid: &str) {
    if paid.is_empty() || paid != format!("{}/{}", s.combat.turn, s.combat.round) {
        return;
    }
    let turn = s.combat.turn.clone();
    if let Some(e) = s.combat.list.values_mut().find(|e| e.id == turn && e.char == cid) {
        e.actions = (e.actions + 1).min(3);
    }
}

pub(super) fn give(s: &mut Campaign, c: &mut Ctx, from: &str, to: &str, item: &str, qty: Option<f64>) -> R<()> {
    let mut giver = c.my_char(s, from)?.clone();
    if from == to {
        return fail("Das ist dieselbe Figur.");
    }
    let mut taker = char_by(s, to)?.clone();
    if !c.gm() {
        if !together(s, from, to) {
            return fail("Ihr steht zu weit auseinander.");
        }
        if giver.items.get(item).is_some_and(|i| i.cat == "skill") {
            return fail("Angriffe und Zauber lassen sich nicht weitergeben.");
        }
    }
    let moved = take(&mut giver, item, qty)?;
    let text = format!("{} gibt {} an {}.", giver.name, counted(&moved), taker.name);
    let had = taker.clone();
    put(&mut taker, moved)?;
    if !c.gm() {
        crate::carry::check(s, to, &had, &taker)?;
        spend_action(s, from)?;
    }
    s.chars.insert(from.to_string(), giver);
    s.chars.insert(to.to_string(), taker);
    say(s, c, text, None);
    Ok(())
}

pub(super) fn drop_item(s: &mut Campaign, c: &mut Ctx, scene: &str, cid: &str, item: &str, qty: Option<f64>) -> R<()> {
    let mut ch = c.my_char(s, cid)?.clone();
    let sc = c.scene_for(s, scene)?;
    let Some(t) = sc.tokens.values().find(|t| t.char == cid) else { return fail("Die Figur steht nicht auf der Karte.") };
    let (x, y) = ((t.x + 0.3).min(sc.w as f64 - 0.3), (t.y + 0.3).min(sc.h as f64 - 0.3));
    let bag = sc.tokens.values().find(|b| b.extra.contains_key("bag") && b.loot.is_some() && hypot(b.x - x, b.y - y) < 0.4).map(|b| b.id.clone());
    if bag.is_none() && sc.tokens.values().filter(|b| b.extra.contains_key("bag")).count() >= MAX_BAGS {
        return fail("Hier liegt schon genug herum.");
    }
    let moved = take(&mut ch, item, qty)?;
    let text = format!("{} legt {} ab.", ch.name, counted(&moved));
    let sc = scene_mut(s, scene)?;
    let id = bag.unwrap_or_else(|| {
        let mut b = Token { layer: "prop".into(), name: "Beutel".into(), art: "gi:knapsack".into(), color: "#b08d57".into(), x, y, size: 0.6, loot: Some(Loot { state: "open".into(), items: Coll::new() }), ..Token::new() };
        b.extra.insert("bag".into(), true.into());
        let id = b.id.clone();
        sc.tokens.insert(id.clone(), b);
        id
    });
    let Some(loot) = sc.tokens.get_mut(&id).and_then(|t| t.loot.as_mut()) else { return fail("Hier lässt sich nichts ablegen.") };
    if let Some(i) = loot.items.values_mut().find(|i| same_item(i, &moved)) {
        i.qty = (i.qty + moved.qty).min(BIG);
    } else {
        if loot.items.len() >= MAX_LOOT {
            return fail("Der Beutel ist voll.");
        }
        let key = if loot.items.contains_key(&moved.id) || !safe_key(&moved.id) { uid("i", 10) } else { moved.id.clone() };
        loot.items.insert(key.clone(), Item { id: key, ..moved });
    }
    s.chars.insert(cid.to_string(), ch);
    say(s, c, text, None);
    Ok(())
}

pub(super) fn use_item(s: &mut Campaign, c: &mut Ctx, cid: &str, item: &str, on: Option<&str>) -> R<()> {
    let ch = c.my_char(s, cid)?.clone();
    let Some(it) = ch.items.get(item).cloned() else { return fail("Diesen Gegenstand gibt es nicht mehr.") };
    if it.qty < 1.0 {
        return fail("Davon ist nichts mehr da.");
    }
    let mut label = format!("{} benutzt {}", ch.name, it.name);
    if let Some(on) = on.filter(|o| *o != cid) {
        let other = char_by(s, on)?;
        if !c.gm() {
            if other.kind != "pc" && !can_control(s, c.actor, on) {
                return fail("Das geht nur bei Heldinnen und Helden.");
            }
            if !together(s, cid, on) {
                return fail("Ihr steht zu weit auseinander.");
            }
        }
        label = format!("{label} bei {}", other.name);
    }
    let who = c.speaker(s, Some(cid))?;
    if it.roll.trim().is_empty() {
        say(s, c, format!("{label}."), None);
    } else {
        let mut res = {
            let mut values = resolver(s, cid);
            dice::roll(&it.roll, &mut |n| values.get(n), &mut *c.env.rng).map_err(|e| e.0)?
        };
        if !res.total.is_finite() {
            return fail("Bei dieser Formel kommt keine Zahl heraus.");
        }
        res.label = Some(label.clone());
        let hidden = c.gm() && s.settings.gm_rolls_hidden;
        c.result = serde_json::to_value(&res).ok();
        c.log_roll(s, who, &label, res, hidden);
    }
    // Angriffe und Zauber zählt das Kampfsystem; Dinge kosten hier ihre Aktion
    if !c.gm() && it.cat != "skill" {
        spend_action(s, cid)?;
    }
    // Tränke sind danach verbraucht
    if it.props.as_ref().is_some_and(|p| p.kind == "trank" || p.once) {
        if let Some(ch) = s.chars.get_mut(cid) {
            take(ch, item, Some(1.0))?;
        }
    }
    Ok(())
}

pub(super) fn sketch_place(s: &mut Campaign, c: &mut Ctx, scene: &str, art: &str, at: (f64, f64), size: Option<f64>, name: &str) -> R<()> {
    let sc = c.scene_for(s, scene)?;
    if !c.gm() && !s.settings.draw {
        return fail("Zeichnen ist gerade ausgeschaltet.");
    }
    if !art.starts_with("up:") || !is_art(art) {
        return fail("Das ist keine eigene Zeichnung.");
    }
    let by = c.from();
    if !c.gm() && sc.tokens.values().filter(|t| t.extra.get("by").and_then(Value::as_str) == Some(by.as_str())).count() >= MAX_SKETCHES {
        return fail("Du hast hier schon sehr viel abgelegt.");
    }
    let (min, max) = if c.gm() { (0.25, 20.0) } else { (0.5, 6.0) };
    let size = number(size.unwrap_or(2.0), min, max)?;
    let (x, y) = (number(at.0, 0.0, sc.w as f64)?, number(at.1, 0.0, sc.h as f64)?);
    let name = one_line(name, 80);
    let mut t = Token { layer: "prop".into(), name: if name.is_empty() { "Zeichnung".into() } else { name }, art: art.into(), x, y, size, ..Token::new() };
    t.extra.insert("by".into(), by.into());
    c.result = Some(t.id.clone().into());
    scene_mut(s, scene)?.tokens.insert(t.id.clone(), t);
    Ok(())
}

pub(super) fn sketch_del(s: &mut Campaign, c: &mut Ctx, scene: &str, id: &str) -> R<()> {
    let sc = c.scene_for(s, scene)?;
    let by = sc.tokens.get(id).and_then(|t| t.extra.get("by")).and_then(Value::as_str);
    if by.is_none() || (!c.gm() && by != Some(c.actor.key())) {
        return fail("Du kannst nur deine eigenen Zeichnungen wegnehmen.");
    }
    scene_mut(s, scene)?.tokens.shift_remove(id);
    Ok(())
}
