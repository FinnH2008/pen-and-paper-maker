//! Fähigkeiten am Spieltisch ausführen: `talent.use`, Auslöser, laufende Boni und verbrauchte Anwendungen.
use crate::fight::{BLOCK_KEY, base_catalog, bestiary, conditions, edit_play, health, in_range, distance, remember, scaled, set_conditions, set_health, spot, talent_state, Attack, Fighter, Run, Spot, Swing};
use crate::play::{degree, Degree};
use crate::talent::{abilities, Ability, Amount, Buff, Tat, TalentState, Wirkung};
use pnp_core::state::{Char, Token};
use pnp_core::util::uid;
use pnp_core::{apply_action, Action, Actor, FxHit};
use serde_json::{json, Value};

type R<T = ()> = Result<T, String>;

struct Ctx<'a> {
    scene: &'a str,
    target: Option<Spot>,
    point: Option<(f64, f64)>,
}

fn text<'v>(a: &'v Value, key: &str) -> &'v str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

fn element_of(art: &str) -> (&'static str, &'static str) {
    match art {
        "Feuer" => ("feuer", "#ff6b2c"),
        "Licht" => ("licht", "#ffe08a"),
        "Leere" => ("schatten", "#8e6bbf"),
        "Blitz" => ("blitz", "#8fd0ff"),
        "Schall" => ("schall", "#c9e4ff"),
        _ => ("waffe", "#f2e6c4"),
    }
}

