//! Aussehen: Kennung `av:` (überträgt nur die Einstellungen, jeder Rechner malt selbst), Vorschau auf
//! einem Nebenfaden und die Auswahl auf dem Papyrus.
use super::paper;
use crate::design::btn;
use crate::art::Art;
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions, Ui};
use pnp_avatar::{fields, Appearance, FieldKind, GROUPS};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..=c.len() {
            out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut n, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = ABC.iter().position(|&x| x == c)? as u32;
        n = (n << 6 | v) & 0x00ff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    Some(out)
}

pub fn encode(a: &Appearance) -> String {
    let json = serde_json::to_vec(a).unwrap_or_default();
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    let data = z.write_all(&json).and_then(|()| z.finish()).unwrap_or_default();
    format!("av:{}", base64(&data))
}

/// Fremde Daten: begrenzt entpacken, Unbekanntes fällt auf Vorgaben zurück.
pub fn decode(art: &str) -> Option<Appearance> {
    let data = unbase64(art.strip_prefix("av:")?)?;
    let mut json = Vec::new();
    flate2::read::DeflateDecoder::new(data.as_slice()).take(16 * 1024).read_to_end(&mut json).ok()?;
    serde_json::from_slice(&json).ok()
}

/// Rundes Kopfbild (RGBA, nicht vormultipliziert) für Figurenmarke und Listen.
pub fn head_picture(art: &str, size: u32) -> Option<pnp_avatar::Image> {
    Some(pnp_avatar::portrait(&decode(art)?, size.clamp(16, 512)))
}

type Done = Arc<Mutex<Option<(Appearance, ColorImage)>>>;

/// Malt die ganze Figur auf einem eigenen Faden; liegen mehrere Wünsche an, gilt nur der letzte.
pub struct Preview {
    jobs: Sender<(Appearance, u32, u32)>,
    done: Done,
    asked: Option<(Appearance, u32, u32)>,
    tex: Option<TextureHandle>,
}

fn work(jobs: Receiver<(Appearance, u32, u32)>, done: Done, ctx: Context) {
    while let Ok(mut job) = jobs.recv() {
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
        }
        let (a, w, h) = job;
        let img = pnp_avatar::render(&a, w, h);
        let img = ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba);
        *done.lock().unwrap_or_else(|e| e.into_inner()) = Some((a, img));
        ctx.request_repaint();
    }
}

impl Preview {
    pub fn new(ctx: &Context) -> Preview {
        let (tx, rx) = channel();
        let done: Done = Arc::default();
        let (d, c) = (done.clone(), ctx.clone());
        // ohne Faden bliebe nur das Bild leer
        let _ = std::thread::Builder::new().name("avatar".into()).spawn(move || work(rx, d, c));
        Preview { jobs: tx, done, asked: None, tex: None }
    }

    /// Zeigt die Figur im Seitenverhältnis 2:3; bis das neue Bild fertig ist, bleibt das alte stehen.
    pub fn show(&mut self, ui: &mut Ui, look: &Appearance, max_height: f32) {
        let w = ui.available_width().min(max_height * 2.0 / 3.0).max(60.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), w * 1.5), egui::Sense::hover());
        let rect = egui::Rect::from_center_size(rect.center(), egui::vec2(w, w * 1.5));
        let ppp = ui.ctx().pixels_per_point();
        let px = ((w * ppp) as u32).clamp(96, 512) / 32 * 32;
        let want = (look.clone(), px, px * 3 / 2);
        if self.asked.as_ref() != Some(&want) {
            let _ = self.jobs.send(want.clone());
            self.asked = Some(want);
        }
        if let Some((_, img)) = self.done.lock().unwrap_or_else(|e| e.into_inner()).take() {
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.tex = Some(ui.ctx().load_texture("avatar", img, TextureOptions::LINEAR)),
            }
        }
        match &self.tex {
            Some(t) => {
                ui.painter().image(t.id(), rect, crate::design::unit(), Color32::WHITE);
            }
            None => {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "wird gemalt …", crate::theme::body(14.0), paper::INK_SOFT);
            }
        }
        ui.painter().rect_stroke(rect, 3, egui::Stroke::new(2.0, paper::INK_SOFT), egui::StrokeKind::Outside);
    }
}

