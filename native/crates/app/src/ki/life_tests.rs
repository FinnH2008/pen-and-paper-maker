use super::*;
use crate::ki::life_data::{NpcLife, Rules};
use pnp_core::{Actor, Env};
use serde_json::json;

const STEP: u64 = 250;

/// Leere Stube 20×14, ohne Nebel; Figuren werden mit `npc`/`hero` hineingestellt.
struct Stube {
    c: Campaign,
    life: Life,
    now: u64,
    held: BTreeSet<String>,
    talking: BTreeMap<String, String>,
    /// alles, was geschah
    log: Vec<(u64, Cmd)>,
    bubbles: Vec<(u64, String, Bubble)>,
}

impl Stube {
    fn new(seed: u32) -> Stube {
        let mut c = pnp_core::data::demo_campaign();
        crate::sheet::demo_heroes(&mut c);
        let sid = c.scene.clone();
        c.chars.retain(|_, ch| ch.kind == "pc");
        let sc = &mut c.scenes[&sid];
        (sc.w, sc.h) = (20, 14);
        sc.rows = vec!["f".repeat(20); 14];
        sc.tint = "day".into();
        sc.fog.mode = "off".into();
        sc.tokens.clear();
        Stube { c, life: Life::seeded(seed), now: 1_000, held: BTreeSet::new(), talking: BTreeMap::new(), log: Vec::new(), bubbles: Vec::new() }
    }

    fn token(&mut self, id: &str, cid: &str, layer: &str, name: &str, x: i64, y: i64) {
        let t = Token { id: id.into(), char: cid.into(), layer: layer.into(), name: name.into(), x: x as f64 + 0.5, y: y as f64 + 0.5, ..Token::new() };
        let sid = self.c.scene.clone();
        self.c.scenes[&sid].tokens.insert(id.into(), t);
    }

    fn npc(&mut self, id: &str, desc: &str, x: i64, y: i64) {
        let mut ch = Char::new();
        (ch.id, ch.name, ch.kind, ch.desc, ch.shared) = (id.into(), id.into(), "npc".into(), desc.into(), true);
        ch.ai = Some(pnp_core::Ai { on: true, ..Default::default() });
        self.c.chars.insert(id.into(), ch);
        self.token(&format!("t{id}"), id, "token", id, x, y);
    }

    fn hero(&mut self, x: i64, y: i64) -> String {
        let id = self.c.chars.values().find(|x| x.kind == "pc").unwrap().id.clone();
        self.c.chars[&id].owners.insert("p1".into(), true);
        let name = self.c.chars[&id].name.clone();
        self.token("th", &id, "token", &name, x, y);
        id
    }

    fn at(&self, token: &str) -> Cell {
        cell_of(&self.c.scenes[&self.c.scene].tokens[token])
    }

    fn apply(&mut self, a: &Value) {
        let mut env = Env::new();
        crate::fight::apply(&mut self.c, a, &Actor::Gm, &mut env).unwrap_or_else(|e| panic!("{a}: {e}"));
    }

    fn step(&mut self, heard: &[(String, Value)]) -> Vec<Cmd> {
        self.now += STEP;
        let walking = BTreeSet::new();
        let t = Table { state: &self.c, now: self.now, held: &self.held, talking: &self.talking, walking: &walking };
        let cmds = self.life.tick(&t, heard);
        for cmd in &cmds {
            match cmd {
                Cmd::Walk { steps, .. } => steps.iter().for_each(|s| self.apply(s)),
                Cmd::Write(a) => self.apply(a),
                Cmd::Mood { .. } => {}
            }
            self.log.push((self.now, cmd.clone()));
        }
        for (id, b) in self.life.bubbles() {
            if !self.bubbles.iter().any(|x| x.2.n == b.n) {
                self.bubbles.push((self.now, id.clone(), b.clone()));
            }
        }
        cmds
    }

    fn run(&mut self, seconds: u64) {
        for _ in 0..seconds * 1000 / STEP {
            self.step(&[]);
        }
    }

    fn walks(&self) -> usize {
        self.log.iter().filter(|c| matches!(c.1, Cmd::Walk { .. })).count()
    }

    fn walked(&self, npc: &str) -> bool {
        self.log.iter().any(|c| matches!(&c.1, Cmd::Walk { npc: n, .. } if n == npc))
    }

