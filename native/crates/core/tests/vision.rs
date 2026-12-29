//! tests/unit/vision.test.mjs
use pnp_core::vision::{can_walk, reveal, visible_cells};
use pnp_core::*;

fn scene_of(w: usize, h: usize, rows: &[&str]) -> Scene {
    let mut s = Scene::new(w, h, 'g');
    s.rows = rows.iter().map(|r| r.to_string()).collect();
    s
}
fn scene() -> Scene {
    scene_of(9, 7, &["ggggggggg", "gggg#gggg", "gggg#gggg", "ggggDgggg", "gggg#gggg", "#########", "ggggggggg"])
}
fn at(x: usize, y: usize) -> usize {
    y * 9 + x
}

#[test]
fn mauern_stoppen_den_blick() {
    let v = visible_cells(&scene(), 1.5, 3.5, 20.0);
    for c in [at(1, 3), at(3, 3), at(4, 3), at(4, 2)] {
        assert!(v.contains(&c));
    }
    assert!((5..9).all(|x| !v.contains(&at(x, 3))), "hinter der Tür");
    assert!((0..9).all(|x| !v.contains(&at(x, 6))), "hinter der Mauer");
    assert!((0..4).all(|x| v.contains(&at(x, 5))), "keine Lücken");
}

#[test]
fn radius_tuer_unsinn_ecke() {
    let mut s = scene();
    let near = visible_cells(&s, 0.5, 0.5, 2.0);
    assert!(near.contains(&at(2, 0)) && !near.contains(&at(5, 0)));
    s.rows[3] = "ggggOgggg".into();
    assert!(visible_cells(&s, 1.5, 3.5, 20.0).contains(&at(7, 3)));
    assert!(visible_cells(&s, f64::NAN, 1.0, 5.0).is_empty());
    assert!(visible_cells(&s, -3.0, 1.0, 5.0).is_empty());
    let c = scene_of(3, 3, &["g#g", "#gg", "ggg"]);
    assert!(!visible_cells(&c, 0.5, 0.5, 9.0).contains(&4));
    assert!(!can_walk(&c, (0.5, 0.5), (1.5, 1.5)));
}

#[test]
fn laufen() {
    let s = scene();
    let w = |a, b| can_walk(&s, a, b);
    assert!(w((1.5, 3.5), (3.5, 3.5)));
    assert!(!w((1.5, 3.5), (6.5, 3.5)));
    assert!(w((1.5, 0.5), (8.5, 0.5)));
    assert!(!w((1.5, 3.5), (1.5, 6.5)));
    assert!(!w((1.5, 3.5), (-1.0, 3.5)) && !w((1.5, 3.5), (99.0, 3.5)) && !w((1.5, 3.5), (f64::NAN, 3.5)));
    assert!(w((4.5, 3.5), (3.5, 3.5)), "aus versperrtem Start heraus");
    assert!(!w((4.5, 2.5), (4.5, 1.5)));
    let water = scene_of(3, 1, &["gWg"]);
    assert!(!can_walk(&water, (0.5, 0.5), (2.5, 0.5)));
    assert!(visible_cells(&water, 0.5, 0.5, 5.0).contains(&2));
    let mut empty = scene_of(3, 1, &["..."]);
    assert!(!can_walk(&empty, (0.5, 0.5), (2.5, 0.5)));
    empty.bg.art = "up:abc".into();
    assert!(can_walk(&empty, (0.5, 0.5), (2.5, 0.5)));
}

#[test]
fn aufdecken() {
    let mut state = new_campaign("", None);
    for (id, kind) in [("pc", "pc"), ("ork", "monster")] {
        state.chars.insert(id.into(), Char { id: id.into(), kind: kind.into(), ..Char::default() });
    }
    let mut s = scene();
    s.fog.mode = "auto".into();
    for (id, ch, x, y) in [("a", "pc", 1.5, 3.5), ("b", "ork", 7.5, 6.5)] {
        s.tokens.insert(id.into(), Token { id: id.into(), char: ch.into(), x, y, ..Token::default() });
    }
    let rows = reveal(&s, &state);
    let lit = |rows: &[String], x: usize, y: usize| rows[y].as_bytes()[x] == b'1';
    assert!(lit(&rows, 3, 3) && !lit(&rows, 7, 3) && !lit(&rows, 7, 6));
    s.fog.rows = rows.clone();
    assert_eq!(reveal(&s, &state), rows);
    s.tokens["a"].x = 6.5;
    let more = reveal(&s, &state);
    assert!(lit(&more, 7, 3) && lit(&more, 1, 3));
}
