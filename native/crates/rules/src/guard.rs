//! Was Mitspieler an ihren Figuren ändern dürfen. Der Gastgeber schickt jede Spieler-Aktion hier durch;
//! Spieler-Nachrichten gelten als feindlich. Ohne die Spielregel „freier Bogen“ gilt:
//!
//! * Neue Figuren werden gegen die Regeln geprüft; Werte und Einträge rechnet der Gastgeber selbst aus.
//!   Eigene Inhalte warten auf die Genehmigung der Spielleitung.
//! * Aufsteigen nur bis zur freigegebenen Stufe.
//! * Silber, Gegenstände, Lebenspunkte und Vorräte können nur weniger werden. Neues kommt aus Kisten,
//!   von der Spielleitung oder über einen genehmigten Antrag.
use crate::bogen::{core_parts, extra_cost, health, Bogen, GENERATED};
use crate::catalog::{class_template, Catalog};
use crate::character::{Draft, PlayState, Sheet, START_SILVER};
use crate::consume::{helpless, rest, use_item, HELPLESS};
use crate::creation::{slots, validate, Slot};
use crate::{Proposal, Status};
use pnp_core::state::{Char, Item};
use pnp_core::util::uid;
use pnp_core::{apply_json, can_control, field_value, Actor, Applied, Campaign, Env, FieldValue};
use serde_json::Value;

/// Spielregel (`settings`): Spieler dürfen den Bogen frei ändern. Standard: aus.
pub const FREE_KEY: &str = "freeSheets";
/// Spielregel (`settings`): höchste Stufe neuer Spielerfiguren. Standard: 1.
pub const START_KEY: &str = "startLevel";
/// Feld der Figur: bis zu dieser Stufe hat die Spielleitung den Aufstieg freigegeben.
pub const RELEASE_KEY: &str = "frei";
/// Feld der Figur: eigene Inhalte warten auf die Genehmigung.
pub const REVIEW_KEY: &str = "pruefen";
/// Feld des Mitspielers: die Spielleitung erlaubt eine weitere Heldenfigur.
pub const MORE_KEY: &str = "weitereFigur";
/// Feld der Figur: wer sie selbst abgegeben hat (zählt für ihn weiter, solange sie niemandem gehört).
const LEFT_KEY: &str = "abgegebenVon";

const MAX_REQUESTS: usize = 20;
const MAX_CONDITIONS: usize = 40;

type R<T = ()> = Result<T, String>;

fn fail<T>(msg: &str) -> R<T> {
    Err(msg.to_string())
}

pub fn free_sheets(state: &Campaign) -> bool {
    state.settings.free_sheets
}

pub fn start_level(state: &Campaign) -> u8 {
    state.settings.extra.get(START_KEY).and_then(Value::as_f64).map_or(1, |l| l.clamp(1.0, 20.0) as u8)
}

pub fn released_level(ch: &Char) -> u8 {
    ch.extra.get(RELEASE_KEY).and_then(Value::as_f64).map_or(0, |l| l.clamp(0.0, 20.0) as u8)
}

pub fn under_review(ch: &Char) -> bool {
    ch.extra.get(REVIEW_KEY).and_then(Value::as_bool).unwrap_or(false)
}

fn left_by(ch: &Char, pid: &str) -> bool {
    !ch.owners.values().any(|o| *o) && ch.extra.get(LEFT_KEY).and_then(Value::as_str) == Some(pid)
}

fn has_hero(state: &Campaign, pid: &str) -> bool {
    state.chars.values().any(|c| c.kind == "pc" && (c.owners.get(pid) == Some(&true) || left_by(c, pid)))
}

/// Eine Heldenfigur je Person, weitere nur mit Freigabe.
pub fn may_add_hero(state: &Campaign, pid: &str) -> bool {
    !has_hero(state, pid) || state.players.get(pid).and_then(|p| p.extra.get(MORE_KEY)).and_then(Value::as_bool) == Some(true)
}

const ONE_HERO: &str = "Du hast schon eine Heldenfigur. Für eine weitere braucht es die Freigabe der Spielleitung.";

/// Die Freigabe gilt für genau eine Figur.
fn used_up(state: &mut Campaign, pid: &str) {
    if let Some(p) = state.players.get_mut(pid) {
        p.extra.shift_remove(MORE_KEY);
    }
}

