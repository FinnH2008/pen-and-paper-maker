//! Weitergeben und Tauschen zwischen Figuren. Nichts wechselt den Besitzer, ohne dass die Gegenseite
//! zustimmt; bei der Annahme wandert alles in einem Schritt (nichts geht verloren, nichts doppelt).
//!
//! * `deal.offer {from, to, items:[{item, qty}], silver}` – Angebot (auch ein einfaches `item.give`)
//! * `deal.counter {id, rev, items, silver}` – wer am Zug ist, legt seine Seite dazu; dann stimmt die andere zu
//! * `deal.accept {id, rev}` / `deal.decline {id}`
//!
//! Die Spielleitung verschiebt sofort und darf jedes Angebot annehmen oder streichen.
use crate::consume::{helpless, HELPLESS};
use pnp_core::state::{Char, Deal, DealSide, Item, LogEntry};
use pnp_core::util::{fmt_num, uid};
use pnp_core::{apply_json, can_control, carry, put, refund_action, spend_action, take, together, Actor, Applied, Campaign, Env};
use serde_json::{json, Value};

/// offene Angebote je Person
const MAX_OPEN: usize = 10;
const MAX_ITEMS: usize = 20;

type R<T = ()> = Result<T, String>;

fn fail<T>(msg: &str) -> R<T> {
    Err(msg.to_string())
}

fn text<'a>(a: &'a Value, key: &str) -> &'a str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn silver(ch: &Char) -> u32 {
    let v = serde_json::from_str::<Value>(&ch.sheet).ok().and_then(|s| s.pointer("/play/silver").and_then(Value::as_u64));
    v.map_or(0, |v| u32::try_from(v).unwrap_or(u32::MAX))
}

pub(crate) fn set_silver(ch: &mut Char, value: u32) {
    crate::fight::edit_play(ch, |p| {
        p.insert("silver".into(), value.into());
    });
}

/// Taschengeld einer Figur ohne Bogen und Laden – mehr kann sie nie verschenken.
const POCKET: u32 = 20;
const PURSE: &str = "purse";

/// So viel Silber hat eine Figur wirklich: Ladenkasse, Bogen oder ihr kleiner Beutel.
pub fn purse(state: &Campaign, npc: &str) -> u32 {
    if let Some(s) = pnp_core::shop::get(state, npc) {
        return s.cash;
    }
    state.chars.get(npc).map_or(0, |c| {
        if c.sheet.is_empty() {
            c.extra.get(PURSE).and_then(Value::as_u64).map_or(POCKET, |v| u32::try_from(v).unwrap_or(u32::MAX))
        } else {
            silver(c)
        }
    })
}

fn set_purse(state: &mut Campaign, npc: &str, value: u32) {
    let mut shops = pnp_core::shop::list(state);
    if let Some(s) = shops.get_mut(npc) {
        s.cash = value.min(1_000_000);
        pnp_core::shop::save(state, &shops);
    } else if let Some(c) = state.chars.get_mut(npc) {
        if c.sheet.is_empty() {
            c.extra.insert(PURSE.into(), value.into());
        } else {
            set_silver(c, value);
        }
    }
}

/// `deal.npc {npc, char, silver, give}`: Silber zwischen einer Figur der Spielleitung und einem Helden.
fn npc_silver(state: &mut Campaign, a: &Value, env: &mut Env) -> R {
    let (npc, cid) = (text(a, "npc"), text(a, "char"));
    let Some(amount) = a.get("silver").and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).filter(|v| *v > 0) else { return fail("Das ist kein gültiger Betrag.") };
    let (Some(from), Some(hero)) = (state.chars.get(npc).filter(|c| c.kind != "pc"), state.chars.get(cid)) else { return fail("Diese Figur gibt es nicht.") };
    if hero.sheet.is_empty() {
        return Err(format!("{} hat keinen Bogen für Silber.", hero.name));
    }
    let give = a["give"] == true;
    let (giver, taker) = if give { (from.name.clone(), hero.name.clone()) } else { (hero.name.clone(), from.name.clone()) };
    let (own, theirs) = (silver(hero), purse(state, npc));
    let Some(left) = (if give { theirs } else { own }).checked_sub(amount) else { return Err(format!("{giver} hat nicht so viel Silber.")) };
    let (hero_now, npc_now) = if give { (own.saturating_add(amount), left) } else { (left, theirs.saturating_add(amount)) };
    if let Some(c) = state.chars.get_mut(cid) {
        set_silver(c, hero_now);
    }
    set_purse(state, npc, npc_now);
    let show = pnp_core::char_place(state, cid);
    pnp_core::announce(state, format!("{giver} gibt {amount} Silber an {taker}."), show, false, env.now);
    Ok(())
}