    fn said(&self, npc: &str) -> Vec<&str> {
        self.bubbles.iter().filter(|b| b.1 == npc && !b.2.stage).map(|b| b.2.text.as_str()).collect()
    }

    fn set_life(&mut self, id: &str, life: NpcLife) {
        self.apply(&data::set_npc(id, &life));
    }
}

#[test]
fn gehen_umher_und_bleiben_in_der_naehe() {
    let mut s = Stube::new(1);
    s.npc("bea", "Marktfrau", 8, 6);
    s.token("fass", "", "prop", "Fass", 9, 6);
    s.run(1);
    for _ in 0..1200 {
        s.step(&[]);
        let c = s.at("tbea");
        assert!(steps(c, (8, 6)) <= 2, "{c:?}");
        assert_ne!(c, (9, 6), "nicht ins Fass");
    }
    assert!(s.walks() >= 5, "{}", s.walks());
    assert!(s.walks() <= 40, "nicht hibbelig: {}", s.walks());
    // ohne Helden in Sicht bleibt es still
    assert!(s.bubbles.is_empty(), "{:?}", s.bubbles);
}

#[test]
fn gleicher_zufall_gleicher_abend() {
    let play = |seed| {
        let mut s = Stube::new(seed);
        s.npc("bea", "Marktfrau", 8, 6);
        s.npc("jost", "Torwache", 12, 8);
        s.hero(3, 3);
        s.run(200);
        s.log.iter().map(|c| format!("{:?}", c)).collect::<Vec<_>>()
    };
    assert_eq!(play(7), play(7));
}

#[test]
fn stehen_still_wenn_sie_muessen() {
    let still = |f: &dyn Fn(&mut Stube)| {
        let mut s = Stube::new(2);
        s.npc("bea", "Marktfrau", 8, 6);
        f(&mut s);
        s.run(150);
        s
    };
    assert!(still(&|_| {}).walks() > 0);
    // die Spielleitung hat die Figur in der Hand
    assert_eq!(still(&|s| _ = s.held.insert("tbea".into())).walks(), 0);
    assert_eq!(still(&|s| _ = s.talking.insert("bea".into(), "p1".into())).walks(), 0);
    let fight = still(&|s| {
        s.hero(3, 3);
        s.c.combat.on = true;
    });
    assert_eq!((fight.walks(), fight.bubbles.iter().filter(|b| b.2.stage).count()), (0, 0));
    let off = still(&|s| {
        s.hero(6, 6);
        s.apply(&data::set_rules(&Rules { aus: true, ..Default::default() }));
    });
    assert!(off.walks() == 0 && off.bubbles.is_empty() && off.life.looks().is_empty());
    let pause = still(&|s| {
        s.hero(6, 6);
        s.apply(&data::set_rules(&Rules { pause: true, ..Default::default() }));
    });
    assert!(pause.walks() == 0 && pause.bubbles.is_empty());
    let single = still(&|s| {
        s.hero(6, 6);
        s.set_life("bea", NpcLife { aus: true, ..Default::default() });
    });
    assert!(single.walks() == 0 && single.bubbles.is_empty());
    assert_eq!(still(&|s| s.c.chars["bea"].ai.as_mut().unwrap().follow = true).walks(), 0);
    let locked = still(&|s| {
        let sid = s.c.scene.clone();
        s.c.scenes[&sid].tokens["tbea"].locked = true;
    });
    assert_eq!(locked.walks(), 0);
    let hidden = still(&|s| {
        s.hero(6, 6);
        let sid = s.c.scene.clone();
        s.c.scenes[&sid].tokens["tbea"].hidden = true;
    });
    assert!(hidden.walks() == 0 && hidden.bubbles.is_empty());
    let down = still(&|s| {
        let sid = s.c.scene.clone();
        s.c.scenes[&sid].tokens["tbea"].conds.insert("bewusstlos".into(), true);
    });
    assert_eq!(down.walks(), 0);
}

#[test]
fn versetzte_figur_hat_einen_neuen_platz() {
    let mut s = Stube::new(3);
    s.npc("bea", "Marktfrau", 8, 6);
    s.run(40);
    let sid = s.c.scene.clone();
    (s.c.scenes[&sid].tokens["tbea"].x, s.c.scenes[&sid].tokens["tbea"].y) = (15.5, 10.5);
    let moved = s.now;
    s.run(100);
    assert!(s.log.iter().all(|c| !matches!(c.1, Cmd::Walk { .. }) || c.0 <= moved || c.0 >= moved + SETTLE));
    assert!(steps(s.at("tbea"), (15, 10)) <= 2, "{:?}", s.at("tbea"));
    let heim = data::npc(&s.c.chars["bea"]).heim.unwrap();
    assert_eq!((heim.x, heim.y), (15, 10));
}