/// Wie `pnp_core::apply_json`, mit der Prüfung der Spieler-Änderungen an Figuren.
pub fn apply(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env) -> R<Applied> {
    let kind = action.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "party.rest" {
        return rest(state, actor, env);
    }
    if kind == "item.use" {
        return use_item(state, action, actor, env);
    }
    if kind.starts_with("deal.") || kind == "item.give" {
        return crate::trade::apply(state, action, actor, env);
    }
    if kind == "pool.loot" {
        return crate::pool::loot(state, action, actor, env);
    }
    if let Actor::Player(_) = actor {
        let cid = action.get("char").and_then(Value::as_str).unwrap_or("");
        let cid = if kind == "item.stash" { action.get("from").and_then(Value::as_str).unwrap_or("") } else { cid };
        if matches!(kind, "item.drop" | "item.stash" | "item.move") && can_control(state, actor, cid) && helpless(state, cid) {
            return fail(HELPLESS);
        }
    }
    let Actor::Player(pid) = actor else { return apply_json(state, action, actor, env) };
    if free_sheets(state) {
        return apply_json(state, action, actor, env);
    }
    if kind == "char.claim" || kind == "char.release" {
        let cid = action.get("id").and_then(Value::as_str).unwrap_or("");
        let own = state.chars.get(cid).is_some_and(|c| left_by(c, pid));
        let more = kind == "char.claim" && !own && has_hero(state, pid);
        let mut next = state.clone();
        let applied = apply_json(&mut next, action, actor, env)?;
        if more && !may_add_hero(state, pid) {
            return fail(ONE_HERO);
        }
        if more {
            used_up(&mut next, pid);
        }
        if let Some(ch) = next.chars.get_mut(cid) {
            if kind == "char.release" && ch.kind == "pc" {
                ch.extra.insert(LEFT_KEY.into(), pid.clone().into());
            } else {
                ch.extra.shift_remove(LEFT_KEY);
            }
        }
        *state = next;
        return Ok(applied);
    }
    if kind == "token.place" {
        let cid = action.get("char").and_then(Value::as_str).unwrap_or("");
        if can_control(state, actor, cid) && state.chars.get(cid).is_some_and(under_review) {
            return fail("Die Spielleitung prüft deine eigenen Inhalte noch.");
        }
    }
    if !matches!(kind, "char.create" | "char.set" | "char.del") {
        return apply_json(state, action, actor, env);
    }
    // Der Kern prüft Rechte und Formen auf einer Kopie, dann entscheiden die Regeln.
    let mut next = state.clone();
    let applied = apply_json(&mut next, action, actor, env)?;
    if kind == "char.create" {
        if !may_add_hero(state, pid) {
            return fail(ONE_HERO);
        }
        if has_hero(state, pid) {
            used_up(&mut next, pid);
        }
        let id = applied.result.as_ref().and_then(Value::as_str).unwrap_or("").to_string();
        check_new(&mut next, &id, pid)?;
    } else {
        let id = action.get("id").and_then(Value::as_str).unwrap_or("");
        check_change(state, &mut next, id, pid)?;
    }
    *state = next;
    Ok(applied)
}

fn check_new(next: &mut Campaign, id: &str, pid: &str) -> R {
    let Some(ch) = next.chars.get(id) else { return Ok(()) };
    if ch.sheet.is_empty() {
        if !ch.values.is_empty() || !ch.items.is_empty() {
            return fail("Werte und Gegenstände kommen aus dem Charakterbogen oder von der Spielleitung.");
        }
        return Ok(());
    }
    let Some(sent) = Bogen::parse(&ch.sheet) else { return fail("Der Charakterbogen ist nicht lesbar.") };
    let review = needs_review(&sent);
    let bogen = new_bogen(sent, pid, id, start_level(next))?;
    let cat = bogen.catalog();
    let sheet = bogen.effective(None, &[], &cat);
    let (values, items) = core_parts(next, id, &sheet, &cat, sheet.stats.hp_max);
    let Some(ch) = next.chars.get_mut(id) else { return Ok(()) };
    ch.sheet = bogen.text();
    ch.values = values.into_iter().collect();
    ch.items = items.into_iter().map(|i| (i.id.clone(), i)).collect();
    let ch = ch.clone();
    pnp_core::carry::check(next, id, &Char { items: Default::default(), ..ch.clone() }, &ch)?;
    let Some(ch) = next.chars.get_mut(id) else { return Ok(()) };
    if review {
        ch.extra.insert(REVIEW_KEY.into(), true.into());
    }
    Ok(())
}