/// Gehört die Figur (auch) einem anderen Mitspieler als diesem? Dann muss der zustimmen.
fn somebody_else(state: &Campaign, cid: &str, pid: &str) -> bool {
    state.chars.get(cid).is_some_and(|c| c.kind == "pc" && c.owners.get(pid) != Some(&true) && c.owners.values().any(|o| *o))
}

/// Die angebotene Seite: Abbild der Sachen und Silber, gegen den Bogen geprüft.
fn side(state: &Campaign, cid: &str, a: &Value) -> R<DealSide> {
    let Some(ch) = state.chars.get(cid) else { return fail("Diese Figur gibt es nicht.") };
    let list = a.get("items").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    if list.len() > MAX_ITEMS {
        return fail("So viel auf einmal geht nicht.");
    }
    let mut items: Vec<Item> = Vec::new();
    for entry in list {
        let Some(it) = ch.items.get(text(entry, "item")) else { return fail("Diesen Gegenstand gibt es nicht mehr.") };
        if it.cat == "skill" {
            return fail("Angriffe und Zauber lassen sich nicht weitergeben.");
        }
        let qty = match entry.get("qty") {
            None | Some(Value::Null) => it.qty.min(1.0),
            Some(q) => q.as_f64().unwrap_or(f64::NAN),
        };
        if !(qty > 0.0 && qty <= it.qty && (qty.fract() == 0.0 || qty == it.qty)) {
            return fail("So viele davon hast du nicht.");
        }
        if items.iter().any(|i| i.id == it.id) {
            return fail("Jeder Gegenstand nur einmal je Angebot.");
        }
        items.push(Item { qty, ..it.clone() });
    }
    let silver = match a.get("silver") {
        None | Some(Value::Null) => 0,
        Some(v) => match v.as_u64().and_then(|v| u32::try_from(v).ok()) {
            Some(v) => v,
            None => return fail("Das ist kein gültiger Betrag."),
        },
    };
    if silver > self::silver(ch) {
        return fail("So viel Silber hast du nicht.");
    }
    Ok(DealSide { char: cid.to_string(), items, silver })
}

fn listed(side: &DealSide) -> String {
    let mut parts: Vec<String> = side.items.iter().map(|i| if i.qty == 1.0 { i.name.clone() } else { format!("{}× {}", fmt_num(i.qty), i.name) }).collect();
    if side.silver > 0 {
        parts.push(format!("{} Silber", side.silver));
    }
    parts.join(", ")
}

/// Nimmt die angebotene Seite aus dem Inventar und gibt sie der Gegenseite.
fn move_side(state: &mut Campaign, from: &DealSide, to: &str) -> R {
    let gone = "Das Angebot stimmt nicht mehr: ein Gegenstand oder Silber fehlt.";
    let (Some(mut giver), Some(mut taker)) = (state.chars.get(&from.char).cloned(), state.chars.get(to).cloned()) else { return fail("Diese Figur gibt es nicht.") };
    for offered in &from.items {
        // genau das, was angeboten war – kein untergeschobener Ersatz
        let same = giver.items.get(&offered.id).is_some_and(|i| i.qty >= offered.qty && Item { qty: offered.qty, n: offered.n, ..i.clone() } == *offered);
        if !same {
            return fail(gone);
        }
        let moved = take(&mut giver, &offered.id, Some(offered.qty))?;
        put(&mut taker, moved)?;
    }
    if from.silver > 0 {
        if taker.sheet.is_empty() {
            return Err(format!("{} hat keinen Bogen für Silber.", taker.name));
        }
        let Some(left) = silver(&giver).checked_sub(from.silver) else { return fail(gone) };
        set_silver(&mut giver, left);
        let now = silver(&taker).saturating_add(from.silver);
        set_silver(&mut taker, now);
    }
    state.chars.insert(from.char.clone(), giver);
    state.chars.insert(to.to_string(), taker);
    Ok(())
}

