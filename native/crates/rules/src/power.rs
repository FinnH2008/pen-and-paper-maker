//! Wirkungen von Gegenständen (`ItemProps::powers`): beim Essen, Trinken, Benutzen, Anlegen und Tragen.
//! Der Gastgeber würfelt, auch Rettungswürfe. Was dauert, steht im Spielstand der Figur (`dinge`).
use crate::fight::{conditions, edit_play, health, mend, set_conditions, set_health, Sheets, BLOCK_KEY};
use crate::talent::Buff;
use pnp_core::state::{Char, Item, Power};
use pnp_core::{Actor, Applied, Campaign, Env};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Etwas, das ein Gegenstand angerichtet hat und noch anhält.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lasting {
    /// Zustand, den der Gegenstand gesetzt hat
    pub cond: String,
    /// oder ein Bonus: Ziel und Höhe
    pub z: String,
    pub w: i32,
    pub name: String,
    /// verbleibende Runden; 0 = ohne Ende
    pub left: u32,
    /// bei Angelegtem und Getragenem: woher es kommt (leer = einmal benutzt)
    pub key: String,
}

pub fn lasting(ch: &Char) -> Vec<Lasting> {
    let v = if ch.sheet.starts_with('{') {
        serde_json::from_str::<Value>(&ch.sheet).ok().and_then(|s| s.pointer("/play/dinge").cloned())
    } else {
        ch.extra.get(BLOCK_KEY).and_then(|b| b.get("dinge")).cloned()
    };
    v.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn store(state: &mut Campaign, cid: &str, mut list: Vec<Lasting>) {
    let Some(ch) = state.chars.get_mut(cid) else { return };
    if lasting(ch) == list {
        return;
    }
    let extra = list.len().saturating_sub(40);
    list.drain(..extra);
    edit_play(ch, |p| {
        if list.is_empty() {
            p.remove("dinge");
        } else {
            p.insert("dinge".into(), json!(list));
        }
    });
}

/// Boni aus Gegenständen, wie die der Fähigkeiten.
pub(crate) fn buffs(ch: &Char) -> Vec<Buff> {
    lasting(ch).into_iter().filter(|l| !l.z.is_empty()).map(|l| Buff { z: l.z, w: l.w, name: l.name, bis: "ding".into(), ..Buff::default() }).collect()
}

pub(crate) fn save_name(save: &str) -> &'static str {
    match save {
        "zaeh" => "Zähigkeit",
        "reflex" => "Reflex",
        _ => "Wille",
    }
}

fn cond_name(id: &str) -> String {
    crate::fight::base_catalog().conditions.get(id).map_or_else(|| id.to_string(), |c| c.name.clone())
}

/// Schaden durch einen Gegenstand: vorläufige Punkte zuerst, bei 0 gehen Helden zu Boden.
fn hurt(state: &mut Campaign, cid: &str, amount: i32) {
    let Some((hp, _, temp)) = health(state, cid) else { return };
    let soaked = amount.clamp(0, temp);
    let now = (hp - (amount - soaked)).max(0);
    set_health(state, cid, now, temp - soaked);
    if now == 0 && hp > 0 && state.chars.get(cid).is_some_and(|c| c.kind == "pc") {
        let mut c = state.chars.get(cid).map(conditions).unwrap_or_default();
        crate::play::knock_out(&mut c, false);
        set_conditions(state, cid, &c);
    }
}

struct Run<'a, 'e, 's> {
    env: &'a mut Env<'e>,
    sheets: &'a Sheets<'s>,
    /// schon gewürfelte Rettungswürfe dieses Gegenstands: (Art, Ziel, gelungen)
    saves: Vec<(String, u32, bool)>,
}

