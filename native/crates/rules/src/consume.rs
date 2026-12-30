//! Verbrauchsgegenstände wirken beim Benutzen von selbst (der Gastgeber würfelt, heilt, hebt Zustände auf
//! und verbraucht ein Stück), und die Rast der ganzen Gruppe.
use crate::fight::{conditions, edit_play, health, mend, set_conditions, set_health};
use pnp_core::state::Item;
use pnp_core::{apply_json, Actor, Applied, Campaign, Env};
use serde_json::{json, Value};

/// Was ein Verbrauchsgegenstand bewirkt.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    /// Heilung, falls der Gegenstand keine eigene Würfelformel hat; leer = keine Heilung
    pub heal: Option<&'static str>,
    pub cures: Vec<String>,
    /// ein Stück ist danach weg
    pub used_up: bool,
}

/// None = kein Verbrauchsgegenstand mit eigener Wirkung.
pub fn consumable(item: &Item) -> Option<Effect> {
    let effect = |heal, cures: &[&str]| Some(Effect { heal, cures: cures.iter().map(|c| (*c).to_string()).collect(), used_up: true });
    if let Some(p) = item.props.as_ref().filter(|p| p.heal || !p.cures.is_empty()) {
        return Some(Effect { heal: p.heal.then_some(""), cures: p.cures.clone(), used_up: true });
    }
    let name = item.name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let potion = item.props.as_ref().is_some_and(|p| p.kind == "trank");
    if has(&["gegengift", "antidot"]) {
        effect(None, &["vergiftet"])
    } else if has(&["verband", "verbände"]) {
        effect(Some(""), &["blutend"])
    } else if has(&["riechsalz"]) {
        effect(None, &["benommen", "betaeubt"])
    } else if has(&["heiltrank", "lebenstrank", "heilsalbe"]) || (potion && (has(&["heil"]) || item.text.to_lowercase().contains("heilt"))) {
        let big = has(&["großer", "grosser", "große"]);
        effect(Some(if big { "3d8+10" } else { "1d8" }), &[])
    } else {
        // eigene Wirkungen; was man isst oder trinkt, lässt sich auch anderen geben (auch wenn die Wirkung geheim ist)
        (item.verb() != "benutzen" || item.powers().iter().any(|p| p.when == "nutzen")).then(|| Effect { heal: None, cures: Vec::new(), used_up: item.used_up() })
    }
}

/// Kann die Figur gerade nichts tun?
pub(crate) fn helpless(state: &Campaign, cid: &str) -> bool {
    let knocked = |id: &str| matches!(id, "bewusstlos" | "sterbend");
    let sheet = state.chars.get(cid).is_some_and(|c| conditions(c).keys().any(|k| knocked(k)));
    let token = state.scenes.get(&state.scene).is_some_and(|s| s.tokens.values().any(|t| t.char == cid && t.conds.iter().any(|(k, on)| *on && knocked(k))));
    sheet || token
}

pub(crate) const HELPLESS: &str = "Deine Figur ist bewusstlos.";

/// `item.use`: Berechtigung, Wirkung (auch auf andere: `on`) und Verbrauch. Der Kern prüft Rechte,
/// Abstand und Aktionen, würfelt und schreibt das Logbuch.
pub(crate) fn use_item(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env) -> Result<Applied, String> {
    let text = |k: &str| action.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (cid, iid) = (text("char"), text("item"));
    let on = Some(text("on")).filter(|o| !o.is_empty() && *o != cid);
    let target = on.clone().unwrap_or_else(|| cid.clone());
    let found = state.chars.get(&cid).and_then(|c| c.items.get(&iid)).cloned();
    let effect = found.as_ref().and_then(consumable);
    if !actor.is_gm() && pnp_core::can_control(state, actor, &cid) {
        if helpless(state, &cid) {
            return Err(HELPLESS.into());
        }
        if on.is_some() && effect.is_none() {
            return Err("Das lässt sich nicht bei anderen anwenden.".into());
        }
        // benutzen muss ihn, bei wem er wirkt
        if let Some(why) = state.chars.get(&target).zip(found.as_ref()).and_then(|(ch, i)| crate::usable::blocked(state, ch, i)) {
            return Err(why);
        }
    }
    let (Some(item), Some(effect)) = (found, effect) else { return apply_json(state, action, actor, env) };
    let formula = if item.roll.trim().is_empty() { effect.heal.unwrap_or("").to_string() } else { item.roll.clone() };
    let mut next = state.clone();
    if let Some(i) = next.chars.get_mut(&cid).and_then(|c| c.items.get_mut(&iid)) {
        i.roll = formula;
    }
    let applied = apply_json(&mut next, action, actor, env)?;
    // genau ein Stück ist verbraucht, auch wenn der Kern es nicht als Trank kennt
    if let Some(ch) = next.chars.get_mut(&cid) {
        if let Some(i) = ch.items.get_mut(&iid) {
            i.roll = item.roll.clone();
            if i.qty >= item.qty && effect.used_up {
                i.qty -= 1.0;
            }
            if i.qty < 1.0 {
                ch.items.shift_remove(&iid);
            }
        }
    }
    if effect.heal.is_some() {
        let total = applied.result.as_ref().and_then(|r| r.get("total")).and_then(Value::as_f64).unwrap_or(0.0);
        mend(&mut next, &target, total.clamp(0.0, 10_000.0) as i32);
    }
    if let Some(mut c) = next.chars.get(&target).map(conditions) {
        for id in &effect.cures {
            c.shift_remove(id.as_str());
        }
        set_conditions(&mut next, &target, &c);
    }
    *state = next;
    Ok(applied)
}

/// Rast (`party.rest`, nur Spielleitung): alle Helden bekommen Lebenspunkte, Plätze und Fokus zurück.
pub(crate) fn rest(state: &mut Campaign, actor: &Actor, env: &mut Env) -> Result<Applied, String> {
    if !actor.is_gm() {
        return Err("Die Rast ruft die Spielleitung aus.".into());
    }
    let mut next = state.clone();
    let heroes: Vec<String> = next.chars.values().filter(|c| c.kind == "pc").map(|c| c.id.clone()).collect();
    for cid in heroes {
        if let Some((_, max, _)) = health(&next, &cid) {
            set_health(&mut next, &cid, max, 0);
        }
        if let Some(ch) = next.chars.get_mut(&cid).filter(|c| !c.sheet.is_empty()) {
            let hp = ch.values.get("lp").and_then(|v| v.get("max")).cloned();
            edit_play(ch, |p| {
                p.insert("slots_used".into(), json!(vec![0u8; 11]));
                p.insert("focus_used".into(), json!(0));
                // Fähigkeiten sind wieder frisch
                p.remove("talente");
                p.remove("dinge");
                p.insert("temp_hp".into(), json!(0));
                if let Some(hp) = hp.and_then(|v| v.as_f64()) {
                    p.insert("hp".into(), json!(hp as i64));
                }
            });
        }
        if let Some(mut c) = next.chars.get(&cid).map(conditions) {
            c.retain(|k, _| matches!(k.as_str(), "gezeichnet" | "verzaubert"));
            set_conditions(&mut next, &cid, &c);
        }
    }
    let applied = apply_json(&mut next, &json!({ "type": "chat", "text": "Die Gruppe rastet und erholt sich." }), actor, env)?;
    *state = next;
    Ok(applied)
}