/// Beide Seiten zugleich; danach zählt das Inventarlimit (für die Spielleitung nicht).
fn execute(state: &mut Campaign, deal: &Deal, gm: bool) -> R<String> {
    let mut next = state.clone();
    move_side(&mut next, &deal.a, &deal.b.char)?;
    move_side(&mut next, &deal.b, &deal.a.char)?;
    for cid in [&deal.a.char, &deal.b.char] {
        if let (false, Some(before), Some(after)) = (gm, state.chars.get(cid), next.chars.get(cid)) {
            carry::check(&next, cid, before, after).map_err(|e| format!("{}: {e}", after.name))?;
        }
    }
    for cid in [&deal.a.char, &deal.b.char] {
        crate::guard::refresh(&mut next, cid);
    }
    let name = |id: &str| next.chars.get(id).map_or("?", |c| c.name.as_str()).to_string();
    let mut lines = Vec::new();
    for (from, to) in [(&deal.a, &deal.b.char), (&deal.b, &deal.a.char)] {
        if !from.items.is_empty() || from.silver > 0 {
            lines.push(format!("{} gibt {} an {}.", name(&from.char), listed(from), name(to)));
        }
    }
    *state = next;
    Ok(lines.join(" "))
}

fn say(state: &mut Campaign, env: &mut Env, deal: &Deal, text: String) {
    // „Zeigen“ führt zu dem, der etwas bekommen hat
    let got = if deal.a.items.is_empty() && deal.a.silver == 0 { &deal.a.char } else { &deal.b.char };
    let show = pnp_core::char_place(state, got);
    pnp_core::announce(state, text, show, false, env.now);
}

/// Damit beide Seiten sehen, wo das Angebot gelandet ist.
fn offered(state: &mut Campaign, env: &mut Env, deal: &Deal, pid: &str) {
    let name = |id: &str| state.chars.get(id).map_or("?", |c| c.name.as_str()).to_string();
    let text = format!("{} bietet {} an: {}. Wartet auf Zustimmung.", name(&deal.a.char), name(&deal.b.char), listed(&deal.a));
    let mut to: pnp_core::state::Flags = state.chars.get(&deal.b.char).map(|c| c.owners.clone()).unwrap_or_default();
    to.insert(pid.to_string(), true);
    to.insert("gm".to_string(), true);
    let show = Some(pnp_core::char_place(state, &deal.b.char));
    pnp_core::add_log(state, LogEntry { kind: "sys".into(), text, to: Some(to), show, ..LogEntry::default() }, env.now);
}

/// Darf diese Person für die Figur handeln (und ist die Figur handlungsfähig)?
fn may_act(state: &Campaign, actor: &Actor, cid: &str) -> R {
    if actor.is_gm() {
        return Ok(());
    }
    if !can_control(state, actor, cid) {
        return fail("Diese Figur gehört dir nicht.");
    }
    if helpless(state, cid) {
        return fail(HELPLESS);
    }
    Ok(())
}

