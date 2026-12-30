//! Die Schriftrolle selbst: Papyrus mit Holzstäben, Ausrollen, und die Bausteine zum Schreiben darauf.
//! Knöpfe und Eingaben mit dunklem Grund kommen aus `design`; hier steht nur, was auf Pergament Tinte braucht.
use crate::design::{self, gradient, gradient_h, inner_shadow, kit, tile};
use crate::theme::{body, bold, head, PARCH_INK};
use egui::{pos2, vec2, Align2, Color32, Context, CornerRadius, Id, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder};

pub const INK: Color32 = PARCH_INK;
pub const INK_SOFT: Color32 = Color32::from_rgb(0x6b, 0x52, 0x33);
pub const WAX: Color32 = Color32::from_rgb(0x8e, 0x24, 0x18);
pub const RULE: Color32 = Color32::from_rgb(0xa8, 0x86, 0x55);

/// Höhe eines Stabs
const ROD: f32 = 30.0;

fn rod(p: &egui::Painter, r: Rect) {
    let shade = r.translate(vec2(0.0, 7.0));
    p.rect_filled(shade, 14, Color32::from_black_alpha(90));
    let mid = r.center().y;
    p.rect_filled(r, 14, Color32::from_rgb(0x4a, 0x2c, 0x14));
    let inner = r.shrink2(vec2(12.0, 0.0));
    p.add(gradient(Rect::from_min_max(inner.min, pos2(inner.right(), mid)), Color32::from_rgb(0x5a, 0x36, 0x18), Color32::from_rgb(0xb4, 0x80, 0x45)));
    p.add(gradient(Rect::from_min_max(pos2(inner.left(), mid), inner.max), Color32::from_rgb(0x86, 0x58, 0x2c), Color32::from_rgb(0x2c, 0x19, 0x0b)));
    for x in [r.left() + 6.0, r.right() - 6.0] {
        let c = pos2(x, mid);
        p.circle_filled(c, r.height() * 0.62, Color32::from_rgb(0x3a, 0x28, 0x0c));
        p.circle_filled(c, r.height() * 0.52, Color32::from_rgb(0xc9, 0x9a, 0x4b));
        p.circle_filled(c - vec2(3.0, 3.0), r.height() * 0.2, Color32::from_rgb(0xff, 0xe6, 0xa8));
    }
}

/// Ausgefranste Kante: leicht unregelmäßiger Umriss des Blatts.
fn sheet_outline(r: Rect) -> Vec<egui::Pos2> {
    let wob = |i: usize| ((i as f32 * 12.9898).sin() * 43758.5).fract().abs();
    let n = (r.height() / 26.0).ceil().max(2.0) as usize;
    let mut pts = Vec::with_capacity(n * 2 + 4);
    for i in 0..=n {
        pts.push(pos2(r.right() - wob(i) * 5.0, egui::lerp(r.y_range(), i as f32 / n as f32)));
    }
    for i in (0..=n).rev() {
        pts.push(pos2(r.left() + wob(i + 97) * 5.0, egui::lerp(r.y_range(), i as f32 / n as f32)));
    }
    pts
}

fn parchment(ui: &Ui, r: Rect) {
    let kit = kit(ui.ctx());
    let p = ui.painter();
    p.add(egui::epaint::Shadow { offset: [0, 14], blur: 40, spread: 4, color: Color32::from_black_alpha(200) }.as_shape(r.shrink(6.0), CornerRadius::same(4)));
    p.add(Shape::line(sheet_outline(r), Stroke::new(2.0, Color32::from_rgb(0x8a, 0x66, 0x38))));
    let inner = r.shrink2(vec2(4.0, 0.0));
    p.add(tile(&kit.parchment, inner, inner.min, 760.0, Color32::from_rgb(244, 232, 206)));
    let edge = Color32::from_rgba_unmultiplied(105, 58, 16, 120);
    p.add(inner_shadow(inner, 46.0, edge));
    // Schatten der aufgerollten Enden
    let dark = Color32::from_rgba_unmultiplied(70, 36, 8, 150);
    let clear = Color32::TRANSPARENT;
    p.add(gradient(Rect::from_min_max(inner.min, pos2(inner.right(), inner.top() + 36.0)), dark, clear));
    p.add(gradient(Rect::from_min_max(pos2(inner.left(), inner.bottom() - 36.0), inner.max), clear, dark));
}

