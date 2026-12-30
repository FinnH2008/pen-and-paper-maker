//! `view_for`: was ein Spieler sehen darf. Grundsatz: nur ausdrücklich Erlaubtes geht raus (Positivliste) –
//! jeder Eintrag wird neu aufgebaut, unbekannte Felder (`extra`) fallen weg.
use crate::state::*;
use crate::story::{available_choices, fill_vars};

fn scene_view(scene: &Scene, pid: &str, mine: &dyn Fn(&str) -> bool) -> Scene {
    let fog_on = scene.fog.mode != "off";
    let lit = |x: i64, y: i64| !fog_on || crate::vision::cell(&scene.fog.rows, x, y) == Some('1');
    let sees = |t: &Token| sees(scene, t);
    let rows = scene
        .rows
        .iter()
        .enumerate()
        .map(|(y, r)| r.chars().enumerate().map(|(x, c)| if !lit(x as i64, y as i64) { '?' } else if c == 'Q' { 'D' } else { c }).collect())
        .collect();
    let (w, h) = (scene.w as i64, scene.h as i64);
    // Zeichnungen, die vollständig im Verdeckten liegen, könnten Geheimnisse verraten.
    let visible_draw = |d: &Draw| {
        if !fog_on || d.by == pid {
            return true;
        }
        let p = &d.pts;
        let at = |v: f64| v.floor() as i64;
        if (d.kind == "rect" || d.kind == "circle") && p.len() >= 4 {
            let (x0, x1, y0, y1) = if d.kind == "circle" {
                let r = crate::util::hypot(p[2] - p[0], p[3] - p[1]);
                (p[0] - r, p[0] + r, p[1] - r, p[1] + r)
            } else {
                (p[0].min(p[2]), p[0].max(p[2]), p[1].min(p[3]), p[1].max(p[3]))
            };
            return (at(y0).max(0)..=at(y1).min(h - 1)).any(|y| (at(x0).max(0)..=at(x1).min(w - 1)).any(|x| lit(x, y)));
        }
        p.as_chunks::<2>().0.iter().any(|&[x, y]| lit(at(x), at(y)))
    };
    Scene {
        id: scene.id.clone(),
        name: scene.name.clone(),
        w: scene.w,
        h: scene.h,
        rows,
        bg: scene.bg.clone(),
        grid: scene.grid.clone(),
        fog: scene.fog.clone(),
        tint: scene.tint.clone(),
        weather: scene.weather.clone(),
        tokens: scene
            .tokens
            .iter()
            .filter(|(_, t)| mine(&t.char) || sees(t))
            .map(|(k, t)| (k.clone(), Token { link: None, extra: ["by", "bag"].iter().filter_map(|k| t.extra.get_key_value(*k)).map(|(k, v)| (k.clone(), v.clone())).collect(), loot: t.loot.as_ref().map(loot_view), ..t.clone() }))
            .collect(),
        draws: scene.draws.iter().filter(|(_, d)| visible_draw(d)).map(|(k, d)| (k.clone(), d.clone())).collect(),
        extra: Extra::new(),
    }
}

/// Was in einer Kiste liegt, sieht man erst, wenn sie offen ist.
fn loot_view(l: &Loot) -> Loot {
    let items = if l.state == "open" { l.items.iter().map(|(k, i)| (k.clone(), i.without_secrets())).collect() } else { Coll::new() };
    Loot { state: l.state.clone(), items }
}

/// Nicht versteckt und der Mittelpunkt ist aufgedeckt.
fn sees(scene: &Scene, t: &Token) -> bool {
    let x = (scene.w as i64 - 1).min(t.x.floor() as i64);
    let y = (scene.h as i64 - 1).min(t.y.floor() as i64);
    !t.hidden && (scene.fog.mode == "off" || crate::vision::cell(&scene.fog.rows, x, y) == Some('1'))
}

/// Figuren, die für eine vorbereitete Szene angelegt wurden (`ort`), kennt die Gruppe erst, wenn sie dort war.
fn veiled(state: &Campaign, ch: &Char) -> bool {
    let Some(sid) = ch.extra.get("ort").and_then(|v| v.as_str()) else { return false };
    let here = || state.scenes.get(&state.scene).is_some_and(|s| s.tokens.values().any(|t| t.char == ch.id && !t.hidden));
    state.scenes.contains_key(sid) && sid != state.scene && state.world.visited.get(sid) != Some(&true) && !here()
}

