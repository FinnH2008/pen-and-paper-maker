//! Eigenes Bild laden und zuschneiden: Ausschnitt, rund oder eckig, drehen, spiegeln, Hintergrund entfernen.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::imaging::{self, Cut};
use crate::theme;
use egui::{vec2, Color32, Context, Rect, Sense, TextureHandle, TextureOptions, Ui};
use image::RgbaImage;
use std::path::Path;

/// Kantenlänge des fertigen Bildes.
const OUT: u32 = 512;
const PREVIEW: u32 = 300;

pub enum Outcome {
    Open,
    Closed,
    /// fertiges Bild als `art`-Angabe (`up:…`)
    Done(String),
}

#[derive(Default)]
pub struct Bild {
    path: String,
    /// Quelle ohne Bearbeitung und dieselbe mit entferntem Hintergrund
    source: Option<RgbaImage>,
    cleared: Option<(u8, RgbaImage)>,
    cut: Cut,
    remove_bg: bool,
    tolerance: u32,
    zoom: u32,
    angle: u32,
    preview: Option<(Cut, TextureHandle)>,
    error: String,
}

impl Bild {
    pub fn new() -> Bild {
        Bild { tolerance: 30, zoom: 100, ..Bild::default() }
    }

    fn load(&mut self, path: &Path) {
        let read = || -> Result<RgbaImage, String> {
            let size = std::fs::metadata(path).map_err(|_| "Die Datei wurde nicht gefunden.".to_string())?.len();
            if size > imaging::MAX_FILE {
                return Err("Die Datei ist zu groß.".into());
            }
            imaging::decode_file(&std::fs::read(path).map_err(|e| e.to_string())?)
        };
        match read() {
            Ok(img) => {
                self.set_source(img);
                self.path = path.display().to_string();
            }
            Err(e) => self.error = e,
        }
    }

    pub fn set_source(&mut self, img: RgbaImage) {
        self.source = Some(img);
        self.cleared = None;
        self.preview = None;
        self.cut = Cut { round: self.cut.round, ..Cut::default() };
        (self.zoom, self.angle) = (100, 0);
        self.error.clear();
    }

    /// Das Bild, aus dem gerade ausgeschnitten wird.
    fn working(&mut self) -> Option<&RgbaImage> {
        let src = self.source.as_ref()?;
        if !self.remove_bg {
            return Some(src);
        }
        let t = self.tolerance.min(255) as u8;
        if self.cleared.as_ref().is_none_or(|c| c.0 != t) {
            let mut img = src.clone();
            imaging::remove_background(&mut img, t);
            self.cleared = Some((t, img));
            self.preview = None;
        }
        self.cleared.as_ref().map(|c| &c.1)
    }

    fn finish(&mut self, shell: &mut Shell) -> Option<String> {
        let cut = self.cut;
        let img = imaging::crop(self.working()?, &cut, OUT);
        let result = imaging::png_for_transfer(&img).ok_or_else(|| "Das Bild lässt sich nicht speichern.".to_string()).and_then(|d| shell.art.assets.add(d));
        match result {
            Ok(art) => Some(art),
            Err(e) => {
                self.error = e;
                None
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, shell: &mut Shell) -> Outcome {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(p) = dropped {
            self.load(&p);
        }
        let mut done = None;
        let mut cancel = false;
        let open = widgets::window(ctx, "bild", 430.0, "Bild zuschneiden", |ui| {
            let height = (ctx.content_rect().height() - 170.0).max(200.0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                self.picker(ui, shell);
                if !self.error.is_empty() {
                    ui.colored_label(theme::EMBER, &self.error);
                }
                if self.source.is_some() {
                    self.editor(ui);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if btn("Übernehmen").icon("check-mark").primary().enabled(self.source.is_some()).show(ui, &mut shell.art).clicked() {
                        done = self.finish(shell);
                    }
                    cancel = btn("Abbrechen").show(ui, &mut shell.art).clicked();
                });
            });
        });
        match done {
            Some(art) => Outcome::Done(art),
            None if !open || cancel => Outcome::Closed,
            None => Outcome::Open,
        }
    }

