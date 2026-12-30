//! Kontaktbögen: `cargo run --release -p pnp-avatar --example kontaktbogen -- <art> <datei.png>`
//! Arten: klassen, voelker, regeln, zufall, koepfe, tempo oder ein Feldschlüssel wie `outfit`.
use pnp_avatar::*;

fn main() {
    let mut args = std::env::args().skip(1);
    let kind = args.next().unwrap_or_else(|| "klassen".into());
    let out = args.next().unwrap_or_else(|| "kontaktbogen.png".into());
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let base = |i: usize| {
        let mut a = Appearance { hair_color: Rgb(0x6b, 0x3b, 0x22), ..Appearance::default() };
        if i % 2 == 1 {
            a.figure = Figure::Feminin;
        }
        a
    };
    let mut heads = false;
    let list: Vec<Appearance> = match kind.as_str() {
        "tempo" => return speed(),
        // Einzelbild groß: Klasse als dritter Parameter, dazu Brustbild
        "gross" => {
            let a = std::env::args().nth(3).map_or_else(Appearance::default, |c| c.parse().map_or_else(|_| Appearance::for_class(&c), Appearance::random));
            for (n, img) in [("", render(&a, 640, 960)), ("-kopf", bust(&a, 640))] {
                let size = tiny_skia::IntSize::from_wh(img.width, img.height).unwrap();
                tiny_skia::Pixmap::from_vec(img.rgba, size).unwrap().save_png(out.replace(".png", &format!("{n}.png"))).unwrap();
            }
            return;
        }
        "klassen" => CLASSES.iter().map(|c| Appearance::for_class(c)).collect(),
        "voelker" => Race::ALL.iter().map(|r| { let mut a = Appearance::for_race(*r); a.dress("x"); a.cloak = Cloak::Keiner; a.hand_right = Item::Leer; a }).collect(),
        // Völker von pnp-rules in wechselnden Klassen
        "regeln" => {
            let r = [Race::Zwerg, Race::Elf, Race::Halbling, Race::Gnom, Race::Halbork, Race::Echse, Race::Kraehenvolk, Race::Fuchsvolk, Race::Uhrwerk, Race::Moorwesen];
            r.iter().chain(&r[4..]).chain(&r[6..]).enumerate().take(18).map(|(i, r)| {
                let mut a = Appearance::for_race(*r);
                if i % 2 == 1 { a.figure = Figure::Feminin; a.set_race(*r); }
                a.dress(["Krieger", "Schurke", "Heiler", "Barde", "Barbar", "Mönch", "Schurke", "Waldläufer", "Schmied", "Druide", "Mönch", "Magier", "Magier", "Adliger", "Mönch", "Barbar", "Mönch", "Barbar"][i]);
                a.headgear = Headgear::Keine;
                a
            }).collect()
        }
        "vkoepfe" => { heads = true; Race::ALL.iter().map(|r| Appearance::for_race(*r)).collect() }
        "kkoepfe" => { heads = true; CLASSES.iter().map(|c| Appearance::for_class(c)).collect() }
        "zufall" => (0..18).map(|i| Appearance::random(seed * 100 + i)).collect(),
        "koepfe" => { heads = true; (0..24).map(|i| Appearance::random(seed * 100 + i)).collect() }
        key => {
            let f = fields().into_iter().find(|f| f.key == key).expect("unbekanntes Feld");
            heads = matches!(f.group, "Gesicht" | "Haare & Bart") || matches!(key, "headgear" | "horns" | "skin_detail");
            let n = match f.kind { FieldKind::Choice(n) => n.len(), FieldKind::Color(c) => c.len(), FieldKind::Slider => 5 };
            (0..n).map(|i| {
                let mut a = base(if key == "beard" { 0 } else { i });
                match f.kind {
                    FieldKind::Choice(_) => { a.set_choice(key, i); }
                    FieldKind::Color(c) => { a.set_color(key, c[i].1); }
                    FieldKind::Slider => { a.set_slider(key, i as f32 / 4.0); }
                }
                if key == "aura" { a.aura_strength = 0.8; }
                a
            }).collect()
        }
    };
    let (w, h, cols) = if heads { (300, 300, 6) } else { (320, 480, 6) };
    let rows = list.len().div_ceil(cols);
    let mut sheet = tiny_skia::Pixmap::new((w * cols) as u32, (h * rows) as u32).unwrap();
    for (i, a) in list.iter().enumerate() {
        let img = if heads { portrait(a, w as u32) } else { render(a, w as u32, h as u32) };
        let (ox, oy) = (i % cols * w, i / cols * h);
        let sw = sheet.width() as usize;
        let d = sheet.data_mut();
        for y in 0..h {
            for x in 0..w {
                let s = &img.rgba[(y * w + x) * 4..][..4];
                let o = ((oy + y) * sw + ox + x) * 4;
                for j in 0..3 {
                    d[o + j] = (s[j] as u32 * s[3] as u32 / 255) as u8;
                }
                d[o + 3] = 255;
            }
        }
    }
    sheet.save_png(&out).unwrap();
}

fn speed() {
    let _ = render(&Appearance::default(), 512, 768);
    let mut all: Vec<(f32, String)> = CLASSES.iter().map(|c| {
        let a = Appearance::for_class(c);
        render(&a, 512, 768);
        // Bestwert aus mehreren Läufen, damit Fremdlast nicht stört
        let best = (0..12).map(|_| {
            let t = std::time::Instant::now();
            std::hint::black_box(render(&a, 512, 768));
            t.elapsed().as_secs_f32() * 1000.0
        }).fold(f32::MAX, f32::min);
        (best, c.to_string())
    }).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (t, c) in &all { println!("{t:6.1} ms  {c}"); }
    let t = std::time::Instant::now();
    for i in 0..10 { std::hint::black_box(portrait(&Appearance::random(i), 256)); }
    println!("{:6.1} ms  Porträt 256 (neuer Hintergrund)", t.elapsed().as_secs_f32() * 100.0);
}
