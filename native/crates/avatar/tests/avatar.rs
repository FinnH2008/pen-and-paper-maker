use pnp_avatar::*;

fn visible(img: &Image) -> usize {
    img.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 200).count()
}

#[test]
fn json_hin_und_zurueck() {
    for i in 0..40 {
        let a = Appearance::random(i);
        let s = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Appearance>(&s).unwrap(), a);
    }
}

#[test]
fn unvollstaendige_und_fremde_daten() {
    let a: Appearance = serde_json::from_str(r#"{"race":"Zwerg","hair":"gibtsnicht","height":9e9,"neu":1}"#).unwrap();
    assert_eq!((a.race, a.hair), (Race::Zwerg, Hair::default()));
    // unsinnige Reglerwerte dürfen das Zeichnen nicht stören
    let img = render(&a, 64, 96);
    assert_eq!(img.rgba.len(), 64 * 96 * 4);
    let nan = Appearance { height: f32::NAN, wear: -4.0, ..Default::default() };
    render(&nan, 32, 48);
}

#[test]
fn zufall_ist_wiederholbar() {
    assert_eq!(Appearance::random(7), Appearance::random(7));
    assert_ne!(Appearance::random(7), Appearance::random(8));
    let a = Appearance::random(7);
    assert_eq!(render(&a, 96, 144), render(&a, 96, 144));
}

#[test]
fn felder_lesen_und_setzen() {
    let mut a = Appearance::default();
    for f in fields() {
        assert!(GROUPS.contains(&f.group));
        match f.kind {
            FieldKind::Choice(n) => {
                assert!(a.set_choice(f.key, n.len() - 1) && !a.set_choice(f.key, n.len()));
                assert_eq!(a.choice(f.key), Some(n.len() - 1));
            }
            FieldKind::Color(c) => {
                assert!(a.set_color(f.key, c[1].1));
                assert_eq!(a.color(f.key), Some(c[1].1));
            }
            FieldKind::Slider => {
                assert!(a.set_slider(f.key, 3.0));
                assert_eq!(a.slider(f.key), Some(1.0));
            }
        }
    }
    assert!(!a.set_choice("unsinn", 0));
}

/// Jeder Eintrag jeder Liste muss sich zeichnen lassen und das Bild auch wirklich ändern.
#[test]
fn jede_auswahl_ist_sichtbar() {
    for f in fields() {
        let FieldKind::Choice(names) = f.kind else { continue };
        let mut seen: Vec<(Vec<u8>, &str)> = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let mut a = Appearance { hand_right: Item::Magie, background: Background::Nebel, ..Default::default() };
            if f.key.starts_with("metal") {
                a.dress("Ritter");
            }
            a.set_choice(f.key, i);
            let mut px = render(&a, 160, 240).rgba;
            px.extend(portrait(&a, 160).rgba);
            // „Passend“ entspricht absichtlich einer der übrigen Möglichkeiten
            if *name != "Passend zur Kleidung" {
                if let Some(o) = seen.iter().find(|o| o.0 == px) {
                    panic!("{}: „{}“ und „{name}“ sehen gleich aus", f.label, o.1);
                }
                seen.push((px, name));
            }
        }
    }
}

#[test]
fn portraet_ist_rund() {
    let img = portrait(&Appearance::default(), 128);
    assert_eq!((img.width, img.rgba[3]), (128, 0));
    assert_eq!(img.rgba[(64 * 128 + 64) * 4 + 3], 255);
}

#[test]
fn durchsichtiger_hintergrund_und_randgroessen() {
    let a = Appearance { background: Background::Keine, ..Default::default() };
    let img = render(&a, 256, 384);
    let n = visible(&img);
    assert!(n > 256 * 384 / 12 && n < 256 * 384 / 2, "{n}");
    for (w, h) in [(0, 0), (1, 1), (3, 200), (200, 3)] {
        let i = render(&a, w, h);
        assert_eq!(i.rgba.len(), (i.width * i.height * 4) as usize);
    }
}

#[test]
fn klassen_sind_bekannt() {
    for c in CLASSES {
        assert!(Appearance::default().dress(c), "{c}");
    }
    assert!(!Appearance::default().dress("Astronaut"));
}