#[test]
fn gruesst_einmal_und_plaudert_sparsam() {
    let mut s = Stube::new(4);
    for (i, x) in [5, 7, 9, 11, 13].into_iter().enumerate() {
        s.npc(&format!("n{i}"), "Bauer", x, 5);
    }
    s.hero(8, 8);
    for _ in 0..240 * 4 {
        s.step(&[]);
        assert!(s.life.bubbles().len() <= 3);
    }
    let times: Vec<u64> = s.bubbles.iter().map(|b| b.0).collect();
    assert!(times.len() >= 5, "{times:?}");
    assert!(times.windows(2).all(|w| w[1] - w[0] >= CHATTER_GAP), "{times:?}");
    for i in 0..5 {
        let id = format!("n{i}");
        assert!(s.said(&id).len() <= 1, "{id}: {:?}", s.said(&id));
        let own: Vec<u64> = s.bubbles.iter().filter(|b| b.1 == id).map(|b| b.0).collect();
        assert!(own.windows(2).all(|w| w[1] - w[0] >= OWN_GAP), "{own:?}");
    }
    // nicht öfter als alle paar Sekunden etwas
    assert!(times.len() <= 240 / 5, "{}", times.len());
}

#[test]
fn begruesst_wieder_erst_nach_laengerer_abwesenheit_und_mit_namen() {
    let mut s = Stube::new(5);
    s.npc("bea", "Marktfrau", 4, 5);
    s.npc("x", "Bauer", 18, 12);
    s.set_life("x", NpcLife { aus: true, ..Default::default() });
    let hero = s.hero(6, 5);
    s.run(20);
    assert_eq!(s.said("bea").len(), 1);
    s.c.chars["bea"].extra.insert(data::TRUST.into(), json!({ "p1": { "w": 80 } }));
    let move_hero = |s: &mut Stube, x: f64| s.apply(&json!({ "type": "token.move", "scene": s.c.scene, "id": "th", "x": x, "y": 5.5 }));
    move_hero(&mut s, 19.5);
    s.run(20);
    move_hero(&mut s, 6.5);
    s.run(10);
    assert_eq!(s.said("bea").len(), 1, "kurz weg zählt nicht");
    move_hero(&mut s, 19.5);
    s.run(100);
    move_hero(&mut s, 6.5);
    s.run(20);
    let said = s.said("bea");
    let first = s.c.chars[&hero].name.split_whitespace().next().unwrap().to_string();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[1].contains(&first), "{said:?}");
}

#[test]
fn schaut_zur_gruppe_nur_mit_sichtlinie() {
    let mut s = Stube::new(6);
    s.npc("bea", "Marktfrau", 4, 5);
    s.npc("kai", "Bauer", 12, 5);
    let sid = s.c.scene.clone();
    for row in &mut s.c.scenes[&sid].rows {
        row.replace_range(10..11, "#");
    }
    s.hero(6, 5);
    s.run(1);
    assert_eq!(s.life.looks().get("bea"), Some(&(6.5, 5.5)));
    assert!(!s.life.looks().contains_key("kai"));
    s.run(30);
    assert!(s.said("kai").is_empty());
}

#[test]
fn waffe_gezogen_wache_kommt_scheue_weichen() {
    let mut s = Stube::new(8);
    s.npc("jost", "Torwache", 12, 5);
    s.npc("pim", "ein scheuer Schreiber", 7, 7);
    s.npc("bea", "Marktfrau", 4, 5);
    let hero = s.hero(6, 5);
    s.run(1);
    let draw = [("p1".to_string(), json!({ "type": "chat", "text": "Mira zieht ihr Schwert", "emote": true }))];
    let pim = s.at("tpim");
    s.step(&draw);
    // die Wache kommt, die Marktfrau ruft nach ihr oder mahnt, der Schreiber bringt Abstand zwischen sich und die Klinge
    assert!(steps(s.at("tjost"), (6, 5)) <= 1, "{:?}", s.at("tjost"));
    assert!(s.walked("pim") && s.at("tpim") != pim);
    assert!(!s.bubbles.is_empty() && s.life.bubbles().len() <= 2);
    assert!(s.log.iter().any(|c| matches!(c.1, Cmd::Mood { .. })));
    assert!(data::trust(&s.c.chars["jost"], "p1").w < 35);
    assert!(data::trust(&s.c.chars["jost"], &data::person_of(&s.c, &hero)).w < 35);
    // dieselbe Sache gleich noch einmal ändert nichts mehr
    let (n, walks) = (s.bubbles.len(), s.walks());
    s.step(&draw);
    assert_eq!((s.bubbles.len(), s.walks()), (n, walks));
}