    fn picker(&mut self, ui: &mut Ui, shell: &mut Shell) {
        #[cfg(windows)]
        if btn("Datei wählen …").icon("cloud-upload").wide().show(ui, &mut shell.art).clicked() {
            if let Some(path) = rfd::FileDialog::new().add_filter("Bild (PNG, JPG)", &["png", "jpg", "jpeg"]).pick_file() {
                self.load(&path);
            }
        }
        ui.horizontal(|ui| {
            let go = ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let clicked = btn("Laden").small().show(ui, &mut shell.art).clicked();
                    let r = widgets::field(ui, widgets::input(&mut self.path, "Pfad zur Bilddatei"));
                    clicked || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                })
                .inner;
            if go {
                let path = std::path::PathBuf::from(self.path.trim().trim_matches('"'));
                self.load(&path);
            }
        });
        if self.source.is_none() {
            widgets::hint(ui, "PNG oder JPG wählen – oder die Datei einfach ins Fenster ziehen.");
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let mut cut = self.cut;
        widgets::segmented(ui, &mut cut.round, &[(true, "Rund"), (false, "Eckig")]);
        widgets::slider(ui, &mut self.zoom, 40..=600, "Vergrößerung %");
        widgets::slider(ui, &mut self.angle, 0..=359, "Drehung °");
        cut.zoom = self.zoom as f32 / 100.0;
        cut.angle = self.angle as f32;
        ui.horizontal(|ui| {
            if ui.button("Links 90°").clicked() {
                self.angle = (self.angle + 270) % 360;
            }
            if ui.button("Rechts 90°").clicked() {
                self.angle = (self.angle + 90) % 360;
            }
            if ui.button("Spiegeln").clicked() {
                cut.mirror = !cut.mirror;
            }
            if ui.button("Mittig").clicked() {
                cut.center = (0.0, 0.0);
                self.zoom = 100;
            }
        });
        if widgets::toggle(ui, &mut self.remove_bg, "Hintergrund entfernen") {
            self.preview = None;
        }
        if self.remove_bg {
            widgets::slider(ui, &mut self.tolerance, 2..=120, "Empfindlichkeit");
        }
        self.cut = cut;

        ui.vertical_centered(|ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(PREVIEW as f32, PREVIEW as f32), Sense::click_and_drag());
            // Karomuster zeigt, was durchsichtig wird
            let p = ui.painter();
            for y in 0..15 {
                for x in 0..15 {
                    let c = if (x + y) % 2 == 0 { Color32::from_gray(70) } else { Color32::from_gray(45) };
                    p.rect_filled(Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * 20.0, vec2(20.0, 20.0)), 0, c);
                }
            }
            if resp.dragged() {
                if let Some(side) = self.source.as_ref().map(|s| self.cut.side(s)) {
                    let d = resp.drag_delta() * side / PREVIEW as f32;
                    let d = vec2(if self.cut.mirror { -d.x } else { d.x }, d.y);
                    self.cut.center = (self.cut.center.0 - d.x, self.cut.center.1 - d.y);
                }
            }
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta().y);
                if scroll.abs() > 0.1 {
                    self.zoom = ((self.zoom as f32 * (scroll * 0.004).exp()) as u32).clamp(40, 600);
                }
            }
            let cut = self.cut;
            let ctx = ui.ctx().clone();
            if self.preview.as_ref().is_none_or(|p| p.0 != cut) || self.remove_bg && self.cleared.as_ref().is_none_or(|c| u32::from(c.0) != self.tolerance) {
                if let Some(img) = self.working().map(|s| imaging::crop(s, &cut, PREVIEW)) {
                    let color = egui::ColorImage::from_rgba_unmultiplied([PREVIEW as usize; 2], img.as_raw());
                    self.preview = Some((cut, ctx.load_texture("zuschnitt", color, TextureOptions::LINEAR)));
                }
            }
            if let Some((_, tex)) = &self.preview {
                ui.painter().image(tex.id(), rect, crate::design::unit(), Color32::WHITE);
            }
            widgets::corners(ui.painter(), rect, 16.0, egui::Stroke::new(2.0, theme::BRASS_HI));
            widgets::hint(ui, "Ziehen verschiebt, Mausrad vergrößert.");
        });
    }
}

/// Bildwahl in Formularen: Symbole und „eigenes Bild“.
#[derive(Default)]
pub struct Picker {
    editor: Option<Bild>,
}

impl Picker {
    /// Ändert `art`; das Zuschneiden läuft als eigenes Fenster.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, art: &mut String, icons: &[&str]) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for name in icons {
                let full = format!("gi:{name}");
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                let on = *art == full;
                ui.painter().rect_filled(r, 3, theme::FIELD);
                ui.painter().rect_stroke(r, 3, egui::Stroke::new(if on { 2.0 } else { 1.0 }, if on || resp.hovered() { theme::BRASS_HI } else { theme::LINE }), egui::StrokeKind::Inside);
                shell.art.paint(ui.painter(), &full, r.shrink(5.0), if on { theme::BRASS_HI } else { theme::INK });
                if resp.clicked() {
                    *art = full;
                }
            }
        });
        ui.horizontal(|ui| {
            if art.starts_with("up:") {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                shell.art.paint(ui.painter(), art, r, Color32::WHITE);
            }
            if btn("Eigenes Bild …").icon("cloud-upload").small().show(ui, &mut shell.art).clicked() {
                self.editor = Some(Bild::new());
            }
        });
        if let Some(e) = &mut self.editor {
            match e.show(ui.ctx(), shell) {
                Outcome::Open => {}
                Outcome::Closed => self.editor = None,
                Outcome::Done(a) => {
                    *art = a;
                    self.editor = None;
                }
            }
        }
    }
}
