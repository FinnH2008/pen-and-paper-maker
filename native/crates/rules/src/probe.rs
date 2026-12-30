//! Angeforderte Proben (`probe.*`), beim Gastgeber gerechnet: die Spielleitung verlangt Würfe (`probe.ask`),
//! Spieler würfeln (`probe.roll`, `probe.reroll`), knacken oder brechen Verschlossenes (`probe.try`), setzen
//! Fähigkeiten ein (`probe.self`). Schlösser und Fallen legt `probe.lock` fest. Spieler-Nachrichten sind feindlich.
use crate::fight::{d20_group, Run};
use crate::model::Attr;
use crate::play::{degree, prof_bonus, Degree, RANKS};
use crate::talent::{check_mods, CheckMod};
use pnp_core::data::terrain;
use pnp_core::proben::{self, door_key, Goal, Lock, Outcome, Probe, KEY, LOCKS};
use pnp_core::util::uid;
use pnp_core::{apply_action, view_for, Action, Actor, Campaign, Event, EventKind, LogEntry};
use serde_json::{json, Value};

type R<T = ()> = Result<T, String>;

const MAX_PROBES: usize = 12;
const REACH: f64 = 1.6;

/// Typische Proben der Spielleitung.
pub struct Template {
    pub name: &'static str,
    pub kind: &'static str,
    pub what: &'static str,
    pub tag: &'static str,
    pub dc: i32,
}

const fn t(name: &'static str, kind: &'static str, what: &'static str, tag: &'static str, dc: i32) -> Template {
    Template { name, kind, what, tag, dc }
}

pub const TEMPLATES: [Template; 18] = [
    t("Schloss knacken", "fertigkeit", "fingerfertigkeit", "schloss", 20),
    t("Gitter hochstemmen", "fertigkeit", "athletik", "aufbrechen", 20),
    t("Klettern", "fertigkeit", "athletik", "klettern", 15),
    t("Schleichen", "fertigkeit", "heimlichkeit", "schleichen", 15),
    t("Umschauen", "wahrnehmung", "wahrnehmung", "", 15),
    t("Falle entdecken", "wahrnehmung", "wahrnehmung", "falle", 18),
    t("Überreden", "fertigkeit", "diplomatie", "", 15),
    t("Lüge durchschauen", "wahrnehmung", "wahrnehmung", "luege", 15),
    t("Balancieren", "fertigkeit", "akrobatik", "balancieren", 15),
    t("Spuren lesen", "fertigkeit", "ueberleben", "spuren", 15),
    t("Erste Hilfe", "fertigkeit", "heilkunde", "wunden", 15),
    t("Magie erkennen", "fertigkeit", "arkankunde", "magie", 15),
    t("Kraftprobe", "attribut", "kra", "kraft", 15),
    t("Gift widerstehen", "rettung", "zaeh", "gift", 17),
    t("Ausweichen", "rettung", "reflex", "", 17),
    t("Furcht widerstehen", "rettung", "wille", "furcht", 17),
    t("Feilschen", "fertigkeit", "diplomatie", "handel", 15),
    t("Verkleiden", "fertigkeit", "taeuschung", "verkleiden", 15),
];

pub const DIFFICULTIES: [(&str, i32); 6] = [("Sehr leicht", 10), ("Leicht", 13), ("Mittel", 15), ("Schwer", 20), ("Sehr schwer", 25), ("Legendär", 30)];

/// Üblicher Zielwert für eine Stufe.
pub fn level_dc(level: u8) -> i32 {
    let l = i32::from(level.clamp(1, 20));
    14 + l + l / 3
}

/// (Kennung, Name) aller Fertigkeiten, nach Name geordnet.
pub fn skills() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = crate::fight::base_catalog().skills.values().map(|s| (s.id.clone(), s.name.clone())).collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// Name dessen, worauf gewürfelt wird.
pub fn check_name(kind: &str, what: &str) -> String {
    match kind {
        "wahrnehmung" => "Wahrnehmung".into(),
        "rettung" => match what {
            "zaeh" => "Zähigkeit",
            "reflex" => "Reflex",
            _ => "Wille",
        }
        .into(),
        "attribut" => Attr::ALL.iter().find(|a| a.key() == what).map_or_else(|| what.to_string(), |a| a.name().to_string()),
        _ => crate::fight::base_catalog().skills.get(what).map_or_else(|| what.to_string(), |s| s.name.clone()),
    }
}

