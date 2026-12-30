//! Import: baut jeden bekannten Wert mit dem richtigen Typ neu auf (Dateien sind nicht vertrauenswürdig).
use crate::dice::{Die, Fate, Group, RollResult, Sides};
use crate::persona;
use crate::state::*;
use crate::util::{cut, fmt_num, is_art, is_color, jnum, safe_key, uid};
use indexmap::IndexMap;
use serde_json::{Map, Value};

const LONG: usize = 100_000;

fn clean(v: &Value, depth: u32) -> Value {
    match v {
        Value::String(s) => Value::String(cut(s, LONG * 2)),
        Value::Number(_) | Value::Bool(_) => v.clone(),
        _ if depth > 20 => Value::Null,
        Value::Array(a) => Value::Array(a.iter().take(20_000).map(|x| clean(x, depth + 1)).collect()),
        Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| safe_key(k)).map(|(k, x)| (k.clone(), clean(x, depth + 1))).collect()),
        Value::Null => Value::Null,
    }
}

type Obj = Map<String, Value>;

static EMPTY: std::sync::LazyLock<Obj> = std::sync::LazyLock::new(Obj::new);
static NULL: Value = Value::Null;

fn obj(v: &Value) -> &Obj {
    v.as_object().unwrap_or(&EMPTY)
}

/// Felder eines Eintrags mit Typprüfung (S, N, B, C, A, E aus state.js).
struct In<'a>(&'a Obj);

impl<'a> In<'a> {
    fn of(v: &'a Value) -> Self {
        In(obj(v))
    }
    fn get(&self, k: &str) -> &'a Value {
        self.0.get(k).unwrap_or(&NULL)
    }
    fn s_or(&self, k: &str, max: usize, d: &str) -> String {
        match self.get(k) {
            Value::String(s) => cut(s, max),
            Value::Number(n) => cut(&n.as_f64().map(fmt_num).unwrap_or_default(), max),
            _ => d.to_string(),
        }
    }
    fn s(&self, k: &str, max: usize) -> String {
        self.s_or(k, max, "")
    }
    fn n_in(&self, k: &str, d: f64, lo: f64, hi: f64) -> f64 {
        let n = match self.get(k) {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        };
        n.filter(|x: &f64| x.is_finite()).map_or(d, |x| x.clamp(lo, hi))
    }
    fn n(&self, k: &str, d: f64) -> f64 {
        self.n_in(k, d, -1e15, 1e15)
    }
    fn i(&self, k: &str, d: i64) -> i64 {
        self.n(k, d as f64) as i64
    }
    fn b(&self, k: &str, d: bool) -> bool {
        self.get(k).as_bool().unwrap_or(d)
    }
    fn c(&self, k: &str, d: &str) -> String {
        self.get(k).as_str().filter(|c| is_color(c)).unwrap_or(d).to_string()
    }
    fn a(&self, k: &str) -> String {
        self.get(k).as_str().filter(|a| is_art(a)).unwrap_or("").to_string()
    }
    fn e(&self, k: &str, list: &[&str]) -> String {
        self.get(k).as_str().filter(|v| list.contains(v)).unwrap_or(list[0]).to_string()
    }
    /// unbekannte Felder
    fn extra(&self, known: &str) -> Extra {
        self.0.iter().filter(|(k, _)| !known.split(' ').any(|x| x == k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
    }
    fn list<T>(&self, k: &str, max: usize, f: impl Fn(&Value) -> T) -> Vec<T> {
        self.get(k).as_array().into_iter().flatten().take(max).filter(|x| x.is_object()).map(f).collect()
    }
    fn strings(&self, k: &str, max: usize, len: usize) -> Vec<String> {
        self.get(k).as_array().into_iter().flatten().take(max).map(|v| v.as_str().map(|s| cut(s, len)).unwrap_or_else(|| v.as_f64().map(fmt_num).unwrap_or_default())).collect()
    }
}

/// Sammlung { id: Eintrag } – der Schlüssel ist die id.
fn coll<T>(v: &Value, f: impl Fn(&str, &Value) -> T) -> Coll<T> {
    obj(v).iter().filter(|(_, x)| x.is_object()).map(|(k, x)| (k.clone(), f(k, x))).collect()
}

fn flags(v: &Value) -> Flags {
    obj(v).iter().filter(|(_, x)| **x == Value::Bool(true)).map(|(k, _)| (k.clone(), true)).collect()
}

fn is_fx_id(s: &str) -> bool {
    (1..=24).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase())
}

