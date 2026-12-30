# pnp-rules

Regelsystem für Freundesabende, an die Mechanik von Pathfinder 2e angelehnt; alle Namen und Texte sind eigene.
Reine Logik ohne GUI. Daten in `data/*.json`, alles auch selbst anlegbar.

**Inhalt:** 11 Völker mit Erbe und Volkstalenten, 27 Herkünfte, 13 Klassen (je 14 Klassentalente),
16 Fertigkeiten mit Talenten, allgemeine Talente, Waffen/Rüstungen/Ausrüstung, Zustände, Aktionen,
14 Elemente, 12 Formen, 21 Wirkungen, 41 fertige Zauber, Stufe 1–20.

## Regeln kurz
- Attribute Kraft, Geschick, Zähigkeit, Verstand, Gespür, Ausstrahlung; der Wert ist der Bonus.
  Stärken: je +1, über +4 zwei Stärken je Punkt; vier neue auf Stufe 5/10/15/20.
- Übungsgrade: ungeübt +0, sonst Stufe + 2/4/6/8.
- Drei Aktionen + Reaktion; Angriffe −5/−10 (flink −4/−8).
- Erfolgsgrade: ±10 kritisch, natürliche 20/1 verschiebt um einen Grad.
- Talente: Volk 1/5/9/13/17, Klasse 1 und gerade Stufen, Fertigkeit gerade, allgemein 3/7/11/15/19;
  Fertigkeit steigern ungerade ab 3 (Schattenläufer: Talent und Steigerung jede Stufe).

## API
```rust
let mut cat = Catalog::builtin();
let fehler = cat.add(Homebrew { .. });               // eigene Völker/Klassen/Talente/… (gleiche id ersetzt)
let klasse = catalog::class_template("Sternenkoch"); // Gerüst für eigene Klassen

// Erstellung: Entwurf füllen, je Schritt Optionen und Probleme zeigen
let mut d = Draft { level: 1, ..Draft::default() };
creation::steps(&d, &cat);                            // Reihenfolge der Reiter
creation::options(&d, &cat, Step::Volk);              // Volk, Erbe, Herkunft, Klasse, …
creation::slots(&d, &cat, 1);                         // welche Wahlen die Stufe verlangt
creation::feat_options(&d, &cat, 1, Slot::ClassFeat); // dazu increase_options, free_skill_options/_count
validate(&d, &cat);                                   // Vec<Problem { step, text, blocking }>
let d = autobuild(d, &cat, seed);                     // „Würfle mir eine Figur“ (füllt nur Offenes)
let mut bogen: Sheet = Sheet::from_draft(d, &cat)?;   // Sheet { build, stats, play }, serde
bogen.level_up(LevelChoice { .. }, &cat)?;  bogen.refresh(&cat);  bogen.rest();

// Spiel
degree(w20, summe, sg);                               // Degree
let mut zug = Turn::start(&bogen.play.conditions, &cat);
zug.spend("2")?;  zug.strike(agile)?;                 // liefert Mehrfachangriffs-Abzug
play::condition_modifier(&conds, &cat, "rk", None);   // auch end_turn, knock_out, recovery_check, is_dead

// Zauberschmiede
let z: Spell = forge(&spec, &cat);                    // rank, points, formula(s), description, color, effect_id, hints
forge::suggest_name(&spec, &cat, variante);
forge::limit_rank(&spec, &cat, 3);
random_spec(&cat, seed, max_rank, Some("arkan"));
cat.spells;                                           // fertige Rezepte

// Genehmigung
let mut v = Proposal::new(id, spieler, figur, stufe, Content::Item(item), notiz);
assess(&v.content, v.level, &cat);                    // schwach | passend | stark | zustark + Hinweise
v.approve(kommentar)?;  // oder v.modify(weaken(&v.content, v.level, &cat), ..)?, v.reject(..)?
v.apply(&mut bogen, &cat)?;

// pnp-core
let system = core_map::core_system(&cat);             // Regelwerk für die Kampagne
let figur = core_map::to_core_char(&bogen, &cat, id); // state::Char; Tabelle der Abbildung in core_map.rs
```

## Kampf (`fight`, `monsters`)
`fight::apply(state, aktion, akteur, env, sheets)` rechnet auf dem Gastgeber: `fight.start/spawn/init_all/attack/cast/act/hp/cond/turn/undo/cleanup/monster_save/monster_del`
sowie `combat.start/next/prev/add`, `turn.end`, `init.roll`. Spieler dürfen nur eigene Figuren führen. Monster: `data/monsters.json` und eigene.
Schrittweite beim Bewegen wird nicht erzwungen; Wirkungen ohne feste Mechanik (z. B. Illusion, Beschwören) entscheidet die Spielleitung.

## Proben (`probe`)
`probe.ask/roll/reroll/rollall/self/try/lock/cancel/clear` über dieselbe `fight::apply`. Stand in `Campaign.extra`
(`pnp_core::proben`, dort auch, was Spieler davon sehen): Zielwerte von Schlössern und geheimen Proben bleiben beim Gastgeber.

## Talente (`talent`)
Jedes Talent und Klassenmerkmal hat Wirkungen (`data/wirkungen.json`, Bausteine `Wirkung`/`Tat`): feste Boni,
Proben-Vorteile, Zusatzschaden, Auslöser und nutzbare Fähigkeiten (`talent.use`, je Kampf/Tag; `talent_run.rs`).

## Zauberkosten
Punkte = Σ(Wirkungskosten × Stärke) × Form × Fläche × Dauer × Aktionen × (1,2 ohne nötige Rettung),
plus Reichweite, minus Zutaten/Nebenwirkungen (max. 40 %), ×1,1 lautlos bzw. fremdes Element.
Rang = ⌈(Punkte − 5)/10⌉ (1–10); alle Stärken 0 = Kniff. Über 105 Punkte: `overloaded`.

## Vereinfachungen
Zauberkundige wählen Zauber frei bis zur Zahl ihrer Plätze (keine tägliche Vorbereitung);
Schilde zählen erst, wenn die App „Schild heben“ anwendet (+`Armor::ac`).