#[test]
fn nur_wer_es_sieht_reagiert() {
    let mut s = Stube::new(9);
    s.npc("bea", "Marktfrau", 14, 5);
    let sid = s.c.scene.clone();
    for row in &mut s.c.scenes[&sid].rows {
        row.replace_range(10..11, "#");
    }
    s.hero(6, 5);
    s.run(1);
    s.step(&[("p1".into(), json!({ "type": "chat", "text": "Ich ziehe mein Schwert", "emote": true }))]);
    assert!(s.bubbles.is_empty() && s.log.iter().all(|c| !matches!(c.1, Cmd::Mood { .. })));
}

#[test]
fn ertappt_beim_stehlen_und_verletzte() {
    let mut s = Stube::new(10);
    s.npc("bea", "Marktfrau", 8, 5);
    let hero = s.hero(6, 5);
    s.run(1);
    let wish = json!([{ "id": "w1", "by": "p1", "char": hero, "text": "Ich klaue ihr den Beutel", "scene": s.c.scene, "status": "fertig", "success": false, "token": "tbea", "probe": "p9", "n": 1 }]);
    s.c.extra.insert(pnp_core::wish::KEY.into(), wish);
    s.run(1);
    assert!(s.said("bea").iter().any(|t| t.contains("Dieb") || t.contains("gehört")), "{:?}", s.said("bea"));
    let tr = data::trust(&s.c.chars["bea"], "p1");
    assert!(tr.w <= 10 && !tr.offen, "{tr:?}");

    let mut s = Stube::new(11);
    s.npc("bea", "Marktfrau", 8, 5);
    let hero = s.hero(6, 5);
    s.c.chars[&hero].values.insert("hp".into(), json!({ "cur": 10, "max": 10 }));
    crate::fight::apply(&mut s.c, &json!({ "type": "fight.hp", "who": hero, "delta": 0 }), &Actor::Gm, &mut Env::new()).ok();
    s.run(2);
    let before = s.said("bea").len();
    crate::fight::apply(&mut s.c, &json!({ "type": "fight.hp", "who": hero, "delta": -4 }), &Actor::Gm, &mut Env::new()).unwrap();
    s.run(2);
    assert_eq!(s.said("bea").len(), before + 1, "{:?}", s.said("bea"));
}

#[test]
fn vertrauen_durch_worte_und_proben() {
    let mut s = Stube::new(12);
    s.npc("bea", "Marktfrau", 8, 5);
    let hero = s.hero(6, 5);
    s.run(1);
    let say = |text: &str| [("p1".to_string(), json!({ "type": "npc.say", "char": "bea", "text": text }))];
    for _ in 0..6 {
        s.step(&say("Vielen Dank!"));
    }
    // Danken allein macht noch keine Freunde
    assert_eq!(data::trust(&s.c.chars["bea"], "p1").w, 35 + 6);
    s.step(&say("Du Lügner!"));
    assert_eq!(data::trust(&s.c.chars["bea"], "p1").w, 33);
    let probe = |deg: u8| json!([{ "id": "p7", "kind": "fertigkeit", "what": "diplomatie", "dc": 15, "chars": [hero], "results": { hero.clone(): { "degree": deg, "total": 20, "die": 12 } }, "goal": { "art": "vertrauen", "token": "bea", "scene": s.c.scene } }]);
    let value = probe(2);
    s.c.extra.insert(pnp_core::proben::KEY.into(), value);
    s.run(1);
    let tr = data::trust(&s.c.chars["bea"], &data::person_of(&s.c, &hero));
    assert!(tr.offen && tr.secret() && tr.w == 48, "{tr:?}");
}