fn file_id(s: String) -> String {
    let ok = (1..=100).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok { s } else { String::new() }
}

fn or_uid(id: String, prefix: &str) -> String {
    if safe_key(&id) { id } else { uid(prefix, 10) }
}

fn fix_field(v: &Value) -> Field {
    let f = In::of(v);
    let opt = |k: &str| f.0.contains_key(k);
    Field {
        id: or_uid(f.s("id", 100), "f"),
        key: f.s("key", 60),
        name: f.s("name", 80),
        group: f.s("group", 80),
        kind: f.get("type").as_str().filter(|t| FIELD_TYPES.contains(t)).unwrap_or("text").into(),
        def: f.get("def").clone(),
        formula: opt("formula").then(|| f.s("formula", 300)),
        roll: opt("roll").then(|| f.s("roll", 300)),
        max: opt("max").then(|| f.n_in("max", 0.0, 0.0, 1e9)),
        color: opt("color").then(|| f.c("color", "")),
        options: opt("options").then(|| f.strings("options", 200, 200)),
        extra: f.extra("id key name group type def formula roll max color options"),
    }
}

pub(crate) fn fix_system(v: &Value) -> System {
    if !v.is_object() {
        return minimal_system();
    }
    let s = In::of(v);
    System {
        id: s.s("id", 100),
        name: s.s("name", 100),
        desc: s.s("desc", LONG),
        fields: s.list("fields", 500, fix_field),
        initiative: s.s_or("initiative", 300, "1d20"),
        quick: s.strings("quick", 50, 300).into_iter().filter(|q| !q.is_empty()).collect(),
        conditions: s.list("conditions", 200, |v| {
            let c = In::of(v);
            Condition {
                id: or_uid(c.s("id", 100), "z"),
                name: c.s("name", 80),
                icon: c.a("icon"),
                color: c.c("color", "#e9b949"),
                voice: c.0.contains_key("voice").then(|| c.s("voice", 24)),
                extra: c.extra("id name icon color voice"),
            }
        }),
        extra: s.extra("id name desc fields initiative quick conditions"),
    }
}

/// Feldwert einer Figur; None bei null (dann gilt die Vorgabe).
fn fix_value(v: &Value) -> Option<Value> {
    Some(match v {
        Value::String(s) => Value::String(cut(s, LONG)),
        Value::Number(_) | Value::Bool(_) => v.clone(),
        Value::Object(o) => {
            let i = In(o);
            Value::Object(["cur", "max"].iter().filter(|k| o.contains_key(**k)).map(|k| (k.to_string(), jnum(i.n(k, 0.0)))).collect())
        }
        Value::Null => return None,
        Value::Array(_) => Value::from(""),
    })
}

fn fix_item(id: &str, v: &Value) -> Item {
    let i = In::of(v);
    Item {
        id: id.into(),
        name: i.s("name", 120),
        qty: i.n_in("qty", 1.0, 0.0, 1e9),
        art: i.a("art"),
        text: i.s("text", LONG),
        roll: i.s("roll", 300),
        cat: i.e("cat", &["item", "skill"]),
        n: i.n("n", 0.0),
        props: i.get("props").is_object().then(|| fix_props(i.get("props"))),
    }
}