impl Run<'_, '_, '_> {
    fn roll(&mut self, formula: &str) -> i32 {
        let rng = &mut *self.env.rng;
        pnp_core::dice::roll(formula, &mut |_| 0.0, rng).map_or(0, |r| r.total.clamp(0.0, 10_000.0) as i32)
    }

    /// Gelingt der Rettungswurf? Je Art und Zielwert nur einmal gewürfelt.
    fn saved(&mut self, state: &Campaign, cid: &str, p: &Power, lines: &mut Vec<String>) -> bool {
        if p.save.is_empty() {
            return false;
        }
        if let Some(s) = self.saves.iter().find(|s| s.0 == p.save && s.1 == p.dc) {
            return s.2;
        }
        let bonus = crate::probe::check(state, cid, self.sheets, "rettung", &p.save, "").map_or(0, |c| c.bonus);
        let die = ((self.env.rng)() * 20.0).floor().clamp(0.0, 19.0) as i32 + 1;
        let ok = die == 20 || (die > 1 && die + bonus >= p.dc as i32);
        lines.push(format!("Rettungswurf {} {} gegen {}: {}", save_name(&p.save), die + bonus, p.dc, if ok { "gelungen" } else { "misslungen" }));
        self.saves.push((p.save.clone(), p.dc, ok));
        ok
    }

    /// Eine Wirkung auf `cid`; was man davon merkt, kommt in `lines`.
    fn act(&mut self, state: &mut Campaign, cid: &str, p: &Power, name: &str, key: &str, lines: &mut Vec<String>) {
        let mut list = state.chars.get(cid).map(lasting).unwrap_or_default();
        let mut entry = Lasting { name: name.to_string(), left: p.rounds, key: key.to_string(), ..Lasting::default() };
        if !self.saved(state, cid, p, lines) {
            let rounds = if p.rounds > 0 { format!(" ({} Runden)", p.rounds) } else { String::new() };
            match p.art.as_str() {
                "zustand" if !p.target.is_empty() => {
                    let mut c = state.chars.get(cid).map(conditions).unwrap_or_default();
                    let ours = !c.contains_key(&p.target) || list.iter().any(|l| l.cond == p.target);
                    let stage = c.entry(p.target.clone()).or_insert(0);
                    *stage = (*stage).max(p.value.clamp(1, 10) as u8);
                    set_conditions(state, cid, &c);
                    if ours {
                        list.retain(|l| l.cond != p.target);
                        entry.cond = p.target.clone();
                    }
                    lines.push(format!("ist jetzt {}{rounds}", cond_name(&p.target)));
                }
                "entfernen" => {
                    let mut c = state.chars.get(cid).map(conditions).unwrap_or_default();
                    if c.shift_remove(&p.target).is_some() {
                        set_conditions(state, cid, &c);
                        list.retain(|l| l.cond != p.target);
                        lines.push(format!("ist nicht mehr {}", cond_name(&p.target)));
                    }
                }
                "heilen" => {
                    let n = self.roll(&p.formula);
                    mend(state, cid, n);
                    lines.push(format!("heilt {n} Lebenspunkte"));
                }
                "schaden" => {
                    let n = self.roll(&p.formula);
                    hurt(state, cid, n);
                    lines.push(format!("nimmt {n} Schaden"));
                }
                "bonus" if !p.target.is_empty() && p.value != 0 => {
                    list.retain(|l| !(l.z == p.target && l.name == name && l.key == key));
                    (entry.z, entry.w) = (p.target.clone(), p.value);
                    lines.push(format!("{} {:+}{rounds}", target_name(&p.target), p.value));
                }
                _ => {}
            }
        }
        // Angelegtes merkt man sich auch ohne bleibende Folge, sonst wirkt es immer wieder
        if !key.is_empty() || !entry.cond.is_empty() && entry.left > 0 || !entry.z.is_empty() {
            list.push(entry);
        }
        store(state, cid, list);
    }
}

pub fn target_name(z: &str) -> String {
    if let Some(a) = z.strip_prefix("attr:") {
        return crate::model::Attr::ALL.iter().find(|x| x.key() == a).map_or_else(|| a.to_string(), |x| x.name().to_string());
    }
    match z {
        "angriff" => "Angriff",
        "schaden" => "Schaden",
        "rk" => "Rüstungsklasse",
        "zaeh" => "Zähigkeit",
        "reflex" => "Reflex",
        "wille" => "Wille",
        "wahrnehmung" => "Wahrnehmung",
        "tempo" => "Tempo",
        "alles" => "alle Proben",
        _ => return crate::fight::base_catalog().skills.get(z).map_or_else(|| z.to_string(), |s| s.name.clone()),
    }
    .to_string()
}

fn report(state: &mut Campaign, cid: &str, item: &str, lines: Vec<String>, gm: bool, now: i64) {
    let Some(name) = state.chars.get(cid).map(|c| c.name.clone()) else { return };
    if lines.is_empty() {
        return;
    }
    let secret = gm && !pnp_core::open_char(state, cid);
    let show = pnp_core::char_place(state, cid);
    pnp_core::announce(state, format!("{name} – {item}: {}.", lines.join(", ")), show, secret, now);
}

/// Laufende Runden herunterzählen (Zugende im Kampf).
pub(crate) fn tick(state: &mut Campaign, cid: &str) -> Vec<String> {
    let Some(ch) = state.chars.get(cid) else { return Vec::new() };
    let mut list = lasting(ch);
    if list.iter().all(|l| l.left == 0) {
        return Vec::new();
    }
    let mut over = Vec::new();
    let mut conds = conditions(ch);
    list.retain_mut(|l| {
        if l.left == 0 {
            return true;
        }
        l.left -= 1;
        if l.left > 0 {
            return true;
        }
        if !l.cond.is_empty() && conds.shift_remove(&l.cond).is_some() {
            over.push(format!("{} klingt ab", cond_name(&l.cond)));
        } else if !l.z.is_empty() {
            over.push(format!("{} {:+} ({}) endet", target_name(&l.z), l.w, l.name));
        }
        // der Merker für Angelegtes bleibt
        (l.cond, l.z) = (String::new(), String::new());
        !l.key.is_empty()
    });
    set_conditions(state, cid, &conds);
    store(state, cid, list);
    over
}