/// Bonus einer Figur samt Herkunft, dazu die Fähigkeiten, die hier zählen können.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Check {
    pub bonus: i32,
    pub parts: Vec<(String, i32)>,
    pub mods: Vec<CheckMod>,
}

pub fn check(state: &Campaign, cid: &str, sheets: &crate::fight::Sheets, kind: &str, what: &str, tag: &str) -> Option<Check> {
    let ch = state.chars.get(cid)?;
    let f = crate::fight::fighter(state, cid, sheets)?;
    let mut parts: Vec<(String, i32)> = Vec::new();
    let mut mods = Vec::new();
    let attr;
    let target = match kind {
        "wahrnehmung" => "wahrnehmung",
        "attribut" => "",
        _ => what,
    };
    let sheet = ch.sheet.starts_with('{').then(|| sheets(state, ch)).flatten();
    if let Some((sheet, cat)) = &sheet {
        let s = &sheet.stats;
        let level = sheet.build.level.clamp(1, 20);
        let stat = match kind {
            "wahrnehmung" => Some((&s.perception, Attr::Gsp)),
            "rettung" => Some(match what {
                "zaeh" => (&s.fortitude, Attr::Zae),
                "reflex" => (&s.reflex, Attr::Ges),
                _ => (&s.will, Attr::Gsp),
            }),
            "attribut" => None,
            _ => s.skills.get(what).map(|v| (v, cat.skills.get(what).map_or(Attr::Kra, |k| k.attr))),
        };
        match stat {
            Some((v, a)) => {
                attr = Some(a);
                parts.push((a.name().into(), s.attrs[a as usize]));
                if v.rank > 0 {
                    parts.push((format!("Übung ({})", RANKS[usize::from(v.rank.min(4))]), prof_bonus(v.rank, level)));
                }
                let from = s.sources.get(target).cloned().unwrap_or_default();
                let listed: i32 = from.iter().map(|x| x.1).sum();
                parts.extend(from);
                if listed != v.bonus {
                    parts.push(("Höchstgrenze".into(), v.bonus - listed));
                }
            }
            None => {
                let a = Attr::ALL.into_iter().find(|a| a.key() == what)?;
                attr = Some(a);
                parts.push((a.name().into(), s.attrs[a as usize]));
            }
        }
        mods = check_mods(&sheet.build, cat, &sheet.play, kind, what, tag);
    } else {
        let a = match kind {
            "attribut" => Attr::ALL.into_iter().find(|a| a.key() == what),
            "fertigkeit" => crate::fight::base_catalog().skills.get(what).map(|s| s.attr),
            _ => None,
        };
        attr = a;
        let block = ch.extra.contains_key(crate::fight::BLOCK_KEY);
        let value = match (kind, what, a) {
            ("wahrnehmung", ..) => f.perception,
            ("rettung", "zaeh", _) | (_, _, Some(Attr::Kra | Attr::Zae)) => f.fort,
            ("rettung", "reflex", _) | (_, _, Some(Attr::Ges)) => f.reflex,
            ("rettung", ..) | (_, _, Some(Attr::Aus)) => f.will,
            _ => f.perception,
        };
        let own = ch.values.get(what).and_then(Value::as_f64).map(|v| v.clamp(-100.0, 100.0) as i32);
        parts.push((if block { "Gegnerwert" } else { "Wert" }.into(), own.unwrap_or(value)));
    }
    let cat = crate::fight::base_catalog();
    let cond = crate::play::condition_modifier(&f.conds, cat, if target.is_empty() { "probe" } else { target }, attr);
    if cond != 0 {
        parts.push(("Zustände".into(), cond));
    }
    for b in &f.buffs {
        let by_attr = attr.is_some_and(|a| b.z.strip_prefix("attr:") == Some(a.key()));
        if b.z == target || by_attr || b.z == "alles" || b.z == "wurf" || (kind == "rettung" && b.z == "rettung") {
            parts.push((b.name.clone(), b.w));
        }
    }
    Some(Check { bonus: parts.iter().map(|p| p.1).sum(), parts, mods })
}