pub(crate) fn apply(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env) -> R<Applied> {
    let kind = text(action, "type");
    let pid = actor.key().to_string();
    let gm = actor.is_gm();
    let done = |result: Option<Value>| Ok(Applied { events: Vec::new(), result, changed: true });
    match kind {
        "deal.npc" => {
            if !gm {
                return fail("Das darf nur die Spielleitung.");
            }
            npc_silver(state, action, env)?;
            done(None)
        }
        "item.give" => {
            let (from, to) = (text(action, "from").to_string(), text(action, "to").to_string());
            if !gm && somebody_else(state, &to, &pid) {
                let offer = json!({ "type": "deal.offer", "from": from, "to": to, "items": [{ "item": text(action, "item"), "qty": action.get("qty").cloned().unwrap_or(Value::Null) }] });
                return apply(state, &offer, actor, env);
            }
            may_act(state, actor, &from)?;
            let applied = apply_json(state, action, actor, env)?;
            crate::guard::refresh(state, &from);
            crate::guard::refresh(state, &to);
            Ok(applied)
        }
        "deal.offer" => {
            let (from, to) = (text(action, "from").to_string(), text(action, "to").to_string());
            may_act(state, actor, &from)?;
            if from == to || !state.chars.contains_key(&to) {
                return fail("An wen soll das gehen?");
            }
            let waits = !gm && somebody_else(state, &to, &pid);
            if !gm {
                let own = can_control(state, actor, &to);
                if !own && state.chars.get(&to).is_some_and(|c| c.kind != "pc" && !c.shared) {
                    return fail("Das geht bei dieser Figur nicht.");
                }
                if !together(state, &from, &to) {
                    return fail("Ihr steht zu weit auseinander.");
                }
            }
            let a = side(state, &from, action)?;
            if a.items.is_empty() && a.silver == 0 {
                return fail("Das Angebot ist leer.");
            }
            let mut deal = Deal { id: uid("h", 10), from: pid.clone(), rev: 1, turn: to.clone(), a, b: DealSide { char: to, ..DealSide::default() }, paid: String::new(), n: env.now as f64 };
            let mut next = state.clone();
            if !gm {
                deal.paid = spend_action(&mut next, &from)?;
            }
            if !waits {
                let line = execute(&mut next, &deal, gm)?;
                say(&mut next, env, &deal, line);
                *state = next;
                return done(None);
            }
            if next.deals.values().filter(|d| d.from == pid).count() >= MAX_OPEN {
                return fail("Du hast schon sehr viele offene Angebote.");
            }
            offered(&mut next, env, &deal, &pid);
            let id = deal.id.clone();
            next.deals.insert(id.clone(), deal);
            *state = next;
            done(Some(id.into()))
        }
        "deal.counter" | "deal.accept" => {
            let Some(mut deal) = state.deals.get(text(action, "id")).cloned() else { return fail("Dieses Angebot gibt es nicht mehr.") };
            may_act(state, actor, &deal.turn)?;
            if action.get("rev").and_then(Value::as_u64) != Some(u64::from(deal.rev)) {
                return fail("Das Angebot hat sich geändert, sieh es dir noch einmal an.");
            }
            if !gm && !together(state, &deal.a.char, &deal.b.char) {
                return fail("Ihr steht zu weit auseinander.");
            }
            if kind == "deal.accept" {
                let mut next = state.clone();
                next.deals.shift_remove(&deal.id);
                let line = execute(&mut next, &deal, gm)?;
                say(&mut next, env, &deal, line);
                *state = next;
                return done(None);
            }
            let mine = side(state, &deal.turn, action)?;
            let other = if deal.turn == deal.a.char {
                deal.a = mine;
                deal.b.char.clone()
            } else {
                deal.b = mine;
                deal.a.char.clone()
            };
            if [&deal.a, &deal.b].iter().all(|s| s.items.is_empty() && s.silver == 0) {
                return fail("Das Angebot ist leer.");
            }
            deal.turn = other;
            deal.rev += 1;
            state.deals.insert(deal.id.clone(), deal);
            done(None)
        }
        "deal.decline" => {
            let Some(deal) = state.deals.get(text(action, "id")).cloned() else { return fail("Dieses Angebot gibt es nicht mehr.") };
            if !gm && ![&deal.a.char, &deal.b.char].iter().any(|c| can_control(state, actor, c)) {
                return fail("Das ist nicht dein Handel.");
            }
            state.deals.shift_remove(&deal.id);
            refund_action(state, &deal.a.char, &deal.paid);
            done(None)
        }
        _ => fail("Diese Aktion gibt es nicht."),
    }
}