fn rgb(c: pnp_avatar::Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

/// Alle Einstellungen eines Reiters. true = etwas geändert.
pub fn editor(ui: &mut Ui, art: &mut Art, look: &mut Appearance, group: &mut usize) -> bool {
    let before = look.clone();
    ui.horizontal_wrapped(|ui| {
        for (i, g) in GROUPS.iter().enumerate() {
            if paper::chip(ui, *group == i, g).clicked() {
                *group = i;
            }
        }
    });
    ui.add_space(4.0);
    let group = GROUPS[(*group).min(GROUPS.len() - 1)];
    for f in fields().into_iter().filter(|f| f.group == group) {
        match f.kind {
            FieldKind::Choice(names) => {
                let now = look.choice(f.key).unwrap_or(0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(132.0, 30.0), egui::Sense::hover());
                    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, f.label, crate::theme::bold(14.5), paper::INK);
                    let mut next = now;
                    if btn("‹").small().show(ui, art).clicked() {
                        next = (now + names.len() - 1) % names.len();
                    }
                    crate::design::combo(ui, f.key, 170.0, names[now.min(names.len() - 1)], |ui| {
                        for (i, n) in names.iter().enumerate() {
                            if ui.selectable_label(i == now, *n).clicked() {
                                next = i;
                            }
                        }
                    });
                    if btn("›").small().show(ui, art).clicked() {
                        next = (now + 1) % names.len();
                    }
                    if next != now {
                        look.set_choice(f.key, next);
                    }
                });
            }
            FieldKind::Color(swatches) => {
                paper::text(ui, f.label);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let now = look.color(f.key).unwrap_or(pnp_avatar::Rgb(0, 0, 0));
                    for &(name, c) in swatches {
                        if paper::blot(ui, rgb(c), c == now, name).clicked() {
                            look.set_color(f.key, c);
                        }
                    }
                    let mut own = [now.0, now.1, now.2];
                    if ui.color_edit_button_srgb(&mut own).changed() {
                        look.set_color(f.key, pnp_avatar::Rgb(own[0], own[1], own[2]));
                    }
                });
            }
            FieldKind::Slider => {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(132.0, 22.0), egui::Sense::hover());
                    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, f.label, crate::theme::bold(14.5), paper::INK);
                    let mut v = look.slider(f.key).unwrap_or(0.5);
                    if paper::ink_slider(ui, &mut v) {
                        look.set_slider(f.key, (v * 20.0).round() / 20.0);
                    }
                });
            }
        }
    }
    *look != before
}

/// Passendes Volk und Kleidung zu den Regeln.
pub fn match_rules(look: &mut Appearance, ancestry: Option<&str>, class: Option<&str>) {
    use pnp_avatar::Race;
    if let Some(a) = ancestry {
        let race = match a {
            "mensch" => Race::Mensch,
            "zwerg" => Race::Zwerg,
            "lichtalb" => Race::Elf,
            "huegling" => Race::Halbling,
            "wichtel" => Race::Gnom,
            "hauer" => Race::Halbork,
            "schuppling" => Race::Echse,
            "kraehling" => Race::Himmelsblut,
            "uhrwerker" => Race::Skelett,
            "fuchsling" => Race::Katzenwesen,
            "moorling" => Race::Waldwesen,
            _ => Race::Mensch,
        };
        look.set_race(race);
    }
    if let Some(c) = class {
        let word = match c {
            "klingenmeister" => "Krieger",
            "zorntraeger" => "Barbar",
            "schattenlaeufer" => "Schurke",
            "faehrtensucher" => "Waldläufer",
            "eidwaechter" => "Paladin",
            "faustweiser" => "Mönch",
            "lichtrufer" => "Heiler",
            "formelweber" => "Magier",
            "blutquell" => "Zauberin",
            "liedweber" => "Barde",
            "hainhueter" => "Druide",
            "tueftler" => "Schmied",
            "paktgaenger" => "Hexer",
            other => other,
        };
        look.dress(word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennung_hin_und_zurueck() {
        for seed in 0..40 {
            let a = Appearance::random(seed);
            let art = encode(&a);
            assert!(pnp_core::util::is_art(&art), "{} Zeichen", art.len());
            assert_eq!(decode(&art), Some(a));
        }
        assert_eq!(decode("av:kaputt"), None);
    }
}