pub(crate) fn fix_props(v: &Value) -> ItemProps {
    let p = In::of(v);
    ItemProps {
        kind: p.e("kind", &ITEM_KINDS_DEFAULT),
        rarity: p.e("rarity", &RARITIES),
        level: p.n_in("level", 1.0, 0.0, 20.0) as u32,
        price: p.n_in("price", 0.0, 0.0, 1e9) as u32,
        effects: p.list("effects", 8, |e| {
            let e = In::of(e);
            ItemEffect { z: e.s("z", 40), w: e.n_in("w", 0.0, -20.0, 20.0) as i32 }
        }),
        weight: p.get("weight").as_f64().map(|w| w.clamp(0.0, 1000.0)),
        slots: p.get("slots").as_f64().map(|n| n.clamp(0.0, 100.0) as u32),
        stack: p.n_in("stack", 0.0, 0.0, 1000.0) as u32,
        bag: p.n_in("bag", 0.0, 0.0, 20.0) as u32,
        need: p.get("need").is_object().then(|| fix_need(p.get("need"))),
        heal: p.b("heal", false),
        cures: words(p.get("cures"), 6),
        once: p.b("once", false),
        use_as: match p.s("useAs", 12).as_str() {
            u @ ("essen" | "trinken" | "benutzen") => u.into(),
            _ => String::new(),
        },
        powers: p.list("powers", 8, fix_power),
    }
}

fn fix_power(v: &Value) -> Power {
    let p = In::of(v);
    Power {
        when: p.e("when", &["nutzen", "anlegen", "tragen"]),
        art: p.e("art", &["zustand", "entfernen", "heilen", "schaden", "bonus"]),
        target: p.s("target", 40),
        formula: p.s("formula", 40),
        value: p.n_in("value", 1.0, -20.0, 20.0) as i32,
        rounds: p.n_in("rounds", 0.0, 0.0, 1000.0) as u32,
        save: match p.s("save", 8).as_str() {
            s @ ("zaeh" | "reflex" | "wille") => s.into(),
            _ => String::new(),
        },
        dc: p.n_in("dc", 0.0, 0.0, 60.0) as u32,
        secret: p.b("secret", false),
    }
}

fn words(v: &Value, max: usize) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 40).take(max).map(str::to_string).collect()
}

fn fix_need(v: &Value) -> Need {
    let n = In::of(v);
    Need {
        classes: words(n.get("classes"), 40),
        ancestries: words(n.get("ancestries"), 40),
        level: n.n_in("level", 0.0, 0.0, 20.0) as u32,
        attr: n.s("attr", 8),
        min: n.n_in("min", 0.0, -10.0, 30.0) as i32,
    }
}

fn fix_deal(id: &str, v: &Value) -> Deal {
    let d = In::of(v);
    let side = |v: &Value| {
        let s = In::of(v);
        DealSide {
            char: s.s("char", 100),
            items: s.get("items").as_array().into_iter().flatten().take(20).map(|i| fix_item(&i["id"].as_str().unwrap_or("").chars().take(100).collect::<String>(), i)).collect(),
            silver: s.n_in("silver", 0.0, 0.0, 1e9) as u32,
        }
    };
    Deal {
        id: id.into(),
        from: d.s("from", 100),
        rev: d.n_in("rev", 0.0, 0.0, 1e9) as u32,
        turn: d.s("turn", 100),
        a: side(d.get("a")),
        b: side(d.get("b")),
        paid: d.s("paid", 100),
        n: d.n("n", 0.0),
    }
}

fn fix_proposal(id: &str, v: &Value) -> Proposal {
    let p = In::of(v);
    Proposal {
        id: id.into(),
        from: p.s("from", 100),
        char: p.s("char", 100),
        item: fix_item(&p.get("item")["id"].as_str().unwrap_or(id).chars().take(100).collect::<String>(), p.get("item")),
        note: p.s("note", 600),
        status: p.e("status", &["open", "ok", "changed", "no"]),
        comment: p.s("comment", 600),
        original: p.get("original").is_object().then(|| fix_item(id, p.get("original"))),
        n: p.n("n", 0.0),
    }
}