/// Nur Zauber aus dem Zauberbuch der eigenen Klasse behalten (für gewürfelte Spielerfiguren):
/// frisch geschmiedete zählen als eigene Inhalte.
pub fn book_only(d: &mut Draft, cat: &Catalog) {
    let tradition = cat.classes.get(&d.class).and_then(|c| c.casting.as_ref()).map(|c| c.tradition.as_str());
    d.spells.retain(|s| Some(s.tradition.as_str()) == tradition && cat.spells.values().any(|x| x == s));
}

/// Braucht diese neue Figur das Ja der Spielleitung?
fn needs_review(b: &Bogen) -> bool {
    let mut known = b.build.clone();
    book_only(&mut known, &Catalog::builtin());
    b.own != Default::default() || !b.build.attr_fix.is_empty() || known.spells != b.build.spells
}

fn new_bogen(sent: Bogen, pid: &str, cid: &str, start: u8) -> R<Bogen> {
    if sent.build.level > start {
        return Err(format!("Neue Figuren beginnen höchstens auf Stufe {start}."));
    }
    check_own(&sent)?;
    let cat = sent.catalog();
    if let Some(p) = validate(&sent.build, &cat).into_iter().find(|p| p.blocking) {
        return Err(p.text);
    }
    if !sent.build.attr_fix.is_empty() && sent.build.attr_fix.len() != 6 {
        return fail("Die frei eingetragenen Attribute sind unvollständig.");
    }
    for &level in sent.build.choices.keys() {
        check_choice(&sent.build, &cat, level)?;
    }
    let cost = extra_cost(&sent.build, &cat);
    if cost > START_SILVER {
        return Err(format!("Die Ausrüstung kostet {cost} Silber, Startgeld sind {START_SILVER}."));
    }
    check_requests(&[], &sent.requests, pid, cid)?;
    let mut out = Bogen {
        play: PlayState { hero_points: 1, silver: START_SILVER - cost, notes: sent.play.notes, ..PlayState::default() },
        build: sent.build,
        own: sent.own,
        off: sent.off,
        requests: sent.requests,
    };
    out.play.hp = out.effective(None, &[], &cat).stats.hp_max;
    Ok(out)
}