/// Fortschritt des Ausrollens (0..1); beim Schließen läuft es rückwärts.
#[derive(Default)]
pub struct Unroll {
    since: f64,
    closing: Option<f64>,
}

const SECONDS: f32 = 0.55;

impl Unroll {
    pub fn start(ctx: &Context) -> Unroll {
        Unroll { since: design::now(ctx), closing: None }
    }

    pub fn close(&mut self, ctx: &Context) {
        if self.closing.is_none() {
            self.closing = Some(design::now(ctx));
        }
    }

    /// None = fertig zugerollt.
    fn progress(&self, ctx: &Context) -> Option<f32> {
        let calm = kit(ctx).reduced();
        let t = design::now(ctx);
        if let Some(end) = self.closing {
            let k = if calm { 1.0 } else { ((t - end) as f32 / (SECONDS * 0.6)).clamp(0.0, 1.0) };
            if k >= 1.0 {
                return None;
            }
            ctx.request_repaint();
            return Some((1.0 - k) * (1.0 - k));
        }
        let k = if calm { 1.0 } else { ((t - self.since) as f32 / SECONDS).clamp(0.0, 1.0) };
        if k < 1.0 {
            ctx.request_repaint();
        }
        Some(1.0 - (1.0 - k).powi(3))
    }

    /// Zeichnet die Rolle mittig und den Inhalt darauf. false = zu (Fenster vergessen).
    pub fn show(&mut self, ctx: &Context, id: &str, add: impl FnOnce(&mut Ui)) -> bool {
        let Some(t) = self.progress(ctx) else { return false };
        let screen = ctx.content_rect();
        let size = vec2((screen.width() - 36.0).min(1240.0), (screen.height() - 20.0).min(900.0));
        let modal = egui::Modal::new(Id::unique(id)).frame(egui::Frame::NONE).backdrop_color(Color32::TRANSPARENT).show(ctx, |ui| {
            ui.painter().with_clip_rect(Rect::EVERYTHING).rect_filled(screen.expand(600.0), 0, Color32::from_black_alpha((190.0 * t) as u8));
            let (full, _) = ui.allocate_exact_size(size, Sense::hover());
            let h = egui::lerp(26.0..=full.height() - ROD * 2.0, t);
            let paper = Rect::from_center_size(full.center(), vec2(full.width() - 40.0, h));
            parchment(ui, paper);
            let inner = Rect::from_center_size(full.center(), vec2(paper.width() - 56.0, full.height() - ROD * 2.0 - 28.0));
            let mut child = ui.new_child(UiBuilder::new().id_salt("blatt").max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            child.set_clip_rect(paper.intersect(inner.expand(8.0)));
            ink_style(&mut child);
            add(&mut child);
            let p = ui.painter();
            rod(p, Rect::from_center_size(pos2(full.center().x, paper.top() - 6.0), vec2(full.width(), ROD)));
            rod(p, Rect::from_center_size(pos2(full.center().x, paper.bottom() + 6.0), vec2(full.width(), ROD)));
        });
        // Esc schließt, ein Klick daneben nicht (sonst ist die halbe Figur weg)
        if modal.is_top_modal && !modal.any_popup_open && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close(ctx);
        }
        true
    }
}

/// Farben für alles, was egui selbst zeichnet (Rollbalken, Textcursor, Hinweise).
fn ink_style(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.weak_text_color = Some(Color32::from_rgb(0x9a, 0x84, 0x62));
    v.text_cursor.stroke.color = WAX;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(160, 110, 50, 90);
    ui.spacing_mut().item_spacing = vec2(7.0, 6.0);
}

pub fn title(ui: &mut Ui, text: &str, size: f32) {
    ui.label(egui::RichText::new(text).font(head(size)).color(INK));
}