/// Was gerade durch Angelegtes und Getragenes wirken soll: (Schlüssel, Name, Wirkung).
fn wanted(state: &Campaign, ch: &Char) -> Vec<(String, String, Power)> {
    let off = crate::bogen::Bogen::parse(&ch.sheet).map(|b| b.off).unwrap_or_default();
    let mut out: Vec<(String, String, Power)> = Vec::new();
    for i in ch.items.values().filter(|i| i.cat != "skill" && i.qty >= 1.0 && crate::usable::blocked(state, ch, i).is_none()) {
        for (n, p) in i.powers().iter().enumerate() {
            let on = p.when == "tragen" || (p.when == "anlegen" && !off.contains(&i.name));
            let key = format!("{}#{n}", i.name);
            if on && !out.iter().any(|x| x.0 == key) {
                out.push((key, i.name.clone(), p.clone()));
            }
        }
    }
    out
}

fn worn_power(i: &Item) -> bool {
    i.powers().iter().any(|p| p.when == "anlegen" || p.when == "tragen")
}

/// Hat irgendwer etwas, das beim Anlegen oder Tragen wirkt (oder gewirkt hat)?
pub(crate) fn watching(state: &Campaign) -> bool {
    state.chars.values().any(|c| c.items.values().any(worn_power) || lasting(c).iter().any(|l| !l.key.is_empty()))
}

/// Gleicht ab, was angelegt und getragen ist: Neues wirkt, Abgelegtes hört auf.
pub(crate) fn sync(state: &mut Campaign, env: &mut Env, sheets: &Sheets) {
    let ids: Vec<String> = state.chars.keys().cloned().collect();
    for cid in ids {
        let Some(ch) = state.chars.get(&cid) else { continue };
        let mut list = lasting(ch);
        if !ch.items.values().any(worn_power) && list.iter().all(|l| l.key.is_empty()) {
            continue;
        }
        let want = wanted(state, ch);
        let gone: Vec<Lasting> = list.iter().filter(|l| !l.key.is_empty() && !want.iter().any(|w| w.0 == l.key)).cloned().collect();
        if !gone.is_empty() {
            list.retain(|l| !gone.contains(l));
            let mut conds = state.chars.get(&cid).map(conditions).unwrap_or_default();
            gone.iter().for_each(|l| {
                conds.shift_remove(&l.cond);
            });
            set_conditions(state, &cid, &conds);
            store(state, &cid, list.clone());
        }
        for (key, name, p) in want {
            if list.iter().any(|l| l.key == key) {
                continue;
            }
            let mut lines = Vec::new();
            Run { env: &mut *env, sheets, saves: Vec::new() }.act(state, &cid, &p, &name, &key, &mut lines);
            // Geheimes bleibt im Stillen: das sieht man an der Figur oder gar nicht
            if !p.secret {
                report(state, &cid, &name, lines, false, env.now);
            }
        }
    }
}

/// `item.use` samt Wirkungen: erst Rechte, Abstand, Verbrauch (`guard`), dann was der Gegenstand anrichtet.
pub(crate) fn use_item(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env, sheets: &Sheets) -> Result<Applied, String> {
    let text = |k: &str| action.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (cid, iid) = (text("char"), text("item"));
    let target = Some(text("on")).filter(|o| !o.is_empty()).unwrap_or_else(|| cid.clone());
    let Some(item) = state.chars.get(&cid).and_then(|c| c.items.get(&iid)).cloned() else { return crate::guard::apply(state, action, actor, env) };
    let mut next = state.clone();
    let applied = crate::guard::apply(&mut next, action, actor, env)?;
    let powers: Vec<&Power> = item.powers().iter().filter(|p| p.when == "nutzen").collect();
    if !powers.is_empty() {
        let mut run = Run { env: &mut *env, sheets, saves: Vec::new() };
        let mut lines = Vec::new();
        for p in &powers {
            run.act(&mut next, &target, p, &item.name, "", &mut lines);
        }
        if lines.iter().all(|l| l.starts_with("Rettungswurf") && l.ends_with("gelungen")) {
            lines.push("nichts passiert".into());
        }
        report(&mut next, &target, &item.name, lines, actor.is_gm(), env.now);
        // wer es benutzt hat, weiß jetzt, was es tut
        if let Some(rest) = next.chars.get_mut(&cid).and_then(|c| c.items.get_mut(&iid)) {
            if let Some(p) = &mut rest.props {
                p.powers.iter_mut().filter(|p| p.when == "nutzen").for_each(|p| p.secret = false);
            }
        }
    }
    *state = next;
    Ok(applied)
}
