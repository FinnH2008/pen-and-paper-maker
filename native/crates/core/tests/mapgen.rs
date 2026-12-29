use pnp_core::data::{is_walkable, terrain};
use pnp_core::mapgen::*;
use pnp_core::util::{fmt_num, hash_str, js_round};
use std::collections::HashMap;

const SIZES: [(usize, usize); 7] = [(12, 12), (20, 16), (32, 24), (48, 48), (80, 80), (64, 20), (18, 70)];

fn map(kind: &str, theme: &str, w: usize, h: usize, seed: u32) -> GeneratedMap {
    generate_map(&Options { kind: kind.into(), theme: theme.into(), w, h, seed: Some(seed), fill: 1.0 })
}

fn canon(m: &GeneratedMap) -> String {
    let f = |n: f64| fmt_num(js_round(n * 1e6) / 1e6);
    let tokens: Vec<String> = m
        .tokens
        .iter()
        .map(|t| [t.art.clone(), t.name.clone(), t.color.clone(), f(t.x), f(t.y), f(t.size), f(t.rot), u8::from(t.flip).to_string(), f(t.light)].join("|"))
        .collect();
    let rooms: Vec<String> = m.rooms.iter().map(|r| format!("{}|{}|{}|{}|{}", r.x, r.y, r.w, r.h, r.name)).collect();
    [m.rows.join("\n"), tokens.join("\n"), rooms.join("\n"), [f(m.spawn.x), f(m.spawn.y), m.tint.clone(), m.weather.clone()].join("|")].join("\n#\n")
}

/// Referenzwerte aus der Web-Version (tools/export-data.mjs).
#[test]
fn gleiche_karten_wie_die_web_version() {
    let golden: Vec<(String, String, usize, usize, serde_json::Value, u32)> = serde_json::from_str(include_str!("data/mapgen_golden.json")).unwrap();
    let mut wrong = vec![];
    for (kind, theme, w, h, seed, hash) in &golden {
        let seed = seed.as_u64().map_or_else(|| seed_of(seed.as_str().unwrap()), |n| n as u32);
        if hash_str(&canon(&map(kind, theme, *w, *h, seed))) != *hash {
            wrong.push(format!("{kind}/{theme} {w}x{h} seed {seed}"));
        }
    }
    assert!(wrong.is_empty(), "{} von {} weichen ab: {:?}", wrong.len(), golden.len(), &wrong[..wrong.len().min(12)]);
}

/// Zahl zusammenhängender begehbarer Gebiete und ihre Zellen.
fn areas(m: &GeneratedMap) -> (usize, usize) {
    let rows: Vec<Vec<char>> = m.rows.iter().map(|r| r.chars().collect()).collect();
    let mut seen = vec![false; m.w * m.h];
    let (mut count, mut cells) = (0, 0);
    for start in 0..m.w * m.h {
        if seen[start] || !is_passable(rows[start / m.w][start % m.w]) {
            continue;
        }
        count += 1;
        seen[start] = true;
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            cells += 1;
            let (x, y) = ((i % m.w) as i64, (i / m.w) as i64);
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if nx < 0 || ny < 0 || nx >= m.w as i64 || ny >= m.h as i64 {
                    continue;
                }
                let n = ny as usize * m.w + nx as usize;
                if !seen[n] && is_passable(rows[ny as usize][nx as usize]) {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
    }
    (count, cells)
}

fn check(m: &GeneratedMap, icons: &HashMap<&str, Vec<String>>, label: &str) {
    assert_eq!(m.rows.len(), m.h, "{label}");
    for r in &m.rows {
        assert_eq!(r.chars().count(), m.w, "{label}");
        assert!(r.chars().all(|c| terrain().contains_key(&c)), "{label}: {r}");
    }
    let (count, cells) = areas(m);
    assert_eq!(count, 1, "{label}: getrennte Gebiete");
    assert!(cells as f64 >= (m.w as f64 * m.h as f64 * 0.08).min(20.0), "{label}: nur {cells} begehbare Zellen");
    let spawn = m.rows[m.spawn.y as usize].chars().nth(m.spawn.x as usize).unwrap();
    assert!(is_walkable(spawn), "{label}: Startpunkt {spawn}");
    for t in &m.tokens {
        assert!(t.id.is_empty() && t.layer == "prop", "{label}");
        assert!(t.x >= 0.0 && t.x <= m.w as f64 && t.y >= 0.0 && t.y <= m.h as f64, "{label}: {} außerhalb", t.name);
        assert!(t.size > 0.0 && t.size <= 4.0, "{label}");
        let (set, name) = t.art.split_once(':').unwrap();
        assert!(icons[set].iter().any(|n| n == name), "{label}: Symbol {} fehlt", t.art);
    }
    for r in &m.rooms {
        assert!(r.x >= 0 && r.y >= 0 && (r.x + r.w) as usize <= m.w && (r.y + r.h) as usize <= m.h, "{label}: Raum {r:?}");
    }
    assert!(pnp_core::TINTS.contains(&m.tint.as_str()) && pnp_core::WEATHER.contains(&m.weather.as_str()), "{label}");
}

#[test]
fn zusammenhaengend_und_gueltig() {
    let icons: HashMap<&str, Vec<String>> = ["gi", "em"]
        .into_iter()
        .map(|set| {
            let path = format!("{}/../../../assets/icons/{set}-index.json", env!("CARGO_MANIFEST_DIR"));
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            (set, serde_json::from_value(v["names"].clone()).unwrap())
        })
        .collect();
    assert!(generators().len() >= 8);
    for g in generators() {
        assert!(!g.name.is_empty() && !g.desc.is_empty() && g.themes.len() >= 2);
        for t in &g.themes {
            for (w, h) in SIZES {
                for seed in 100..if w * h > 2000 { 104 } else { 125 } {
                    check(&map(&g.id, &t.id, w, h, seed), &icons, &format!("{}/{} {w}x{h} seed {seed}", g.id, t.id));
                }
            }
        }
    }
    check(&map("gibtsnicht", "auchnicht", 32, 24, 1), &icons, "Rückfall");
}

#[test]
fn seeds_und_grenzen() {
    for g in generators() {
        for t in &g.themes {
            assert_eq!(map(&g.id, &t.id, 30, 22, 1234), map(&g.id, &t.id, 30, 22, 1234));
            assert_ne!(map(&g.id, &t.id, 30, 22, 1234).tokens, map(&g.id, &t.id, 30, 22, 99).tokens, "{}/{}", g.id, t.id);
            let empty = generate_map(&Options { kind: g.id.clone(), theme: t.id.clone(), w: 30, seed: Some(3), fill: 0.0, ..Options::default() });
            assert!(empty.tokens.is_empty(), "{}/{}", g.id, t.id);
        }
    }
    let m = map("dungeon", "", 500, 1, 1);
    assert_eq!((m.w, m.h), (80, 12));
}