/// Zwischenüberschrift mit Federstrich.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 27.0), Sense::hover());
    let g = ui.painter().layout_no_wrap(text.to_owned(), head(19.0), INK);
    let after = r.left() + g.size().x + 10.0;
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, INK);
    if after < r.right() {
        let y = r.center().y + 2.0;
        ui.painter().add(gradient_h(Rect::from_min_max(pos2(after, y), pos2(r.right(), y + 1.5)), RULE, Color32::TRANSPARENT));
        design::diamond(ui.painter(), pos2(after + 4.0, y + 0.7), 3.5, RULE);
    }
}

pub fn text(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).font(body(15.0)).color(INK)).wrap());
}

pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).font(body(13.5)).color(INK_SOFT)).wrap());
}

pub fn warn(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).font(bold(13.5)).color(WAX)).wrap());
}

/// Kleines Etikett zum Anklicken; gewählt = rotes Siegelwachs.
pub fn chip(ui: &mut Ui, on: bool, label: &str) -> Response {
    chip_colored(ui, on, label, None)
}

pub fn chip_colored(ui: &mut Ui, on: bool, label: &str, dot: Option<Color32>) -> Response {
    let g = ui.painter().layout_no_wrap(label.to_owned(), bold(14.0), Color32::PLACEHOLDER);
    let lead = if dot.is_some() { 14.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0 + lead, 27.0), Sense::click());
    let hot = design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.12);
    let sel = design::soft(ui.ctx(), resp.id.with("an"), on, 0.16);
    let p = ui.painter();
    let fill = Color32::from_rgba_unmultiplied(255, 244, 214, 90).lerp_to_gamma(WAX, sel);
    p.rect(r.shrink(1.0), 9, fill, Stroke::new(1.0 + hot, RULE.lerp_to_gamma(INK, hot)), StrokeKind::Inside);
    if let Some(c) = dot {
        p.circle(pos2(r.left() + 13.0, r.center().y), 5.0, c, Stroke::new(1.0, INK));
    }
    let color = INK.lerp_to_gamma(Color32::from_rgb(0xff, 0xec, 0xc4), sel);
    p.galley(pos2(r.left() + 10.0 + lead, r.center().y - g.size().y / 2.0), g, color);
    resp
}

/// Zeile einer Auswahlliste: Name und Beschreibung über die ganze Breite.
pub fn option(ui: &mut Ui, on: bool, name: &str, note: &str) -> Response {
    let w = ui.available_width();
    let title = ui.painter().layout(name.to_owned(), head(17.5), INK, w - 30.0);
    let note = (!note.is_empty()).then(|| {
        let mut job = egui::text::LayoutJob::simple(note.to_owned(), body(13.5), INK_SOFT, w - 30.0);
        job.wrap.max_rows = if on { 8 } else { 2 };
        ui.painter().layout_job(job)
    });
    let h = title.size().y + note.as_ref().map_or(0.0, |n| n.size().y) + 11.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let hot = design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.12);
    let sel = design::soft(ui.ctx(), resp.id.with("an"), on, 0.18);
    let p = ui.painter();
    let fill = Color32::from_rgba_unmultiplied(150, 98, 40, (14.0 + 26.0 * hot + 34.0 * sel) as u8);
    p.rect_filled(r, 5, fill);
    if sel > 0.0 {
        p.rect_stroke(r, 5, Stroke::new(1.6 * sel, WAX), StrokeKind::Inside);
        p.circle_filled(pos2(r.right() - 13.0, r.top() + 13.0), 6.5 * sel, WAX);
    }
    let x = r.left() + 11.0 + 3.0 * hot;
    let ty = title.size().y;
    p.galley(pos2(x, r.top() + 4.0), title, INK);
    if let Some(n) = note {
        p.galley(pos2(x, r.top() + 5.0 + ty), n, INK_SOFT);
    }
    resp
}