/// Eigene Völker, Klassen usw. nur in dem Rahmen, den auch die Erstellung anbietet.
fn check_own(b: &Bogen) -> R {
    let (own, base) = (&b.own, Catalog::builtin());
    let no = || fail("Diese eigenen Inhalte gehen über die Regeln hinaus.");
    if !(own.feats.is_empty() && own.spells.is_empty() && own.conditions.is_empty() && own.actions.is_empty())
        || !(own.elements.is_empty() && own.forms.is_empty() && own.effects.is_empty())
        || !(own.equipment.weapons.is_empty() && own.equipment.armors.is_empty())
        || own.skills.len() > 4
        || own.ancestries.len() > 2
        || own.classes.len() > 2
        || own.backgrounds.len() > 2
        || own.equipment.gear.len() > 20
    {
        return no();
    }
    if own.skills.iter().any(|s| s.id.is_empty() || base.skills.contains_key(&s.id)) {
        return no();
    }
    let taken = |name: &str| {
        let n = name.trim().to_lowercase();
        base.weapons.values().any(|w| w.name.to_lowercase() == n)
            || base.armors.values().any(|a| a.name.to_lowercase() == n)
            || base.gear.values().any(|g| g.name.to_lowercase() == n)
    };
    let gear_ok = |g: &crate::Gear| !g.id.is_empty() && !base.weapons.contains_key(&g.id) && !base.armors.contains_key(&g.id) && !base.gear.contains_key(&g.id);
    if own.equipment.gear.iter().any(|g| !gear_ok(g) || !g.effects.is_empty() || taken(&g.name)) {
        return no();
    }
    for a in &own.ancestries {
        let ok = match base.ancestries.get(&a.id) {
            // ein mitgeliefertes Volk darf nur neue Erben ohne Zahlenwirkung bekommen
            Some(old) => {
                let mut copy = a.clone();
                copy.heritages.truncate(old.heritages.len());
                copy == *old && a.heritages.iter().skip(old.heritages.len()).all(|h| h.effects.is_empty())
            }
            None => !a.id.is_empty() && (4..=14).contains(&a.hp) && (3..=10).contains(&a.speed) && a.flaw.is_empty() && a.feats.is_empty() && a.heritages.iter().all(|h| h.effects.is_empty()),
        };
        if !ok {
            return no();
        }
    }
    if own.backgrounds.iter().any(|x| x.id.is_empty() || base.backgrounds.contains_key(&x.id) || !x.feat.is_empty() || x.boosts.len() > 2) {
        return no();
    }
    let template = class_template("x");
    for c in &own.classes {
        let mut prof = c.prof.clone();
        if c.casting.is_some() && !template.prof.contains_key("zauber") {
            prof.shift_remove("zauber");
        }
        let kit = c.kit == template.kit || base.classes.values().any(|x| x.kit == c.kit);
        let feats = c.feats.iter().all(|f| {
            f.owner == c.id
                && f.id.starts_with(&format!("{}-", c.id))
                && !base.feats.contains_key(&f.id)
                && base.classes.values().flat_map(|x| &x.feats).any(|o| o.name == f.name && o.effects == f.effects && o.level == f.level && o.kind == f.kind)
        });
        let casting = c.casting.as_ref().is_none_or(|x| x.focus == 0);
        if c.id.is_empty() || base.classes.contains_key(&c.id) || !(6..=12).contains(&c.hp) || c.free_skills > 6 || c.skill_every_level || !c.skills.is_empty() || prof != template.prof || !kit || !feats || !casting {
            return no();
        }
    }
    Ok(())
}

/// Keine Wahl, für die es auf dieser Stufe keinen Platz gibt.
fn check_choice(d: &Draft, cat: &Catalog, level: u8) -> R {
    let Some(c) = d.choice(level) else { return Ok(()) };
    let s = slots(d, cat, level);
    let extra = |used: bool, slot: Slot| used && !s.contains(&slot);
    let skills = c.extra_skills.iter().enumerate().any(|(i, x)| !cat.skills.contains_key(x) || c.extra_skills[..i].contains(x));
    if level == 0
        || level > d.level
        || extra(c.ancestry_feat.is_some(), Slot::AncestryFeat)
        || extra(c.class_feat.is_some(), Slot::ClassFeat)
        || extra(c.skill_feat.is_some(), Slot::SkillFeat)
        || extra(c.general_feat.is_some(), Slot::GeneralFeat)
        || extra(c.skill_increase.is_some(), Slot::SkillIncrease)
        || extra(!c.boosts.is_empty(), Slot::Boosts)
        || skills
    {
        return fail("Auf dieser Stufe gibt es diese Wahl nicht.");
    }
    Ok(())
}

fn check_requests(old: &[Proposal], new: &[Proposal], pid: &str, cid: &str) -> R {
    if new.len() > MAX_REQUESTS.max(old.len()) {
        return fail("Es warten schon viele Anträge von dir.");
    }
    let ok = new.iter().all(|r| match old.iter().find(|o| o.id == r.id) {
        Some(o) => o == r,
        None => {
            // vorgeschlagene Talente nur aus gültigen Bausteinen
            let sound = !matches!(&r.content, crate::approval::Content::Feat(f) if crate::talent::check(&f.wirkungen, crate::fight::base_catalog()).is_some());
            sound && r.status == Status::Offen && r.from == pid && r.character == cid && r.original.is_none() && r.gm_comment.is_empty()
        }
    });
    if ok { Ok(()) } else { fail("Über Anträge entscheidet die Spielleitung.") }
}