fn text<'v>(a: &'v Value, key: &str) -> &'v str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

fn number(a: &Value, key: &str) -> Option<i32> {
    a.get(key).and_then(Value::as_i64).map(|n| n.clamp(0, 60) as i32)
}

fn valid(kind: &str, what: &str) -> bool {
    match kind {
        "wahrnehmung" => what == "wahrnehmung",
        "rettung" => matches!(what, "zaeh" | "reflex" | "wille"),
        "attribut" => Attr::ALL.iter().any(|a| a.key() == what),
        "fertigkeit" => !what.is_empty() && what.len() <= 60,
        _ => false,
    }
}

pub(crate) fn save(state: &mut Campaign, mut list: Vec<Probe>) {
    while list.len() > MAX_PROBES {
        let i = list.iter().position(Probe::done).unwrap_or(0);
        list.remove(i);
    }
    if list.is_empty() {
        state.extra.remove(KEY);
    } else {
        state.extra.insert(KEY.into(), json!(list));
    }
}

pub(crate) fn save_locks(state: &mut Campaign, locks: indexmap::IndexMap<String, Lock>) {
    if locks.is_empty() {
        state.extra.remove(LOCKS);
    } else {
        state.extra.insert(LOCKS.into(), json!(locks));
    }
}

fn door_at(state: &Campaign, scene: &str, x: i64, y: i64) -> Option<&'static str> {
    let sc = state.scenes.get(scene)?;
    let ch = pnp_core::vision::cell(&sc.rows, x, y)?;
    terrain().get(&ch).and_then(|t| t.door.as_deref())
}