pub(crate) fn fix_char(id: &str, v: &Value) -> Char {
    let c = In::of(v);
    Char {
        id: id.into(),
        name: c.s_or("name", 80, "Figur"),
        kind: c.e("kind", &["pc", "npc", "monster"]),
        art: c.a("art"),
        color: c.c("color", "#5b9bd5"),
        owners: flags(c.get("owners")),
        desc: c.s("desc", LONG),
        gm: c.s("gm", LONG),
        values: obj(c.get("values")).iter().filter_map(|(k, v)| fix_value(v).map(|v| (k.clone(), v))).collect(),
        items: coll(c.get("items"), fix_item),
        shared: c.b("shared", false),
        sheet: c.s("sheet", crate::SHEET_MAX),
        grants: c.s("grants", crate::SHEET_MAX),
        folder: c.s("folder", 80),
        ai: c.get("ai").is_object().then(|| {
            let a = In::of(c.get("ai"));
            let fx = a.s("voiceFx", 100);
            let (mut gender, mut voice) = (a.e("gender", &["", "f", "m", "x"]), a.s("voice", 100));
            // Ältere Figuren: Stimme, die dem Aussehen widerspricht, berichtigen
            if gender.is_empty() {
                let seen = persona::guess_gender(&[&c.s("name", 80), &c.s("desc", LONG)]);
                let fixed = persona::voice_for(&voice, seen);
                if fixed != voice {
                    (gender, voice) = (seen.to_string(), fixed);
                }
            }
            Ai {
                on: a.b("on", false),
                persona: a.s("persona", LONG),
                knows: a.s("knows", LONG),
                goal: a.s("goal", LONG),
                memory: a.s("memory", LONG),
                voice,
                voice_fx: if is_fx_id(&fx) { fx } else { String::new() },
                story: a.s("story", LONG),
                gender,
                age: a.e("age", &["", "kind", "jung", "alt"]),
                attitude: a.e("attitude", &["", "freundlich", "misstrauisch", "feindlich"]),
                follow: a.b("follow", false),
            }
        }),
        talk: c.b("talk", false),
        partial: c.b("partial", false),
        extra: c.extra("id name kind art color owners desc gm values items sheet grants shared folder ai talk partial"),
    }
}

fn fix_token(id: &str, v: &Value) -> Token {
    let t = In::of(v);
    let max = MAX_MAP as f64;
    let link = In::of(t.get("link"));
    Token {
        id: id.into(),
        layer: t.e("layer", &["token", "prop"]),
        name: t.s("name", 80),
        art: t.a("art"),
        color: t.c("color", "#d9dfe0"),
        x: t.n_in("x", 0.5, 0.0, max),
        y: t.n_in("y", 0.5, 0.0, max),
        size: t.n_in("size", 1.0, 0.1, 40.0),
        rot: t.n("rot", 0.0),
        flip: t.b("flip", false),
        char: t.s("char", 100),
        hidden: t.b("hidden", false),
        locked: t.b("locked", false),
        conds: flags(t.get("conds")),
        light: t.n_in("light", 0.0, 0.0, 200.0),
        vision: t.n_in("vision", 0.0, 0.0, 200.0),
        info: t.s("info", LONG),
        link: link.get("t").as_str().filter(|x| ["scene", "node", "handout"].contains(x)).map(|x| Link { t: x.into(), id: link.s("id", 100) }),
        loot: t.get("loot").is_object().then(|| {
            let l = In::of(t.get("loot"));
            Loot { state: l.e("state", &["closed", "open", "locked"]), items: coll(l.get("items"), fix_item).into_iter().take(MAX_LOOT).collect() }
        }),
        z: t.n("z", 0.0),
        extra: t.extra("id layer name art color x y size rot flip char hidden locked conds light vision info link loot z"),
    }
}

fn fix_draw(id: &str, v: &Value) -> Draw {
    let d = In::of(v);
    Draw {
        id: id.into(),
        by: d.s_or("by", 100, "gm"),
        kind: d.e("kind", &DRAW_KINDS),
        pts: d.get("pts").as_array().into_iter().flatten().take(20_000).map(|n| n.as_f64().map_or(0.0, |n| n.clamp(-1000.0, 1000.0))).collect(),
        color: d.c("color", "#e5533d"),
        width: d.n_in("width", 1.0, 0.0, 100.0),
        text: d.s("text", 500),
        fill: match d.get("fill") {
            Value::Bool(b) => Value::Bool(*b),
            _ => Value::String(d.c("fill", "")),
        },
    }
}

