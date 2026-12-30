//! Freie Spieleraktionen (`wish.*`), beim Gastgeber geprüft. `wish.ask`: sagen, was die Figur tut.
//! `wish.cancel`: zurückziehen bzw. ablehnen. Nur Spielleitung: `wish.go` (annehmen, mit Probe oder ohne) und
//! `wish.done` (Folgen sind eingetreten). Welche Folgen möglich sind, prüft die App des Gastgebers.
use crate::fight::Run;
use pnp_core::proben::{self, Goal};
use pnp_core::util::uid;
use pnp_core::wish::{self, Wish, DONE, KEY, OPEN, PLANS, READY, REFUSED, ROLL};
use pnp_core::{view_for, Actor, LogEntry};
use serde_json::{json, Value};

type R<T = ()> = Result<T, String>;

const TEXT_MAX: usize = 300;
const RESULT_MAX: usize = 600;
const PLAN_MAX: usize = 8_000;
const MAX_WISHES: usize = 12;

fn text<'v>(a: &'v Value, key: &str) -> &'v str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Eine Zeile ohne Steuerzeichen, höchstens `max` Zeichen.
fn line(s: &str, max: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim().to_string()
}

impl Run<'_, '_, '_> {
    pub(crate) fn wish(&mut self, kind: &str, a: &Value) -> R {
        let mut list = wish::list(&self.state);
        let id = text(a, "id");
        let at = |list: &[Wish]| list.iter().position(|w| w.id == id).ok_or_else(|| "Dieses Vorhaben gibt es nicht mehr.".to_string());
        match kind {
            "wish.ask" => {
                let w = self.new_wish(a, &list)?;
                // was noch auf die Spielleitung wartet, ersetzt das Neue
                let mut old = Vec::new();
                list.retain(|o| {
                    let replaced = o.char == w.char && (o.status == OPEN || o.settled());
                    if replaced {
                        old.push(o.id.clone());
                    }
                    !replaced
                });
                old.iter().for_each(|id| self.drop_plan(id));
                self.result = Some(w.id.clone().into());
                list.push(w);
            }
            "wish.cancel" => {
                let i = at(&list)?;
                let gm = self.actor.is_gm();
                let owner = list[i].by == self.actor.key() || pnp_core::can_control(&self.state, self.actor, &list[i].char);
                if !gm && !owner {
                    return Err("Das ist nicht dein Vorhaben.".into());
                }
                if list[i].settled() {
                    return Err("Das ist schon entschieden.".into());
                }
                // wer schon gewürfelt hat, kann sich nicht mehr herauswinden
                let probes = proben::list(&self.state);
                let rolled = probes.iter().any(|p| p.id == list[i].probe && !p.results.is_empty());
                if !gm && rolled {
                    return Err("Die Würfel sind schon gefallen.".into());
                }
                if list[i].status == ROLL && !rolled {
                    let rest = probes.into_iter().filter(|p| p.id != list[i].probe).collect();
                    crate::probe::save(&mut self.state, rest);
                }
                self.drop_plan(&list[i].id);
                // die Ablehnung soll die Person sehen, das Zurückziehen nicht
                if gm && list[i].by != "gm" {
                    list[i].status = REFUSED.into();
                } else {
                    list.remove(i);
                }
            }
            "wish.go" => {
                self.gm()?;
                let i = at(&list)?;
                if list[i].status != OPEN {
                    return Err("Das ist schon entschieden.".into());
                }
                let plan = a.get("plan").cloned().unwrap_or(Value::Null);
                if !plan.is_object() || plan.to_string().len() > PLAN_MAX {
                    return Err("Die Folgen sind nicht lesbar.".into());
                }
                if let Some(check) = a.get("probe").filter(|c| c.is_object()) {
                    let mut ask = check.clone();
                    ask["chars"] = json!([list[i].char]);
                    ask["reason"] = line(&list[i].text, 80).into();
                    ask["vs"] = "".into();
                    let mut p = self.ask(&ask)?;
                    p.once = true;
                    p.goal = Some(Goal { art: "vorhaben".into(), scene: list[i].scene.clone(), token: list[i].id.clone(), ..Goal::default() });
                    (list[i].status, list[i].probe) = (ROLL.into(), p.id.clone());
                    let mut probes = proben::list(&self.state);
                    self.sys(format!("{} versucht: „{}“ – Probe auf {}.", self.name(&list[i].char), list[i].text, crate::probe::check_name(&p.kind, &p.what)), list[i].scene != self.state.scene);
                    probes.push(p);
                    crate::probe::save(&mut self.state, probes);
                } else {
                    list[i].status = READY.into();
                }
                let mut plans = wish::plans(&self.state);
                plans.insert(list[i].id.clone(), plan);
                self.state.extra.insert(PLANS.into(), json!(plans));
            }
            "wish.done" => {
                self.gm()?;
                let i = at(&list)?;
                if list[i].status != ROLL && list[i].status != READY {
                    return Err("Das ist nicht angenommen.".into());
                }
                let told = line(text(a, "text"), RESULT_MAX);
                let w = &mut list[i];
                (w.status, w.success, w.result) = (DONE.into(), a.get("success").and_then(Value::as_bool), told.clone());
                let (cid, hidden, did) = (w.char.clone(), w.scene != self.state.scene, w.text.clone());
                self.drop_plan(id);
                if !told.is_empty() {
                    let entry = LogEntry { kind: "story".into(), name: format!("{}: {did}", self.name(&cid)), text: told, hidden, ..LogEntry::default() };
                    pnp_core::add_log(&mut self.state, entry, self.env.now);
                }
            }
            _ => return Err("Unbekannte Aktion.".into()),
        }
        while list.len() > MAX_WISHES {
            let i = list.iter().position(Wish::settled).unwrap_or(0);
            let id = list.remove(i).id;
            self.drop_plan(&id);
        }
        if list.is_empty() {
            self.state.extra.remove(KEY);
        } else {
            self.state.extra.insert(KEY.into(), json!(list));
        }
        Ok(())
    }

    fn drop_plan(&mut self, id: &str) {
        let mut plans = wish::plans(&self.state);
        if plans.shift_remove(id).is_some() {
            if plans.is_empty() {
                self.state.extra.remove(PLANS);
            } else {
                self.state.extra.insert(PLANS.into(), json!(plans));
            }
        }
    }

    /// Alles aus der Nachricht ist ungeprüft.
    fn new_wish(&self, a: &Value, list: &[Wish]) -> R<Wish> {
        let cid = text(a, "char");
        if !pnp_core::can_control(&self.state, self.actor, cid) {
            return Err("Diese Figur gehört dir nicht.".into());
        }
        let ch = self.state.chars.get(cid).ok_or("Diese Figur gibt es nicht.")?;
        let player = match self.actor {
            Actor::Player(p) => Some(p),
            Actor::Gm => None,
        };
        if player.is_some() && ch.kind != "pc" {
            return Err("Nur Heldenfiguren handeln so.".into());
        }
        if list.iter().any(|w| w.char == cid && (w.status == ROLL || w.status == READY)) {
            return Err("Bring erst das Angefangene zu Ende (würfeln).".into());
        }
        let said = line(text(a, "text"), TEXT_MAX);
        if said.chars().count() < 3 {
            return Err("Schreib, was deine Figur tut.".into());
        }
        let sid = match text(a, "scene") {
            "" => self.state.scene.as_str(),
            s => s,
        };
        let sc = self.state.scenes.get(sid).ok_or("Diese Karte gibt es nicht.")?;
        if player.is_some() && sid != self.state.scene {
            return Err("Diese Karte ist gerade nicht offen.".into());
        }
        let seen = player.map(|p| view_for(&self.state, p));
        let mut token = text(a, "token").to_string();
        // nur, was die Person selbst sieht
        let visible = seen.as_ref().is_none_or(|v| v.scenes.get(sid).is_some_and(|s| s.tokens.contains_key(&token)));
        if !token.is_empty() && !(sc.tokens.contains_key(&token) && visible) {
            token.clear();
        }
        let lit = |x: i64, y: i64| player.is_none() || sc.fog.mode == "off" || pnp_core::vision::cell(&sc.fog.rows, x, y) == Some('1');
        let cell = a["x"].as_i64().zip(a["y"].as_i64()).filter(|&(x, y)| x >= 0 && y >= 0 && (x as usize) < sc.w && (y as usize) < sc.h && lit(x, y));
        let by = self.actor.key().to_string();
        let n = list.iter().map(|w| w.n).max().unwrap_or(0).wrapping_add(1);
        Ok(Wish { id: uid("w", 8), by, char: cid.into(), text: said, scene: sid.into(), cell: cell.filter(|_| token.is_empty()), token, status: OPEN.into(), n, ..Wish::default() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{Campaign, Env, Player, Token};

    fn run(c: &mut Campaign, actor: &Actor, a: Value) -> R {
        crate::fight::apply(c, &a, actor, &mut Env::new(), &|_, _| None).map(drop)
    }

    fn table() -> (Campaign, String, Actor) {
        let mut c = pnp_core::data::demo_campaign();
        let hero = c.chars.values().find(|x| x.kind == "pc").unwrap().id.clone();
        let p = Player { id: "p1".into(), name: "Ada".into(), ..Player::default() };
        c.players.insert(p.id.clone(), p);
        c.chars[&hero].owners.insert("p1".into(), true);
        let sc = &mut c.scenes[&c.scene.clone()];
        sc.fog.mode = "off".into();
        sc.tokens.insert("geheim".into(), Token { id: "geheim".into(), layer: "prop".into(), name: "Falle".into(), hidden: true, ..Token::new() });
        (c, hero, Actor::player("p1"))
    }

    #[test]
    fn sagen_annehmen_wuerfeln_erzaehlen() {
        let (mut c, hero, p1) = table();
        run(&mut c, &p1, json!({ "type": "wish.ask", "char": hero, "text": "Ich  trete\ndie Tür ein", "token": "geheim" })).unwrap();
        let w = wish::list(&c).remove(0);
        // Verstecktes lässt sich nicht als Ziel unterschieben
        assert_eq!((w.text.as_str(), w.status.as_str(), w.token.as_str()), ("Ich trete die Tür ein", OPEN, ""));
        // Ein Spieler kann weder annehmen noch Ergebnisse erfinden
        for a in [json!({ "type": "wish.go", "id": w.id, "plan": {} }), json!({ "type": "wish.done", "id": w.id, "text": "Alles Gold ist mein" })] {
            assert!(run(&mut c, &p1, a).is_err());
        }
        let go = json!({ "type": "wish.go", "id": w.id, "plan": { "secret": "GEHEIMPLAN" }, "probe": { "kind": "fertigkeit", "what": "athletik", "dc": 15 } });
        run(&mut c, &Actor::Gm, go).unwrap();
        let w = wish::list(&c).remove(0);
        let probe = proben::list(&c).remove(0);
        assert_eq!((w.status.as_str(), probe.once, probe.chars.clone()), (ROLL, true, vec![hero.clone()]));
        let view = view_for(&c, "p1");
        assert!(!serde_json::to_string(&view).unwrap().contains("GEHEIMPLAN"), "Folgen verraten");
        assert_eq!(wish::list(&view).len(), 1);
        // neues Vorhaben erst nach dem Würfeln
        assert!(run(&mut c, &p1, json!({ "type": "wish.ask", "char": hero, "text": "Ich laufe weg" })).is_err());
        run(&mut c, &p1, json!({ "type": "probe.roll", "id": probe.id, "char": hero })).unwrap();
        assert!(run(&mut c, &p1, json!({ "type": "probe.reroll", "id": probe.id, "char": hero })).is_err());
        assert!(run(&mut c, &p1, json!({ "type": "wish.cancel", "id": w.id })).is_err());
        run(&mut c, &Actor::Gm, json!({ "type": "wish.done", "id": w.id, "success": true, "text": "Die Tür kracht auf." })).unwrap();
        assert_eq!(wish::list(&c)[0].status, DONE);
        assert!(wish::plans(&c).is_empty());
        assert!(c.log.values().any(|e| e.kind == "story" && e.text == "Die Tür kracht auf."));
    }

    #[test]
    fn nur_eigene_figuren_und_ablehnen() {
        let (mut c, hero, p1) = table();
        let other = c.chars.values().find(|x| x.kind == "npc").unwrap().id.clone();
        assert!(run(&mut c, &p1, json!({ "type": "wish.ask", "char": other, "text": "Ich gebe auf" })).is_err());
        assert!(run(&mut c, &p1, json!({ "type": "wish.ask", "char": hero, "text": " " })).is_err());
        run(&mut c, &p1, json!({ "type": "wish.ask", "char": hero, "text": "Ich klettere aufs Dach" })).unwrap();
        run(&mut c, &p1, json!({ "type": "wish.ask", "char": hero, "text": "Ich klettere doch nicht" })).unwrap();
        let list = wish::list(&c);
        assert_eq!(list.len(), 1);
        run(&mut c, &Actor::Gm, json!({ "type": "wish.cancel", "id": list[0].id })).unwrap();
        assert_eq!(wish::list(&c)[0].status, REFUSED);
    }
}
