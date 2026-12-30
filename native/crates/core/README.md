# pnp-core

Kern der nativen App: Zustand, Aktionen, Spielersicht, Würfel, Karten, Daten. Ohne GUI und Netz.
Verhalten wie `js/core` und `js/data` der Web-Version.

```
cargo test -p pnp-core
cargo clippy -p pnp-core --all-targets
node crates/core/tools/export-data.mjs   # (in native/) data/*.json und Referenzwerte neu aus der Web-Version
```

## API

Am Paket-Wurzelpfad (`pnp_core::…`):

- Alle Zustandstypen aus `state`: `Campaign` (serde, JSON wie im Web), `Scene`, `Token`, `Char`, `Player`, `LogEntry`, `Story`, `System`, `Field` …; Sammlungen sind `IndexMap` (`Coll<T>`). Dazu `new_campaign(name, Option<System>)`, `add_log`, `voice_effect_for`, `Scene::new(w, h, fill)`, `Token::new()`, `Char::new()`, `Node::new()`, `MAX_MAP`, `LOG_MAX`, `TEXT_MAX`, `TINTS`, `WEATHER`.
- `migrate(&Value) -> Result<Campaign, String>`: Kampagnendatei laden und aufräumen (setzt `online` und `vc` zurück).
- `apply_action(&mut Campaign, &Action, &Actor, &mut Env) -> Result<Applied, String>`: bei Fehler bleibt der Zustand unverändert.
- `apply_json(&mut Campaign, &Value, &Actor, &mut Env)`: dasselbe für Nachrichten aus dem Netz (`{"type": …}`).
  - `Actor::Gm` | `Actor::player(pid)`. Die Identität bestimmt immer der Server, nie die Nachricht.
  - `Env::new()` (echte Zeit und Zufall) oder `Env::with(now_ms, rng)`.
  - `Applied { events: Vec<Event{to, kind}>, result: Option<Value>, changed }`; `to` = `"all"` | `"gm"` | pid.
- `view_for(&Campaign, pid) -> Campaign`: Sicht eines Spielers ohne Geheimnisse. Nur diese an Spieler schicken.
- `resolver(&Campaign, cid).get(name)`, `field_value(&Campaign, cid, feld)`, `turn_order(&Combat)`, `can_control(&Campaign, &Actor, cid)`.

Kisten: `Token.loot = Some(Loot { state: "closed" | "open" | "locked", items })`, Einträge wie im Figurenbogen
(`Item`: `name`, `qty`, `art`, `text`). Die Spielleitung stellt hin, befüllt und ändert mit `set`/`merge`/`del` unter
`scenes.<sid>.tokens.<tid>.loot`. Spieler: `loot.open {scene,id}`, `loot.close`, `loot.take {scene,id,item,char,qty?}`,
jeweils nur mit eigener Figur direkt daneben. `view_for` zeigt den Inhalt nur offener Kisten.

Items (`things.rs`): `Campaign.library` ist der Vorrat der Spielleitung (Spieler sehen ihn nicht), `Item.props` die Werte
eigener Items (Art, Seltenheit, Stufe, Preis, Wirkung); an solchen Items ändern Spieler nur die Anzahl. Aktionen:
`item.give {from,to,item,qty?}`, `item.drop {scene,char,item,qty?}` (Beutel auf der Karte), `item.use {char,item}`,
`sketch.place {scene,art,x,y,size?,name}` und `sketch.del {scene,id}` (eigene Zeichnung als Gegenstand).
Vorschläge (`Campaign.proposals`): Spieler `prop.submit {char,item,note}`, `prop.withdraw {id}`; nur die Spielleitung
`prop.decide {id,verdict:"ok"|"changed"|"no",item?,comment}`. Spieler sehen nur die eigenen.

Logbuch und Aufgaben: alle schreiben mit `journal.write {id?,title,text}` / `journal.remove {id}` (Mitspieler nur
eigene, höchstens 100; `JournalEntry.by`). `Campaign.quests` führt die Spielleitung (`set`/`del`); `view_for` zeigt nur
freigegebene ohne geheime Schritte und Notiz. `table.roll` würfelt auch mitgelieferte Vorlagen (`data/tables.json` und
`data/tables-mehr.txt`); eine eigene Tabelle mit derselben id ersetzt die Vorlage.

Welt (`world.rs`): `Campaign.world` mit `places` (Lage je Szene), `exits`, `regions`, `pins`, `visited`, `show`; die
Spielleitung ändert es mit `set`/`merge`/`del` unter `world.…`. Reisen: `exit.use {exit, tokens?}` (`travel.rs`);
Spieler nur bei `Exit.open`, mit eigener Figur am Weg und den übrigen anwesenden Helden in der Nähe.

Klang je Szene (`sound.rs`): `scenes.<id>.sound = {amb, music}` gilt beim Wechsel auf die Szene von selbst, außer die
Aktion setzt `audio` selbst. `door` und `loot.open` melden `Sfx` („door“, „chest“).

Module:

- `patch`: `diff(&Value, &Value) -> Vec<Value>`, `apply(&mut Value, &[Value])`, `get_in`, `set_in`, `del_in`, `safe_path`.
- `dice`: `roll(formel, resolve, rng) -> Result<RollResult, DiceError>`, `check`, `has_dice`, `pretty`.
- `tables`: `parse_entries`, `find_table`, `roll_table`, `expand`.
- `story`: `test_cond`, `fill_vars`, `available_choices`, `apply_fx`.
- `vision`: `visible_cells`, `reveal`, `can_walk`, `SIGHT`.
- `mapgen`: `generators()`, `generate_map(&Options{kind, theme, w, h, seed, fill}) -> GeneratedMap`, `seed_of(wort)`, `is_passable`. Gleicher Seed = gleiche Karte wie im Web. Die Token haben keine id.
- `data`: `terrain()`, `is_walkable`, `is_blocking`, `systems()`, `system(id)`, `tables()`, `demo_campaign()`.
- `util`: `uid`, `room_code`, `seeded`, `random`, `now_ms`, `COLORS`, `valid_id`, `is_art`, `is_color`.

## Unterschiede zur Web-Version

- Der Zustand ist typisiert: `set`/`merge` der Spielleitung laufen durch dieselbe Bereinigung wie `migrate`. Unbekannte Felder bleiben in `extra` erhalten.
- Leere Vorgabewerte fehlen teils im JSON; Kommazahlen erscheinen als `1.0`.
- Textlängen zählen Zeichen (Web: UTF-16-Einheiten).