fn fix_scene(id: &str, v: &Value) -> Scene {
    let s = In::of(v);
    let dim = |k: &str, d: f64| s.n(k, d).round().clamp(1.0, MAX_MAP as f64) as usize;
    let (w, h) = (dim("w", 30.0), dim("h", 20.0));
    let (bg, grid, fog) = (In::of(s.get("bg")), In::of(s.get("grid")), In::of(s.get("fog")));
    let lines = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().take(MAX_MAP).map(|r| r.as_str().unwrap_or("").to_string()).collect() };
    Scene {
        id: id.into(),
        name: s.s_or("name", 100, "Szene"),
        w,
        h,
        rows: fit_terrain(&lines(s.get("rows")), w, h, 'g'),
        bg: Bg {
            art: bg.a("art"),
            x: bg.n("x", 0.0),
            y: bg.n("y", 0.0),
            w: bg.n_in("w", s.n("w", 30.0), 0.0, 1000.0),
            h: bg.n_in("h", s.n("h", 20.0), 0.0, 1000.0),
        },
        grid: Grid {
            on: grid.b("on", true),
            color: grid.c("color", "#000000"),
            alpha: grid.n_in("alpha", 0.25, 0.0, 1.0),
            unit: grid.s_or("unit", 12, "m"),
            size: grid.n_in("size", 1.5, 0.0, 1e6),
        },
        fog: Fog { mode: fog.e("mode", &["off", "manual", "auto"]), rows: fit_fog(&lines(fog.get("rows")), w, h) },
        tint: s.e("tint", &TINTS),
        weather: s.e("weather", &WEATHER),
        tokens: coll(s.get("tokens"), fix_token),
        draws: coll(s.get("draws"), fix_draw),
        extra: s.extra("id name w h rows bg grid fog tint weather tokens draws"),
    }
}

fn fix_fx(v: &Value) -> Fx {
    let e = In::of(v);
    let id = e.s("id", 100);
    match e.get("t").as_str().unwrap_or("") {
        "var" => Fx::Var { v: e.s("v", 60), op: e.e("op", &["=", "+"]), val: fix_scalar(e.get("val")) },
        "item" => Fx::Item { name: e.s("name", 120), art: e.a("art") },
        "scene" => Fx::Scene { id },
        "handout" => Fx::Handout { id },
        "amb" => Fx::Amb { id },
        "sfx" => Fx::Sfx { id },
        _ => Fx::Log { text: e.s("text", TEXT_MAX) },
    }
}

/// Zahl bleibt Zahl, alles andere wird zu Text.
fn fix_scalar(v: &Value) -> Value {
    match v {
        Value::Number(_) => v.clone(),
        Value::String(s) => Value::String(cut(s, 500)),
        _ => Value::from(""),
    }
}

fn fix_node(id: &str, v: &Value) -> Node {
    let n = In::of(v);
    Node {
        id: id.into(),
        title: n.s("title", 200),
        kind: n.e("kind", &["scene", "choice", "fight", "secret", "end"]),
        x: n.n("x", 0.0),
        y: n.n("y", 0.0),
        text: n.s("text", LONG),
        gm: n.s("gm", LONG),
        art: n.a("art"),
        scene: n.s("scene", 100),
        amb: n.s("amb", 60),
        seen: n.b("seen", false),
        choices: n.list("choices", 50, |v| {
            let c = In::of(v);
            let k = In::of(c.get("check"));
            Choice {
                id: or_uid(c.s("id", 100), "o"),
                text: c.s("text", 500),
                to: c.s("to", 100),
                cond: c.list("cond", 20, |v| {
                    let q = In::of(v);
                    Cond { v: q.s("v", 60), op: q.e("op", &["=", "!=", ">=", "<=", ">", "<"]), val: fix_scalar(q.get("val")) }
                }),
                check: c.get("check").is_object().then(|| Check { formula: k.s("formula", 300), dc: k.n("dc", 0.0), fail: k.s("fail", 100) }),
                fx: c.list("fx", 50, fix_fx),
            }
        }),
        fx: n.list("fx", 50, fix_fx),
        extra: n.extra("id title kind x y text gm art scene amb choices fx seen"),
    }
}

