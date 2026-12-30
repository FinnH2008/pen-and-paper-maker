//! Drehende Würfelknöpfe: Die Bilder einer Umdrehung entstehen einmal auf einem Nebenfaden.
//! Jedes Bild neu zu rechnen kostete 15 ms und mehr je Frame.
use super::dice3d::{render, Die, Look, Material};
use super::math::{matmul, rotation};
use super::{kit, rest, Kit};
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::sync::{Arc, Mutex, OnceLock};

const FRAMES: usize = 36;
const SIZE: usize = 144;

/// Fertige Umdrehungen je (Seitenzahl, Farbe).
pub type Spins = std::collections::HashMap<(u32, [u8; 4]), Arc<Spin>>;

pub struct Spin {
    images: Vec<OnceLock<ColorImage>>,
    textures: Mutex<Vec<Option<TextureHandle>>>,
}

fn turned(die: &Die, k: usize, color: Color32, mat: &Material, size: usize) -> ColorImage {
    let turn = k as f32 / FRAMES as f32 * std::f32::consts::TAU;
    let rot = matmul(&rotation([0.5, 1.0, 0.1], turn), &die.facing(&rest(die.kind, 0.0, 0.0)));
    render(die, &rot, &Look { glow: 0.1, ..Look::of(color) }, mat, size)
}

fn picture(sides: u32, k: usize, color: Color32, mat: &Material) -> ColorImage {
    if sides != 100 {
        return turned(&Die::new(sides, i64::from(sides)), k, color, mat, SIZE);
    }
    // W100: Zehner- und Einerwürfel wie im Ruhebild nebeneinander
    let part = SIZE * 2 / 3;
    let mut out = ColorImage::filled([SIZE, SIZE], Color32::TRANSPARENT);
    for (die, at) in Die::percent(100).into_iter().zip([0, SIZE - part]) {
        let img = turned(&die, k, color, mat, part);
        for y in 0..part {
            for x in 0..part {
                let o = &mut out.pixels_mut()[(at + y) * SIZE + at + x];
                *o = o.blend(img.pixels()[y * part + x]);
            }
        }
    }
    out
}

/// Bild zum Drehfortschritt `t` (0..1); None, solange es noch nicht gerechnet ist.
pub fn frame(ctx: &Context, kit: &Arc<Kit>, sides: u32, color: Color32, t: f32) -> Option<TextureHandle> {
    let spin = {
        let mut all = kit.spins.lock().unwrap();
        all.entry((sides, color.to_array()))
            .or_insert_with(|| {
                let spin = Arc::new(Spin { images: (0..FRAMES).map(|_| OnceLock::new()).collect(), textures: Mutex::new(vec![None; FRAMES]) });
                let (s, ctx) = (spin.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let kit = self::kit(&ctx);
                    for (k, slot) in s.images.iter().enumerate() {
                        let _ = slot.set(picture(sides, k, color, &kit.marble));
                    }
                });
                spin
            })
            .clone()
    };
    let k = (t * FRAMES as f32).round() as usize % FRAMES;
    let img = spin.images[k].get()?;
    let mut textures = spin.textures.lock().unwrap();
    Some(textures[k].get_or_insert_with(|| ctx.load_texture("würfeldrehung", img.clone(), TextureOptions::LINEAR)).clone())
}
