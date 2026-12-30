//! Bildbearbeitung ohne Oberfläche: laden, zuschneiden, drehen, rund machen, Hintergrund entfernen.
use image::{ImageFormat, ImageReader, Limits, Rgba, RgbaImage};
use std::io::Cursor;

/// Größte Datei, die man laden darf.
pub const MAX_FILE: u64 = 40 * 1024 * 1024;

fn decode(data: &[u8], edge: u32, only_png: bool) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let format = reader.format()?;
    if format != ImageFormat::Png && (only_png || format != ImageFormat::Jpeg) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(edge);
    limits.max_image_height = Some(edge);
    limits.max_alloc = Some(u64::from(edge) * u64::from(edge) * 8 + (16 << 20));
    reader.limits(limits);
    let img = reader.decode().ok()?.into_rgba8();
    (img.width() > 0 && img.height() > 0).then_some(img)
}

/// Fremdes, übertragenes Bild: nur PNG und klein.
pub fn decode_small(data: &[u8]) -> Option<RgbaImage> {
    decode(data, crate::assets::MAX_EDGE, true)
}

/// Eigene Datei des Nutzers (PNG oder JPG); große werden verkleinert.
pub fn decode_file(data: &[u8]) -> Result<RgbaImage, String> {
    let img = decode(data, 10_000, false).ok_or("Das ist kein PNG- oder JPG-Bild (oder es ist riesig).")?;
    Ok(limit(img, 1600))
}

/// Verkleinert, bis keine Kante länger als `edge` ist.
pub fn limit(img: RgbaImage, edge: u32) -> RgbaImage {
    let long = img.width().max(img.height());
    if long <= edge {
        return img;
    }
    let k = edge as f32 / long as f32;
    let (w, h) = (((img.width() as f32 * k) as u32).max(1), ((img.height() as f32 * k) as u32).max(1));
    image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
}

pub fn png(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// PNG, das sicher übertragen werden darf (bei Bedarf kleiner gerechnet).
pub fn png_for_transfer(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut edge = crate::assets::MAX_EDGE.min(512);
    loop {
        let data = png(&limit(img.clone(), edge))?;
        if data.len() <= crate::assets::MAX_BYTES {
            return Some(data);
        }
        if edge <= 64 {
            return None;
        }
        edge /= 2;
    }
}

/// Ausschnitt und Form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    /// 1 = die kürzere Bildkante füllt den Ausschnitt
    pub zoom: f32,
    /// Mitte des Ausschnitts in Bildpunkten des (gedrehten) Bildes, relativ zur Bildmitte
    pub center: (f32, f32),
    /// Drehung in Grad
    pub angle: f32,
    pub mirror: bool,
    pub round: bool,
    /// Toleranz beim Entfernen des Hintergrunds (None = behalten)
    pub remove_bg: Option<u8>,
}

impl Default for Cut {
    fn default() -> Self {
        Cut { zoom: 1.0, center: (0.0, 0.0), angle: 0.0, mirror: false, round: false, remove_bg: None }
    }
}

impl Cut {
    /// Kantenlänge des quadratischen Ausschnitts in Quellpunkten.
    pub fn side(&self, src: &RgbaImage) -> f32 {
        src.width().min(src.height()) as f32 / self.zoom.clamp(0.25, 8.0)
    }
}

fn sample(src: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    // bilinear mit vorgerechnetem Alpha; außerhalb ist durchsichtig
    let (x, y) = (x - 0.5, y - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let mut sum = [0.0f32; 4];
    for (dx, dy, w) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
        let (px, py) = (x0 as i64 + dx, y0 as i64 + dy);
        if px < 0 || py < 0 || px >= i64::from(src.width()) || py >= i64::from(src.height()) {
            continue;
        }
        let c = src.get_pixel(px as u32, py as u32).0;
        let a = f32::from(c[3]) / 255.0 * w;
        for i in 0..3 {
            sum[i] += f32::from(c[i]) * a;
        }
        sum[3] += a;
    }
    sum
}

/// Rechnet den Ausschnitt als `size`×`size` Bild. Verlangt: der Hintergrund ist schon entfernt (siehe `remove_background`).
pub fn crop(src: &RgbaImage, cut: &Cut, size: u32) -> RgbaImage {
    let side = cut.side(src);
    let step = side / size as f32;
    let (sin, cos) = (-cut.angle.to_radians()).sin_cos();
    let (mx, my) = (src.width() as f32 / 2.0, src.height() as f32 / 2.0);
    // beim Verkleinern mehrere Proben je Punkt, sonst flimmert es
    let n = (step.ceil() as u32).clamp(1, 4);
    let r = size as f32 / 2.0;
    RgbaImage::from_fn(size, size, |px, py| {
        let mut sum = [0.0f32; 4];
        for j in 0..n {
            for i in 0..n {
                let ox = (px as f32 + (i as f32 + 0.5) / n as f32 - r) * step + cut.center.0;
                let oy = (py as f32 + (j as f32 + 0.5) / n as f32 - r) * step + cut.center.1;
                let ox = if cut.mirror { 2.0 * cut.center.0 - ox } else { ox };
                let s = sample(src, mx + ox * cos - oy * sin, my + ox * sin + oy * cos);
                for k in 0..4 {
                    sum[k] += s[k];
                }
            }
        }
        let mut a = sum[3] / (n * n) as f32;
        if cut.round {
            let d = (px as f32 + 0.5 - r).hypot(py as f32 + 0.5 - r);
            a *= (r - d + 0.5).clamp(0.0, 1.0);
        }
        if sum[3] <= 0.0 || a <= 0.0 {
            return Rgba([0, 0, 0, 0]);
        }
        let c = |i: usize| (sum[i] / sum[3]).round().clamp(0.0, 255.0) as u8;
        Rgba([c(0), c(1), c(2), (a * 255.0).round().clamp(0.0, 255.0) as u8])
    })
}