fn char_view(state: &Campaign, ch: &Char, mine: bool) -> Option<Char> {
    let talk = ch.shared && ch.ai.as_ref().is_some_and(|a| a.on);
    if mine {
        // Freigaben der Spielleitung sieht man an der eigenen Figur
        let extra = keep(&ch.extra, &["frei", "pruefen", "darf"]);
        let items = ch.items.iter().map(|(k, i)| (k.clone(), i.without_secrets())).collect();
        return Some(Char { gm: String::new(), ai: None, extra, items, talk, partial: false, ..ch.clone() });
    }
    if ch.kind != "pc" && (!ch.shared || veiled(state, ch)) {
        return None;
    }
    let bars = state.system.fields.iter().filter(|f| ch.kind == "pc" && f.kind == "bar").filter_map(|f| ch.values.get(&f.id).map(|v| (f.id.clone(), v.clone())));
    Some(Char {
        id: ch.id.clone(),
        name: ch.name.clone(),
        kind: ch.kind.clone(),
        art: ch.art.clone(),
        color: ch.color.clone(),
        desc: ch.desc.clone(),
        owners: ch.owners.clone(),
        shared: ch.shared,
        values: bars.collect(),
        items: Coll::new(),
        sheet: String::new(),
        grants: String::new(),
        gm: String::new(),
        folder: String::new(),
        ai: None,
        talk,
        partial: true,
        extra: Extra::new(),
    })
}

fn story_view(state: &Campaign) -> Story {
    let story = &state.story;
    let mut out = Story { shown: story.shown, ..Story::default() };
    let Some(node) = story.nodes.get(&story.current).filter(|_| story.shown) else { return out };
    let choices: Vec<CardChoice> = available_choices(state, node).iter().map(|c| CardChoice { id: c.id.clone(), text: fill_vars(&c.text, &story.vars) }).collect();
    out.votes = story.votes.iter().filter(|(_, v)| choices.iter().any(|c| c.id == **v)).map(|(k, v)| (k.clone(), v.clone())).collect();
    out.card = Some(Card {
        id: node.id.clone(),
        title: fill_vars(&node.title, &story.vars),
        text: fill_vars(&node.text, &story.vars),
        art: node.art.clone(),
        kind: node.kind.clone(),
        choices,
    });
    out
}

fn combat_view(state: &Campaign, mine: &dyn Fn(&str) -> bool) -> Combat {
    let cb = &state.combat;
    let scene = state.scenes.get(&state.scene);
    let visible = |e: &Combatant| {
        if e.hidden {
            return false; // vor Kampfbeginn und Verdeckte bleiben geheim
        }
        let Some(scene) = scene else { return true };
        let linked: Vec<&Token> = scene
            .tokens
            .values()
            .filter(|t| if !e.token.is_empty() { t.id == e.token } else { !e.char.is_empty() && t.char == e.char })
            .collect();
        if !linked.is_empty() && !mine(&e.char) && !linked.iter().any(|t| sees(scene, t)) {
            // Helden kennt man auch im Nebel, ausdrücklich versteckte Figuren nie.
            if state.chars.get(&e.char).is_none_or(|c| c.kind != "pc") || linked.iter().all(|t| t.hidden) {
                return false;
            }
        }
        true
    };
    let list: Coll<Combatant> = cb.list.iter().filter(|(_, e)| cb.on && visible(e)).map(|(k, e)| (k.clone(), e.clone())).collect();
    let turn = if list.contains_key(&cb.turn) { cb.turn.clone() } else { String::new() };
    Combat { on: cb.on, round: cb.round, turn, list }
}