/// Das Rezept nach der Erstellung: nur Beschreibendes, Zauber aus dem Buch und freigegebene Stufen.
fn check_build(old: &Bogen, new: &Draft, released: u8) -> R {
    let (o, n) = (&old.build, new);
    if n.level < o.level {
        return fail("Zurückstufen kann nur die Spielleitung.");
    }
    if n.level > o.level && n.level > released.min(20) {
        return fail("Aufsteigen geht erst, wenn die Spielleitung die Stufe freigibt.");
    }
    let mut same = o.clone();
    same.name = n.name.clone();
    same.concept = n.concept.clone();
    same.story = n.story.clone();
    same.appearance = n.appearance.clone();
    same.avatar = n.avatar.clone();
    same.level = n.level;
    same.choices = n.choices.clone();
    same.spells = n.spells.clone();
    if same != *n || n.name.trim().is_empty() {
        return fail("Das kann am Bogen nur die Spielleitung ändern.");
    }
    let cat = old.catalog();
    let levels: std::collections::BTreeSet<u8> = o.choices.keys().chain(n.choices.keys()).copied().collect();
    for level in levels {
        if level > o.level && level <= n.level {
            check_choice(n, &cat, level)?;
        } else if o.choices.get(&level) != n.choices.get(&level) {
            return fail("Frühere Wahlen ändert nur die Spielleitung.");
        }
    }
    let changed = n.level != o.level || n.spells != o.spells;
    if !changed {
        return Ok(());
    }
    let mut known = o.spells.clone();
    let tradition = cat.classes.get(&o.class).and_then(|c| c.casting.as_ref()).map(|c| c.tradition.clone());
    for s in &n.spells {
        match known.iter().position(|k| k == s) {
            Some(i) => {
                known.remove(i);
            }
            None if Some(&s.tradition) == tradition.as_ref() && cat.spells.values().any(|x| x == s) => {}
            None => return fail("Eigene Zauber gehen erst an die Spielleitung."),
        }
    }
    // Was die Spielleitung schon eingetragen hat, bleibt gültig; neue Verstöße nicht.
    let before = validate(o, &cat);
    match validate(n, &cat).into_iter().find(|p| p.blocking && !before.contains(p)) {
        Some(p) => Err(p.text),
        None => Ok(()),
    }
}

/// Der neue Bogen: der alte plus alles, was Spieler ändern dürfen.
fn merge(old: &Bogen, new: Bogen, now_hp: i32, released: u8, pid: &str, cid: &str) -> R<Bogen> {
    check_build(old, &new.build, released)?;
    check_requests(&old.requests, &new.requests, pid, cid)?;
    let cat = old.catalog();
    let mut out = old.clone();
    out.build = new.build;
    let gained = if out.build.level > old.build.level {
        (crate::character::derive(&out.build, &cat, &old.play).hp_max - crate::character::derive(&old.build, &cat, &old.play).hp_max).max(0)
    } else {
        0
    };
    let (p, n) = (&mut out.play, new.play);
    p.hp = n.hp.min(now_hp.saturating_add(gained));
    p.temp_hp = n.temp_hp.clamp(0, p.temp_hp.max(0));
    p.silver = n.silver.min(p.silver);
    p.hero_points = n.hero_points.min(p.hero_points);
    for (used, x) in p.slots_used.iter_mut().zip(n.slots_used) {
        *used = (*used).max(x);
    }
    p.focus_used = p.focus_used.max(n.focus_used);
    for (id, value) in n.conditions {
        if p.conditions.len() < MAX_CONDITIONS || p.conditions.contains_key(&id) {
            let v = p.conditions.entry(id).or_insert(value);
            *v = (*v).max(value);
        }
    }
    p.notes = n.notes;
    out.off = new.off;
    out.off.truncate(200);
    out.requests = new.requests;
    Ok(out)
}

/// Gegenstände dürfen nur weniger werden.
fn check_items(old: &Char, new: &Char) -> R {
    let ok = new.items.iter().all(|(k, i)| old.items.get(k).is_some_and(|o| i.qty <= o.qty && Item { qty: o.qty, ..i.clone() } == *o));
    if ok { Ok(()) } else { fail("Gegenstände kommen aus Kisten, von der Spielleitung oder über einen genehmigten Antrag.") }
}

