//! Fallen lösen aus, wenn eine Heldenfigur sie betritt: Die Bewegung endet auf dem Fallenfeld, dann wirkt die
//! Falle sofort oder nach einem Rettungswurf. Sichtbare (entdeckte) Fallen und abgeschaltete lösen nicht aus.
use crate::fight::{Run, Sheets};
use crate::probe::{level_dc, save, save_locks};
use pnp_core::proben::{self, Goal, Lock, Probe};
use pnp_core::util::uid;
use pnp_core::vision::{cell, path_cells};
use pnp_core::{Actor, Applied, Campaign, Env, Event, EventKind, Scene, Token};
use serde_json::Value;

type R<T = ()> = Result<T, String>;

/// Eine Falle, die ausgelöst wird: Kennung des Gegenstands, Werte und das Feld, auf dem die Figur stehen bleibt.
struct Hit {
    token: String,
    lock: Lock,
    cell: (i64, i64),
}

/// Aufgedeckt und nicht versteckt: Die Gruppe hat die Falle vor Augen.
fn found(scene: &Scene, t: &Token) -> bool {
    !t.hidden && (scene.fog.mode == "off" || cell(&scene.fog.rows, t.x.floor() as i64, t.y.floor() as i64) == Some('1'))
}

fn covers(t: &Token, (x, y): (i64, i64)) -> bool {
    let half = t.size.max(1.0) / 2.0 + 1e-9;
    (x as f64 + 0.5 - t.x).abs() <= half && (y as f64 + 0.5 - t.y).abs() <= half
}

/// Die erste scharfe Falle auf dem Weg und die Namen der entdeckten, über die man steigt.
fn on_the_way(scene: &Scene, locks: &indexmap::IndexMap<String, Lock>, from: (f64, f64), to: (f64, f64)) -> (Option<Hit>, Vec<String>) {
    let armed: Vec<(&Token, &Lock)> = locks.iter().filter(|(_, l)| l.trap && !l.off).filter_map(|(k, l)| Some((scene.tokens.get(k)?, l))).collect();
    let mut seen: Vec<&Token> = Vec::new();
    let mut hit = None;
    if !armed.is_empty() {
        'way: for c in path_cells(from, to).into_iter().skip(1) {
            for &(t, l) in armed.iter().filter(|(t, _)| covers(t, c)) {
                if !found(scene, t) {
                    hit = Some(Hit { token: t.id.clone(), lock: l.clone(), cell: c });
                    break 'way;
                }
                if !seen.iter().any(|s| s.id == t.id) {
                    seen.push(t);
                }
            }
        }
    }
    (hit, seen.iter().map(|t| if t.name.is_empty() { "Falle".into() } else { t.name.clone() }).collect())
}

/// `token.move`, beim Gastgeber: Rechte und Wege prüft der Kern, dann kommen die Fallen.
pub(crate) fn walk(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env, sheets: &Sheets) -> R<Applied> {
    let text = |k: &str| action.get(k).and_then(Value::as_str).unwrap_or("");
    let (scene, id) = (text("scene"), text("id"));
    let number = |k: &str| action.get(k).and_then(Value::as_f64);
    let step = state.scenes.get(scene).and_then(|s| {
        let t = s.tokens.get(id)?;
        state.chars.get(&t.char).filter(|c| c.kind == "pc")?;
        Some((s, (t.x, t.y), (number("x")?, number("y")?), t.char.clone()))
    });
    let Some((sc, from, to, cid)) = step else { return crate::guard::apply(state, action, actor, env) };
    let waiting = |p: &Probe| p.pending(&cid) && p.goal.as_ref().is_some_and(|g| g.art == "ausloesen");
    if !actor.is_gm() && pnp_core::can_control(state, actor, &cid) && proben::list(state).iter().any(waiting) {
        return Err("Die Falle hat dich erwischt – würfle erst den Rettungswurf.".into());
    }
    let (hit, seen) = on_the_way(sc, &proben::locks(state), from, to);
    if hit.is_none() && seen.is_empty() {
        return crate::guard::apply(state, action, actor, env);
    }
    // Erst muss der ganze gewünschte Weg erlaubt sein, dann endet er auf dem Fallenfeld.
    let mut next = state.clone();
    let mut applied = crate::guard::apply(&mut next, action, actor, env)?;
    if let Some(h) = &hit {
        next = state.clone();
        let mut short = action.clone();
        short["x"] = (h.cell.0 as f64 + 0.5).into();
        short["y"] = (h.cell.1 as f64 + 0.5).into();
        applied = crate::guard::apply(&mut next, &short, actor, env)?;
    }
    let mut run = Run { state: next, actor, env, sheets, events: applied.events, result: applied.result };
    for name in seen {
        let line = format!("Vorsicht, Falle! {} steigt behutsam über „{name}“.", run.name(&cid));
        run.sys(line, scene != run.state.scene);
    }
    if let Some(h) = hit {
        run.snap(scene, &cid, h)?;
    }
    run.state.updated = run.env.now;
    *state = run.state;
    Ok(Applied { events: run.events, result: run.result, changed: true })
}