/// Tintenzeile zum Schreiben (auf der Linie, ohne Kasten).
pub fn write(ui: &mut Ui, value: &mut String, hint: &str, max: usize) -> Response {
    let edit = egui::TextEdit::singleline(value).hint_text(hint.to_owned()).frame(egui::Frame::NONE).text_color(INK).font(body(17.0)).desired_width(f32::INFINITY).char_limit(max);
    let r = ui.add(edit);
    let y = r.rect.bottom() + 1.0;
    let w = if r.has_focus() { 1.8 } else { 1.0 };
    ui.painter().line_segment([pos2(r.rect.left(), y), pos2(r.rect.right(), y)], Stroke::new(w, if r.has_focus() { WAX } else { RULE }));
    ui.add_space(2.0);
    r
}

pub fn write_lines(ui: &mut Ui, value: &mut String, hint: &str, rows: usize, max: usize) -> Response {
    let under = ui.painter().add(Shape::Noop);
    let edit = egui::TextEdit::multiline(value).hint_text(hint.to_owned()).frame(egui::Frame::NONE).text_color(INK).font(body(16.0)).desired_rows(rows).desired_width(f32::INFINITY).char_limit(max);
    let r = ui.add(edit);
    ui.painter().set(under, Shape::rect_stroke(r.rect.expand(3.0), 3, Stroke::new(1.0, RULE), StrokeKind::Outside));
    ui.add_space(4.0);
    r
}

/// Zahl mit −/+.
pub fn stepper(ui: &mut Ui, label: &str, value: &mut i32, range: std::ops::RangeInclusive<i32>) -> bool {
    let before = *value;
    ui.horizontal(|ui| {
        if !label.is_empty() {
            text(ui, label);
        }
        if chip(ui, false, "−").clicked() {
            *value -= 1;
        }
        ui.label(egui::RichText::new(value.to_string()).font(head(19.0)).color(INK));
        if chip(ui, false, "+").clicked() {
            *value += 1;
        }
    });
    *value = (*value).clamp(*range.start(), *range.end());
    *value != before
}

/// Regler in Tinte, 0..1.
pub fn ink_slider(ui: &mut Ui, value: &mut f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(260.0), 22.0), Sense::click_and_drag());
    let inner = r.shrink2(vec2(8.0, 0.0));
    let mut changed = false;
    if let Some(q) = resp.interact_pointer_pos() {
        let v = ((q.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
        changed = v != *value;
        *value = v;
    }
    let y = r.center().y;
    let x = egui::lerp(inner.x_range(), *value);
    let p = ui.painter();
    p.line_segment([pos2(inner.left(), y), pos2(inner.right(), y)], Stroke::new(2.0, RULE));
    p.line_segment([pos2(inner.left(), y), pos2(x, y)], Stroke::new(3.0, INK_SOFT));
    p.circle(pos2(x, y), if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 }, WAX, Stroke::new(1.4, INK));
    changed
}

/// Farbklecks zum Anklicken.
pub fn blot(ui: &mut Ui, color: Color32, on: bool, name: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let p = ui.painter();
    let grow = if resp.hovered() { 1.0 } else { 0.0 };
    p.circle(r.center(), 8.5 + grow, color, Stroke::new(1.0, INK));
    if on {
        p.circle_stroke(r.center(), 11.0, Stroke::new(2.0, WAX));
    }
    design::tip(resp, name)
}

/// Würfelfeld für einen Wert: groß die Zahl, darunter der Name; anklickbar.
pub fn stat(ui: &mut Ui, name: &str, value: &str, tip: &str, width: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    let hot = design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.12);
    let p = ui.painter();
    p.rect(r.shrink(1.0), 7, Color32::from_rgba_unmultiplied(255, 244, 214, (60.0 + 90.0 * hot) as u8), Stroke::new(1.0 + hot, RULE.lerp_to_gamma(WAX, hot)), StrokeKind::Inside);
    p.text(pos2(r.center().x, r.top() + 20.0), Align2::CENTER_CENTER, value, head(23.0 + 2.0 * hot), INK);
    p.text(pos2(r.center().x, r.bottom() - 11.0), Align2::CENTER_CENTER, name, body(12.5), INK_SOFT);
    if tip.is_empty() {
        resp
    } else {
        design::tip(resp, tip)
    }
}
