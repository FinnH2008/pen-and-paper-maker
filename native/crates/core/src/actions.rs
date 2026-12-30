//! Jede Änderung am Zustand läuft hier durch – samt Rechteprüfung.
//! Spieler-Eingaben gelten als feindlich: nur geprüfte Werte landen im Zustand. Die GM darf alles.
use crate::data::terrain;
use crate::dice::{self, RollResult};
use crate::migrate::{fix_char, read_state};
use crate::patch::{del_in, get_in, safe_path, set_in};
use crate::state::*;
use crate::story::{apply_fx, available_choices, fill_vars};
use crate::tables::roll_table;
use crate::util::*;
use crate::vision::{can_walk, reveal};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const MAX_OWN_CHARS: usize = 20;
const MAX_CHARS: usize = 500;
const MAX_ITEMS: usize = 200;
const MAX_DRAWS: usize = 500;
const MAX_POINTS: usize = 4000;
const DOOR_REACH: f64 = 1.6;
const BIG: f64 = 1e9;

type R<T = ()> = Result<T, String>;

fn fail<T>(msg: &str) -> R<T> {
    Err(msg.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    Gm,
    Player(String),
}

impl Actor {
    pub fn player(id: impl Into<String>) -> Actor {
        Actor::Player(id.into())
    }
    pub fn is_gm(&self) -> bool {
        *self == Actor::Gm
    }
    /// "gm" oder die Spieler-id
    pub fn key(&self) -> &str {
        match self {
            Actor::Gm => "gm",
            Actor::Player(p) => p,
        }
    }
}

/// Zeit und Zufall einer Aktion.
pub struct Env<'a> {
    pub now: i64,
    pub rng: Box<dyn FnMut() -> f64 + 'a>,
}

impl<'a> Env<'a> {
    pub fn new() -> Env<'a> {
        Env { now: now_ms(), rng: Box::new(random) }
    }
    pub fn with(now: i64, rng: impl FnMut() -> f64 + 'a) -> Env<'a> {
        Env { now, rng: Box::new(rng) }
    }
}

impl Default for Env<'_> {
    fn default() -> Self {
        Env::new()
    }
}

/// Flüchtiges Ereignis; `to` = "all" | "gm" | pid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub to: String,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum EventKind {
    Ping { x: f64, y: f64, from: String, name: String, color: String },
    Sfx { id: String },
    /// `id` = Log-Eintrag
    Roll { id: String, from: String },
    Handout { id: String },
    Focus { x: f64, y: f64 },
    Sound { asset: String, vol: f64 },
    SoundStop,
    Npc { char: String, from: String, n: i64 },
    /// Kampf- und Zaubereffekt auf der Karte; Punkte in Feldern, `size` = Radius bzw. Länge
    Fx { scene: String, element: String, form: String, color: String, from: [f64; 2], to: [f64; 2], size: f64, hits: Vec<FxHit> },
}

/// Getroffene Stelle mit schwebendem Text; `kind`: "dmg" | "heal" | "miss" | "cond"
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FxHit {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub events: Vec<Event>,
    /// neue id (char.create, token.place, draw.add), "ok"/"fail", Wurf, Tabellenergebnis oder Log-Nummer
    pub result: Option<Value>,
    pub changed: bool,
}