fn fix_roll(v: &Value) -> RollResult {
    let r = In::of(v);
    let has = |k: &str| r.0.contains_key(k);
    RollResult {
        formula: r.s("formula", 300),
        total: r.n("total", 0.0),
        groups: r.list("groups", 200, |v| {
            let g = In::of(v);
            let count = g.get("count").as_bool() == Some(true);
            Group {
                sides: if g.get("sides").as_str() == Some("F") { Sides::F(Fate::F) } else { Sides::N(g.n_in("sides", 0.0, 0.0, 1e6) as u32) },
                dice: g.list("dice", 200, |v| {
                    let d = In::of(v);
                    Die {
                        v: d.i("v", 0),
                        drop: d.b("drop", false),
                        x: d.b("x", false),
                        ok: d.0.contains_key("ok").then(|| d.b("ok", false)),
                    }
                }),
                count,
                target: count.then(|| g.s("target", 40)),
            }
        }),
        success: has("success").then(|| r.n("success", 0.0)),
        crit: has("crit").then(|| r.e("crit", &["hit", "miss"])),
        label: has("label").then(|| r.s("label", 200)),
        dc: has("dc").then(|| r.n("dc", 0.0)),
        ok: has("ok").then(|| r.b("ok", false)),
    }
}

fn fix_entry(id: &str, v: &Value) -> LogEntry {
    let e = In::of(v);
    LogEntry {
        id: id.into(),
        n: e.i("n", 0),
        at: e.i("at", 0),
        kind: e.e("type", &["chat", "roll", "sys", "story", "table"]),
        from: e.s_or("from", 100, "gm"),
        name: e.s("name", 200),
        color: e.c("color", ""),
        as_char: e.s("as", 100),
        text: e.s("text", TEXT_MAX),
        to: e.get("to").is_object().then(|| flags(e.get("to"))),
        hidden: e.b("hidden", false),
        emote: e.b("emote", false),
        roll: e.get("roll").is_object().then(|| fix_roll(e.get("roll"))),
        to_npc: e.s("toNpc", 100),
        show: e.get("show").is_object().then(|| serde_json::from_value(e.get("show").clone()).unwrap_or_default()),
    }
}

/// Atmosphären und Musik (Spielstand oder gemerkter Klang einer Szene).
pub(crate) fn fix_audio(v: &Value) -> Audio {
    let audio = In::of(v);
    let music = In::of(audio.get("music"));
    let amb = obj(audio.get("amb"));
    Audio {
        amb: amb.keys().take(32).map(|k| (k.clone(), In(amb).n_in(k, 0.0, 0.0, 1.0))).collect::<IndexMap<_, _>>(),
        music: audio.get("music").is_object().then(|| Music {
            asset: music.s("asset", 200),
            name: music.s("name", 200),
            vol: music.n_in("vol", 0.7, 0.0, 1.0),
            looped: music.b("loop", true),
            at: music.n("at", 0.0),
            on: music.b("on", false),
        }),
    }
}