/// Sicht des Spielers `pid`: gleiche Form wie der Zustand, `view = true`.
pub fn view_for(state: &Campaign, pid: &str) -> Campaign {
    let mine = |cid: &str| state.chars.get(cid).and_then(|c| c.owners.get(pid)) == Some(&true);
    let scene = state.scenes.get(&state.scene);
    let voice_fx = std::iter::once("gm")
        .chain(state.players.keys().map(String::as_str))
        .filter_map(|id| Some((id.to_string(), voice_effect_for(state, id))).filter(|x| !x.1.is_empty()))
        .collect();
    let out = Campaign {
        v: state.v,
        id: state.id.clone(),
        name: state.name.clone(),
        created: state.created,
        updated: state.created,
        view: true,
        // Spielregeln, die die App der Mitspieler kennen muss
        settings: Settings { extra: keep(&state.settings.extra, &["startLevel", "itemRules", crate::carry::MODE_KEY]), ..state.settings.clone() },
        system: System { id: String::new(), extra: Extra::new(), ..state.system.clone() },
        players: state.players.iter().map(|(k, p)| {
            // nur die eigene Freigabe für eine weitere Figur
            let extra = if k == pid { keep(&p.extra, &["weitereFigur"]) } else { Extra::new() };
            (k.clone(), Player { secret: String::new(), extra, ..p.clone() })
        }).collect(),
        chars: state.chars.iter().filter_map(|(k, c)| Some((k.clone(), char_view(state, c, mine(k))?))).collect(),
        scenes: scene.map(|s| Coll::from([(state.scene.clone(), scene_view(s, pid, &mine))])).unwrap_or_default(),
        scene: if scene.is_some() { state.scene.clone() } else { String::new() },
        story: story_view(state),
        handouts: state
            .handouts
            .iter()
            .filter(|(_, h)| h.to.as_ref().is_some_and(|t| t.includes(pid)))
            .map(|(k, h)| (k.clone(), Handout { to: None, ..h.clone() }))
            .collect(),
        notes: Coll::new(),
        library: Coll::new(),
        deals: state.deals.iter().filter(|(_, d)| [&d.a.char, &d.b.char].iter().any(|c| crate::can_control(state, &crate::Actor::player(pid), c))).map(|(k, d)| {
            let mut d = d.clone();
            d.a.items.iter_mut().chain(&mut d.b.items).for_each(|i| *i = i.without_secrets());
            (k.clone(), d)
        }).collect(),
        // ein abgeänderter Vorschlag verrät nicht, was die Spielleitung heimlich dazutat
        proposals: state.proposals.iter().filter(|(_, p)| p.from == pid).map(|(k, p)| (k.clone(), Proposal { item: p.item.without_secrets(), ..p.clone() })).collect(),
        tables: Coll::new(),
        board: Coll::new(), // Soundboard gehört der Spielleitung
        combat: combat_view(state, &mine),
        audio: state.audio.clone(),
        // Verdeckte Einträge sieht nur, wer sie selbst gewürfelt hat; Geflüster nur Absender und Empfänger.
        log: state
            .log
            .iter()
            .filter(|(_, e)| e.from == pid || !(e.hidden || e.to.as_ref().is_some_and(|t| t.get(pid) != Some(&true))))
            .map(|(k, e)| (k.clone(), e.clone()))
            .collect(),
        journal: state.journal.iter().filter(|(_, j)| j.shared).map(|(k, j)| (k.clone(), j.clone())).collect(),
        quests: state
            .quests
            .iter()
            .filter(|(_, q)| q.shared)
            .map(|(k, q)| (k.clone(), Quest { gm: String::new(), steps: q.steps.iter().filter(|s| !s.hidden).cloned().collect(), ..q.clone() }))
            .collect(),
        vc: state.vc.clone(),
        world: crate::world::view(state),
        voice_fx,
        extra: Extra::new(),
    };
    let seen: Vec<&str> = out.scenes.values().flat_map(|s| s.tokens.keys().map(String::as_str)).collect();
    let mut extra = crate::proben::view(state, pid, &seen);
    extra.extend(crate::shop::view(state, pid, &seen).map(|v| (crate::shop::KEY.to_string(), v)));
    extra.extend(crate::wish::view(state, pid).map(|v| (crate::wish::KEY.to_string(), v)));
    Campaign { extra, ..out }
}

fn keep(extra: &Extra, keys: &[&str]) -> Extra {
    keys.iter().filter_map(|k| Some((k.to_string(), extra.get(*k)?.clone()))).collect()
}