impl Run<'_, '_, '_> {
    /// Die Falle schnappt zu und ist danach verbraucht.
    fn snap(&mut self, scene: &str, cid: &str, hit: Hit) -> R {
        let Hit { token, lock, .. } = hit;
        let mut locks = proben::locks(&self.state);
        locks.shift_remove(&token);
        save_locks(&mut self.state, locks);
        let mut name = "Falle".to_string();
        if let Some(t) = self.state.scenes.get_mut(scene).and_then(|s| s.tokens.get_mut(&token)) {
            (t.hidden, t.info) = (false, "Ausgelöst.".into());
            if !t.name.is_empty() {
                name = t.name.clone();
            }
        }
        let shown = scene == self.state.scene;
        self.events.push(Event { to: if shown { "all" } else { "gm" }.into(), kind: EventKind::Sfx { id: "door".into() } });
        self.sys(format!("{} tritt in eine Falle: {name}!", self.name(cid)), !shown);
        if lock.save.is_empty() {
            return self.trap_hit(cid, &lock.damage, &lock.cond, 100);
        }
        let level = self.fighter(cid)?.level.clamp(1, 20) as u8;
        let probe = Probe {
            id: uid("pr", 8),
            reason: format!("Falle: {name}"),
            kind: "rettung".into(),
            what: lock.save,
            tag: "falle".into(),
            dc: Some(if lock.save_dc > 0 { lock.save_dc } else { level_dc(level) }),
            secret: true,
            chars: vec![cid.into()],
            goal: Some(Goal { art: "ausloesen".into(), scene: scene.into(), token, damage: lock.damage, cond: lock.cond, ..Goal::default() }),
            by: "gm".into(),
            ..Probe::default()
        };
        let mut list = proben::list(&self.state);
        list.push(probe);
        save(&mut self.state, list);
        Ok(())
    }

    /// Schaden (in Prozent) und, ab vollem Schaden, der Zustand der Falle.
    pub(crate) fn trap_hit(&mut self, cid: &str, damage: &str, cond: &str, percent: u32) -> R {
        if percent == 0 {
            self.sys(format!("{} entgeht der Falle.", self.name(cid)), false);
            return Ok(());
        }
        let formula = if damage.trim().is_empty() { "2d6" } else { damage.trim() };
        let mut parts = Vec::new();
        if formula != "0" {
            let amount = self.roll(formula, 1)?.total as i32;
            let dealt = self.damage(cid, (amount.max(1) * percent as i32 / 100).max(1), "Falle", false)?;
            parts.push(format!("nimmt {dealt} Schaden"));
        }
        if percent >= 100 && !cond.is_empty() {
            self.add_condition(cid, cond, 1);
            let name = crate::fight::base_catalog().conditions.get(cond).map_or_else(|| cond.to_string(), |c| c.name.clone());
            parts.push(format!("ist jetzt {}", name.to_lowercase()));
        }
        if !parts.is_empty() {
            self.sys(format!("Die Falle schnappt zu! {} {}.", self.name(cid), parts.join(" und ")), false);
        }
        Ok(())
    }
}