impl Run<'_, '_, '_> {
    pub(crate) fn edit_talents(&mut self, cid: &str, f: impl FnOnce(&mut TalentState)) {
        let Some(ch) = self.state.chars.get_mut(cid) else { return };
        let mut t = talent_state(ch);
        let old = t.clone();
        f(&mut t);
        if t != old {
            edit_play(ch, |p| {
                p.insert("talente".into(), json!(t));
            });
        }
    }

    pub(crate) fn drop_buffs(&mut self, cid: &str, gone: impl Fn(&Buff) -> bool) {
        self.edit_talents(cid, |t| t.buffs.retain(|b| !gone(b)));
    }

    /// Zählt eine Anwendung: (Schlüssel, "kampf" | "tag").
    pub(crate) fn spend_uses(&mut self, cid: &str, uses: &[(String, String)]) {
        self.edit_talents(cid, |t| {
            for (key, per) in uses {
                let map = if per == "tag" { &mut t.tag } else { &mut t.kampf };
                let n = map.entry(key.clone()).or_insert(0);
                *n = n.saturating_add(1);
            }
        });
    }

    pub(crate) fn reset_fight(&mut self, cid: &str) {
        self.edit_talents(cid, |t| {
            t.kampf.clear();
            t.buffs.clear();
        });
    }

    /// Talente, die bei `wann` von selbst wirken; `other` ist der Auslösende (Szene, Figur).
    pub(crate) fn trigger(&mut self, cid: &str, wann: &str, other: Option<(&str, &str)>) -> R {
        let Ok(f) = self.fighter(cid) else { return Ok(()) };
        let found: Vec<(String, String, Vec<Tat>, String, u8)> = f
            .talents
            .iter()
            .flat_map(|o| o.wirkungen.iter().enumerate().map(move |(i, w)| (o, i, w)))
            .filter_map(|(o, i, w)| match w {
                Wirkung::Wenn { wann: when, tun, pro, mal } if when == wann => Some((format!("{}#{i}", o.id), o.name.clone(), tun.clone(), pro.clone(), *mal)),
                _ => None,
            })
            .collect();
        for (key, name, tun, pro, mal) in found {
            let state = self.state.chars.get(cid).map(talent_state).unwrap_or_default();
            if !pro.is_empty() && state.used(&key, &pro) >= mal.max(1) {
                continue;
            }
            let scene = other.map_or_else(|| self.state.scene.clone(), |o| o.0.to_string());
            let target = other.and_then(|o| self.origin(o.0, o.1));
            let done = self.run_steps(cid, &name, &tun, &Ctx { scene: &scene, target, point: None })?;
            if !pro.is_empty() {
                self.spend_uses(cid, &[(key, pro)]);
            }
            let hidden = self.entry(cid).is_some_and(|e| e.hidden);
            let line = format!("{}: „{name}“ – {}", self.name(cid), done.join(", "));
            self.sys(line, hidden);
        }
        Ok(())
    }

    /// Aktion `talent.use {who, scene, talent, target?, point?}`.
    pub(crate) fn talent(&mut self, a: &Value) -> R {
        let (cid, scene, key) = (text(a, "who").to_string(), text(a, "scene").to_string(), text(a, "talent"));
        if !pnp_core::can_control(&self.state, self.actor, &cid) {
            return Err("Diese Figur gehört dir nicht.".into());
        }
        let gm = self.actor.is_gm();
        let ch = self.state.chars.get(&cid).ok_or("Diese Figur gibt es nicht.")?;
        let (sheet, cat) = (self.sheets)(&self.state, ch).ok_or("Nur Figuren mit Charakterbogen haben Fähigkeiten.")?;
        let ability: Ability = abilities(&sheet.build, &cat, &sheet.play).into_iter().find(|x| x.key == key).ok_or("Diese Fähigkeit hat die Figur nicht.")?;
        if !gm && ability.left == Some(0) {
            return Err(format!("„{}“ ist verbraucht.", ability.name));
        }
        let before = self.state.clone();
        let f = self.fighter(&cid)?;
        let me = self.origin(&scene, &cid);
        let chosen = text(a, "target");
        let target = if chosen.is_empty() { None } else { Some(self.target(&scene, chosen)?) };
        if ability.target && target.is_none() {
            return Err("Wähle ein Ziel auf der Karte.".into());
        }
        let point = a.get("point").and_then(Value::as_array).and_then(|p| Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?))).filter(|p| p.0.is_finite() && p.1.is_finite());
        if ability.point && point.is_none() {
            return Err("Wähle ein Feld auf der Karte.".into());
        }
        if !gm {
            if let Some(t) = &target {
                let me = me.as_ref().ok_or("Deine Figur steht nicht auf dieser Karte.")?;
                if !in_range(distance((me.x, me.y, me.size), (t.x, t.y, t.size)), reach(&ability, &f)) {
                    return Err("Das Ziel ist zu weit weg.".into());
                }
            }
            if scene != self.state.scene && (target.is_some() || point.is_some()) {
                return Err("Diese Szene läuft gerade nicht.".into());
            }
        }
        self.pay(&cid, &ability.cost)?;
        let done = self.run_steps(&cid, &ability.name, &ability.tun, &Ctx { scene: &scene, target, point })?;
        if !ability.per.is_empty() {
            self.spend_uses(&cid, &[(ability.key.clone(), ability.per.clone())]);
        }
        let hidden = self.entry(&cid).is_some_and(|e| e.hidden) || me.is_some_and(|m| m.hidden);
        let line = format!("{} nutzt „{}“: {}", self.name(&cid), ability.name, if done.is_empty() { ability.desc.clone() } else { done.join(", ") });
        self.sys(line.clone(), hidden);
        remember(&mut self.state, &before, &line);
        Ok(())
    }

    fn hero_side(&self, cid: &str) -> bool {
        self.state.chars.get(cid).is_some_and(|c| c.kind == "pc" || c.owners.values().any(|o| *o))
    }

    /// Alle Figuren auf der Karte bzw. (ohne Standort) die Gefährten im Umkreis um `center`.
    fn around(&self, ctx: &Ctx, cid: &str, center: Option<&Spot>, radius: u8, foes: bool) -> Vec<String> {
        let side = self.hero_side(cid);
        let Some((sc, c)) = self.state.scenes.get(ctx.scene).zip(center) else {
            return if foes { Vec::new() } else { vec![cid.to_string()] };
        };
        let mut found: Vec<(f64, String)> = sc
            .tokens
            .values()
            .filter(|t| t.layer != "prop" && self.state.chars.contains_key(&t.char))
            .filter_map(|t| {
                let d = distance((c.x, c.y, c.size), (t.x, t.y, t.size));
                let other = self.hero_side(&t.char);
                // Unbeteiligte sind keine Gegner
                let counts = if foes { other != side && (self.state.chars[&t.char].kind == "monster" || self.entry(&t.char).is_some() || !side) && health(&self.state, &t.char).is_none_or(|h| h.0 > 0) } else { other == side };
                (counts && in_range(d, u16::from(radius))).then(|| (d, t.char.clone()))
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<String> = Vec::new();
        for (_, c) in found {
            if !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    fn who(&self, ctx: &Ctx, cid: &str, wer: &str, radius: u8, anzahl: u8) -> Vec<String> {
        let me = self.origin(ctx.scene, cid);
        let mut list = match wer {
            "ziel" => vec![ctx.target.as_ref().map_or_else(|| cid.to_string(), |t| t.cid.clone())],
            "nahe" => self.around(ctx, cid, me.as_ref(), if radius == 0 { 3 } else { radius }, false),
            "feinde" => self.around(ctx, cid, me.as_ref(), radius.max(1), true),
            _ => vec![cid.to_string()],
        };
        list.truncate(if anzahl == 0 { 20 } else { usize::from(anzahl) });
        list
    }

    fn amount(&mut self, formula: &str, level: i32) -> R<i32> {
        Ok(self.roll(formula, level)?.total.clamp(-10_000.0, 10_000.0) as i32)
    }

    fn mark(&mut self, ctx: &Ctx, cid: &str, hit: (String, &str), art: &str) {
        let Some(s) = self.origin(ctx.scene, cid) else { return };
        let (element, color) = element_of(art);
        let at = (s.x, s.y);
        let fx = FxHit { x: at.0, y: at.1, text: hit.0, kind: hit.1.into() };
        self.show_fx(ctx.scene, (element, "beruehrung", color), at, at, 1.0, vec![(fx, s.hidden)], s.hidden);
    }

    fn save_roll(&mut self, target: &str, rettung: &str, dc: i32) -> R<Degree> {
        let t = self.fighter(target)?;
        let d = self.d20();
        let deg = degree(d, i32::from(d) + t.save(rettung), dc);
        self.drop_buffs(target, |b| b.z == "wurf" || (b.bis == "wurf" && (b.z == "rettung" || b.z == rettung)));
        Ok(deg)
    }

    fn run_steps(&mut self, cid: &str, name: &str, steps: &[Tat], ctx: &Ctx) -> R<Vec<String>> {
        let mut done = Vec::new();
        for t in steps {
            let f = self.fighter(cid)?;
            match t {
                Tat::Hieb { .. } => self.blow(cid, &f, t, ctx, &mut done)?,
                Tat::Schaden { w, art, rettung, wer, radius, zustand, um } => {
                    let art = if art.is_empty() { "Kraft" } else { art };
                    let total = self.amount(w, f.level)?;
                    let targets = if um == "ziel" {
                        let around = ctx.target.clone();
                        self.around(ctx, cid, around.as_ref(), (*radius).max(1), true)
                    } else {
                        self.who(ctx, cid, wer, *radius, 0)
                    };
                    for target in targets {
                        let deg = if rettung.is_empty() { None } else { Some(self.save_roll(&target, rettung, f.dc)?) };
                        let percent = deg.map_or(100, Degree::save_damage_percent);
                        let dealt = self.damage(&target, scaled(total, percent), art, percent == 200)?;
                        if !zustand.is_empty() && deg.is_some_and(|d| d < Degree::Erfolg) {
                            self.add_condition(&target, zustand, 1);
                        }
                        self.mark(ctx, &target, (format!("−{dealt}"), "dmg"), art);
                        done.push(format!("{}: {dealt} Schaden", self.name(&target)));
                    }
                }
                Tat::Zustand { id, wer, stufe, rettung, radius, anzahl } => {
                    let wer = if wer.is_empty() { "ziel" } else { wer };
                    let cond = base_catalog().conditions.get(id).map_or_else(|| id.clone(), |c| c.name.clone());
                    for target in self.who(ctx, cid, wer, *radius, *anzahl) {
                        if !rettung.is_empty() && self.save_roll(&target, rettung, f.dc)? >= Degree::Erfolg {
                            done.push(format!("{} widersteht", self.name(&target)));
                            continue;
                        }
                        self.add_condition(&target, id, (*stufe).max(1));
                        self.mark(ctx, &target, (cond.clone(), "cond"), "");
                        done.push(format!("{}: {cond}", self.name(&target)));
                    }
                }
                Tat::Weg { id, wer, radius } => {
                    for target in self.who(ctx, cid, wer, *radius, 0) {
                        let Some(mut c) = self.state.chars.get(&target).map(conditions) else { continue };
                        let n = c.len();
                        id.split(',').for_each(|x| {
                            c.shift_remove(x);
                        });
                        if c.len() != n {
                            set_conditions(&mut self.state, &target, &c);
                            done.push(format!("{} ist wieder frei", self.name(&target)));
                        }
                    }
                }
                Tat::Heilen { w, wer, radius } => {
                    let total = self.amount(w, f.level)? + f.heal_bonus;
                    for target in self.who(ctx, cid, wer, *radius, 0) {
                        self.heal(&target, total);
                        self.mark(ctx, &target, (format!("+{total}"), "heal"), "Licht");
                        done.push(format!("{}: +{total} LP", self.name(&target)));
                    }
                }
                Tat::Schutz { w, wer } => {
                    let total = self.amount(w, f.level)?;
                    for target in self.who(ctx, cid, wer, 0, 0) {
                        if let Some((hp, _, temp)) = health(&self.state, &target) {
                            set_health(&mut self.state, &target, hp, temp.max(total));
                            done.push(format!("{}: {total} Schutz", self.name(&target)));
                        }
                    }
                }
                Tat::Buff { z, w, wuerfel, wer, bis, radius, anzahl } => {
                    let value = match w {
                        Amount::Fix(n) => *n,
                        Amount::Formula(f2) => self.amount(f2, f.level)?,
                    };
                    let buff = Buff { z: z.clone(), w: value, wuerfel: wuerfel.clone(), bis: if bis.is_empty() { "zug".into() } else { bis.clone() }, von: cid.into(), name: name.into() };
                    for target in self.who(ctx, cid, wer, *radius, *anzahl) {
                        let b = buff.clone();
                        self.edit_talents(&target, |t| t.add(b));
                        if target != cid {
                            done.push(format!("auf {}", self.name(&target)));
                        }
                    }
                }
                Tat::Bewegen { felder, art } if art == "sprung" => {
                    let (Some(me), Some(p)) = (self.origin(ctx.scene, cid), ctx.point) else { continue };
                    let near = in_range(distance((me.x, me.y, me.size), (p.0, p.1, me.size)), u16::from(*felder));
                    if !self.actor.is_gm() && !(near && self.free(ctx.scene, p, &me)) {
                        return Err("Dorthin kommst du nicht.".into());
                    }
                    self.jump(ctx.scene, &me.token, [p.0.floor() + 0.5, p.1.floor() + 0.5])?;
                    done.push("versetzt sich".into());
                }
                Tat::Bewegen { felder, .. } => {
                    if let (Some(me), Some(to)) = (self.origin(ctx.scene, cid), ctx.target.clone()) {
                        // Ansturm: an das Ziel heran
                        if distance((me.x, me.y, me.size), (to.x, to.y, to.size)) > 1.6 {
                            let cell = self.beside(ctx.scene, &me, &to, f64::from(*felder));
                            match cell {
                                Some(c) => self.jump(ctx.scene, &me.token, c)?,
                                None if !self.actor.is_gm() => return Err("So weit kommst du nicht heran.".into()),
                                None => {}
                            }
                        }
                    } else if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == cid) {
                        e.steps += f64::from(*felder);
                    }
                    done.push(format!("{felder} Felder Bewegung"));
                }
                Tat::Aktion { n } => {
                    if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == cid) {
                        e.actions = e.actions.saturating_add(*n).min(4);
                        done.push("eine Aktion mehr".into());
                    }
                }
                Tat::Wesen { id } => {
                    let who = self.summon(cid, ctx.scene, id)?;
                    done.push(format!("{who} erscheint"));
                }
                Tat::Licht { felder } => {
                    let token = self.origin(ctx.scene, cid).map(|s| s.token);
                    if let Some(t) = token.and_then(|t| self.state.scenes.get_mut(ctx.scene)?.tokens.get_mut(&t)) {
                        t.light = f64::from((*felder).min(40));
                        done.push("leuchtet".into());
                    }
                }
                Tat::Platz { n } => {
                    let Some(ch) = self.state.chars.get_mut(cid) else { continue };
                    edit_play(ch, |p| {
                        let mut left = u64::from(*n);
                        if let Some(slots) = p.get_mut("slots_used").and_then(Value::as_array_mut) {
                            for v in slots.iter_mut().skip(1).rev() {
                                while left > 0 && v.as_u64().unwrap_or(0) > 0 {
                                    *v = json!(v.as_u64().unwrap_or(1) - 1);
                                    left -= 1;
                                }
                            }
                        }
                        if left > 0 {
                            let focus = p.get("focus_used").and_then(Value::as_u64).unwrap_or(0);
                            p.insert("focus_used".into(), json!(focus.saturating_sub(left)));
                        }
                    });
                    done.push("Zauberkraft kehrt zurück".into());
                }
                Tat::Schild => {
                    if f.shield > 0 {
                        if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == cid) {
                            e.shield = true;
                            done.push("Schild erhoben".into());
                        }
                    }
                }
                Tat::Wetter => {
                    if let Some(sc) = self.state.scenes.get_mut(ctx.scene) {
                        let list = pnp_core::WEATHER;
                        let next = list.iter().position(|w| *w == sc.weather).map_or(1, |i| i + 1) % list.len();
                        sc.weather = list[next].to_string();
                        done.push("das Wetter schlägt um".into());
                    }
                }
                Tat::Ansage { text } => done.push(text.clone()),
            }
        }
        Ok(done)
    }

    fn blow(&mut self, cid: &str, f: &Fighter, t: &Tat, ctx: &Ctx, done: &mut Vec<String>) -> R {
        let Tat::Hieb { mal, wuerfel, w, nahe, anzahl, nah, fern, zustand, stufe, ohneabzug, fach, nurwehrlos } = t else { return Ok(()) };
        let melee = f.attacks.iter().find(|a| a.range <= 2);
        let ranged = f.attacks.iter().find(|a| a.range > 2);
        let attacks = self.entry(cid).map_or(0, |e| e.attacks);
        let in_fight = self.state.combat.on;
        let penalty = |a: &Attack| if *ohneabzug || !in_fight { 0 } else { crate::play::multiple_attack_penalty(attacks, a.agile) };
        let me = self.origin(ctx.scene, cid);
        let mut list: Vec<Spot> = Vec::new();
        if *nahe {
            let reach = melee.map_or(1, |a| a.range);
            let found = self.around(ctx, cid, me.as_ref(), reach.min(20) as u8, true);
            let max = if *anzahl == 0 { 8 } else { usize::from(*anzahl) };
            list.extend(found.iter().take(max).filter_map(|c| self.origin(ctx.scene, c)));
            if list.is_empty() {
                return Err("Kein Gegner in Reichweite.".into());
            }
        } else {
            let target = ctx.target.clone().ok_or("Wähle ein Ziel auf der Karte.")?;
            if target.cid == cid {
                return Err("Du kannst dich nicht selbst angreifen.".into());
            }
            list = vec![target; usize::from((*mal).max(1))];
        }
        for target in &list {
            let dist = me.as_ref().map(|_| ()).and_then(|()| self.origin(ctx.scene, cid)).map(|m| distance((m.x, m.y, m.size), (target.x, target.y, target.size)));
            let adjacent = dist.is_none_or(|d| melee.is_some_and(|a| in_range(d, a.range)));
            let attack = if *fern { ranged } else if *nah || *nahe || adjacent { melee } else { ranged };
            let attack = attack.cloned().ok_or(if *fern { "Dafür brauchst du eine Fernwaffe." } else { "Dafür fehlt dir die passende Waffe." })?;
            if !self.actor.is_gm() && !dist.is_some_and(|d| in_range(d, attack.range)) {
                return Err("Das Ziel ist zu weit weg.".into());
            }
            let mut damage = Vec::new();
            if *wuerfel > 0 {
                let sides = attack.damage.split_once('d').map(|x| x.1.chars().take_while(char::is_ascii_digit).collect::<String>()).filter(|s| !s.is_empty()).unwrap_or_else(|| "6".into());
                damage.push(format!("{wuerfel}d{sides}"));
            }
            let with = Swing { penalty: penalty(&attack), w: *w, damage, percent: (*fach).clamp(0, 300) as u32, only_helpless: *nurwehrlos, condition: (zustand.clone(), *stufe) };
            let f = self.fighter(cid)?;
            self.swing(cid, &f, &attack, ctx.scene, target, &with)?;
        }
        if !*ohneabzug {
            if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == cid) {
                e.attacks = e.attacks.saturating_add(list.len().min(3) as u8);
            }
        }
        done.push(if list.len() > 1 { format!("{} Angriffe", list.len()) } else { "Angriff".into() });
        Ok(())
    }

    /// Freies Feld neben dem Ziel, höchstens `max` Felder entfernt.
    fn beside(&self, scene: &str, me: &Spot, to: &Spot, max: f64) -> Option<[f64; 2]> {
        let reach = (to.size.max(1.0) + me.size.max(1.0)) / 2.0;
        let mut cells: Vec<(f64, [f64; 2])> = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let p = ((to.x + f64::from(dx) * reach).floor() + 0.5, (to.y + f64::from(dy) * reach).floor() + 0.5);
                let d = (p.0 - me.x).abs().max((p.1 - me.y).abs());
                if (dx, dy) != (0, 0) && d <= max && self.free(scene, p, me) {
                    cells.push(((p.0 - me.x).hypot(p.1 - me.y), [p.0, p.1]));
                }
            }
        }
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        cells.first().map(|c| c.1)
    }

    fn jump(&mut self, scene: &str, token: &str, to: [f64; 2]) -> R {
        let act = Action::TokensMove { scene: scene.into(), moves: indexmap::IndexMap::from([(token.to_string(), to)]) };
        apply_action(&mut self.state, &act, &Actor::Gm, self.env)?;
        Ok(())
    }

    /// Ein Begleiter erscheint neben der Figur und gehorcht ihren Besitzern; ein früherer gleicher verschwindet.
    fn summon(&mut self, cid: &str, scene: &str, monster: &str) -> R<String> {
        let m = bestiary(&self.state).into_iter().find(|m| m.id == monster).ok_or("Dieses Wesen gibt es nicht.")?;
        let me = self.origin(scene, cid).ok_or("Deine Figur steht nicht auf dieser Karte.")?;
        let tag = format!("{cid}:{monster}");
        let old: Vec<String> = self.state.chars.values().filter(|c| c.extra.get("von").and_then(Value::as_str) == Some(&tag)).map(|c| c.id.clone()).collect();
        for id in &old {
            let entries: Vec<String> = self.state.combat.list.values().filter(|e| &e.char == id).map(|e| e.id.clone()).collect();
            for e in entries {
                apply_action(&mut self.state, &Action::CombatDel { id: e }, &Actor::Gm, self.env)?;
            }
            self.state.scenes.values_mut().for_each(|s| s.tokens.retain(|_, t| &t.char != id));
            self.state.chars.shift_remove(id);
        }
        if self.state.chars.len() >= 500 {
            return Err("Es gibt schon zu viele Figuren.".into());
        }
        let owners = self.state.chars.get(cid).map(|c| c.owners.clone()).unwrap_or_default();
        let mut spot_to = None;
        'search: for r in 1..=3 {
            for dx in -r..=r {
                for dy in -r..=r {
                    let p = (me.x.floor() + f64::from(dx) + 0.5, me.y.floor() + f64::from(dy) + 0.5);
                    if self.free(scene, p, &me) && (dx, dy) != (0, 0) {
                        spot_to = Some(p);
                        break 'search;
                    }
                }
            }
        }
        let (x, y) = spot_to.ok_or("Hier ist kein Platz.")?;
        let id = uid("c", 10);
        let name = format!("{} ({})", m.name, self.name(cid).split_whitespace().next().unwrap_or_default());
        let mut ch = Char { id: id.clone(), name: name.clone(), kind: "npc".into(), art: m.art.clone(), color: m.color.clone(), desc: m.text.clone(), owners, ..Char::default() };
        let bar = json!({ "cur": m.hp, "max": m.hp });
        let mut block = json!({ "monster": m });
        match crate::fight::health_field(&self.state).map(|f| f.id.clone()) {
            Some(field) => {
                ch.values.insert(field, bar);
            }
            None => block["hp"] = bar,
        }
        ch.extra.insert(BLOCK_KEY.into(), block);
        ch.extra.insert("von".into(), tag.into());
        self.state.chars.insert(id.clone(), ch);
        let tid = uid("t", 10);
        let token = Token { id: tid.clone(), name: name.clone(), art: m.art.clone(), color: m.color.clone(), x, y, size: m.size.min(2.0), char: id.clone(), ..Token::default() };
        if let Some(sc) = self.state.scenes.get_mut(scene) {
            sc.tokens.insert(tid.clone(), token);
        }
        if self.state.combat.on {
            apply_action(&mut self.state, &Action::CombatAdd { tokens: Some(vec![tid]), chars: None, name: None }, &Actor::Gm, self.env)?;
            let ids: Vec<String> = self.state.combat.list.values().filter(|e| e.char == id).map(|e| e.id.clone()).collect();
            self.roll_inits(&ids)?;
        }
        let at = spot(&Token { x, y, ..Token::default() }, &self.state);
        self.show_fx(scene, ("schatten", "beschwoerung", "#c9a227"), (at.x, at.y), (at.x, at.y), 1.0, Vec::new(), false);
        Ok(name)
    }
}

/// Wie weit eine Fähigkeit ein Ziel erreicht.
pub fn reach(a: &Ability, f: &Fighter) -> u16 {
    let walk: u16 = a.tun.iter().map(|t| match t {
        Tat::Bewegen { felder, art } if art != "sprung" => u16::from(*felder),
        _ => 0,
    }).sum();
    if a.range > 0 {
        return a.range + walk;
    }
    let weapon = a.tun.iter().find_map(|t| match t {
        Tat::Hieb { fern, nah, .. } => f.attacks.iter().filter(|x| (!*fern || x.range > 2) && (!*nah || x.range <= 2)).map(|x| x.range).max(),
        _ => None,
    });
    weapon.map_or(6, |w| w + walk)
}