impl Run<'_, '_, '_> {
    pub(crate) fn probe(&mut self, kind: &str, a: &Value) -> R {
        let mut list = proben::list(&self.state);
        match kind {
            "probe.ask" => {
                self.gm()?;
                let p = self.ask(a)?;
                let names: Vec<String> = p.chars.iter().map(|c| self.name(c)).collect();
                self.sys(format!("Probe verlangt: {} ({}) von {}.", p.reason, check_name(&p.kind, &p.what), names.join(", ")), p.blind);
                list.push(p);
            }
            "probe.roll" | "probe.reroll" => {
                let id = text(a, "id");
                let i = list.iter().position(|p| p.id == id).ok_or("Diese Probe gibt es nicht mehr.")?;
                let used = used_keys(a);
                self.roll_probe(&mut list[i], text(a, "char"), &used, kind == "probe.reroll")?;
            }
            "probe.rollall" => {
                self.gm()?;
                let id = text(a, "id");
                let i = list.iter().position(|p| p.id == id).ok_or("Diese Probe gibt es nicht mehr.")?;
                for cid in list[i].chars.clone() {
                    if list[i].pending(&cid) && self.state.chars.contains_key(&cid) {
                        self.roll_probe(&mut list[i], &cid, &[], false)?;
                    }
                }
            }
            "probe.self" => {
                let cid = text(a, "char").to_string();
                self.may(&cid)?;
                let (k, what, tag) = (text(a, "kind"), text(a, "what"), text(a, "tag"));
                if !valid(k, what) {
                    return Err("So eine Probe gibt es nicht.".into());
                }
                let reason = clean(text(a, "reason"), 80);
                let reason = if reason.is_empty() { check_name(k, what) } else { reason };
                let mut p = Probe { id: uid("pr", 8), reason, kind: k.into(), what: what.into(), tag: clean(tag, 30), chars: vec![cid.clone()], by: self.actor.key().into(), ..Probe::default() };
                self.roll_probe(&mut p, &cid, &used_keys(a), false)?;
                list.push(p);
            }
            "probe.try" => {
                let p = self.try_open(a, &list)?;
                list.push(p);
            }
            "probe.cancel" => {
                let id = text(a, "id");
                let i = list.iter().position(|p| p.id == id).ok_or("Diese Probe gibt es nicht mehr.")?;
                // eigene, noch nicht gewürfelte Versuche darf man abbrechen
                if !self.actor.is_gm() && (list[i].by != self.actor.key() || !list[i].results.is_empty()) {
                    return Err("Das darf nur die Spielleitung.".into());
                }
                list.remove(i);
            }
            "probe.clear" => {
                self.gm()?;
                list.retain(|p| !p.done());
            }
            "probe.lock" => return self.set_lock(a),
            _ => return Err("Unbekannte Aktion.".into()),
        }
        save(&mut self.state, list);
        Ok(())
    }

    fn may(&self, cid: &str) -> R {
        if !pnp_core::can_control(&self.state, self.actor, cid) {
            return Err("Diese Figur gehört dir nicht.".into());
        }
        Ok(())
    }

    pub(crate) fn ask(&mut self, a: &Value) -> R<Probe> {
        let (kind, what) = (text(a, "kind"), text(a, "what"));
        if !valid(kind, what) {
            return Err("So eine Probe gibt es nicht.".into());
        }
        let chars: Vec<String> = match a.get("chars") {
            Some(Value::Array(v)) => {
                let mut out: Vec<String> = Vec::new();
                for c in v.iter().filter_map(Value::as_str).filter(|c| self.state.chars.contains_key(*c)) {
                    if !out.iter().any(|x| x == c) && out.len() < 20 {
                        out.push(c.to_string());
                    }
                }
                out
            }
            // alle: die Helden der Spieler, sonst alle Helden
            _ => {
                let pcs = self.state.chars.values().filter(|c| c.kind == "pc");
                let owned: Vec<String> = pcs.clone().filter(|c| c.owners.iter().any(|o| *o.1 && self.state.players.contains_key(o.0))).map(|c| c.id.clone()).collect();
                if owned.is_empty() { pcs.map(|c| c.id.clone()).take(20).collect() } else { owned }
            }
        };
        if chars.is_empty() {
            return Err("Wähle mindestens eine Figur.".into());
        }
        let vs = text(a, "vs");
        let vs_name = if vs.is_empty() { String::new() } else { self.state.chars.get(vs).map(|c| c.name.clone()).ok_or("Diesen Gegner gibt es nicht.")? };
        let vs_what = if text(a, "vsWhat").is_empty() { "wahrnehmung" } else { text(a, "vsWhat") };
        let reason = clean(text(a, "reason"), 80);
        let goal = a.get("goal").and_then(|g| serde_json::from_value::<Goal>(g.clone()).ok()).filter(|g| !g.art.is_empty());
        Ok(Probe {
            id: uid("pr", 8),
            reason: if reason.is_empty() { check_name(kind, what) } else { reason },
            kind: kind.into(),
            what: what.into(),
            tag: clean(text(a, "tag"), 30),
            dc: if vs.is_empty() { number(a, "dc") } else { None },
            secret: a["secret"] == true,
            blind: a["blind"] == true,
            chars,
            vs: vs.into(),
            vs_name,
            vs_what: vs_what.into(),
            goal,
            by: "gm".into(),
            ..Probe::default()
        })
    }

    /// Eine Figur würfelt (oder wiederholt) und die Folgen treten ein.
    pub(crate) fn roll_probe(&mut self, p: &mut Probe, cid: &str, used: &[String], again: bool) -> R {
        self.may(cid)?;
        if !p.chars.iter().any(|c| c == cid) {
            return Err("Diese Figur ist nicht gefragt.".into());
        }
        let old = p.results.get(cid).cloned();
        if again && p.goal.as_ref().is_some_and(|g| g.art == "ausloesen") {
            return Err("Die Falle ist schon zugeschnappt – da hilft kein zweiter Wurf.".into());
        }
        if again && p.once {
            return Err("Das ist schon geschehen – da hilft kein zweiter Wurf.".into());
        }
        match (&old, again) {
            (Some(_), false) => return Err("Du hast schon gewürfelt.".into()),
            (None, true) => return Err("Es gibt noch nichts zu wiederholen.".into()),
            (Some(o), true) if !self.actor.is_gm() && (p.blind || o.degree.is_some_and(|d| d >= 2)) => return Err("Wiederholen geht nur nach einem Fehlschlag.".into()),
            _ => {}
        }
        let check = check(&self.state, cid, self.sheets, &p.kind, &p.what, &p.tag).ok_or("Diese Figur kann darauf nicht würfeln.")?;
        // Von selbst wirkt alles Passende; Angeklicktes muss es geben und noch übrig sein.
        let mut on: Vec<&CheckMod> = check.mods.iter().filter(|m| m.auto).collect();
        for key in used {
            let m = check.mods.iter().find(|m| &m.key == key).ok_or("Diese Fähigkeit zählt hier nicht.")?;
            if m.left == Some(0) {
                return Err(format!("„{}“ ist verbraucht.", m.name));
            }
            if !m.auto {
                on.push(m);
            }
        }
        if again && !on.iter().any(|m| m.art == "neu") {
            return Err("Dafür fehlt dir eine Fähigkeit zum Wiederholen.".into());
        }
        let mut bonus = check.bonus;
        let mut parts = check.parts.clone();
        for m in on.iter().filter(|m| m.art.is_empty()) {
            bonus += m.w;
            parts.push((m.name.clone(), m.w));
        }
        let advantage = on.iter().any(|m| m.art == "vorteil");
        let first = self.d20();
        let second = if advantage { self.d20() } else { 0 };
        let (die, other) = if second > first { (second, first) } else { (first, second) };
        let total = i32::from(die) + bonus;
        let dc = if p.vs.is_empty() {
            p.dc
        } else {
            if p.vs_total.is_none() {
                let kind = match p.vs_what.as_str() {
                    "zaeh" | "reflex" | "wille" => "rettung",
                    "wahrnehmung" => "wahrnehmung",
                    _ => "fertigkeit",
                };
                let their = crate::probe::check(&self.state, &p.vs, self.sheets, kind, &p.vs_what, "").map_or(0, |c| c.bonus);
                let d = self.d20();
                p.vs_total = Some(i32::from(d) + their);
                let line = format!("{} hält dagegen: {} {} (W20 {d} {their:+}).", p.vs_name, check_name(kind, &p.vs_what), i32::from(d) + their);
                self.sys(line, true);
            }
            p.vs_total
        };
        let deg = dc.map(|dc| {
            let mut d = degree(die, total, dc);
            if d == Degree::Erfolg && on.iter().any(|m| m.art == "hoch") {
                d = Degree::KritErfolg;
            }
            if d == Degree::KritFehlschlag && on.iter().any(|m| m.art == "netz") {
                d = Degree::Fehlschlag;
            }
            d
        });
        let names: Vec<String> = on.iter().map(|m| m.name.clone()).collect();
        let spend: Vec<(String, String)> = on.iter().filter(|m| !m.per.is_empty()).map(|m| (m.key.clone(), m.per.clone())).collect();
        self.spend_uses(cid, &spend);
        self.drop_buffs(cid, |b| b.z == "wurf" || (b.bis == "wurf" && (b.z == p.what || b.z == "rettung")));
        let n = old.map_or(0, |o| o.n) + 1;
        p.results.insert(cid.into(), Outcome { die, other, bonus, total, dc: dc.unwrap_or(0), degree: deg.map(|d| d as u8), parts, used: names.clone(), n });

        let mut line = format!("{}: {} {total}", p.reason, check_name(&p.kind, &p.what));
        if let Some(dc) = dc.filter(|_| !p.secret && !p.blind) {
            line += &if p.vs.is_empty() { format!(" gegen SG {dc}") } else { format!(" gegen {} {dc}", p.vs_name) };
        }
        if let Some(d) = deg {
            line += &format!(" – {}", d.name());
        }
        if !names.is_empty() {
            line += &format!(" ({})", names.join(", "));
        }
        self.log_check(cid, line, [first, second], bonus, total, deg, p.blind)?;
        self.consequences(p, cid, deg)
    }

    #[allow(clippy::too_many_arguments)]
    fn log_check(&mut self, cid: &str, text: String, dice: [u8; 2], bonus: i32, total: i32, deg: Option<Degree>, blind: bool) -> R {
        let [a, b] = dice;
        let mut roll = self.roll(&format!("0{bonus:+}"), 1)?;
        if b == 0 {
            roll.formula = format!("1d20{bonus:+}");
            roll.groups = d20_group(a);
        } else {
            let mut seq = [a, b].map(|v| (f64::from(v) - 0.5) / 20.0).into_iter();
            roll.formula = format!("2d20kh1{bonus:+}");
            roll.groups = pnp_core::dice::roll("2d20kh1", &mut |_| 0.0, &mut || seq.next().unwrap_or(0.5)).map_err(|e| e.0)?.groups;
        }
        roll.total = f64::from(total);
        roll.ok = deg.map(|d| d >= Degree::Erfolg);
        roll.crit = match deg {
            Some(Degree::KritErfolg) => Some("hit".into()),
            Some(Degree::KritFehlschlag) => Some("miss".into()),
            _ => None,
        };
        let color = self.state.chars.get(cid).map_or_else(String::new, |c| c.color.clone());
        // Verdeckte Ergebnisse gehören der Spielleitung, auch wenn ein Spieler den Würfel wirft.
        let from = if blind { "gm".to_string() } else { self.actor.key().to_string() };
        let e = LogEntry { kind: "roll".into(), from: from.clone(), name: self.name(cid), color, as_char: cid.into(), text, hidden: blind, roll: Some(roll), ..LogEntry::default() };
        let (id, _) = pnp_core::add_log(&mut self.state, e, self.env.now);
        let to = if blind { "gm" } else { "all" };
        self.events.push(Event { to: to.into(), kind: EventKind::Roll { id, from } });
        Ok(())
    }

    /// Schloss auf, Falle entschärft oder ausgelöst, Verborgenes entdeckt.
    fn consequences(&mut self, p: &Probe, cid: &str, deg: Option<Degree>) -> R {
        let (Some(goal), Some(deg)) = (&p.goal, deg) else { return Ok(()) };
        if goal.art == "ausloesen" {
            return self.trap_hit(cid, &goal.damage, &goal.cond, deg.save_damage_percent());
        }
        let scene = goal.scene.clone();
        let key = if goal.art == "tuer" { door_key(&scene, goal.x, goal.y) } else { goal.token.clone() };
        let mut locks = proben::locks(&self.state);
        let audience = if scene == self.state.scene { "all" } else { "gm" };
        let sound = |run: &mut Run, id: &str| run.events.push(Event { to: audience.into(), kind: EventKind::Sfx { id: id.into() } });
        if deg >= Degree::Erfolg {
            match goal.art.as_str() {
                "tuer" if door_at(&self.state, &scene, goal.x, goal.y).is_some_and(|d| d != "open") => {
                    let paint = Action::TerrainPaint { scene: scene.clone(), ch: "O".into(), cells: vec![goal.x as f64, goal.y as f64] };
                    apply_action(&mut self.state, &paint, &Actor::Gm, self.env)?;
                    locks.shift_remove(&key);
                    sound(self, "door");
                    self.sys("Die Tür ist offen.".into(), audience != "all");
                }
                "kiste" => {
                    if let Some(l) = self.state.scenes.get_mut(&scene).and_then(|s| s.tokens.get_mut(&goal.token)).and_then(|t| t.loot.as_mut()).filter(|l| l.state != "open") {
                        l.state = "open".into();
                        locks.shift_remove(&key);
                        sound(self, "chest");
                    }
                }
                "falle" => {
                    if locks.shift_remove(&key).is_some() {
                        if let Some(t) = self.state.scenes.get_mut(&scene).and_then(|s| s.tokens.get_mut(&goal.token)) {
                            t.info = "Entschärft.".into();
                        }
                        self.sys("Die Falle ist entschärft.".into(), false);
                    }
                }
                "entdecken" => {
                    if let Some(t) = self.state.scenes.get_mut(&scene).and_then(|s| s.tokens.get_mut(&goal.token)).filter(|t| t.hidden) {
                        t.hidden = false;
                        let name = t.name.clone();
                        self.sys(format!("{} entdeckt: {name}!", self.name(cid)), false);
                    }
                }
                _ => {}
            }
        } else if goal.art == "falle" && deg == Degree::KritFehlschlag {
            if let Some(trap) = locks.shift_remove(&key) {
                if let Some(t) = self.state.scenes.get_mut(&scene).and_then(|s| s.tokens.get_mut(&goal.token)) {
                    t.info = "Ausgelöst.".into();
                }
                sound(self, "door");
                self.trap_hit(cid, &trap.damage, &trap.cond, 100)?;
            }
        }
        if deg < Degree::Erfolg {
            let how = match p.what.as_str() {
                "athletik" => "brechen",
                _ => "knacken",
            };
            if let Some(l) = locks.get_mut(&key).filter(|_| matches!(goal.art.as_str(), "tuer" | "kiste" | "falle")) {
                let mark = format!("{cid}:{how}");
                if !l.tried.contains(&mark) && l.tried.len() < 60 {
                    l.tried.push(mark);
                }
            } else if matches!(goal.art.as_str(), "tuer" | "kiste") {
                locks.insert(key, Lock { tried: vec![format!("{cid}:{how}")], ..Lock::default() });
            }
        }
        save_locks(&mut self.state, locks);
        Ok(())
    }

    /// Spieler versucht sich selbst an einer Tür, Kiste oder Falle: legt die Probe an, gewürfelt wird danach.
    fn try_open(&mut self, a: &Value, list: &[Probe]) -> R<Probe> {
        let cid = text(a, "char").to_string();
        self.may(&cid)?;
        let scene = text(a, "scene").to_string();
        let how = text(a, "how");
        let me = self.origin(&scene, &cid).ok_or("Deine Figur steht nicht auf dieser Karte.")?;
        let token = text(a, "token");
        let locks = proben::locks(&self.state);
        let gone = "Dort gibt es nichts zu tun.";
        let (art, x, y, key, thing) = if token.is_empty() {
            let x = a.get("x").and_then(Value::as_i64).ok_or(gone)?;
            let y = a.get("y").and_then(Value::as_i64).ok_or(gone)?;
            if !self.actor.is_gm() && scene != self.state.scene {
                return Err(gone.into());
            }
            if (me.x - (x as f64 + 0.5)).hypot(me.y - (y as f64 + 0.5)) > REACH + 1e-9 {
                return Err("Du stehst zu weit weg.".into());
            }
            match door_at(&self.state, &scene, x, y) {
                Some("locked") => {}
                Some("closed") => return Err("Die Tür ist gar nicht abgeschlossen – öffne sie einfach.".into()),
                _ => return Err(gone.into()),
            }
            ("tuer", x, y, door_key(&scene, x, y), "Tür")
        } else {
            if let Actor::Player(p) = self.actor {
                if !view_for(&self.state, p).scenes.get(&scene).is_some_and(|s| s.tokens.contains_key(token)) {
                    return Err(gone.into());
                }
            }
            let t = self.state.scenes.get(&scene).and_then(|s| s.tokens.get(token)).ok_or(gone)?;
            if (me.x - t.x).hypot(me.y - t.y) > REACH + (t.size.max(1.0) - 1.0) / 2.0 + (me.size.max(1.0) - 1.0) / 2.0 + 1e-9 {
                return Err("Du stehst zu weit weg.".into());
            }
            if how == "entschaerfen" {
                if !locks.get(token).is_some_and(|l| l.trap) {
                    return Err(gone.into());
                }
                ("falle", 0, 0, token.to_string(), "Falle")
            } else {
                if !t.loot.as_ref().is_some_and(|l| l.state == "locked") {
                    return Err(gone.into());
                }
                ("kiste", 0, 0, token.to_string(), "Kiste")
            }
        };
        let (skill, tag, verb) = match (art, how) {
            ("falle", "entschaerfen") => ("fingerfertigkeit", "falle", "entschärfen"),
            ("tuer" | "kiste", "knacken") => ("fingerfertigkeit", "schloss", "knacken"),
            ("tuer" | "kiste", "brechen") => ("athletik", "aufbrechen", "aufbrechen"),
            _ => return Err(gone.into()),
        };
        let mark = format!("{cid}:{}", if skill == "athletik" { "brechen" } else { "knacken" });
        let lock = locks.get(&key).cloned().unwrap_or_default();
        if !self.actor.is_gm() && lock.tried.contains(&mark) {
            return Err("Das hast du hier schon versucht. Ein anderer Weg oder jemand anderes kann es schaffen.".into());
        }
        let goal = Goal { art: art.into(), scene: scene.clone(), x, y, token: token.into(), ..Goal::default() };
        if list.iter().any(|p| p.goal.as_ref() == Some(&goal) && p.pending(&cid) && p.what == skill) {
            return Err("Der Würfel wartet schon auf dich.".into());
        }
        self.pay(&cid, "2")?;
        let level = self.fighter(&cid)?.level.clamp(1, 20) as u8;
        let dc = if skill == "athletik" { lock.force } else { lock.pick };
        Ok(Probe {
            id: uid("pr", 8),
            reason: format!("{thing} {verb}"),
            kind: "fertigkeit".into(),
            what: skill.into(),
            tag: tag.into(),
            dc: Some(if dc > 0 { dc } else { level_dc(level) }),
            secret: true,
            chars: vec![cid],
            goal: Some(goal),
            by: self.actor.key().into(),
            ..Probe::default()
        })
    }

    /// Zielwerte eines Schlosses oder eine Falle festlegen (`clear` entfernt sie).
    fn set_lock(&mut self, a: &Value) -> R {
        self.gm()?;
        let scene = text(a, "scene");
        if !self.state.scenes.contains_key(scene) {
            return Err("Diese Szene gibt es nicht.".into());
        }
        let token = text(a, "token");
        let key = if token.is_empty() {
            door_key(scene, a.get("x").and_then(Value::as_i64).unwrap_or(-1), a.get("y").and_then(Value::as_i64).unwrap_or(-1))
        } else {
            token.to_string()
        };
        let mut locks = proben::locks(&self.state);
        if a["clear"] == true {
            locks.shift_remove(&key);
        } else {
            if locks.len() >= 500 && !locks.contains_key(&key) {
                return Err("Es gibt schon sehr viele Schlösser.".into());
            }
            let l = locks.entry(key).or_default();
            if let Some(n) = number(a, "pick") {
                l.pick = n;
            }
            if let Some(n) = number(a, "force") {
                l.force = n;
            }
            if let Some(t) = a.get("trap").and_then(Value::as_bool) {
                l.trap = t;
            }
            if let Some(d) = a.get("damage").and_then(Value::as_str) {
                let d = clean(d, 30);
                if !d.is_empty() && pnp_core::dice::check(&d).is_some() {
                    return Err("Diese Schadensformel geht nicht.".into());
                }
                l.damage = d;
            }
            if let Some(off) = a.get("off").and_then(Value::as_bool) {
                l.off = off;
            }
            if let Some(s) = a.get("save").and_then(Value::as_str) {
                if !s.is_empty() && !valid("rettung", s) {
                    return Err("Diesen Rettungswurf gibt es nicht.".into());
                }
                l.save = s.into();
            }
            if let Some(n) = number(a, "saveDc") {
                l.save_dc = n;
            }
            if let Some(c) = a.get("cond").and_then(Value::as_str) {
                if !c.is_empty() && crate::fight::base_catalog().conditions.get(c).is_none() {
                    return Err("Diesen Zustand gibt es nicht.".into());
                }
                l.cond = c.into();
            }
            // Fallen verstecken bzw. zeigen: sichtbare gelten als entdeckt und lösen nicht aus
            if let Some(hide) = a.get("hide").and_then(Value::as_bool).filter(|_| !token.is_empty()) {
                if let Some(t) = self.state.scenes.get_mut(scene).and_then(|s| s.tokens.get_mut(token)) {
                    t.hidden = hide;
                }
            }
            // neu festgelegt heißt: alle dürfen es wieder versuchen
            l.tried.clear();
        }
        save_locks(&mut self.state, locks);
        Ok(())
    }
}

fn used_keys(a: &Value) -> Vec<String> {
    let mut out: Vec<String> = a.get("use").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    out.sort();
    out.dedup();
    out.truncate(10);
    out
}