/// Liest einen Zustand typsicher ein, ohne Szenen zu ergänzen oder Verbindungen zu verwerfen
/// (für Änderungen der GM auf der JSON-Ebene).
pub(crate) fn read_state(v: &Value) -> Campaign {
    let s = In::of(v);
    let (story, combat, settings) = (In::of(s.get("story")), In::of(s.get("combat")), In::of(s.get("settings")));
    let mut log = coll(s.get("log"), fix_entry);
    trim_log(&mut log);
    Campaign {
        v: VERSION,
        id: s.s("id", 100),
        name: s.s("name", 100),
        created: s.i("created", 0),
        updated: s.i("updated", 0),
        view: false,
        settings: Settings {
            create_chars: settings.b("createChars", true),
            draw: settings.b("draw", true),
            doors: settings.b("doors", true),
            locked: settings.b("locked", false),
            gm_rolls_hidden: settings.b("gmRollsHidden", false),
            npc_chat: settings.b("npcChat", true),
            free_sheets: settings.b("freeSheets", false),
            extra: settings.extra("createChars draw doors locked gmRollsHidden npcChat freeSheets"),
        },
        system: fix_system(s.get("system")),
        players: coll(s.get("players"), |id, v| {
            let p = In::of(v);
            Player {
                id: id.into(),
                name: p.s("name", 40),
                color: p.c("color", "#5b9bd5"),
                secret: p.s("secret", 200),
                online: p.b("online", false),
                seen: p.i("seen", 0),
                extra: p.extra("id name color secret online seen"),
            }
        }),
        chars: coll(s.get("chars"), fix_char),
        world: crate::world::fix(s.get("world"), &coll(s.get("scenes"), fix_scene)),
        scenes: coll(s.get("scenes"), fix_scene),
        scene: s.s("scene", 100),
        story: Story {
            nodes: coll(story.get("nodes"), fix_node),
            start: story.s("start", 100),
            current: story.s("current", 100),
            shown: story.b("shown", false),
            vars: obj(story.get("vars")).iter().map(|(k, v)| (k.clone(), if v.is_number() { v.clone() } else { Value::String(In(obj(story.get("vars"))).s(k, 500)) })).collect(),
            trail: {
                let t: Vec<String> = story.get("trail").as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
                t[t.len().saturating_sub(500)..].to_vec()
            },
            votes: obj(story.get("votes")).iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect(),
            card: None,
        },
        handouts: coll(s.get("handouts"), |id, v| {
            let h = In::of(v);
            let to = match h.get("to") {
                Value::String(t) if t == "all" => Audience::All,
                t @ Value::Object(_) => Audience::Some(flags(t)),
                _ => Audience::None,
            };
            Handout { id: id.into(), title: h.s("title", 200), text: h.s("text", LONG), art: h.a("art"), to: Some(to), n: h.n("n", 0.0) }
        }),
        notes: coll(s.get("notes"), |id, v| {
            let x = In::of(v);
            Note { id: id.into(), title: x.s("title", 200), text: x.s("text", LONG), n: x.n("n", 0.0) }
        }),
        tables: coll(s.get("tables"), |id, v| {
            let t = In::of(v);
            Table { id: id.into(), name: t.s("name", 100), group: t.s("group", 80), entries: t.s("entries", LONG) }
        }),
        combat: Combat {
            on: combat.b("on", false),
            round: combat.n_in("round", 0.0, 0.0, 1e15) as i64,
            turn: combat.s("turn", 100),
            list: coll(combat.get("list"), |id, v| {
                let e = In::of(v);
                Combatant {
                    id: id.into(),
                    name: e.s("name", 80),
                    init: (!e.get("init").is_null()).then(|| e.n("init", 0.0)),
                    art: e.a("art"),
                    color: e.c("color", ""),
                    char: e.s("char", 100),
                    token: e.s("token", 100),
                    hidden: e.b("hidden", false),
                    actions: e.n_in("actions", 0.0, 0.0, 4.0) as u8,
                    reaction: e.b("reaction", false),
                    attacks: e.n_in("attacks", 0.0, 0.0, 9.0) as u8,
                    shield: e.b("shield", false),
                    speed: e.n_in("speed", 0.0, 0.0, 60.0) as u8,
                    steps: e.n_in("steps", 0.0, 0.0, 600.0),
                }
            }),
        },
        audio: fix_audio(s.get("audio")),
        log,
        journal: coll(s.get("journal"), |id, v| {
            let j = In::of(v);
            JournalEntry { id: id.into(), n: j.n("n", 0.0), at: j.i("at", 0), title: j.s("title", 200), text: j.s("text", LONG), until: j.i("until", 0), shared: j.b("shared", false), by: j.s("by", 100) }
        }),
        quests: coll(s.get("quests"), |id, v| {
            let q = In::of(v);
            let state = q.s("state", 10);
            Quest {
                id: id.into(),
                n: q.n("n", 0.0),
                title: q.s("title", 200),
                text: q.s("text", LONG),
                reward: q.s("reward", 500),
                gm: q.s("gm", LONG),
                state: if matches!(state.as_str(), "done" | "failed") { state } else { "open".into() },
                shared: q.b("shared", false),
                by: q.s("by", 100),
                steps: q.get("steps").as_array().into_iter().flatten().take(40).map(|x| {
                    let x = In::of(x);
                    Step { text: x.s("text", 500), done: x.b("done", false), hidden: x.b("hidden", false) }
                }).collect(),
            }
        }),
        vc: coll(s.get("vc"), |_, v| {
            let c = In::of(v);
            Vc { peer: c.s("peer", 128), muted: c.b("muted", false) }
        }),
        voice_fx: obj(s.get("voiceFx")).iter().filter_map(|(k, v)| v.as_str().filter(|f| is_fx_id(f)).map(|f| (k.clone(), f.to_string()))).collect(),
        board: coll(s.get("board"), |id, v| {
            let b = In::of(v);
            BoardKey { id: id.into(), name: b.s("name", 80), icon: b.a("icon"), sfx: file_id(b.s("sfx", 101)), asset: file_id(b.s("asset", 101)), vol: b.n_in("vol", 1.0, 0.0, 1.0), n: b.n("n", 0.0) }
        }),
        library: coll(s.get("library"), fix_item).into_iter().take(MAX_LIBRARY).collect(),
        deals: coll(s.get("deals"), fix_deal),
        proposals: coll(s.get("proposals"), fix_proposal),
        extra: s.extra("v id name created updated view settings system players chars scenes scene story handouts notes tables combat audio log journal quests vc voiceFx board library deals proposals world"),
    }
}

