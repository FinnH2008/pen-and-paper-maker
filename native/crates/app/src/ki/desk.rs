//! Der Tisch der Spielleitung für freie Vorhaben: je offenem Vorhaben eine Karte (Vorschlag nach Stichwörtern,
//! dann vom Modell), nach dem Würfeln die Folgen anwenden und erzählen. Läuft auch ganz ohne Modell.
use super::wish::{self, Choice, Effect, Plan};
use super::{Info, Job, Motor, WishJob};
use crate::session::Session;
use pnp_core::proben;
use pnp_core::wish::{self as wishes, Wish, OPEN, READY, ROLL};
use pnp_core::Campaign;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// So lange rollen erst die Würfel, bevor etwas geschieht.
const SUSPENSE: Duration = Duration::from_millis(2200);

pub struct Card {
    pub wish: Wish,
    pub plan: Plan,
    /// das Modell überlegt noch
    pub thinking: bool,
    /// der Vorschlag stammt vom Modell
    pub ai: bool,
    /// die Spielleitung hat selbst Hand angelegt: nichts mehr überschreiben
    pub edited: bool,
    /// Vorschlag des Modells, noch nicht übernommen (nichts soll unter dem Mauszeiger wegspringen)
    pub offered: Option<Plan>,
}

impl Card {
    pub fn take_offer(&mut self) {
        if let Some(plan) = self.offered.take() {
            (self.plan, self.ai, self.edited) = (plan, true, false);
        }
    }
}

/// Wege und Gefühle, die nach dem Eintreten zu zeigen sind
#[derive(Default)]
pub struct Stage {
    pub walks: Vec<(String, Vec<Value>)>,
    pub moods: Vec<(String, &'static str)>,
}

#[derive(Default)]
pub struct Desk {
    pub cards: Vec<Card>,
    /// gewürfelt: (wann es geschieht, gelungen)
    due: HashMap<String, (Instant, bool)>,
}

pub(super) fn job(state: &Campaign, card: &Card) -> WishJob {
    let w = &card.wish;
    let hero = state.chars.get(&w.char).map_or_else(String::new, |c| match c.desc.trim() {
        "" => c.name.clone(),
        d => format!("{} ({})", c.name, pnp_core::util::cut(d, 60)),
    });
    let mut checks: Vec<String> = pnp_rules::probe::skills().into_iter().map(|s| s.1).collect();
    checks.push("Wahrnehmung".into());
    let effects = wish::offer(state, w, &card.plan.aim).into_iter().filter(|c| c.model).map(|c: Choice| (c.key, c.label)).collect();
    WishJob { id: w.id.clone(), checks, effects, scene: wish::brief(state, w, &card.plan.aim), hero, text: w.text.clone() }
}

impl Desk {
    /// `brain`: ein Modell ist geladen oder wird es gerade
    pub fn tick(&mut self, session: &mut Session, motor: &mut Motor, info: &Info, brain: bool) -> Stage {
        let list = wishes::list(&session.state);
        self.cards.retain(|c| list.iter().any(|w| w.id == c.wish.id && w.status == OPEN));
        self.due.retain(|id, _| list.iter().any(|w| w.id == *id && w.status == ROLL));
        for w in list.iter().filter(|w| w.status == OPEN) {
            if !self.cards.iter().any(|c| c.wish.id == w.id) {
                let plan = wish::guess(&session.state, w);
                let mut card = Card { wish: w.clone(), plan, thinking: false, ai: false, edited: false, offered: None };
                if brain {
                    card.thinking = true;
                    motor.submit(Job::Wish(Box::new(job(&session.state, &card))));
                }
                self.cards.push(card);
            }
        }
        if !brain {
            self.cards.iter_mut().for_each(|c| c.thinking = false);
        }

        let mut stage = Stage::default();
        let now = Instant::now();
        let probes = proben::list(&session.state);
        for w in list.into_iter().filter(|w| w.status == ROLL || w.status == READY) {
            if w.status == READY {
                self.happen(session, motor, info, &w, true, &mut stage);
                continue;
            }
            let probe = probes.iter().find(|p| p.id == w.probe);
            if let Some(degree) = probe.and_then(|p| p.results.get(&w.char)).and_then(|o| o.degree) {
                self.due.entry(w.id.clone()).or_insert((now + SUSPENSE, degree >= 2));
            }
            match self.due.get(&w.id) {
                // auch wenn die Probe inzwischen weggeräumt ist: der Wurf gilt
                Some(&(at, success)) if now >= at => {
                    self.due.remove(&w.id);
                    self.happen(session, motor, info, &w, success, &mut stage);
                }
                // die Probe wurde verworfen, bevor jemand gewürfelt hat
                None if probe.is_none() => {
                    session.dispatch(json!({ "type": "wish.cancel", "id": w.id }));
                }
                _ => {}
            }
        }
        stage
    }

    fn happen(&mut self, session: &mut Session, motor: &mut Motor, info: &Info, w: &Wish, success: bool, stage: &mut Stage) {
        let plan: Plan = wishes::plans(&session.state).get(&w.id).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let out = wish::resolve(&session.state, w, &plan, success);
        let text = wish::story(&session.state, w, &plan, success, &out);
        let shown = w.scene == session.state.scene;
        let rev = session.rev;
        // zuerst abhaken: so treten die Folgen nie zweimal ein
        session.dispatch(json!({ "type": "wish.done", "id": w.id, "success": success, "text": text }));
        if session.rev == rev {
            return;
        }
        for action in out.actions {
            session.dispatch(action);
        }
        stage.walks.extend(out.walks);
        stage.moods.extend(out.moods);
        if shown && info.tts {
            motor.submit(Job::Tell { text });
        }
    }

    pub fn propose(&mut self, state: &Campaign, id: &str, raw: Option<&wish::Raw>) {
        let Some(card) = self.cards.iter_mut().find(|c| c.wish.id == id) else { return };
        card.thinking = false;
        if let Some(raw) = raw {
            card.offered = Some(wish::from_model(state, &card.wish, &card.plan, raw));
        }
    }

    pub fn ask_again(&mut self, state: &Campaign, motor: &mut Motor, id: &str) {
        let Some(card) = self.cards.iter_mut().find(|c| c.wish.id == id && !c.thinking) else { return };
        (card.thinking, card.edited) = (true, false);
        motor.submit(Job::Wish(Box::new(job(state, card))));
    }

    /// Annehmen: mit Probe an die Figur, sonst tritt es gleich ein.
    pub fn accept(&mut self, session: &mut Session, id: &str) {
        let Some(card) = self.cards.iter().find(|c| c.wish.id == id) else { return };
        let probe = card.plan.check.as_ref().map(|c| json!({ "kind": c.kind, "what": c.what, "tag": c.tag, "dc": c.dc, "secret": c.secret }));
        let mut plan = card.plan.clone();
        if probe.is_none() {
            plan.failure = Vec::<Effect>::new();
        }
        session.dispatch(json!({ "type": "wish.go", "id": id, "probe": probe, "plan": plan }));
    }

    pub fn discard(&mut self, session: &mut Session, id: &str) {
        session.dispatch(json!({ "type": "wish.cancel", "id": id }));
    }

    /// Wann spätestens wieder nachgesehen werden muss
    pub fn wait(&self) -> Option<Duration> {
        self.due.values().map(|d| d.0).min().map(|t| t.saturating_duration_since(Instant::now()))
    }
}