/// Werte dürfen nur durch Verbrauch sinken (Lebenspunkte, Punkte); Notizen sind frei.
fn check_values(old: &Campaign, new: &Campaign, cid: &str) -> R {
    let (Some(a), Some(b)) = (old.chars.get(cid), new.chars.get(cid)) else { return Ok(()) };
    for key in a.values.keys().chain(b.values.keys()) {
        if a.values.get(key) == b.values.get(key) {
            continue;
        }
        let Some(f) = old.system.fields.iter().find(|f| f.id == *key) else { return fail("Dieses Feld gibt es nicht.") };
        let ok = match (field_value(old, cid, key), field_value(new, cid, key)) {
            _ if matches!(f.kind.as_str(), "text" | "long") => true,
            (Some(FieldValue::Bar { cur, max }), Some(FieldValue::Bar { cur: c, max: m })) => c <= cur && m == max,
            (Some(FieldValue::Num(x)), Some(FieldValue::Num(y))) => y == x || (y <= x && (f.kind == "pips" || f.id == "vorl")),
            (x, y) => x == y,
        };
        if !ok {
            return Err(format!("„{}“ kann nur die Spielleitung erhöhen oder ändern.", f.name));
        }
    }
    Ok(())
}

fn check_change(old: &Campaign, next: &mut Campaign, cid: &str, pid: &str) -> R {
    let (Some(a), Some(b)) = (old.chars.get(cid), next.chars.get(cid)) else { return Ok(()) };
    check_items(a, b)?;
    check_values(old, next, cid)?;
    let sheet_changed = a.sheet != b.sheet;
    let items_changed = a.items != b.items;
    if !sheet_changed && (!items_changed || a.sheet.is_empty()) {
        return Ok(());
    }
    let Some(before) = Bogen::parse(&a.sheet) else { return fail("Einen Bogen legt für diese Figur nur die Spielleitung an.") };
    let grants: Vec<Proposal> = serde_json::from_str(&a.grants).unwrap_or_default();
    let cat = before.catalog();
    let now_hp = health(old, cid, &before.effective(Some(a), &grants, &cat));
    let bogen = if sheet_changed {
        let Some(sent) = Bogen::parse(&b.sheet) else { return fail("Der Charakterbogen ist nicht lesbar.") };
        merge(&before, sent, now_hp, released_level(a), pid, cid)?
    } else {
        before.clone()
    };
    let sheet = bogen.effective_in(old, Some(b), &grants, &cat);
    let hp = if sheet_changed { bogen.play.hp } else { health(next, cid, &sheet) };
    if sheet_changed {
        if let Some(ch) = next.chars.get_mut(cid) {
            ch.sheet = bogen.text();
        }
    }
    write(next, cid, &sheet, &cat, hp);
    Ok(())
}

/// Werte und selbst erzeugte Angriffe neu eintragen, nachdem sich die Sachen geändert haben.
pub(crate) fn refresh(state: &mut Campaign, cid: &str) {
    let Some(ch) = state.chars.get(cid) else { return };
    let Some(bogen) = Bogen::parse(&ch.sheet) else { return };
    let grants: Vec<Proposal> = serde_json::from_str(&ch.grants).unwrap_or_default();
    let cat = bogen.catalog();
    let sheet = bogen.effective_in(state, Some(ch), &grants, &cat);
    let hp = health(state, cid, &sheet);
    write(state, cid, &sheet, &cat, hp);
}

fn write(state: &mut Campaign, cid: &str, sheet: &Sheet, cat: &Catalog, hp: i32) {
    let (values, items) = core_parts(state, cid, sheet, cat, hp.min(sheet.stats.hp_max));
    let Some(ch) = state.chars.get_mut(cid) else { return };
    ch.values.extend(values);
    // selbst erzeugte Angriffe und Zauber ersetzen
    let equal = |a: &Item, b: &Item| a.name == b.name && a.roll == b.roll && a.text == b.text;
    let wanted: Vec<Item> = items.into_iter().filter(|i| i.cat == "skill").collect();
    ch.items.retain(|_, i| i.cat != "skill" || !GENERATED.iter().any(|p| i.name.starts_with(p)) || wanted.iter().any(|w| equal(w, i)));
    for w in wanted {
        if !ch.items.values().any(|i| equal(&w, i)) {
            let id = uid("i", 10);
            ch.items.insert(id.clone(), Item { id, ..w });
        }
    }
}