/// Macht aus einem gespeicherten oder importierten Stand eine vollständige Kampagne. Fehler sind deutsche Meldungen.
pub fn migrate(input: &Value) -> Result<Campaign, String> {
    let Some(o) = input.as_object() else { return Err("Das ist keine Kampagne – die Datei hat den falschen Aufbau.".into()) };
    if let Some(v) = o.get("v") {
        if !crate::util::to_num(v).is_some_and(|v| v >= 1.0 && v <= f64::from(VERSION)) {
            return Err("Diese Kampagne stammt aus einer anderen Version. Aktualisiere die App und versuch es noch einmal.".into());
        }
    }
    if !["scenes", "system", "chars"].iter().any(|k| o.get(*k).is_some_and(Value::is_object)) {
        return Err("Das ist keine Kampagne – dir fehlen darin Szenen, Figuren und Regelwerk.".into());
    }
    let mut s = read_state(&clean(input, 0));
    let base = new_campaign("", None);
    if !safe_key(&s.id) {
        s.id = base.id;
    }
    if s.name.is_empty() && !o.get("name").is_some_and(Value::is_string) {
        s.name = base.name;
    }
    if s.created == 0 {
        s.created = base.created;
    }
    if s.updated == 0 {
        s.updated = base.updated;
    }
    if s.scenes.is_empty() {
        s.scenes = base.scenes;
    }
    if !s.scenes.contains_key(&s.scene) {
        s.scene = s.scenes.keys().next().cloned().unwrap_or_default();
    }
    for p in s.players.values_mut() {
        p.online = false;
    }
    if !s.story.nodes.contains_key(&s.story.start) {
        s.story.start.clear();
    }
    if !s.story.nodes.contains_key(&s.story.current) {
        s.story.current.clear();
    }
    if !s.combat.list.contains_key(&s.combat.turn) {
        s.combat.turn.clear();
    }
    s.vc.clear(); // Verbindungen aus einer früheren Sitzung gibt es nicht mehr
    Ok(s)
}
