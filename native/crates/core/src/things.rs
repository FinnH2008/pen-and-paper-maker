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

/// Meldung über Gegenstände mit „Zeigen“; `secret` erfährt nur die Spielleitung.
pub fn announce(s: &mut Campaign, text: String, show: Place, secret: bool, now: i64) {
    let to = secret.then(|| Flags::from([("gm".to_string(), true)]));
    add_log(s, LogEntry { kind: "sys".into(), text, to, show: Some(show), ..LogEntry::default() }, now);
}

/// Die Figur und, falls sie auf der aktiven Karte steht, ihre Stelle.
pub fn char_place(s: &Campaign, cid: &str) -> Place {
    let mut out = Place { char: cid.into(), ..Place::default() };
    if let Some(t) = s.scenes.get(&s.scene).and_then(|sc| sc.tokens.values().find(|t| t.char == cid)) {
        (out.scene, out.token, out.x, out.y) = (s.scene.clone(), t.id.clone(), t.x, t.y);
    }
    out
}

/// Dürfen alle von dieser Figur wissen?
pub fn open_char(s: &Campaign, cid: &str) -> bool {
    s.chars.get(cid).is_some_and(|c| c.kind == "pc" || c.shared || c.owners.values().any(|on| *on))
}

/// Sehen die Mitspieler diese Stelle der aktiven Karte?
pub fn open_spot(s: &Campaign, scene: &str, x: f64, y: f64) -> bool {
    let Some(sc) = s.scenes.get(scene).filter(|_| scene == s.scene) else { return false };
    let (x, y) = ((sc.w as i64 - 1).min(x.floor() as i64), (sc.h as i64 - 1).min(y.floor() as i64));
    sc.fog.mode == "off" || crate::vision::cell(&sc.fog.rows, x, y) == Some('1')
}