/// unterscheidet „fehlt“ von `null`
fn some<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// Aktionen wie im Vertrag (docs/ARCHITEKTUR.md); JSON mit `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Action {
    // ── nur Spielleitung ──
    #[serde(rename = "set")]
    Set { path: Vec<Value>, #[serde(default, deserialize_with = "some", skip_serializing_if = "Option::is_none")] value: Option<Value> },
    #[serde(rename = "del")]
    Del { path: Vec<Value> },
    #[serde(rename = "merge")]
    Merge { path: Vec<Value>, value: Value },
    #[serde(rename = "batch")]
    Batch { actions: Vec<Action> },
    #[serde(rename = "scene.activate")]
    SceneActivate { id: String },
    #[serde(rename = "story.goto")]
    StoryGoto { id: String },
    #[serde(rename = "story.choose")]
    StoryChoose { choice: String, #[serde(default)] outcome: Option<String> },
    #[serde(rename = "story.show")]
    StoryShow { #[serde(default)] on: bool },
    #[serde(rename = "combat.start")]
    CombatStart,
    #[serde(rename = "combat.next")]
    CombatNext,
    #[serde(rename = "combat.prev")]
    CombatPrev,
    #[serde(rename = "combat.end")]
    CombatEnd,
    #[serde(rename = "combat.add")]
    CombatAdd { #[serde(default)] tokens: Option<Vec<String>>, #[serde(default)] chars: Option<Vec<String>>, #[serde(default)] name: Option<String> },
    #[serde(rename = "combat.del")]
    CombatDel { id: String },
    #[serde(rename = "combat.set")]
    CombatSet { id: String, #[serde(default)] init: Option<f64> },
    #[serde(rename = "sfx")]
    Sfx { id: String },
    #[serde(rename = "board.play")]
    BoardPlay { id: String },
    #[serde(rename = "board.stop")]
    BoardStop,
    #[serde(rename = "focus")]
    Focus { x: f64, y: f64 },
    #[serde(rename = "player.kick")]
    PlayerKick { id: String },
    #[serde(rename = "table.roll")]
    TableRoll { id: String, #[serde(default)] hidden: bool },
    #[serde(rename = "terrain.paint")]
    TerrainPaint { scene: String, ch: String, cells: Vec<f64> },
    #[serde(rename = "fog.paint")]
    FogPaint { scene: String, #[serde(default)] on: bool, cells: Vec<f64> },
    #[serde(rename = "fog.all")]
    FogAll { scene: String, #[serde(default)] on: bool },
    #[serde(rename = "tokens.move")]
    TokensMove { scene: String, moves: IndexMap<String, [f64; 2]> },
    #[serde(rename = "tokens.del")]
    TokensDel { scene: String, ids: Vec<String> },
    #[serde(rename = "handout.show")]
    HandoutShow { id: String, to: Value },
    #[serde(rename = "log.clear")]
    LogClear,
    #[serde(rename = "npc.reply")]
    NpcReply { char: String, text: String, #[serde(default)] to: Option<Value> },
    #[serde(rename = "npc.memory")]
    NpcMemory { char: String, memory: String },
    /// Die Spielleitung erzählt allen etwas (steht als Pergament im Chat).
    #[serde(rename = "narrate")]
    Narrate { text: String },
    #[serde(rename = "voice.fx")]
    VoiceFx {
        id: String,
        effect: String,
        /// Dauer in Sekunden, 0 = bis aufgehoben
        #[serde(default)]
        secs: u32,
    },
    /// verdict: "ok" | "changed" (dann mit `item`) | "no"
    #[serde(rename = "prop.decide")]
    PropDecide { id: String, verdict: String, #[serde(default)] item: Option<Value>, #[serde(default)] comment: String },
    // ── alle (Spieler mit Prüfung) ──
    #[serde(rename = "chat")]
    Chat {
        text: String,
        #[serde(default)]
        to: Option<Value>,
        #[serde(default, rename = "as")]
        as_char: Option<String>,
        #[serde(default)]
        emote: bool,
    },
    #[serde(rename = "roll")]
    Roll {
        formula: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        char: Option<String>,
        #[serde(default)]
        dc: Option<Value>,
        #[serde(default)]
        hidden: Option<bool>,
    },
    #[serde(rename = "token.move")]
    TokenMove { scene: String, id: String, x: f64, y: f64 },
    #[serde(rename = "char.create")]
    CharCreate { #[serde(default)] char: Option<Value> },
    #[serde(rename = "char.set")]
    CharSet { id: String, path: Vec<String>, #[serde(default, deserialize_with = "some", skip_serializing_if = "Option::is_none")] value: Option<Value> },
    #[serde(rename = "char.del")]
    CharDel { id: String, path: Vec<String> },
    #[serde(rename = "char.claim")]
    CharClaim { id: String },
    #[serde(rename = "char.release")]
    CharRelease { id: String },
    /// `x`/`y` wirken nur bei der GM
    #[serde(rename = "token.place")]
    TokenPlace { char: String, #[serde(default)] x: Option<f64>, #[serde(default)] y: Option<f64> },
    #[serde(rename = "ping")]
    Ping { x: f64, y: f64 },
    #[serde(rename = "door")]
    Door { scene: String, x: f64, y: f64 },
    /// draw: { id?, kind, pts, color, width?, text?, fill? }
    #[serde(rename = "draw.add")]
    DrawAdd { scene: String, draw: Value },
    #[serde(rename = "draw.del")]
    DrawDel { scene: String, id: String },
    #[serde(rename = "vote")]
    Vote { #[serde(default)] choice: Option<String> },
    #[serde(rename = "init.roll")]
    InitRoll { char: String },
    #[serde(rename = "turn.end")]
    TurnEnd,
    #[serde(rename = "player.set")]
    PlayerSet { #[serde(default)] name: Option<String>, #[serde(default)] color: Option<String> },
    #[serde(rename = "npc.say")]
    NpcSay { char: String, text: String, #[serde(default)] private: bool, #[serde(default, rename = "as")] as_char: Option<String> },
    #[serde(rename = "voice.set")]
    VoiceSet { peer: String, #[serde(default)] muted: bool },
    #[serde(rename = "voice.leave")]
    VoiceLeave,
    #[serde(rename = "loot.open")]
    LootOpen { scene: String, id: String },
    #[serde(rename = "loot.close")]
    LootClose { scene: String, id: String },
    #[serde(rename = "prop.submit")]
    PropSubmit { char: String, item: Value, #[serde(default)] note: String },
    #[serde(rename = "prop.withdraw")]
    PropWithdraw { id: String },
    #[serde(rename = "item.give")]
    ItemGive { from: String, to: String, item: String, #[serde(default)] qty: Option<f64> },
    #[serde(rename = "item.drop")]
    ItemDrop { scene: String, char: String, item: String, #[serde(default)] qty: Option<f64>, #[serde(default, skip_serializing_if = "Option::is_none")] x: Option<f64>, #[serde(default, skip_serializing_if = "Option::is_none")] y: Option<f64> },
    /// Gegenstand aus dem Bogen in eine Kiste
    #[serde(rename = "item.stash")]
    ItemStash { from: String, item: String, scene: String, token: String, #[serde(default)] qty: Option<f64> },
    /// hingelegten Gegenstand verschieben; Mitspieler nur mit einer Figur `char`, die danebensteht
    #[serde(rename = "item.move")]
    ItemMove { scene: String, id: String, x: f64, y: f64, #[serde(default)] char: String },
    /// Spielleitung vergibt Neues: an eine Figur (`to`), in eine Kiste (`scene`, `token`) oder auf die Karte (`scene`, `x`, `y`)
    #[serde(rename = "item.grant")]
    ItemGrant { item: Value, #[serde(default)] to: String, #[serde(default)] scene: String, #[serde(default)] token: String, #[serde(default)] x: f64, #[serde(default)] y: f64 },
    #[serde(rename = "item.use")]
    ItemUse { char: String, item: String, #[serde(default, skip_serializing_if = "Option::is_none")] on: Option<String> },
    /// eigene Zeichnung (`up:`-Bild) als Gegenstand auf die Karte
    #[serde(rename = "sketch.place")]
    SketchPlace { scene: String, art: String, x: f64, y: f64, #[serde(default)] size: Option<f64>, #[serde(default)] name: String },
    #[serde(rename = "sketch.del")]
    SketchDel { scene: String, id: String },
    /// Gegenstand aus einer offenen Kiste in den Bogen einer Figur; ohne `qty` den ganzen Stapel.
    /// durch einen Ausgang reisen; `tokens` nur für die Spielleitung, ohne = alle Helden der Karte
    /// Logbuch: neuer Eintrag (ohne `id`) oder eigenen ändern; die Spielleitung darf jeden
    #[serde(rename = "journal.write")]
    JournalWrite { #[serde(default)] id: Option<String>, title: String, text: String },
    #[serde(rename = "journal.remove")]
    JournalRemove { id: String },
    #[serde(rename = "exit.use")]
    ExitUse { exit: String, #[serde(default)] tokens: Option<Vec<String>> },
    #[serde(rename = "loot.take")]
    LootTake { scene: String, id: String, item: String, char: String, #[serde(default)] qty: Option<f64> },
}

/// So viele Logbuch-Einträge darf eine Person höchstens haben.
const JOURNAL_PER_PLAYER: usize = 100;

/// Überschrift dessen, was die Spielleitung mit `narrate` erzählt
pub const NARRATOR: &str = "Erzählt";
const GM_ONLY: &str = "set del merge batch scene.activate story.goto story.choose story.show combat.start combat.next combat.prev combat.end \
combat.add combat.del combat.set sfx board.play board.stop focus player.kick table.roll terrain.paint fog.paint fog.all tokens.move tokens.del \
handout.show log.clear npc.reply npc.memory voice.fx prop.decide item.grant narrate";
const FOR_ALL: &str = "chat roll token.move char.create char.set char.del char.claim char.release token.place ping door draw.add draw.del vote \
init.roll turn.end player.set npc.say voice.set voice.leave loot.open loot.close loot.take prop.submit prop.withdraw item.give item.drop item.stash item.move item.use sketch.place sketch.del exit.use journal.write journal.remove";

impl Action {
    pub fn is_gm_only(&self) -> bool {
        use Action::*;
        !matches!(
            self,
            Chat { .. } | Roll { .. } | TokenMove { .. } | CharCreate { .. } | CharSet { .. } | CharDel { .. } | CharClaim { .. } | CharRelease { .. }
                | TokenPlace { .. } | Ping { .. } | Door { .. } | DrawAdd { .. } | DrawDel { .. } | Vote { .. } | InitRoll { .. } | TurnEnd
                | PlayerSet { .. } | NpcSay { .. } | VoiceSet { .. } | VoiceLeave | LootOpen { .. } | LootClose { .. } | LootTake { .. }
                | PropSubmit { .. } | PropWithdraw { .. } | ItemGive { .. } | ItemDrop { .. } | ItemStash { .. } | ItemMove { .. } | ItemUse { .. } | SketchPlace { .. } | SketchDel { .. } | ExitUse { .. }
                | JournalWrite { .. } | JournalRemove { .. }
        )
    }
}

// ───────────── Werte ─────────────

pub fn can_control(state: &Campaign, actor: &Actor, cid: &str) -> bool {
    match actor {
        Actor::Gm => true,
        Actor::Player(p) => state.chars.get(cid).and_then(|c| c.owners.get(p)) == Some(&true),
    }
}

fn present(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| !v.is_null())
}

fn bar_value(ch: Option<&Char>, f: &Field) -> (f64, f64) {
    let v = present(ch.and_then(|c| c.values.get(&f.id)));
    let max = f.max.map(jnum);
    let def = present(Some(&f.def));
    let (base_cur, base_max) = match &f.def {
        Value::Object(o) => (present(o.get("cur")).cloned(), present(o.get("max")).cloned()),
        _ => (def.cloned().or_else(|| max.clone()), max.clone().or_else(|| def.cloned())),
    };
    let (cur, max) = match v {
        Some(Value::Object(o)) => (present(o.get("cur")).cloned().or(base_cur), present(o.get("max")).cloned().or(base_max)),
        Some(v) => (Some(v.clone()), base_max),
        None => (base_cur, base_max),
    };
    (cur.as_ref().and_then(to_num).unwrap_or(0.0), max.as_ref().and_then(to_num).unwrap_or(0.0))
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Werte für Formeln: @key, @key.max; berechnete Felder mit Schutz vor Zirkelbezügen.
pub struct Resolver<'a> {
    state: &'a Campaign,
    ch: Option<&'a Char>,
    memo: HashMap<String, f64>,
    busy: HashSet<String>,
}

pub fn resolver<'a>(state: &'a Campaign, cid: &str) -> Resolver<'a> {
    Resolver { state, ch: state.chars.get(cid), memo: HashMap::new(), busy: HashSet::new() }
}

impl Resolver<'_> {
    pub fn get(&mut self, name: &str) -> f64 {
        let Some(ch) = self.ch else { return 0.0 };
        let low = name.to_lowercase();
        if let Some(v) = self.memo.get(&low) {
            return *v;
        }
        if self.busy.contains(&low) || self.busy.len() > 40 {
            return 0.0;
        }
        let is_max = low.ends_with(".max");
        let key = if is_max { &low[..low.len() - 4] } else { &low };
        let state = self.state;
        let Some(f) = state.system.fields.iter().find(|x| x.key.to_lowercase() == key) else { return 0.0 };
        self.busy.insert(low.clone());
        let v = match f.kind.as_str() {
            "calc" => self.calc(f),
            "bar" => {
                let (cur, max) = bar_value(Some(ch), f);
                if is_max { max } else { cur }
            }
            "pips" if is_max => f.max.unwrap_or(0.0),
            kind => {
                let raw = present(ch.values.get(&f.id)).unwrap_or(&f.def);
                if kind == "check" { f64::from(u8::from(truthy(raw))) } else { to_num(raw).unwrap_or(0.0) }
            }
        };
        self.busy.remove(&low);
        self.memo.insert(low, v);
        v
    }

    fn calc(&mut self, f: &Field) -> f64 {
        let formula = f.formula.as_deref().filter(|x| !x.is_empty()).unwrap_or("0");
        dice::roll(formula, &mut |n| self.get(n), &mut || 0.0).map(|r| r.total).ok().filter(|v| v.is_finite()).unwrap_or(0.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Num(f64),
    Bar { cur: f64, max: f64 },
    Check(bool),
    Text(String),
}

/// Wert eines Feldes (id oder key) einer Figur.
pub fn field_value(state: &Campaign, cid: &str, field: &str) -> Option<FieldValue> {
    let fields = &state.system.fields;
    let f = fields.iter().find(|x| x.id == field).or_else(|| fields.iter().find(|x| x.key == field))?;
    let ch = state.chars.get(cid);
    let raw = present(ch.and_then(|c| c.values.get(&f.id))).unwrap_or(&f.def);
    Some(match f.kind.as_str() {
        "calc" => FieldValue::Num(resolver(state, cid).calc(f)),
        "bar" => {
            let (cur, max) = bar_value(ch, f);
            FieldValue::Bar { cur, max }
        }
        "num" | "pips" => FieldValue::Num(to_num(raw).unwrap_or(0.0)),
        "check" => FieldValue::Check(truthy(raw)),
        _ => FieldValue::Text(to_text(raw)),
    })
}

fn sort_name(s: &str) -> String {
    s.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u").replace('ß', "ss")
}

/// Zugreihenfolge: höchste Initiative zuerst, ohne Wurf ans Ende.
pub fn turn_order(combat: &Combat) -> Vec<&Combatant> {
    let mut out: Vec<&Combatant> = combat.list.values().collect();
    let init = |e: &Combatant| e.init.filter(|v| !v.is_nan()).unwrap_or(f64::NEG_INFINITY);
    out.sort_by(|a, b| init(b).total_cmp(&init(a)).then_with(|| sort_name(&a.name).cmp(&sort_name(&b.name))).then_with(|| a.id.cmp(&b.id)));
    out
}

// ───────────── Prüfungen ─────────────

// Namen und Beschriftungen: keine Steuer- oder Richtungszeichen, keine Umbrüche.
fn one_line(v: &str, max: usize) -> String {
    let odd = |c: char| c.is_whitespace() || c < ' ' || c == '\u{7f}' || ('\u{202a}'..='\u{202e}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c) || c == '\u{feff}';
    let joined = cut(v, max * 2).split(odd).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    cut(&joined, max)
}

fn body(text: &str, empty: &str) -> R<String> {
    let cut = cut(text, TEXT_MAX);
    let t = cut.trim();
    if t.is_empty() { fail(empty) } else { Ok(t.to_string()) }
}

fn number(v: f64, lo: f64, hi: f64) -> R<f64> {
    if v.is_finite() { Ok(v.clamp(lo, hi)) } else { fail("Hier wird eine Zahl erwartet.") }
}
fn finite(v: f64) -> R<f64> {
    number(v, -BIG, BIG)
}
/// Zahl oder Zahl-Text.
fn loose(v: Option<&Value>) -> R<f64> {
    finite(v.and_then(to_num).unwrap_or(f64::NAN))
}
fn text(v: Option<&Value>, max: usize) -> R<String> {
    match v {
        Some(Value::String(s)) => Ok(cut(s, max)),
        _ => fail("Hier wird Text erwartet."),
    }
}
fn object(v: Option<&Value>) -> R<&serde_json::Map<String, Value>> {
    v.and_then(Value::as_object).ok_or_else(|| "Die Angaben sind unvollständig.".into())
}
fn image(v: Option<&Value>) -> R<String> {
    match v.and_then(Value::as_str) {
        Some(a) if is_art(a) => Ok(a.to_string()),
        _ => fail("Dieses Bild ist nicht erlaubt (nur Symbole, Uploads oder https-Adressen)."),
    }
}
fn color_str(v: &str) -> R<String> {
    if is_color(v) { Ok(v.to_string()) } else { fail("Das ist keine gültige Farbe.") }
}
fn color(v: Option<&Value>) -> R<String> {
    color_str(v.and_then(Value::as_str).unwrap_or(""))
}

fn scene_by<'a>(s: &'a Campaign, id: &str) -> R<&'a Scene> {
    s.scenes.get(id).ok_or_else(|| "Diese Szene gibt es nicht.".into())
}
fn scene_mut<'a>(s: &'a mut Campaign, id: &str) -> R<&'a mut Scene> {
    s.scenes.get_mut(id).ok_or_else(|| "Diese Szene gibt es nicht.".into())
}
fn char_by<'a>(s: &'a Campaign, id: &str) -> R<&'a Char> {
    s.chars.get(id).ok_or_else(|| "Diese Figur gibt es nicht.".into())
}

// ───────────── Kontext ─────────────

struct Ctx<'a, 'e> {
    actor: &'a Actor,
    env: &'a mut Env<'e>,
    events: Vec<Event>,
    result: Option<Value>,
    depth: u32,
}

impl Ctx<'_, '_> {
    fn gm(&self) -> bool {
        self.actor.is_gm()
    }
    fn from(&self) -> String {
        self.actor.key().to_string()
    }
    fn event(&mut self, to: &str, kind: EventKind) {
        self.events.push(Event { to: to.to_string(), kind });
    }
    fn my_char<'s>(&self, s: &'s Campaign, cid: &str) -> R<&'s Char> {
        let ch = char_by(s, cid)?;
        if !can_control(s, self.actor, cid) {
            return fail("Diese Figur gehört dir nicht.");
        }
        Ok(ch)
    }
    /// Spieler dürfen nur in der aktiven Szene handeln.
    fn scene_for<'s>(&self, s: &'s Campaign, id: &str) -> R<&'s Scene> {
        if !self.gm() && id != s.scene {
            return fail("Diese Szene ist gerade nicht aktiv.");
        }
        scene_by(s, id)
    }

    /// Log-Eintrag mit Absender: Figur `cid` oder die Person selbst.
    fn speaker(&self, s: &Campaign, cid: Option<&str>) -> R<LogEntry> {
        let mut e = LogEntry { from: self.from(), ..LogEntry::default() };
        if let Some(cid) = cid.filter(|c| !c.is_empty()) {
            let ch = self.my_char(s, cid)?;
            (e.name, e.color, e.as_char) = (ch.name.clone(), ch.color.clone(), cid.to_string());
            return Ok(e);
        }
        match s.players.get(self.actor.key()).filter(|_| !self.gm()) {
            Some(p) => (e.name, e.color) = (p.name.clone(), p.color.clone()),
            None => e.name = "Spielleitung".into(),
        }
        Ok(e)
    }

    fn log_roll(&mut self, s: &mut Campaign, mut who: LogEntry, label: &str, res: RollResult, hidden: bool) {
        (who.kind, who.text, who.hidden, who.roll) = ("roll".into(), label.into(), hidden, Some(res));
        let (id, _) = add_log(s, who, self.env.now);
        let kind = EventKind::Roll { id, from: self.from() };
        if !hidden {
            self.event("all", kind);
        } else {
            self.event("gm", kind.clone());
            if !self.gm() {
                let pid = self.from();
                self.event(&pid, kind);
            }
        }
    }
}

/// Empfänger eines Flüsterns: None = alle.
fn recipients(s: &Campaign, to: Option<&Value>) -> R<Option<Flags>> {
    let Some(to) = present(to) else { return Ok(None) };
    let ids: Flags = object(Some(to))?
        .iter()
        .filter(|(k, v)| **v == Value::Bool(true) && (*k == "gm" || s.players.contains_key(*k)))
        .take(50)
        .map(|(k, _)| (k.clone(), true))
        .collect();
    if ids.is_empty() {
        return fail("Diesen Empfänger gibt es nicht.");
    }
    Ok(Some(ids))
}

fn judge(res: &RollResult, dc: f64) -> bool {
    res.success.map_or(res.total >= dc, |s| s > 0.0)
}

// ───────────── Figuren-Eingaben ─────────────

fn field_input(f: &Field, v: Option<&Value>) -> R<Value> {
    Ok(match f.kind.as_str() {
        "num" => jnum(loose(v)?),
        "pips" => {
            let max = f.max.filter(|m| *m > 0.0).unwrap_or(100.0);
            jnum(js_round(loose(v)?.clamp(0.0, max)))
        }
        "bar" => {
            let o = object(v)?;
            json!({ "cur": jnum(loose(o.get("cur"))?), "max": jnum(loose(o.get("max"))?) })
        }
        "check" => match v {
            Some(Value::Bool(b)) => Value::Bool(*b),
            Some(n) if n.as_f64() == Some(0.0) || n.as_f64() == Some(1.0) => Value::Bool(n.as_f64() == Some(1.0)),
            _ => return fail("Hier wird Ja oder Nein erwartet."),
        },
        "text" => text(v, 500)?.into(),
        "long" => text(v, TEXT_MAX)?.into(),
        "select" => {
            let s = text(v, 200)?;
            if f.options.as_ref().is_some_and(|o| !o.is_empty() && !s.is_empty() && !o.contains(&s)) {
                return fail("Diese Auswahl gibt es nicht.");
            }
            s.into()
        }
        _ => return fail("Dieses Feld kann man nicht ändern."),
    })
}

const ITEM_KEYS: [&str; 7] = ["name", "qty", "art", "text", "roll", "cat", "n"];

fn item_prop(k: &str, v: Option<&Value>) -> R<Value> {
    Ok(match k {
        "name" => one_line(&text(v, 240)?, 120).into(),
        "qty" => jnum(loose(v)?.max(0.0)),
        "art" => image(v)?.into(),
        "text" => text(v, TEXT_MAX)?.into(),
        "roll" => text(v, 300)?.into(),
        "cat" => match v.and_then(Value::as_str) {
            Some(c @ ("item" | "skill")) => c.into(),
            _ => return fail("Unbekannte Art von Eintrag."),
        },
        _ => jnum(finite(v.and_then(Value::as_f64).unwrap_or(f64::NAN))?),
    })
}

fn item_input(iid: &str, v: Option<&Value>, prev: Option<&Item>) -> R<Value> {
    if prev.is_none() && !valid_id(iid) {
        return fail("Ungültige Kennung für einen Gegenstand.");
    }
    let mut it = serde_json::to_value(prev.cloned().unwrap_or_default()).map_err(|e| e.to_string())?;
    it["id"] = iid.into();
    let input = object(v)?;
    // bestätigte Gegenstände (mit Eigenschaften): nur die Menge
    let fixed = prev.is_some_and(|p| p.props.is_some());
    for k in ITEM_KEYS.into_iter().filter(|k| !fixed || *k == "qty") {
        if let Some(x) = input.get(k) {
            it[k] = item_prop(k, Some(x))?;
        }
    }
    Ok(it)
}

/// Prüft eine Änderung eines Spielers an seiner Figur. Ergebnis: Pfad und Wert (None = zurücksetzen).
fn player_edit(s: &Campaign, ch: &Char, path: &[String], v: Option<&Value>) -> R<(Vec<String>, Option<Value>)> {
    let parts: Vec<&str> = path.iter().map(String::as_str).collect();
    let same = || path.to_vec();
    let field = |id: &str| s.system.fields.iter().find(|f| f.id == id);
    Ok(match parts.as_slice() {
        ["name"] => {
            let name = one_line(&text(v, 160)?, 80);
            if name.is_empty() {
                return fail("Deine Figur braucht einen Namen.");
            }
            (same(), Some(name.into()))
        }
        ["art"] => (same(), Some(image(v)?.into())),
        ["color"] => (same(), Some(color(v)?.into())),
        ["desc"] => (same(), Some(text(v, TEXT_MAX)?.into())),
        ["sheet"] => match v.and_then(Value::as_str) {
            Some(t) if t.len() <= SHEET_MAX => (same(), Some(t.into())),
            _ => return fail("Der Charakterbogen ist zu groß."),
        },
        ["values"] => {
            let mut out = serde_json::Map::new();
            for (fid, val) in object(v)? {
                if let Some(f) = field(fid).filter(|f| f.kind != "calc" && f.kind != "dice" && safe_key(fid)) {
                    out.insert(fid.clone(), field_input(f, Some(val))?);
                }
            }
            (same(), Some(Value::Object(out)))
        }
        ["values", key, rest @ ..] => {
            let Some(f) = field(key).filter(|_| safe_key(key)) else { return fail("Dieses Feld gibt es nicht.") };
            match rest {
                [] if v.is_some_and(Value::is_null) => (same(), None),
                [] => (same(), Some(field_input(f, v)?)),
                [prop @ ("cur" | "max")] if f.kind == "bar" => {
                    let (cur, max) = bar_value(Some(ch), f);
                    let mut bar = json!({ "cur": jnum(cur), "max": jnum(max) });
                    bar[*prop] = jnum(loose(v)?);
                    (path[..2].to_vec(), Some(bar))
                }
                _ => return fail("Diesen Wert kannst du nicht ändern."),
            }
        }
        ["items"] => {
            let entries = object(v)?;
            if entries.len() > MAX_ITEMS {
                return fail("Das sind zu viele Gegenstände.");
            }
            let mut out = serde_json::Map::new();
            for (iid, it) in entries {
                out.insert(iid.clone(), item_input(iid, Some(it), ch.items.get(iid))?);
            }
            (same(), Some(Value::Object(out)))
        }
        ["items", key] => {
            let prev = ch.items.get(*key);
            if prev.is_none() && ch.items.len() >= MAX_ITEMS {
                return fail("Dein Inventar ist voll.");
            }
            (same(), Some(item_input(key, v, prev)?))
        }
        ["items", key, prop] if ch.items.contains_key(*key) && ITEM_KEYS.contains(prop) => {
            if *prop != "qty" && ch.items.get(*key).is_some_and(|i| i.props.is_some()) {
                return fail("Diesen Gegenstand hat die Spielleitung bestätigt.");
            }
            (same(), Some(item_prop(prop, v)?))
        }
        _ => return fail("Diesen Wert kannst du nicht ändern."),
    })
}

/// Setzt oder löscht einen Wert in einer Figur und liest sie typsicher neu ein.
fn edit_char(cid: &str, ch: &Char, path: &[String], value: Option<Value>) -> R<Char> {
    let mut v = serde_json::to_value(ch).map_err(|e| e.to_string())?;
    let path: Vec<Value> = path.iter().map(|p| json!(p)).collect();
    match value {
        Some(x) => set_in(&mut v, &path, x),
        None => del_in(&mut v, &path),
    }
    Ok(fix_char(cid, &v))
}

// ───────────── Karte ─────────────

/// Nächstes freies, begehbares Feld bei den Helden (sonst im aufgedeckten Bereich bzw. in der Mitte).
fn free_spot(s: &Campaign, scene: &Scene) -> (f64, f64) {
    let taken: HashSet<(i64, i64)> = scene.tokens.values().map(|t| (t.x.floor() as i64, t.y.floor() as i64)).collect();
    let fog = scene.fog.mode != "off";
    let lit = |x: usize, y: usize| !fog || crate::vision::cell(&scene.fog.rows, x as i64, y as i64) == Some('1');
    let mut pts: Vec<(f64, f64)> = scene.tokens.values().filter(|t| s.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).map(|t| (t.x, t.y)).collect();
    if pts.is_empty() && fog {
        for (y, r) in scene.fog.rows.iter().enumerate() {
            pts.extend(r.chars().enumerate().filter(|(_, c)| *c == '1').map(|(x, _)| (x as f64 + 0.5, y as f64 + 0.5)));
        }
    }
    if pts.is_empty() {
        pts.push((scene.w as f64 / 2.0, scene.h as f64 / 2.0));
    }
    let n = pts.len() as f64;
    let (ax, ay) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let mut best = None;
    let mut score = f64::INFINITY;
    for y in 0..scene.h {
        for x in 0..scene.w {
            let Some(ch) = crate::vision::cell(&scene.rows, x as i64, y as i64) else { continue };
            let Some(t) = terrain().get(&ch) else { continue };
            let solid = t.solid && !(ch == '.' && !scene.bg.art.is_empty());
            if t.blocks || solid || taken.contains(&(x as i64, y as i64)) {
                continue;
            }
            let d = hypot(x as f64 + 0.5 - ax, y as f64 + 0.5 - ay) + if lit(x, y) { 0.0 } else { 1000.0 };
            if d < score {
                score = d;
                best = Some((x as f64 + 0.5, y as f64 + 0.5));
            }
        }
    }
    best.unwrap_or(((scene.w / 2) as f64 + 0.5, (scene.h / 2) as f64 + 0.5))
}

fn move_token(scene: &mut Scene, tid: &str, x: f64, y: f64) {
    let (w, h) = (scene.w as f64, scene.h as f64);
    if let Some(t) = scene.tokens.get_mut(tid) {
        (t.x, t.y) = (x.clamp(0.0, w), y.clamp(0.0, h));
    }
}

/// Bewegung eines Mitspielers im Kampf: nur im eigenen Zug und nur so weit, wie die Aktionen reichen.
/// Liefert den Kampfeintrag samt neuem Stand (Aktionen, bezahlte Felder), falls es etwas zu verbuchen gibt.
fn walk_cost(cb: &Combat, t: &Token, to: (f64, f64)) -> R<Option<(String, u8, f64)>> {
    let mine = |e: &&Combatant| e.token == t.id || (e.token.is_empty() && e.char == t.char);
    let Some(e) = cb.list.values().find(mine) else { return Ok(None) };
    if cb.turn != e.id {
        return fail("Im Kampf bewegst du dich, wenn du am Zug bist.");
    }
    if e.speed == 0 {
        return Ok(None);
    }
    // Diagonalen zählen anderthalb; das halbe Feld Spielraum fängt das Einrasten ab
    let (dx, dy) = ((to.0 - t.x).abs(), (to.1 - t.y).abs());
    let way = dx.max(dy) + dx.min(dy) / 2.0;
    let speed = f64::from(e.speed);
    let need = ((way - e.steps - 0.5) / speed).ceil().max(0.0);
    if need > f64::from(e.actions) {
        let left = (e.steps + f64::from(e.actions) * speed).floor();
        return fail(&format!("Zu weit – in diesem Zug kommst du noch {left} Felder."));
    }
    Ok(Some((e.id.clone(), e.actions - need as u8, (e.steps + need * speed - way).max(0.0))))
}

/// Setzt für eine Liste [x,y,x,y,…] das Zeichen ch.
fn paint_rows(rows: &[String], cells: &[f64], ch: char) -> R<Vec<String>> {
    if cells.len() > MAX_MAP * MAX_MAP * 2 {
        return fail("Die Liste fehlt oder ist zu lang.");
    }
    let mut out: Vec<Vec<char>> = rows.iter().map(|r| r.chars().collect()).collect();
    for &[x, y] in cells.as_chunks::<2>().0 {
        if x.fract() == 0.0 && y.fract() == 0.0 && x >= 0.0 && y >= 0.0 {
            if let Some(cell) = out.get_mut(y as usize).and_then(|r| r.get_mut(x as usize)) {
                *cell = ch;
            }
        }
    }
    Ok(out.into_iter().map(|r| r.into_iter().collect()).collect())
}

// ───────────── Story und Kampf ─────────────

fn goto(s: &mut Campaign, c: &mut Ctx, id: &str) -> R {
    let Some(node) = s.story.nodes.get_mut(id) else { return fail("Diesen Story-Knoten gibt es nicht.") };
    node.seen = true;
    let node = node.clone();
    s.story.current = id.to_string();
    s.story.trail.push(id.to_string());
    let extra = s.story.trail.len().saturating_sub(500);
    s.story.trail.drain(..extra);
    s.story.votes.clear();
    if s.scenes.contains_key(&node.scene) {
        s.scene = node.scene.clone();
    }
    if safe_key(&node.amb) {
        let vol = s.audio.amb.get(&node.amb).copied().filter(|v| *v > 0.0).unwrap_or(0.6);
        s.audio.amb = IndexMap::from([(node.amb.clone(), vol)]);
    }
    let events = apply_fx(s, &node.fx, c.env.now, None);
    c.events.extend(events);
    if s.story.shown {
        let text = fill_vars(&node.text, &s.story.vars);
        add_log(s, LogEntry { kind: "story".into(), name: node.title, text, ..LogEntry::default() }, c.env.now);
    }
    Ok(())
}

fn roll_init(s: &Campaign, c: &mut Ctx, cid: &str) -> R<RollResult> {
    let formula = if s.system.initiative.is_empty() { "1d20" } else { &s.system.initiative };
    let mut res = resolver(s, cid);
    dice::roll(formula, &mut |n| res.get(n), &mut *c.env.rng).map_err(|e| e.0)
}

fn add_combatant(s: &mut Campaign, c: &mut Ctx, token: Option<&Token>, cid: &str) {
    let ch = s.chars.get(cid);
    let first = |a: Option<&String>, b: Option<&String>| a.filter(|x| !x.is_empty()).or(b).cloned().unwrap_or_default();
    let mut name = first(token.map(|t| &t.name), ch.map(|c| &c.name));
    let art = first(token.map(|t| &t.art), ch.map(|c| &c.art));
    let color = first(token.map(|t| &t.color), ch.map(|c| &c.color));
    if name.is_empty() {
        name = "Unbekannt".into();
    }
    let pc = ch.is_some_and(|c| c.kind == "pc");
    let char = if ch.is_some() { cid.to_string() } else { String::new() };
    // Spielerfiguren würfeln selbst
    let init = (!pc).then(|| roll_init(s, c, cid).map_or(0.0, |r| r.total));
    let id = uid("k", 10);
    let entry = Combatant { id: id.clone(), name, init, art, color, char, token: token.map(|t| t.id.clone()).unwrap_or_default(), hidden: token.is_some_and(|t| t.hidden), ..Combatant::default() };
    s.combat.list.insert(id, entry);
}

fn add_named(s: &mut Campaign, c: &mut Ctx, name: &str) {
    add_combatant(s, c, None, "");
    if let Some((_, e)) = s.combat.list.last_mut() {
        e.name = name.to_string();
    }
}

fn first_turn(combat: &Combat) -> String {
    turn_order(combat).first().map(|e| e.id.clone()).unwrap_or_default()
}

/// Nächster (dir 1) oder voriger (dir -1) Zug.
fn advance(cb: &mut Combat, dir: i32) {
    let order: Vec<String> = turn_order(cb).iter().map(|e| e.id.clone()).collect();
    match order.iter().position(|id| *id == cb.turn) {
        _ if order.is_empty() => cb.turn.clear(),
        None => cb.turn = order[0].clone(),
        Some(i) if dir > 0 => {
            if i == order.len() - 1 {
                cb.round = cb.round.saturating_add(1);
            }
            cb.turn = order[(i + 1) % order.len()].clone();
        }
        Some(i) if i > 0 => cb.turn = order[i - 1].clone(),
        Some(_) if cb.round > 1 => {
            cb.round -= 1;
            cb.turn = order[order.len() - 1].clone();
        }
        Some(_) => {}
    }
}

fn need_fight(s: &Campaign) -> R {
    if s.combat.on { Ok(()) } else { fail("Gerade läuft kein Kampf.") }
}

// ───────────── Aktionen der GM auf JSON-Ebene ─────────────

fn gm_path(p: &[Value]) -> R<&[Value]> {
    if safe_path(p) { Ok(p) } else { fail("Ungültiger Pfad.") }
}

fn container(root: &Value, path: &[Value]) -> R {
    for i in 1..=path.len() {
        match get_in(root, &path[..i]) {
            None => break,
            Some(v) if i < path.len() && !v.is_object() && !v.is_array() => return fail("Dieser Pfad führt ins Leere."),
            _ => {}
        }
    }
    Ok(())
}

fn edit_json(s: &mut Campaign, f: impl FnOnce(&mut Value) -> R) -> R {
    let mut v = serde_json::to_value(&*s).map_err(|e| e.to_string())?;
    f(&mut v)?;
    *s = read_state(&v);
    Ok(())
}

// ───────────── Kisten ─────────────

/// Die Kiste, falls der Handelnde an sie herankommt. Spieler brauchen eine eigene Figur (`char`: genau diese) daneben.
fn chest<'s>(s: &'s Campaign, c: &Ctx, scene: &str, id: &str, char: Option<&str>) -> R<&'s Loot> {
    let sc = c.scene_for(s, scene)?;
    let Some((t, loot)) = sc.tokens.get(id).filter(|t| c.gm() || !t.hidden).and_then(|t| Some((t, t.loot.as_ref()?))) else {
        return fail("Hier gibt es nichts zu öffnen.");
    };
    if !c.gm() {
        let reach = |o: &Token| DOOR_REACH + (t.size.max(1.0) - 1.0) / 2.0 + (o.size.max(1.0) - 1.0) / 2.0 + 1e-9;
        let near = sc.tokens.values().any(|o| {
            !o.char.is_empty() && char.is_none_or(|x| o.char == x) && can_control(s, c.actor, &o.char) && hypot(o.x - t.x, o.y - t.y) <= reach(o)
        });
        if !near {
            return fail("Du stehst zu weit weg.");
        }
    }
    Ok(loot)
}

fn take_loot(s: &mut Campaign, c: &mut Ctx, scene: &str, id: &str, item: &str, char: &str, qty: Option<f64>) -> R<()> {
    let mut ch = c.my_char(s, char)?.clone();
    let had = ch.clone();
    let loot = chest(s, c, scene, id, Some(char))?;
    if loot.state != "open" {
        return fail("Erst öffnen.");
    }
    let Some(found) = loot.items.get(item).cloned() else { return fail("Das hat schon jemand genommen.") };
    let want = match qty {
        Some(q) => finite(q)?,
        None => found.qty,
    };
    if want <= 0.0 && found.qty > 0.0 {
        return fail("Die Menge muss größer als null sein.");
    }
    let amount = want.min(found.qty);
    // gleiche Sachen liegen im Bogen auf einem Stapel
    let same = ch.items.values_mut().find(|i| same_item(i, &found));
    match same {
        Some(i) => i.qty = (i.qty + amount).min(BIG),
        None => {
            if ch.items.len() >= MAX_ITEMS {
                return fail("Dein Inventar ist voll.");
            }
            let key = if ch.items.contains_key(item) || !safe_key(item) { uid("i", 10) } else { item.to_string() };
            ch.items.insert(key.clone(), Item { id: key, qty: amount, ..found.clone() });
        }
    }
    if !c.gm() {
        crate::carry::check(s, char, &had, &ch)?;
    }
    let from = scene_mut(s, scene)?.tokens.get_mut(id).ok_or("Hier gibt es nichts zu öffnen.")?;
    let title = if from.name.is_empty() { "der Kiste".to_string() } else { from.name.clone() };
    let bag = from.extra.contains_key("bag");
    if let Some(l) = from.loot.as_mut() {
        if amount < found.qty {
            if let Some(i) = l.items.get_mut(item) {
                i.qty -= amount;
            }
        } else {
            l.items.shift_remove(item);
        }
    }
    // ein leer geräumter Beutel verschwindet
    if from.extra.get("bag").is_some() && from.loot.as_ref().is_some_and(|l| l.items.is_empty()) {
        scene_mut(s, scene)?.tokens.shift_remove(id);
    }
    let count = if amount == 1.0 { String::new() } else { format!("{}× ", fmt_num(amount)) };
    let text = if bag { format!("{} hebt {count}{} auf.", ch.name, found.name) } else { format!("{} nimmt {count}{} aus: {title}.", ch.name, found.name) };
    s.chars.insert(char.to_string(), ch);
    let secret = c.gm() && !things::open_char(s, char);
    let show = things::char_place(s, char);
    things::announce(s, text, show, secret, c.env.now);
    Ok(())
}

#[path = "things.rs"]
mod things;
pub use things::{announce, char_place, lay, open_char, open_spot, put, refund_action, spend_action, take, together};
use things::same_item;

#[path = "travel.rs"]
mod travel;

// ───────────── Ausführen ─────────────

fn run(s: &mut Campaign, a: &Action, c: &mut Ctx) -> R {
    use Action as A;
    if a.is_gm_only() && !c.gm() {
        return fail("Das darf nur die Spielleitung.");
    }
    match a {
        A::Set { path, value } => {
            let path = gm_path(path)?;
            let Some(value) = value else { return fail("Der Wert fehlt.") };
            edit_json(s, |v| {
                container(v, path)?;
                set_in(v, path, value.clone());
                Ok(())
            })?;
        }
        A::Del { path } => {
            let path = gm_path(path)?;
            edit_json(s, |v| {
                del_in(v, path);
                Ok(())
            })?;
        }
        A::Merge { path, value } => {
            let path = gm_path(path)?;
            edit_json(s, |v| {
                container(v, path)?;
                let value = object(Some(value))?;
                match get_in(v, path) {
                    Some(t) if !t.is_object() => return fail("Hier lässt sich nichts zusammenführen."),
                    Some(_) => {}
                    None => set_in(v, path, json!({})),
                }
                for (k, x) in value {
                    if safe_path(&[json!(k)]) {
                        let mut full = path.to_vec();
                        full.push(json!(k));
                        set_in(v, &full, x.clone());
                    }
                }
                Ok(())
            })?;
        }
        A::Batch { actions } => {
            c.depth += 1;
            if c.depth > 3 {
                return fail("Zu tief verschachtelt.");
            }
            if actions.len() > 2000 {
                return fail("Die Liste fehlt oder ist zu lang.");
            }
            for sub in actions {
                run(s, sub, c)?;
            }
            c.depth -= 1;
        }
        A::SceneActivate { id } => {
            scene_by(s, id)?;
            s.scene = id.clone();
        }
        A::StoryGoto { id } => goto(s, c, id)?,
        A::StoryChoose { choice, outcome } => {
            let Some(node) = s.story.nodes.get(&s.story.current) else { return fail("Gerade ist keine Story-Szene aktiv.") };
            let Some(choice) = node.choices.iter().find(|x| x.id == *choice).cloned() else { return fail("Diese Entscheidung gibt es nicht.") };
            let mut ok = true;
            if let Some(check) = &choice.check {
                match outcome.as_deref() {
                    Some(o @ ("ok" | "fail")) => ok = o == "ok",
                    _ => {
                        let formula = if check.formula.is_empty() { "1d20" } else { &check.formula };
                        let vars = &s.story.vars;
                        let mut res = dice::roll(formula, &mut |n| vars.get(n).and_then(to_num).unwrap_or(0.0), &mut *c.env.rng).map_err(|e| e.0)?;
                        ok = judge(&res, check.dc);
                        (res.dc, res.ok, res.label) = (Some(check.dc), Some(ok), Some("Probe".into()));
                        let hidden = s.settings.gm_rolls_hidden;
                        let who = LogEntry { from: "gm".into(), name: "Probe".into(), ..LogEntry::default() };
                        c.log_roll(s, who, &choice.text, res, hidden);
                    }
                }
            }
            c.result = Some(if ok { "ok" } else { "fail" }.into());
            if ok {
                let events = apply_fx(s, &choice.fx, c.env.now, None);
                c.events.extend(events);
            }
            s.story.votes.clear();
            let target = if ok { choice.to.clone() } else { choice.check.map(|k| k.fail).unwrap_or_default() };
            if s.story.nodes.contains_key(&target) {
                goto(s, c, &target)?;
            }
        }
        A::StoryShow { on } => s.story.shown = *on,
        A::CombatStart => {
            (s.combat.on, s.combat.round) = (true, 1);
            s.combat.turn = first_turn(&s.combat);
        }
        A::CombatNext => {
            need_fight(s)?;
            advance(&mut s.combat, 1);
        }
        A::CombatPrev => {
            need_fight(s)?;
            advance(&mut s.combat, -1);
        }
        A::CombatEnd => s.combat = Combat::default(),
        A::CombatAdd { tokens, chars, name } => {
            let tokens = tokens.as_deref().unwrap_or_default();
            let chars = chars.as_deref().unwrap_or_default();
            if tokens.len() > 200 || chars.len() > 200 {
                return fail("Die Liste fehlt oder ist zu lang.");
            }
            for tid in tokens {
                let token = s.scenes.get(&s.scene).and_then(|sc| sc.tokens.get(tid)).or_else(|| s.scenes.values().find_map(|sc| sc.tokens.get(tid))).cloned();
                if let Some(t) = token.filter(|_| !s.combat.list.values().any(|e| e.token == *tid)) {
                    add_combatant(s, c, Some(&t), &t.char.clone());
                }
            }
            for cid in chars {
                if !s.chars.contains_key(cid) || s.combat.list.values().any(|e| e.char == *cid) {
                    continue;
                }
                let scene = s.scenes.get(&s.scene).or_else(|| s.scenes.values().next());
                let token = scene.and_then(|sc| sc.tokens.values().find(|t| t.char == *cid)).cloned();
                add_combatant(s, c, token.as_ref(), cid);
            }
            if tokens.is_empty() && chars.is_empty() {
                let name = one_line(name.as_deref().unwrap_or(""), 80);
                if name.is_empty() {
                    return fail("Wen soll ich zum Kampf hinzufügen?");
                }
                add_named(s, c, &name);
            }
            if s.combat.on && !s.combat.list.contains_key(&s.combat.turn) {
                s.combat.turn = first_turn(&s.combat);
            }
        }
        A::CombatDel { id } => {
            if !s.combat.list.contains_key(id) {
                return fail("Diesen Kampfteilnehmer gibt es nicht.");
            }
            if s.combat.turn == *id {
                advance(&mut s.combat, 1);
                if s.combat.turn == *id {
                    s.combat.turn.clear();
                }
            }
            s.combat.list.shift_remove(id);
        }
        A::CombatSet { id, init } => {
            let init = init.map(finite).transpose()?;
            let Some(e) = s.combat.list.get_mut(id) else { return fail("Diesen Kampfteilnehmer gibt es nicht.") };
            e.init = init;
        }
        A::Sfx { id } => {
            if !safe_key(id) {
                return fail("Diesen Klang gibt es nicht.");
            }
            c.event("all", EventKind::Sfx { id: id.clone() });
        }
        // eigene Tondatei geht vor eingebautem Effekt
        A::BoardPlay { id } => {
            let Some(b) = s.board.get(id) else { return fail("Diese Taste gibt es auf dem Soundboard nicht.") };
            let kind = if !b.asset.is_empty() {
                EventKind::Sound { asset: b.asset.clone(), vol: b.vol.clamp(0.0, 1.0) }
            } else if !b.sfx.is_empty() {
                EventKind::Sfx { id: b.sfx.clone() }
            } else {
                return fail("Auf dieser Taste liegt noch kein Klang.");
            };
            c.event("all", kind);
        }
        A::BoardStop => c.event("all", EventKind::SoundStop),
        A::Focus { x, y } => {
            let kind = EventKind::Focus { x: finite(*x)?, y: finite(*y)? };
            c.event("all", kind);
        }
        A::PlayerKick { id } => {
            if s.players.shift_remove(id).is_none() {
                return fail("Diese Person sitzt nicht am Tisch.");
            }
            s.story.votes.shift_remove(id);
            s.vc.shift_remove(id);
            crate::state::set_voice_fx(s, id, "", 0, 0);
            for ch in s.chars.values_mut() {
                ch.owners.shift_remove(id);
            }
        }
        A::TableRoll { id, hidden } => {
            let all = crate::tables::with_builtin(&s.tables);
            let Some(t) = all.get(id) else { return fail("Diese Tabelle gibt es nicht.") };
            let name = t.name.clone();
            let result = cut(&roll_table(&all, id, &mut *c.env.rng), TEXT_MAX);
            c.result = Some(result.clone().into());
            add_log(s, LogEntry { kind: "table".into(), name, text: result, hidden: *hidden, ..LogEntry::default() }, c.env.now);
        }
        A::TerrainPaint { scene, ch, cells } => {
            let sc = scene_mut(s, scene)?;
            let mut chars = ch.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else { return fail("Dieses Gelände gibt es nicht.") };
            if !terrain().contains_key(&ch) {
                return fail("Dieses Gelände gibt es nicht.");
            }
            sc.rows = paint_rows(&fit_terrain(&sc.rows, sc.w, sc.h, 'g'), cells, ch)?;
        }
        // on: true deckt auf, false verdeckt
        A::FogPaint { scene, on, cells } => {
            let sc = scene_mut(s, scene)?;
            sc.fog.rows = paint_rows(&fit_fog(&sc.fog.rows, sc.w, sc.h), cells, if *on { '1' } else { '0' })?;
        }
        A::FogAll { scene, on } => {
            let sc = scene_mut(s, scene)?;
            sc.fog.rows = fit_rows::<&str>(&[], sc.w, sc.h, if *on { '1' } else { '0' }, |_| true);
        }
        A::TokensMove { scene, moves } => {
            let sc = scene_mut(s, scene)?;
            for (tid, [x, y]) in moves {
                if sc.tokens.contains_key(tid) {
                    move_token(sc, tid, finite(*x)?, finite(*y)?);
                }
            }
        }
        A::TokensDel { scene, ids } => {
            let Some(sc) = s.scenes.get_mut(scene) else { return fail("Diese Szene gibt es nicht.") };
            if ids.len() > 5000 {
                return fail("Die Liste fehlt oder ist zu lang.");
            }
            for tid in ids {
                if sc.tokens.shift_remove(tid).is_some() {
                    s.combat.list.values_mut().filter(|e| e.token == *tid).for_each(|e| e.token.clear());
                }
            }
        }
        A::HandoutShow { id, to } => {
            if !s.handouts.contains_key(id) {
                return fail("Dieses Handout gibt es nicht.");
            }
            let to = match to.as_str() {
                Some("all") => Audience::All,
                Some("none") => Audience::None,
                _ => Audience::Some(recipients(s, Some(to))?.ok_or("An wen soll das Handout gehen?")?),
            };
            let targets: Vec<String> = match &to {
                Audience::All => vec!["all".into()],
                Audience::Some(f) => f.keys().cloned().collect(),
                Audience::None => vec![],
            };
            for t in targets {
                c.event(&t, EventKind::Handout { id: id.clone() });
            }
            if let Some(h) = s.handouts.get_mut(id) {
                h.to = Some(to);
            }
        }
        A::LogClear => s.log.clear(),
        A::NpcReply { char, text, to } => {
            let ch = char_by(s, char)?;
            let (name, color) = (ch.name.clone(), ch.color.clone());
            let text = body(text, "Die Antwort ist leer.")?;
            let to = recipients(s, to.as_ref())?;
            add_log(s, LogEntry { name, color, as_char: char.clone(), text, to, ..LogEntry::default() }, c.env.now);
        }
        A::Narrate { text } => {
            let text = body(text, "Es gibt nichts zu erzählen.")?;
            add_log(s, LogEntry { kind: "story".into(), name: NARRATOR.into(), text, ..LogEntry::default() }, c.env.now);
        }
        // Eigene Aktion, damit das fortgeschriebene Gedächtnis nicht im Rückgängig-Verlauf landet.
        A::NpcMemory { char, memory } => {
            char_by(s, char)?;
            let Some(ai) = s.chars.get_mut(char).and_then(|c| c.ai.as_mut()) else { return fail("Diese Figur hat kein Gedächtnis.") };
            ai.memory = cut(memory, TEXT_MAX);
        }
        A::VoiceFx { id, effect, secs } => {
            if id != "gm" && !s.players.contains_key(id) {
                return fail("Diese Person sitzt nicht am Tisch.");
            }
            if effect.len() > 24 || !effect.bytes().all(|b| b.is_ascii_lowercase()) {
                return fail("Diesen Stimmfilter gibt es nicht.");
            }
            crate::state::set_voice_fx(s, id, effect, *secs, c.env.now);
        }

        A::Chat { text, to, as_char, emote } => {
            let text = body(text, "Schreib erst etwas.")?;
            let mut e = c.speaker(s, as_char.as_deref())?;
            (e.text, e.to, e.emote) = (text, recipients(s, to.as_ref())?, *emote);
            add_log(s, e, c.env.now);
        }
        A::Roll { formula, label, char, dc, hidden } => {
            if formula.trim().is_empty() || formula.chars().count() > 300 {
                return fail("Die Formel ist leer oder zu lang.");
            }
            let who = c.speaker(s, char.as_deref())?;
            let label = one_line(label.as_deref().unwrap_or(""), 200);
            let mut res = {
                let mut values = resolver(s, &who.as_char);
                dice::roll(formula, &mut |n| values.get(n), &mut *c.env.rng).map_err(|e| e.0)?
            };
            if !res.total.is_finite() {
                return fail("Bei dieser Formel kommt keine Zahl heraus.");
            }
            if !label.is_empty() {
                res.label = Some(label.clone());
            }
            if let Some(dc) = present(dc.as_ref()).filter(|v| v.as_str() != Some("")) {
                let dc = loose(Some(dc))?;
                (res.dc, res.ok) = (Some(dc), Some(judge(&res, dc)));
            }
            let hidden = if c.gm() { hidden.unwrap_or(s.settings.gm_rolls_hidden) } else { *hidden == Some(true) };
            c.result = serde_json::to_value(&res).ok();
            c.log_roll(s, who, &label, res, hidden);
        }
        A::ExitUse { exit, tokens } => travel::travel(s, c, exit, tokens.as_deref())?,
        A::TokenMove { scene, id, x, y } => {
            let sc = c.scene_for(s, scene)?;
            let Some(t) = sc.tokens.get(id) else { return fail("Diese Figur steht nicht auf der Karte.") };
            let (x, y) = (finite(*x)?, finite(*y)?);
            if !c.gm() {
                if t.char.is_empty() || !can_control(s, c.actor, &t.char) {
                    return fail("Das ist nicht deine Figur.");
                }
                if t.locked {
                    return fail("Diese Figur ist gerade festgesetzt.");
                }
                if s.settings.locked {
                    return fail("Die Spielleitung hat die Bewegung gerade gesperrt.");
                }
                if !can_walk(sc, (t.x, t.y), (x, y)) {
                    return fail("Da kommst du nicht durch.");
                }
                let paid = if s.combat.on { walk_cost(&s.combat, t, (x, y))? } else { None };
                if let Some((entry, actions, steps)) = paid {
                    if let Some(e) = s.combat.list.get_mut(&entry) {
                        (e.actions, e.steps) = (actions, steps);
                    }
                }
            }
            move_token(scene_mut(s, scene)?, id, x, y);
        }
        A::CharCreate { char } => {
            let empty = json!({});
            let raw = object(Some(present(char.as_ref()).unwrap_or(&empty)))?;
            if !c.gm() {
                if !s.settings.create_chars {
                    return fail("Neue Figuren legt hier nur die Spielleitung an.");
                }
                if s.chars.keys().filter(|cid| can_control(s, c.actor, cid)).count() >= MAX_OWN_CHARS {
                    return fail("Du hast schon sehr viele Figuren.");
                }
                if s.chars.len() >= MAX_CHARS {
                    return fail("In dieser Kampagne gibt es schon zu viele Figuren.");
                }
            }
            let id = match raw.get("id") {
                None => uid("c", 10),
                Some(Value::String(i)) if i.is_empty() => uid("c", 10),
                Some(Value::String(i)) if valid_id(i) => {
                    if s.chars.contains_key(i) {
                        return fail("Diese Figur gibt es schon.");
                    }
                    i.clone()
                }
                Some(_) => return fail("Ungültige Kennung für die Figur."),
            };
            let ch = if c.gm() {
                let mut v = serde_json::to_value(Char::default()).map_err(|e| e.to_string())?;
                for (k, x) in raw {
                    v[k.as_str()] = x.clone();
                }
                fix_char(&id, &v)
            } else {
                // Besitzer, Art, GM-Notizen und KI legt nie der Spieler fest.
                let mut ch = Char { id: id.clone(), owners: Flags::from([(c.from(), true)]), ..Char::default() };
                for k in ["name", "art", "color", "desc", "values", "items", "sheet"] {
                    if let Some(x) = raw.get(k) {
                        let (path, value) = player_edit(s, &ch, &[k.to_string()], Some(x))?;
                        ch = edit_char(&id, &ch, &path, value)?;
                    }
                }
                crate::carry::check(s, &id, &Char { items: Coll::new(), ..ch.clone() }, &ch)?;
                ch
            };
            c.result = Some(id.clone().into());
            s.chars.insert(id, ch);
        }
        A::CharSet { id, path, value } => {
            let ch = c.my_char(s, id)?;
            let json_path: Vec<Value> = path.iter().map(|p| json!(p)).collect();
            gm_path(&json_path)?;
            let next = if c.gm() {
                if path[0] == "id" || value.is_none() {
                    return fail("Diesen Wert kann ich nicht setzen.");
                }
                container(&serde_json::to_value(ch).map_err(|e| e.to_string())?, &json_path)?;
                edit_char(id, ch, path, value.clone())?
            } else {
                let (path, value) = player_edit(s, ch, path, value.as_ref())?;
                let next = edit_char(id, ch, &path, value)?;
                crate::carry::check(s, id, ch, &next)?;
                next
            };
            // neues Aussehen: Figuren auf den Karten, die noch das alte Bild tragen, ziehen mit
            if next.art != ch.art {
                let old = ch.art.clone();
                for t in s.scenes.values_mut().flat_map(|sc| sc.tokens.values_mut()).filter(|t| t.char == *id && t.art == old) {
                    t.art = next.art.clone();
                }
            }
            s.chars.insert(id.clone(), next);
        }
        A::CharDel { id, path } => {
            let ch = c.my_char(s, id)?;
            if path.len() != 2 || path[0] != "items" || !ch.items.contains_key(&path[1]) {
                return fail("Entfernen kannst du nur Gegenstände und Fähigkeiten.");
            }
            if let Some(ch) = s.chars.get_mut(id) {
                ch.items.shift_remove(&path[1]);
            }
        }
        A::CharClaim { id } => {
            if c.gm() {
                return fail("Das ist nur für Mitspieler gedacht.");
            }
            let ch = char_by(s, id)?;
            if ch.kind != "pc" || ch.owners.values().any(|o| *o) {
                return fail("Diese Figur ist nicht frei.");
            }
            if let Some(ch) = s.chars.get_mut(id) {
                ch.owners = Flags::from([(c.from(), true)]);
            }
        }
        A::CharRelease { id } => {
            c.my_char(s, id)?;
            if let Some(ch) = s.chars.get_mut(id) {
                if c.gm() {
                    ch.owners.clear();
                } else {
                    ch.owners.shift_remove(c.actor.key());
                }
            }
        }
        A::TokenPlace { char, x, y } => {
            let ch = c.my_char(s, char)?;
            let scene = scene_by(s, &s.scene)?;
            if !c.gm() && scene.tokens.values().any(|t| t.char == *char) {
                return fail("Deine Figur steht schon auf der Karte.");
            }
            let (x, y) = match x {
                Some(x) if c.gm() => (number(*x, 0.0, scene.w as f64)?, number(y.unwrap_or(f64::NAN), 0.0, scene.h as f64)?),
                _ => free_spot(s, scene),
            };
            let t = Token { name: ch.name.clone(), art: ch.art.clone(), color: ch.color.clone(), char: char.clone(), x, y, ..Token::new() };
            c.result = Some(t.id.clone().into());
            let sid = s.scene.clone();
            scene_mut(s, &sid)?.tokens.insert(t.id.clone(), t);
        }
        A::Ping { x, y } => {
            let (name, color) = match s.players.get(c.actor.key()).filter(|_| !c.gm()) {
                Some(p) => (p.name.clone(), p.color.clone()),
                None => ("Spielleitung".into(), "#e9b949".into()),
            };
            let kind = EventKind::Ping { x: number(*x, -1000.0, 1000.0)?, y: number(*y, -1000.0, 1000.0)?, from: c.from(), name, color };
            c.event("all", kind);
        }
        A::Door { scene, x, y } => {
            let sc = c.scene_for(s, scene)?;
            let (x, y) = (finite(*x)?.floor(), finite(*y)?.floor());
            if !c.gm() {
                if !s.settings.doors {
                    return fail("Türen öffnet hier nur die Spielleitung.");
                }
                let near = sc.tokens.values().any(|t| !t.char.is_empty() && can_control(s, c.actor, &t.char) && hypot(t.x - (x + 0.5), t.y - (y + 0.5)) <= DOOR_REACH + 1e-9);
                if !near {
                    return fail("Du stehst zu weit weg.");
                }
            }
            let door = crate::vision::cell(&sc.rows, x as i64, y as i64).and_then(|ch| terrain().get(&ch)).and_then(|t| t.door.as_deref());
            let Some(door) = door else { return fail("Dort ist keine Tür.") };
            if door == "locked" && !c.gm() {
                return fail("Die Tür ist verschlossen.");
            }
            let ch = if door == "open" { 'D' } else { 'O' };
            let sc = scene_mut(s, scene)?;
            sc.rows = paint_rows(&sc.rows, &[x, y], ch)?;
            let to = if *scene == s.scene { "all" } else { "gm" };
            c.event(to, EventKind::Sfx { id: "door".into() });
        }
        A::LootOpen { scene, id } | A::LootClose { scene, id } => {
            let open = matches!(a, A::LootOpen { .. });
            let loot = chest(s, c, scene, id, None)?;
            if !c.gm() && loot.state == "locked" {
                return fail("Das ist verschlossen.");
            }
            let state = if open { "open" } else { "closed" };
            if open && loot.state != "open" {
                let to = if *scene == s.scene { "all" } else { "gm" };
                c.event(to, EventKind::Sfx { id: "chest".into() });
            }
            if let Some(l) = scene_mut(s, scene)?.tokens.get_mut(id).and_then(|t| t.loot.as_mut()) {
                l.state = state.into();
            }
        }
        A::LootTake { scene, id, item, char, qty } => take_loot(s, c, scene, id, item, char, *qty)?,
        A::PropSubmit { char, item, note } => things::submit(s, c, char, item, note)?,
        A::PropWithdraw { id } => things::withdraw(s, c, id)?,
        A::PropDecide { id, verdict, item, comment } => things::decide(s, c, id, verdict, item.as_ref(), comment)?,
        A::ItemGive { from, to, item, qty } => things::give(s, c, from, to, item, *qty)?,
        A::ItemDrop { scene, char, item, qty, x, y } => things::drop_item(s, c, scene, char, item, *qty, x.zip(*y))?,
        A::ItemStash { from, item, scene, token, qty } => things::stash(s, c, from, item, scene, token, *qty)?,
        A::ItemMove { scene, id, x, y, char } => things::move_item(s, c, scene, id, (*x, *y), char)?,
        A::ItemGrant { item, to, scene, token, x, y } => things::grant(s, c, item, to, scene, token, (*x, *y))?,
        A::ItemUse { char, item, on } => things::use_item(s, c, char, item, on.as_deref())?,
        A::SketchPlace { scene, art, x, y, size, name } => things::sketch_place(s, c, scene, art, (*x, *y), *size, name)?,
        A::SketchDel { scene, id } => things::sketch_del(s, c, scene, id)?,
        A::DrawAdd { scene, draw } => {
            let sc = c.scene_for(s, scene)?;
            if !c.gm() && !s.settings.draw {
                return fail("Zeichnen ist gerade ausgeschaltet.");
            }
            let d = object(Some(draw))?;
            let kind = d.get("kind").and_then(Value::as_str).filter(|k| DRAW_KINDS.contains(k)).ok_or("Diese Zeichenart gibt es nicht.")?;
            let raw = d.get("pts").and_then(Value::as_array).filter(|p| p.len() <= MAX_POINTS).ok_or("Die Liste fehlt oder ist zu lang.")?;
            let pts = raw
                .iter()
                .map(|n| number(n.as_f64().unwrap_or(f64::NAN), -5.0, MAX_MAP as f64 + 5.0).map(|n| js_round(n * 1000.0) / 1000.0))
                .collect::<R<Vec<f64>>>()?;
            let min = if kind == "text" || kind == "free" { 2 } else { 4 };
            if pts.len() < min || pts.len() % 2 != 0 {
                return fail("Die Zeichnung ist unvollständig.");
            }
            let body = match present(d.get("text")) {
                Some(t) => text(Some(t), 500)?,
                None => String::new(),
            };
            if kind == "text" && body.trim().is_empty() {
                return fail("Der Text ist leer.");
            }
            let fill = match present(d.get("fill")) {
                None => Value::from(""),
                Some(Value::Bool(b)) => Value::Bool(*b),
                Some(v) if v.as_str() == Some("") => Value::from(""),
                Some(v) => color(Some(v))?.into(),
            };
            let id = match d.get("id") {
                None => uid("d", 10),
                Some(Value::String(i)) if i.is_empty() => uid("d", 10),
                Some(Value::String(i)) if valid_id(i) && !sc.draws.contains_key(i) => i.clone(),
                Some(_) => return fail("Diese Kennung ist schon vergeben oder ungültig."),
            };
            if !c.gm() && sc.draws.values().filter(|x| x.by == c.actor.key()).count() >= MAX_DRAWS {
                return fail("Du hast schon sehr viel gezeichnet.");
            }
            let width = number(present(d.get("width")).map_or(1.0, |w| w.as_f64().unwrap_or(f64::NAN)), 0.0, 100.0)?;
            let new = Draw { id: id.clone(), by: c.from(), kind: kind.into(), pts, color: color(d.get("color"))?, width, text: body, fill };
            c.result = Some(id.clone().into());
            scene_mut(s, scene)?.draws.insert(id, new);
        }
        A::DrawDel { scene, id } => {
            let sc = c.scene_for(s, scene)?;
            let Some(d) = sc.draws.get(id) else { return fail("Diese Zeichnung gibt es nicht.") };
            if !c.gm() && d.by != c.actor.key() {
                return fail("Du kannst nur deine eigenen Zeichnungen löschen.");
            }
            scene_mut(s, scene)?.draws.shift_remove(id);
        }
        A::Vote { choice } => {
            if c.gm() {
                return fail("Abstimmen können nur Mitspieler.");
            }
            let Some(node) = s.story.nodes.get(&s.story.current).filter(|_| s.story.shown) else { return fail("Gerade gibt es nichts zu entscheiden.") };
            match choice.as_deref().filter(|x| !x.is_empty()) {
                None => {
                    s.story.votes.shift_remove(c.actor.key());
                }
                Some(choice) => {
                    if !available_choices(s, node).iter().any(|x| x.id == choice) {
                        return fail("Diese Wahl gibt es gerade nicht.");
                    }
                    s.story.votes.insert(c.from(), choice.to_string());
                }
            }
        }
        A::InitRoll { char } => {
            let ch = c.my_char(s, char)?;
            let (kind, ch_color) = (ch.kind.clone(), ch.color.clone());
            if !c.gm() {
                need_fight(s)?;
            }
            let mut entries: Vec<String> = s.combat.list.values().filter(|e| e.char == *char).map(|e| e.id.clone()).collect();
            if entries.is_empty() {
                let token = s.scenes.get(&s.scene).and_then(|sc| sc.tokens.values().find(|t| t.char == *char)).cloned();
                add_combatant_pending(s, char, token.as_ref(), &mut entries);
            }
            if !c.gm() {
                entries.retain(|id| s.combat.list.get(id).is_some_and(|e| e.init.is_none()));
                if entries.is_empty() {
                    return fail("Du hast deine Initiative schon gewürfelt.");
                }
            }
            for id in entries {
                let mut res = roll_init(s, c, char)?;
                res.label = Some("Initiative".into());
                let Some(e) = s.combat.list.get_mut(&id) else { continue };
                e.init = Some(res.total);
                // Würfe der GM für Gegner und NSC landen nicht im offenen Log – sonst verriete der Name sie.
                let hidden = c.gm() && (kind != "pc" || e.hidden || s.settings.gm_rolls_hidden);
                let who = LogEntry { from: c.from(), name: e.name.clone(), color: ch_color.clone(), as_char: char.clone(), ..LogEntry::default() };
                c.result = serde_json::to_value(&res).ok();
                c.log_roll(s, who, "Initiative", res, hidden);
            }
            if s.combat.on && !s.combat.list.contains_key(&s.combat.turn) {
                s.combat.turn = first_turn(&s.combat);
            }
        }
        A::TurnEnd => {
            need_fight(s)?;
            let mine = s.combat.list.get(&s.combat.turn).is_some_and(|e| !e.char.is_empty() && can_control(s, c.actor, &e.char));
            if !c.gm() && !mine {
                return fail("Du bist gerade nicht am Zug.");
            }
            advance(&mut s.combat, 1);
        }
        A::PlayerSet { name, color } => {
            if c.gm() {
                return fail("Das ist nur für Mitspieler gedacht.");
            }
            let Some(p) = s.players.get_mut(c.actor.key()) else { return fail("Du gehörst nicht zu diesem Tisch.") };
            if let Some(name) = name {
                let name = one_line(name, 40);
                if name.is_empty() {
                    return fail("Du brauchst einen Namen.");
                }
                p.name = name;
            }
            if let Some(color) = color {
                p.color = color_str(color)?;
            }
        }
        A::NpcSay { char, text, private, as_char } => {
            if !c.gm() && !s.settings.npc_chat {
                return fail("Gespräche mit KI-Figuren sind gerade ausgeschaltet.");
            }
            if !s.chars.get(char).is_some_and(|ch| ch.shared && ch.ai.as_ref().is_some_and(|a| a.on)) {
                return fail("Mit dieser Figur kannst du gerade nicht reden.");
            }
            let text = body(text, "Schreib erst etwas.")?;
            // „sprechen als“: als eine der eigenen Figuren (die Spielleitung: als jede)
            let mut e = c.speaker(s, as_char.as_deref())?;
            (e.text, e.to, e.to_npc) = (text, private.then(|| Flags::from([(c.from(), true)])), char.clone());
            let (_, n) = add_log(s, e, c.env.now);
            let from = c.from();
            c.event("gm", EventKind::Npc { char: char.clone(), from, n });
            c.result = Some(n.into());
        }
        A::VoiceSet { peer, muted } => {
            if peer.is_empty() || peer.len() > 128 || !peer.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) {
                return fail("Ungültige Sprachverbindung.");
            }
            s.vc.insert(c.from(), Vc { peer: peer.clone(), muted: *muted });
        }
        A::JournalWrite { id, title, text } => {
            let text = body(text, "Der Eintrag ist leer.")?;
            let title = one_line(title, 120);
            let title = if title.is_empty() { "Notiz".to_string() } else { title };
            let me = if c.gm() { String::new() } else { c.actor.key().to_string() };
            match id {
                Some(id) => {
                    let Some(j) = s.journal.get_mut(id).filter(|j| c.gm() || j.by == me) else { return fail("Diesen Eintrag kannst du nicht ändern.") };
                    (j.title, j.text) = (title, text);
                }
                None => {
                    if !c.gm() && s.journal.values().filter(|j| j.by == me).count() >= JOURNAL_PER_PLAYER {
                        return fail("Dein Logbuch ist voll – lösche erst alte Einträge.");
                    }
                    let id = uid("j", 8);
                    let n = s.journal.values().fold(0.0f64, |m, j| m.max(j.n)) + 1.0;
                    // Einträge von Mitspielern sehen alle; die der Spielleitung zeigt sie selbst.
                    let shared = !c.gm();
                    s.journal.insert(id.clone(), JournalEntry { id: id.clone(), n, at: c.env.now, title, text, until: 0, shared, by: me });
                    c.result = Some(id.into());
                }
            }
        }
        A::JournalRemove { id } => {
            let me = c.actor.key();
            if !s.journal.get(id).is_some_and(|j| c.gm() || j.by == me) {
                return fail("Diesen Eintrag kannst du nicht löschen.");
            }
            s.journal.shift_remove(id);
        }
        A::VoiceLeave => {
            s.vc.shift_remove(c.actor.key());
        }
    }
    Ok(())
}

/// Eintrag für jemanden, der selbst Initiative würfelt.
fn add_combatant_pending(s: &mut Campaign, cid: &str, token: Option<&Token>, entries: &mut Vec<String>) {
    let Some(ch) = s.chars.get(cid) else { return };
    let first = |a: Option<&String>, b: &String| a.filter(|x| !x.is_empty()).unwrap_or(b).clone();
    let id = uid("k", 10);
    let e = Combatant {
        id: id.clone(),
        name: first(token.map(|t| &t.name), &ch.name),
        art: first(token.map(|t| &t.art), &ch.art),
        color: first(token.map(|t| &t.color), &ch.color),
        char: cid.into(),
        token: token.map(|t| t.id.clone()).unwrap_or_default(),
        hidden: token.is_some_and(|t| t.hidden),
        init: None,
        ..Combatant::default()
    };
    s.combat.list.insert(id.clone(), e);
    entries.push(id);
}

// Wovon das automatische Aufdecken abhängt.
fn sight<'a>(s: &Campaign, scene: &'a Scene) -> Vec<(&'a str, f64, f64, f64, f64)> {
    scene.tokens.values().filter(|t| s.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).map(|t| (t.id.as_str(), t.x, t.y, t.vision, t.light)).collect()
}

/// Nacharbeiten: aktive Szene gültig halten, Nebel aufdecken, Zeitstempel.
fn finish(prev: &Campaign, s: &mut Campaign, now: i64) {
    if !s.scenes.contains_key(&s.scene) {
        s.scene = s.scenes.keys().next().cloned().unwrap_or_default();
    }
    // neue Szene, neuer Klang – außer die Aktion hat ihn selbst gesetzt (Story-Knoten)
    if prev.scene != s.scene && prev.audio == s.audio {
        crate::sound::enter_scene(s, now);
    }
    // Was die Gruppe gesehen hat, bleibt im Atlas besucht.
    if prev.scene != s.scene && !prev.scene.is_empty() && !s.scene.is_empty() {
        for id in [&prev.scene, &s.scene] {
            if s.scenes.contains_key(id) {
                s.world.visited.insert(id.clone(), true);
            }
        }
    }
    let mut revealed = Vec::new();
    for (sid, scene) in s.scenes.iter().filter(|(_, sc)| sc.fog.mode == "auto") {
        let before = prev.scenes.get(sid);
        let activated = *sid == s.scene && prev.scene != *sid;
        if !activated {
            if before == Some(scene) {
                continue;
            }
            if before.is_some_and(|b| b.rows == scene.rows && b.fog.mode == "auto" && sight(prev, b) == sight(s, scene)) {
                continue;
            }
        }
        revealed.push((sid.clone(), reveal(scene, s)));
    }
    for (sid, rows) in revealed {
        if let Some(sc) = s.scenes.get_mut(&sid) {
            sc.fog.rows = rows;
        }
    }
    s.updated = now;
}

fn member(state: &Campaign, actor: &Actor) -> R {
    match actor {
        Actor::Gm => Ok(()),
        Actor::Player(p) if p != "gm" && state.players.contains_key(p) => Ok(()),
        _ => fail("Du gehörst nicht zu diesem Tisch."),
    }
}

/// Wendet eine Aktion an. Bei Unerlaubtem oder Ungültigem bleibt `state` unverändert, der Fehler ist eine deutsche Meldung.
pub fn apply_action(state: &mut Campaign, action: &Action, actor: &Actor, env: &mut Env) -> R<Applied> {
    member(state, actor)?;
    let mut next = state.clone();
    let mut c = Ctx { actor, env, events: Vec::new(), result: None, depth: 0 };
    run(&mut next, action, &mut c)?;
    let changed = next != *state;
    if changed {
        finish(state, &mut next, c.env.now);
        *state = next;
    }
    Ok(Applied { events: c.events, result: c.result, changed })
}

/// Wie `apply_action` für Aktionen aus dem Netz (rohes JSON).
pub fn apply_json(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env) -> R<Applied> {
    member(state, actor)?;
    let kind = action.get("type").and_then(Value::as_str).unwrap_or("");
    let gm_only = GM_ONLY.split_whitespace().any(|t| t == kind);
    if !gm_only && !FOR_ALL.split_whitespace().any(|t| t == kind) {
        return fail("Unbekannte Aktion.");
    }
    if gm_only && !actor.is_gm() {
        return fail("Das darf nur die Spielleitung.");
    }
    let action = Action::deserialize(action).map_err(|_| "Die Angaben sind unvollständig.".to_string())?;
    apply_action(state, &action, actor, env)
}
