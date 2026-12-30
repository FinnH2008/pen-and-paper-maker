//! Per Code gemalte 2D-Avatare für Pen-&-Paper-Figuren.
//!
//! [`Appearance`] beschreibt das Aussehen vollständig, [`render`] malt die Ganzfigur,
//! [`portrait`] ein rundes Kopfbild für die Karte. [`fields`] liefert alle Einstellungen
//! mit deutschen Namen, damit die Oberfläche sich selbst aufbauen kann.

mod appearance;
mod back;
mod beast;
mod canvas;
mod hair;
mod head;
mod item;
mod preset;
mod rig;
mod scene;
mod wear;

pub use appearance::*;
pub use preset::CLASSES;

/// Größte zulässige Kantenlänge eines Bildes.
pub const MAX_SIZE: u32 = 4096;

/// Fertiges Bild, 8 Bit je Kanal, RGBA mit nicht vormultipliziertem Alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Malt die ganze Figur. Das Seitenverhältnis ist frei; ideal ist 2:3 (z. B. 512 × 768).
/// Größen werden auf 1..=[`MAX_SIZE`] begrenzt.
pub fn render(a: &Appearance, width: u32, height: u32) -> Image {
    let a = a.sane();
    let (w, h) = (width.clamp(1, MAX_SIZE), height.clamp(1, MAX_SIZE));
    let r = rig::Rig::new(&a);
    // kleine Völker etwas heranholen, ohne den Größenunterschied zu verlieren
    let tall = rig::GROUND - r.top();
    let zoom = 1.0 + (760.0 / tall - 1.0).clamp(0.0, 0.5) * 0.45;
    let s = (w as f32 / rig::W).min(h as f32 / rig::H) * zoom;
    let base = h as f32 - (rig::H - rig::GROUND) * s / zoom;
    let v = scene::View { w, h, scale: s, ox: w as f32 / 2.0 - r.cx * s, oy: base - rig::GROUND * s };
    finish(scene::compose(&a, v, &r), w, h)
}

/// Rundes Kopfbild (durchsichtige Ecken) für Spielfiguren auf der Karte.
pub fn portrait(a: &Appearance, size: u32) -> Image {
    let mut img = bust(a, size);
    let n = img.width;
    let c = n as f32 / 2.0;
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let k = (c - d).clamp(0.0, 1.0);
            let i = ((y * n + x) * 4 + 3) as usize;
            img.rgba[i] = (img.rgba[i] as f32 * k) as u8;
        }
    }
    img
}

/// Quadratisches Brustbild ohne runden Zuschnitt, etwa für den Charakterbogen.
pub fn bust(a: &Appearance, size: u32) -> Image {
    let a = a.sane();
    let n = size.clamp(1, MAX_SIZE);
    let r = rig::Rig::new(&a);
    // Hüte und Hörner brauchen Luft nach oben
    let extra = match a.headgear {
        Headgear::Zauberhut => 0.42,
        Headgear::Krone | Headgear::Fluegelhelm | Headgear::Hoernerhelm | Headgear::Schlapphut | Headgear::Heiligenschein => 0.16,
        _ => 0.0f32,
    }
    .max(match a.horns {
        Horns::Geweih | Horns::Zweige => 0.36,
        Horns::Geschwungen | Horns::Teufel | Horns::Einhorn => 0.18,
        _ => 0.0,
    });
    let span = (1.82 + extra) * r.u;
    let s = n as f32 / span;
    let v = scene::View { w: n, h: n, scale: s, ox: n as f32 / 2.0 - r.head.0 * s, oy: (0.92 + extra * 0.80) * r.u * s - r.head.1 * s };
    finish(scene::compose(&a, v, &r), n, n)
}

fn finish(p: Option<tiny_skia::Pixmap>, width: u32, height: u32) -> Image {
    // `None` ist nach der Größenbegrenzung nur bei Speichermangel möglich
    let rgba = p.map_or_else(|| vec![0; width as usize * height as usize * 4], |p| p.take_demultiplied());
    Image { width, height, rgba }
}