/// Entfernt die zusammenhängende Fläche vom Rand her, deren Farbe einer der vier Ecken ähnelt.
pub fn remove_background(img: &mut RgbaImage, tolerance: u8) {
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return;
    }
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].map(|(x, y)| img.get_pixel(x, y).0);
    let tol = i32::from(tolerance);
    let like = |c: [u8; 4]| c[3] == 0 || corners.iter().any(|k| (0..3).map(|i| (i32::from(c[i]) - i32::from(k[i])).pow(2)).sum::<i32>() <= tol * tol * 3);
    let mut gone = vec![false; (w * h) as usize];
    let mut todo: Vec<(u32, u32)> = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)])).collect();
    while let Some((x, y)) = todo.pop() {
        let i = (y * w + x) as usize;
        if gone[i] || !like(img.get_pixel(x, y).0) {
            continue;
        }
        gone[i] = true;
        todo.extend([(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].into_iter().filter(|(a, b)| *a < w && *b < h));
    }
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if gone[i] {
                img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                continue;
            }
            // Kante weich auslaufen lassen
            let holes = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].iter().filter(|(a, b)| *a < w && *b < h && gone[(*b * w + *a) as usize]).count();
            if holes > 0 {
                let p = img.get_pixel_mut(x, y);
                p.0[3] = (u32::from(p.0[3]) * (8 - holes as u32) / 8) as u8;
            }
        }
    }
}

/// Schneidet den durchsichtigen Rand weg und füllt zu einem Quadrat auf. None = alles durchsichtig.
pub fn trim_square(img: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p.0[3] > 8 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let side = (x1 - x0).max(y1 - y0) + 8;
    let mut out = RgbaImage::new(side, side);
    let part = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
    image::imageops::replace(&mut out, &part, i64::from((side - (x1 - x0)) / 2), i64::from((side - (y1 - y0)) / 2));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> RgbaImage {
        // weißer Grund, rotes Quadrat in der Mitte, weißer Punkt darin
        RgbaImage::from_fn(100, 80, |x, y| {
            if (48..52).contains(&x) && (38..42).contains(&y) {
                Rgba([255, 255, 255, 255])
            } else if (30..70).contains(&x) && (20..60).contains(&y) {
                Rgba([200, 20, 20, 255])
            } else {
                Rgba([250, 250, 250, 255])
            }
        })
    }

    #[test]
    fn hintergrund_nur_vom_rand_her() {
        let mut img = picture();
        remove_background(&mut img, 20);
        assert_eq!(img.get_pixel(2, 2).0[3], 0);
        assert_eq!(img.get_pixel(50, 40).0[3], 255, "eingeschlossenes Weiß bleibt");
        assert_eq!(img.get_pixel(40, 30).0, [200, 20, 20, 255]);
        let t = trim_square(&img).unwrap();
        assert_eq!(t.dimensions(), (48, 48));
        assert!(trim_square(&RgbaImage::new(10, 10)).is_none());
    }

    #[test]
    fn ausschnitt_drehen_rund() {
        let img = picture();
        let full = crop(&img, &Cut::default(), 64);
        assert_eq!(full.get_pixel(32, 32).0, [255, 255, 255, 255]);
        assert_eq!(full.get_pixel(1, 1).0[3], 255);
        let round = crop(&img, &Cut { round: true, zoom: 2.0, angle: 90.0, ..Cut::default() }, 64);
        assert_eq!(round.get_pixel(1, 1).0[3], 0);
        assert_eq!(round.get_pixel(32, 12).0, [200, 20, 20, 255]);
        // außerhalb des Bildes ist durchsichtig
        let off = crop(&img, &Cut { center: (500.0, 0.0), ..Cut::default() }, 16);
        assert!(off.pixels().all(|p| p.0[3] == 0));
    }

    #[test]
    fn nur_brauchbare_bilder() {
        let data = png(&picture()).unwrap();
        assert!(decode_small(&data).is_some());
        assert!(decode_small(&png(&RgbaImage::new(2000, 4)).unwrap()).is_none());
        assert!(decode_small(b"GIF89a").is_none());
        assert!(decode_file(b"nix").is_err());
        assert_eq!(decode_file(&png(&RgbaImage::new(3200, 100)).unwrap()).unwrap().dimensions(), (1600, 50));
    }
}