/// „Feld 5/7, bei Kai“ – Namen nur von Heldinnen und Helden, damit nichts verraten wird.
fn where_text(s: &Campaign, scene: &str, x: f64, y: f64) -> String {
    let field = format!("Feld {}/{}", x.floor() + 1.0, y.floor() + 1.0);
    let by = s.scenes.get(scene).and_then(|sc| {
        sc.tokens
            .values()
            .filter(|t| !t.hidden && hypot(t.x - x, t.y - y) <= DOOR_REACH)
            .filter_map(|t| Some((hypot(t.x - x, t.y - y), s.chars.get(&t.char).filter(|c| c.kind == "pc")?)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    });
    match by {
        Some((_, ch)) => format!("{field}, bei {}", ch.name),
        None => field,
    }
}

/// Legt `item` auf die Karte: zu dem, was an derselben Stelle schon liegt, oder als neuen Gegenstand.
pub fn lay(sc: &mut Scene, item: Item, x: f64, y: f64) -> R<String> {
    let there = sc.tokens.values().find(|b| b.extra.contains_key("bag") && b.loot.is_some() && hypot(b.x - x, b.y - y) < 0.4).map(|b| b.id.clone());
    let id = match there {
        Some(id) => id,
        None => {
            if sc.tokens.values().filter(|b| b.extra.contains_key("bag")).count() >= MAX_BAGS {
                return fail("Hier liegt schon genug herum.");
            }
            let art = if item.art.starts_with("gi:") || item.art.starts_with("up:") { item.art.clone() } else { "gi:knapsack".into() };
            let mut b = Token { layer: "prop".into(), name: item.name.clone(), art, color: "#e8c874".into(), x, y, size: 0.6, loot: Some(Loot { state: "open".into(), items: Coll::new() }), ..Token::new() };
            b.extra.insert("bag".into(), true.into());
            let id = b.id.clone();
            sc.tokens.insert(id.clone(), b);
            id
        }
    };
    let Some(t) = sc.tokens.get_mut(&id) else { return fail("Hier lässt sich nichts ablegen.") };
    let Some(loot) = t.loot.as_mut() else { return fail("Hier lässt sich nichts ablegen.") };
    stack(loot, item)?;
    // Verschiedenes zusammen ist ein Beutel
    if loot.items.len() > 1 {
        (t.name, t.art) = ("Beutel".into(), "gi:knapsack".into());
    }
    Ok(id)
}

fn stack(loot: &mut Loot, item: Item) -> R<()> {
    if let Some(i) = loot.items.values_mut().find(|i| same_item(i, &item)) {
        i.qty = (i.qty + item.qty).min(BIG);
    } else {
        if loot.items.len() >= MAX_LOOT {
            return fail("Da passt nichts mehr hinein.");
        }
        let key = if loot.items.contains_key(&item.id) || !safe_key(&item.id) { uid("i", 10) } else { item.id.clone() };
        loot.items.insert(key.clone(), Item { id: key, ..item });
    }
    Ok(())
}

/// Ins Angebot eines Händlers; false, wenn die Figur keinen Laden hat.
fn to_shop(s: &mut Campaign, cid: &str, item: &Item) -> R<bool> {
    let mut shops = crate::shop::list(s);
    let Some(shop) = shops.get_mut(cid) else { return Ok(false) };
    if let Some(i) = shop.stock.values_mut().find(|i| same_item(i, item)) {
        i.qty = (i.qty + item.qty).min(BIG);
    } else {
        if shop.stock.len() >= MAX_LOOT {
            return fail("Der Laden ist voll.");
        }
        let key = uid("i", 10);
        shop.stock.insert(key.clone(), Item { id: key, ..item.clone() });
    }
    crate::shop::save(s, &shops);
    Ok(true)
}

/// Darf ein Mitspieler mit seiner Figur `cid` an diese Stelle langen?
fn within_reach(sc: &Scene, cid: &str, x: f64, y: f64) -> R<()> {
    let near = sc.tokens.values().filter(|t| t.char == cid && !t.hidden).any(|t| {
        hypot(t.x - x, t.y - y) <= DOOR_REACH + (t.size.max(1.0) - 1.0) / 2.0 + 1e-9 && crate::vision::can_walk(sc, (t.x, t.y), (x, y))
    });
    if near {
        Ok(())
    } else {
        fail("So weit reicht deine Figur nicht.")
    }
}

fn on_map(sc: &Scene, x: f64, y: f64) -> R<(f64, f64)> {
    let (x, y) = (finite(x)?, finite(y)?);
    if x < 0.0 || y < 0.0 || x >= sc.w as f64 || y >= sc.h as f64 {
        return fail("Das liegt neben der Karte.");
    }
    Ok((x, y))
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
    let name = s.chars.get(&p.char).map(|c| c.name.clone()).unwrap_or_default();
    let got = if verdict == "no" { String::new() } else { format!(" – {name} bekommt {}", counted(&p.item)) };
    let show = (verdict != "no").then(|| char_place(s, &p.char));
    let to = Some(Flags::from([(p.from.clone(), true)]));
    add_log(s, LogEntry { kind: "sys".into(), text: format!("Vorschlag „{}“ {how}{got}{note}", p.item.name), to, show, ..LogEntry::default() }, c.env.now);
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
    let secret = c.gm() && !open_char(s, from) && !open_char(s, to);
    let mut next = s.clone();
    let text = if to_shop(&mut next, to, &moved)? {
        format!("{} gibt {} an {} – liegt jetzt im Laden.", giver.name, counted(&moved), taker.name)
    } else {
        let had = taker.clone();
        let text = format!("{} gibt {} an {}.", giver.name, counted(&moved), taker.name);
        put(&mut taker, moved)?;
        if !c.gm() {
            crate::carry::check(&next, to, &had, &taker)?;
        }
        next.chars.insert(to.to_string(), taker);
        text
    };
    if !c.gm() {
        spend_action(&mut next, from)?;
    }
    next.chars.insert(from.to_string(), giver);
    *s = next;
    let show = char_place(s, to);
    announce(s, text, show, secret, c.env.now);
    Ok(())
}

pub(super) fn drop_item(s: &mut Campaign, c: &mut Ctx, scene: &str, cid: &str, item: &str, qty: Option<f64>, at: Option<(f64, f64)>) -> R<()> {
    let mut ch = c.my_char(s, cid)?.clone();
    let sc = c.scene_for(s, scene)?;
    let (x, y) = match at {
        Some((x, y)) => {
            let (x, y) = on_map(sc, x, y)?;
            if !c.gm() {
                within_reach(sc, cid, x, y)?;
            }
            (x, y)
        }
        None => {
            let Some(t) = sc.tokens.values().find(|t| t.char == cid) else { return fail("Die Figur steht nicht auf der Karte.") };
            ((t.x + 0.3).min(sc.w as f64 - 0.3), (t.y + 0.3).min(sc.h as f64 - 0.3))
        }
    };
    if !c.gm() && ch.items.get(item).is_some_and(|i| i.cat == "skill") {
        return fail("Angriffe und Zauber lassen sich nicht hinlegen.");
    }
    let moved = take(&mut ch, item, qty)?;
    let what = counted(&moved);
    let id = lay(scene_mut(s, scene)?, moved, x, y)?;
    let secret = c.gm() && !open_spot(s, scene, x, y);
    let text = format!("{} legt {what} hin ({}).", ch.name, where_text(s, scene, x, y));
    s.chars.insert(cid.to_string(), ch);
    announce(s, text, Place { char: String::new(), scene: scene.into(), token: id, x, y }, secret, c.env.now);
    Ok(())
}

pub(super) fn stash(s: &mut Campaign, c: &mut Ctx, cid: &str, item: &str, scene: &str, token: &str, qty: Option<f64>) -> R<()> {
    let mut ch = c.my_char(s, cid)?.clone();
    let open = chest(s, c, scene, token, Some(cid))?.state == "open";
    if !c.gm() {
        if !open {
            return fail("Erst öffnen.");
        }
        if ch.items.get(item).is_some_and(|i| i.cat == "skill") {
            return fail("Angriffe und Zauber lassen sich nicht weitergeben.");
        }
    }
    let moved = take(&mut ch, item, qty)?;
    let what = counted(&moved);
    let mut next = s.clone();
    let Some(t) = scene_mut(&mut next, scene)?.tokens.get_mut(token) else { return fail("Diese Kiste gibt es nicht.") };
    let Some(loot) = t.loot.as_mut() else { return fail("Diese Kiste gibt es nicht.") };
    stack(loot, moved)?;
    let title = if t.name.is_empty() { "Kiste".to_string() } else { t.name.clone() };
    let (x, y, hidden) = (t.x, t.y, t.hidden);
    if !c.gm() {
        spend_action(&mut next, cid)?;
    }
    let secret = c.gm() && (hidden || !open || !open_spot(&next, scene, x, y));
    let text = format!("{} legt {what} in: {title}.", ch.name);
    next.chars.insert(cid.to_string(), ch);
    *s = next;
    announce(s, text, Place { char: String::new(), scene: scene.into(), token: token.into(), x, y }, secret, c.env.now);
    Ok(())
}

pub(super) fn move_item(s: &mut Campaign, c: &mut Ctx, scene: &str, id: &str, to: (f64, f64), cid: &str) -> R<()> {
    let sc = c.scene_for(s, scene)?;
    let Some(t) = sc.tokens.get(id).filter(|t| t.extra.contains_key("bag") && (c.gm() || !t.hidden)) else { return fail("Hier liegt nichts.") };
    let (x, y) = on_map(sc, to.0, to.1)?;
    if !c.gm() {
        c.my_char(s, cid)?;
        if t.locked {
            return fail("Das lässt sich nicht verschieben.");
        }
        within_reach(sc, cid, t.x, t.y)?;
        within_reach(sc, cid, x, y)?;
    }
    move_token(scene_mut(s, scene)?, id, x, y);
    Ok(())
}

pub(super) fn grant(s: &mut Campaign, c: &mut Ctx, item: &Value, to: &str, scene: &str, token: &str, at: (f64, f64)) -> R<()> {
    let mut item = item.clone();
    if item.get("art").and_then(Value::as_str).is_some_and(|a| a.starts_with("url:")) {
        item["art"] = "".into();
    }
    let item = new_item(&item)?;
    let what = counted(&item);
    let mut next = s.clone();
    let (text, show, secret) = if !to.is_empty() {
        let mut ch = char_by(&next, to)?.clone();
        let name = ch.name.clone();
        let text = if to_shop(&mut next, to, &item)? {
            format!("{what} liegt jetzt im Laden von {name}.")
        } else {
            put(&mut ch, item)?;
            next.chars.insert(to.to_string(), ch);
            // die Spielleitung darf über die Grenze, die Figur ist dann überladen
            let over = if crate::carry::overloaded(&next, to) { " (jetzt überladen)" } else { "" };
            format!("{name} bekommt {what}{over}.")
        };
        (text, char_place(&next, to), !open_char(&next, to))
    } else if !token.is_empty() {
        let Some(t) = scene_mut(&mut next, scene)?.tokens.get_mut(token) else { return fail("Diese Kiste gibt es nicht.") };
        let title = if t.name.is_empty() { "Kiste".to_string() } else { t.name.clone() };
        let (x, y, hidden) = (t.x, t.y, t.hidden);
        let Some(loot) = t.loot.as_mut() else { return fail("Diese Kiste gibt es nicht.") };
        stack(loot, item)?;
        let shut = loot.state != "open" || hidden;
        (format!("{what} liegt jetzt in: {title}."), Place { char: String::new(), scene: scene.into(), token: token.into(), x, y }, shut || !open_spot(&next, scene, x, y))
    } else {
        let sc = scene_mut(&mut next, scene)?;
        let (x, y) = on_map(sc, at.0, at.1)?;
        let id = lay(sc, item, x, y)?;
        let text = format!("{what} liegt jetzt auf der Karte ({}).", where_text(&next, scene, x, y));
        let secret = !open_spot(&next, scene, x, y);
        (text, Place { char: String::new(), scene: scene.into(), token: id, x, y }, secret)
    };
    *s = next;
    announce(s, text, show, secret, c.env.now);
    Ok(())
}

pub(super) fn use_item(s: &mut Campaign, c: &mut Ctx, cid: &str, item: &str, on: Option<&str>) -> R<()> {
    let ch = c.my_char(s, cid)?.clone();
    let Some(it) = ch.items.get(item).cloned() else { return fail("Diesen Gegenstand gibt es nicht mehr.") };
    if it.qty < 1.0 {
        return fail("Davon ist nichts mehr da.");
    }
    let verb = match it.verb() {
        "essen" => "isst",
        "trinken" => "trinkt",
        _ => "benutzt",
    };
    let mut label = format!("{} {verb} {}", ch.name, it.name);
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
        label = match it.verb() {
            "essen" => format!("{} gibt {} {} zu essen", ch.name, other.name, it.name),
            "trinken" => format!("{} flößt {} {} ein", ch.name, other.name, it.name),
            _ => format!("{label} bei {}", other.name),
        };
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
    if it.used_up() {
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
