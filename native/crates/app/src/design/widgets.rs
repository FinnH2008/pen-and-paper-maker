//! Bedienelemente des Design-Systems. Alle bewegen sich weich und achten auf „Weniger Animationen“.
use super::math::{ease_out, step};
use super::{appear, cutout, glide, kit, light, now, soft, sprite, tile, unit, Kit};
use crate::art::Art;
use crate::theme::*;
use egui::{
    pos2, vec2, Align2, Color32, Context, CornerRadius, Id, LayerId, Mesh, Order, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetText,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    Primary,
    Danger,
    Ghost,
}

pub struct Btn<'a> {
    text: &'a str,
    icon: &'a str,
    kind: Kind,
    height: f32,
    wide: bool,
    on: bool,
    enabled: bool,
    tip: &'a str,
}

/// Knopf im Messingrahmen, wahlweise mit Symbol (game-icons-Name).
pub fn btn(text: &str) -> Btn<'_> {
    Btn { text, icon: "", kind: Kind::Plain, height: 38.0, wide: false, on: false, enabled: true, tip: "" }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl<'a> Btn<'a> {
    pub fn icon(mut self, i: &'a str) -> Self {
        self.icon = i;
        self
    }
    /// die eine wichtige Aktion
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    /// ohne Rahmen, bis man ihn berührt
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }
    pub fn small(mut self) -> Self {
        self.height = 30.0;
        self
    }
    pub fn big(mut self) -> Self {
        self.height = 52.0;
        self
    }
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    pub fn tip(mut self, t: &'a str) -> Self {
        self.tip = t;
        self
    }

    pub fn show(self, ui: &mut Ui, art: &mut Art) -> Response {
        let h = self.height;
        let size = if h < 34.0 { 14.5 } else if h > 45.0 { 21.0 } else { 16.0 };
        let font = if h > 45.0 { head(size) } else { bold(size) };
        let galley = (!self.text.is_empty()).then(|| ui.painter().layout_no_wrap(self.text.to_owned(), font, Color32::PLACEHOLDER));
        let isz = if self.icon.is_empty() { 0.0 } else if self.text.is_empty() { h * 0.54 } else { size * 1.18 };
        let tw = galley.as_ref().map_or(0.0, |g| g.size().x);
        let gap = if isz > 0.0 && tw > 0.0 { 7.0 } else { 0.0 };
        let pad = if self.text.is_empty() { 0.0 } else { h * 0.42 };
        let mut w = (isz + gap + tw + pad * 2.0).max(h);
        if self.wide {
            w = w.max(ui.available_width());
        }
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, if self.text.is_empty() { self.tip } else { self.text }));
        let ctx = ui.ctx().clone();
        let kit = kit(&ctx);
        let hot = soft(&ctx, resp.id.with("heiß"), resp.hovered() && self.enabled, 0.14);
        let down = soft(&ctx, resp.id.with("druck"), resp.is_pointer_button_down_on() && self.enabled, 0.06);
        let on = soft(&ctx, resp.id.with("an"), self.on, 0.18);
        let alpha = if self.enabled { 1.0 } else { 0.42 };
        // ruhende Geisterknöpfe haben keinen Rahmen
        let body = if self.kind == Kind::Ghost { hot.max(on) } else { 1.0 };
        let r = rect.translate(vec2(0.0, down * 1.5)).shrink(down * 1.2);
        let c = r.center();
        let p = ui.painter();
        let (top, bottom, glow) = match self.kind {
            Kind::Primary => (rgb(0xf2, 0xc6, 0x6e).lerp_to_gamma(rgb(0xff, 0xe2, 0xa0), hot), rgb(0x9a, 0x62, 0x20).lerp_to_gamma(rgb(0xc4, 0x86, 0x32), hot), rgb(255, 175, 70)),
            Kind::Danger => (rgb(0x9a, 0x30, 0x20).lerp_to_gamma(rgb(0xc8, 0x46, 0x30), hot), rgb(0x4e, 0x12, 0x0c).lerp_to_gamma(rgb(0x78, 0x1e, 0x14), hot), rgb(255, 80, 50)),
            _ => (rgb(0x25, 0x35, 0x35).lerp_to_gamma(rgb(0x35, 0x55, 0x54), hot), rgb(0x0f, 0x17, 0x18).lerp_to_gamma(rgb(0x18, 0x2b, 0x2c), hot), rgb(90, 190, 180)),
        };
        let (top, bottom) = (top.lerp_to_gamma(rgb(0xa0, 0x6c, 0x26), on), bottom.lerp_to_gamma(rgb(0x3c, 0x24, 0x0c), on));
        let glow = glow.lerp_to_gamma(rgb(255, 170, 70), on);
        if body > 0.003 {
            let fade = body * alpha;
            kit.shine(p, c, r.size() * vec2(0.62, 0.95) + Vec2::splat(6.0), glow, fade * (hot * 0.5 + on * 0.16 + if self.kind == Kind::Primary { 0.1 } else { 0.0 }));
            p.add(Shape::rect_filled(r.translate(vec2(0.0, 2.5)), 2, Color32::from_black_alpha((95.0 * fade) as u8)));
            let fill = r.shrink(1.5);
            p.add(gradient(fill, top.gamma_multiply(fade), bottom.gamma_multiply(fade)));
            // Glanzkante und wandernder Lichtstreif
            p.add(gradient(Rect::from_min_max(fill.min, pos2(fill.right(), fill.top() + h * 0.45)), light(Color32::WHITE, 0.10 * fade), Color32::TRANSPARENT));
            if hot > 0.0 && hot < 1.0 && resp.hovered() {
                let x = egui::lerp(fill.left() - h..=fill.right() + h, ease_out(hot));
                let s = h * 0.45;
                let mut m = Mesh::default();
                for (dx, k) in [(-s, 0.0), (0.0, 0.34), (s, 0.0)] {
                    m.colored_vertex(pos2(x + dx + h * 0.3, fill.top()), light(Color32::WHITE, k));
                    m.colored_vertex(pos2(x + dx - h * 0.3, fill.bottom()), light(Color32::WHITE, k));
                }
                for i in [0, 2] {
                    m.add_triangle(i, i + 1, i + 2);
                    m.add_triangle(i + 1, i + 2, i + 3);
                }
                p.with_clip_rect(fill.intersect(ui.clip_rect())).add(Shape::mesh(m));
            }
            let metal = rgb(196, 186, 172).lerp_to_gamma(Color32::WHITE, hot.max(on).max(if self.kind == Kind::Primary { 0.7 } else { 0.0 }));
            p.add(kit.button.shape(r, h * 0.36, metal.gamma_multiply(fade)));
            if hot + on > 0.0 {
                p.add(kit.button.shape(r, h * 0.36, light(rgb(255, 205, 130), (hot * 0.45 + on * 0.25) * fade)));
            }
        }
        if resp.has_focus() {
            p.rect_stroke(rect.expand(1.0), CornerRadius::same(2), Stroke::new(1.5, BRASS_HI), StrokeKind::Outside);
        }
        let fg = match self.kind {
            Kind::Primary if on < 0.5 => rgb(0x20, 0x11, 0x04),
            Kind::Danger => rgb(0xff, 0xe7, 0xdf),
            Kind::Ghost => INK_2.lerp_to_gamma(BRASS_HI, hot.max(on)),
            _ => INK.lerp_to_gamma(BRASS_HI, on).lerp_to_gamma(Color32::WHITE, hot * 0.6),
        }
        .gamma_multiply(alpha);
        let mut x = c.x - (isz + gap + tw) / 2.0;
        if isz > 0.0 {
            let grow = isz * (1.0 + 0.13 * hot);
            let ic = Rect::from_center_size(pos2(x + isz / 2.0, c.y), Vec2::splat(grow));
            if self.kind != Kind::Primary {
                art.paint(p, self.icon, ic.translate(vec2(0.0, 1.5)), Color32::from_black_alpha((150.0 * alpha) as u8));
            }
            art.paint(p, self.icon, ic, fg);
            x += isz + gap;
        }
        if let Some(g) = galley {
            let at = pos2(x, c.y - g.size().y / 2.0);
            if self.kind != Kind::Primary {
                p.galley_with_override_text_color(at + vec2(0.0, 1.0), g.clone(), Color32::from_black_alpha((190.0 * alpha) as u8));
            }
            p.galley(at, g, fg);
        }
        if resp.clicked() {
            let spark = if self.kind == Kind::Danger { rgb(255, 90, 50) } else { rgb(255, 180, 80) };
            let at = resp.interact_pointer_pos().unwrap_or(c);
            kit.sparks(&ctx, at, if self.kind == Kind::Primary { 26 } else { 7 }, if self.kind == Kind::Primary { 260.0 } else { 130.0 }, spark);
        }
        tip(resp, self.tip)
    }
}

/// Hinweis beim Überfahren (leer = keiner).
pub fn tip(resp: Response, text: &str) -> Response {
    if text.is_empty() {
        return resp;
    }
    resp.on_hover_ui(|ui| {
        ui.label(egui::RichText::new(text).font(body(14.5)).color(PARCH));
    })
}

/// Senkrechter Verlauf als Fläche.
pub fn gradient(r: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut m = Mesh::default();
    for (q, c) in [(r.left_top(), top), (r.right_top(), top), (r.right_bottom(), bottom), (r.left_bottom(), bottom)] {
        m.colored_vertex(q, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// Waagerechter Verlauf als Fläche.
pub fn gradient_h(r: Rect, left: Color32, right: Color32) -> Shape {
    let mut m = Mesh::default();
    for (q, c) in [(r.left_top(), left), (r.right_top(), right), (r.right_bottom(), right), (r.left_bottom(), left)] {
        m.colored_vertex(q, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// Nach innen auslaufender Schatten.
pub fn inner_shadow(r: Rect, width: f32, color: Color32) -> Shape {
    let w = width.min(r.width() / 2.0).min(r.height() / 2.0);
    let i = r.shrink(w);
    let mut m = Mesh::default();
    for q in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()] {
        m.colored_vertex(q, color);
    }
    for q in [i.left_top(), i.right_top(), i.right_bottom(), i.left_bottom()] {
        m.colored_vertex(q, Color32::TRANSPARENT);
    }
    for k in 0..4u32 {
        let n = (k + 1) % 4;
        m.add_triangle(k, n, n + 4);
        m.add_triangle(k, n + 4, k + 4);
    }
    Shape::mesh(m)
}

/// Pergamentblatt im Messingrahmen; `corner` = Eckgröße.
pub fn parchment(kit: &Kit, r: Rect, corner: f32) -> Shape {
    let inner = r.shrink(corner * 0.1);
    Shape::Vec(vec![
        tile(&kit.parchment, inner, inner.min, 420.0, rgb(236, 226, 206)),
        inner_shadow(inner, corner * 0.9, Color32::from_rgba_unmultiplied(70, 38, 10, 130)),
        kit.window.shape(r, corner, Color32::WHITE),
    ])
}

/// Dunkle Tafel im Messingrahmen.
pub fn panel(kit: &Kit, r: Rect, corner: f32) -> Shape {
    let inner = r.shrink(corner * 0.1);
    Shape::Vec(vec![
        egui::epaint::Shadow { offset: [0, 10], blur: 30, spread: 2, color: Color32::from_black_alpha(170) }.as_shape(r, CornerRadius::same(2)).into(),
        Shape::rect_filled(inner, 0, PANEL),
        tile(&kit.leather, inner, inner.min, 460.0, Color32::WHITE),
        gradient(inner, light(rgb(120, 160, 150), 0.10), Color32::from_black_alpha(90)),
        inner_shadow(inner, corner * 0.8, Color32::from_black_alpha(150)),
        kit.window.shape(r, corner, Color32::WHITE),
    ])
}

/// Inhalt in einer gerahmten Tafel; `margin` = Innenabstand, daraus ergibt sich die Größe der Ecken.
pub fn frame<R>(ui: &mut Ui, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let out = egui::Frame::new().inner_margin(margin).show(ui, add);
    let corner = (f32::from(margin) * 2.6).clamp(26.0, 74.0);
    let kit = kit(ui.ctx());
    ui.painter().set(under, panel(&kit, out.response.rect, corner));
    out.inner
}

/// Fenster in der Mitte, das den Rest abdunkelt und aufspringt. `banner` hängt als Stoffbahn am oberen Rand.
/// Liefert false, sobald es zu schließen ist (Klick daneben, Esc oder `ui.close()`).
pub fn window(ctx: &Context, id: &str, width: f32, banner: &str, add: impl FnOnce(&mut Ui)) -> bool {
    let id = Id::unique(id);
    let t = appear(ctx, id, 0.26);
    let k = step(0.0, 0.7, t);
    let modal = egui::Modal::new(id).frame(egui::Frame::NONE).backdrop_color(Color32::TRANSPARENT).show(ctx, |ui| {
        ui.painter().with_clip_rect(Rect::EVERYTHING).rect_filled(ctx.content_rect().expand(600.0), 0, Color32::from_black_alpha((175.0 * k) as u8));
        ui.multiply_opacity(k);
        let under = ui.painter().add(Shape::Noop);
        let cloth = if banner.is_empty() { 0.0 } else { 58.0 };
        let out = egui::Frame::new().inner_margin(egui::Margin { left: 26, right: 26, top: 22 + (cloth * 0.72) as i8, bottom: 24 }).show(ui, |ui| {
            ui.set_width(width);
            add(ui);
        });
        let kit = kit(ctx);
        let r = out.response.rect;
        ui.painter().set(under, panel(&kit, Rect::from_min_max(r.min + vec2(0.0, cloth * 0.32), r.max), 66.0));
        if !banner.is_empty() {
            cloth_title(ui, &kit, pos2(r.center().x, r.top() + cloth / 2.0), cloth, banner);
        }
        r
    });
    super::fx::pop(ctx, modal.response.layer_id, modal.inner.center(), t);
    !modal.should_close()
}

/// Überschrift auf der Stoffbahn an der Messingstange, mittig um `c`.
pub fn cloth_title(ui: &Ui, kit: &Kit, c: Pos2, h: f32, text: &str) {
    let p = ui.painter().with_clip_rect(Rect::EVERYTHING);
    let g = p.layout_no_wrap(text.to_owned(), head(h * 0.44), rgb(0xff, 0xe9, 0xb8));
    if let Some(tex) = &kit.pictures.banner {
        let s = h / tex.resolution_vec2().y;
        // Enden unverzerrt, dazwischen nur Stoff
        let end = 130.0;
        let w = (g.size().x + 60.0).max(end * 2.0 * s + 60.0);
        let r = Rect::from_center_size(c, vec2(w + end * s, h));
        kit.shade(&p, c + vec2(0.0, h * 0.25), r.size() * vec2(0.55, 0.7), 0.6);
        let u = end / tex.resolution_vec2().x;
        let (x1, x2) = (r.left() + end * s, r.right() - end * s);
        for (a, b, ua, ub) in [(r.left(), x1, 0.0, u), (x1, x2, u, 1.0 - u), (x2, r.right(), 1.0 - u, 1.0)] {
            cutout(&p, tex, Rect::from_x_y_ranges(a..=b, r.y_range()), Rect::from_min_max(pos2(ua, 0.0), pos2(ub, 1.0)), Color32::WHITE);
        }
    } else {
        let r = Rect::from_center_size(c + vec2(0.0, h * 0.06), g.size() + vec2(56.0, 18.0));
        kit.shade(&p, r.center(), r.size() * vec2(0.55, 0.8), 0.6);
        p.add(gradient(r.shrink(3.0), rgb(0x1f, 0x4a, 0x4a), rgb(0x0f, 0x29, 0x2b)));
        p.add(kit.button.shape(r, 16.0, Color32::WHITE));
    }
    let at = c + vec2(-g.size().x / 2.0, h * 0.09 - g.size().y / 2.0);
    p.galley_with_override_text_color(at + vec2(0.0, 1.5), g.clone(), Color32::from_black_alpha(200));
    p.galley(at, g, INK);
}

/// Kleine Messing-Überschrift über einem Feld.
pub fn label(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_uppercase()).font(bold(12.5)).color(BRASS).extra_letter_spacing(0.8));
}

pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(13.5)).color(INK_2)).wrap());
}

/// Abschnittsüberschrift mit auslaufender Linie.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(3.0);
    let r = ui.label(egui::RichText::new(text).font(head(20.0)).color(BRASS_HI)).rect;
    let y = r.center().y + 2.0;
    let (a, b) = (r.right() + 10.0, ui.max_rect().right());
    if b > a + 12.0 {
        let p = ui.painter();
        p.add(gradient_h(Rect::from_min_max(pos2(a, y - 0.75), pos2(b, y + 0.75)), BRASS.gamma_multiply(0.8), Color32::TRANSPARENT));
        diamond(p, pos2(a, y), 3.5, BRASS_HI);
    }
}

pub fn diamond(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    p.add(Shape::convex_polygon(vec![c - vec2(0.0, r), c + vec2(r, 0.0), c + vec2(0.0, r), c - vec2(r, 0.0)], color, Stroke::NONE));
}

/// Verzierter Trenner über die verfügbare Breite.
pub fn divider(ui: &mut Ui) {
    let w = ui.available_width();
    let kit = kit(ui.ctx());
    if let Some(tex) = &kit.pictures.divider {
        let s = tex.resolution_vec2();
        let show = w.min(340.0);
        let h = show * s.y / s.x;
        let (r, _) = ui.allocate_exact_size(vec2(w, h.max(12.0)), Sense::hover());
        cutout(ui.painter(), tex, Rect::from_center_size(r.center(), vec2(show, h)), unit(), Color32::WHITE);
    } else {
        let (r, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
        let y = r.center().y;
        let mid = r.center().x;
        ui.painter().add(gradient_h(Rect::from_min_max(pos2(r.left(), y - 0.7), pos2(mid, y + 0.7)), Color32::TRANSPARENT, BRASS));
        ui.painter().add(gradient_h(Rect::from_min_max(pos2(mid, y - 0.7), pos2(r.right(), y + 0.7)), BRASS, Color32::TRANSPARENT));
        diamond(ui.painter(), r.center(), 4.0, BRASS_HI);
    }
}

/// Einzeiliges Eingabefeld; mit [`field`] anzeigen.
pub fn input<'a>(text: &'a mut String, hint: &str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text).hint_text(hint.to_owned()).margin(egui::Margin::symmetric(11, 8)).desired_width(f32::INFINITY)
}

/// Zeigt ein Textfeld mit Messingwinkeln; beim Schreiben läuft eine Lichtlinie auf.
pub fn field(ui: &mut Ui, edit: egui::TextEdit) -> Response {
    let r = ui.add(edit);
    let ctx = ui.ctx().clone();
    let on = soft(&ctx, r.id.with("schreibt"), r.has_focus(), 0.2);
    let hot = soft(&ctx, r.id.with("heiß"), r.hovered(), 0.15);
    let p = ui.painter();
    let q = r.rect;
    p.add(gradient(Rect::from_min_max(q.min, pos2(q.right(), q.top() + 7.0)), Color32::from_black_alpha(120), Color32::TRANSPARENT));
    let line = LINE_2.lerp_to_gamma(BRASS, hot * 0.6).lerp_to_gamma(BRASS_HI, on);
    corners(p, q, 7.0, Stroke::new(1.6, line));
    if on > 0.0 {
        let half = q.width() / 2.0 * ease_out(on);
        let c = q.center().x;
        for (a, b) in [(c - half, c), (c + half, c)] {
            let l = Rect::from_min_max(pos2(a.min(b), q.bottom() - 2.0), pos2(a.max(b), q.bottom()));
            p.add(if a < b { gradient_h(l, Color32::TRANSPARENT, BRASS_HI.gamma_multiply(on)) } else { gradient_h(l, BRASS_HI.gamma_multiply(on), Color32::TRANSPARENT) });
        }
        kit(&ctx).shine(p, pos2(c, q.bottom()), vec2(half, 16.0), rgb(255, 180, 80), 0.35 * on);
    }
    r
}

/// Winkel in den vier Ecken.
pub fn corners(p: &egui::Painter, r: Rect, l: f32, s: Stroke) {
    for (c, dx, dy) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.right_bottom(), -1.0, -1.0), (r.left_bottom(), 1.0, -1.0)] {
        p.add(Shape::line(vec![c + vec2(l * dx, 0.0), c, c + vec2(0.0, l * dy)], s));
    }
}

/// Auswahlliste; `add` füllt das Aufklappfeld.
pub fn combo(ui: &mut Ui, id: &str, width: f32, selected: &str, add: impl FnOnce(&mut Ui)) -> Response {
    let r = egui::ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(egui::RichText::new(selected).font(body(15.5)))
        .icon(|ui, rect, _, open| {
            let c = rect.center();
            let s = if open { -1.0 } else { 1.0 };
            ui.painter().add(Shape::convex_polygon(vec![c + vec2(-5.0, -3.0 * s), c + vec2(5.0, -3.0 * s), c + vec2(0.0, 4.0 * s)], BRASS_HI, Stroke::NONE));
        })
        .show_ui(ui, add)
        .response;
    let hot = soft(ui.ctx(), r.id.with("heiß"), r.hovered(), 0.15);
    let p = ui.painter();
    p.add(gradient(Rect::from_min_max(r.rect.min, r.rect.center_bottom() + vec2(r.rect.width() / 2.0, -r.rect.height() * 0.5)), light(Color32::WHITE, 0.05), Color32::TRANSPARENT));
    corners(p, r.rect, 7.0, Stroke::new(1.6, LINE_2.lerp_to_gamma(BRASS_HI, 0.35 + 0.65 * hot)));
    r
}

/// Umschalter aus mehreren Möglichkeiten; die Markierung gleitet. true, wenn geändert.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let gs: Vec<_> = items.iter().map(|i| ui.painter().layout_no_wrap(i.1.to_owned(), bold(14.0), Color32::PLACEHOLDER)).collect();
    let need: f32 = gs.iter().map(|g| g.size().x + 20.0).sum();
    let (rect, group) = ui.allocate_exact_size(vec2(need + 4.0, 30.0), Sense::hover());
    let mut changed = false;
    let mut cells = Vec::new();
    let mut x = rect.left() + 2.0;
    for (i, g) in gs.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(g.size().x + 20.0, 26.0));
        x = r.right();
        let resp = ui.interact(r, group.id.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *value == items[i].0, items[i].1));
        if resp.clicked() && *value != items[i].0 {
            *value = items[i].0;
            changed = true;
        }
        cells.push((r, resp.hovered()));
    }
    let p = ui.painter();
    p.rect(rect, 2, FIELD, Stroke::new(1.0, LINE), StrokeKind::Inside);
    if let Some(i) = items.iter().position(|i| i.0 == *value) {
        let ctx = ui.ctx();
        let l = glide(ctx, group.id.with("l"), cells[i].0.left(), 0.16);
        let r = glide(ctx, group.id.with("r"), cells[i].0.right(), 0.16);
        let m = Rect::from_x_y_ranges(l..=r, cells[i].0.y_range());
        p.add(gradient(m, rgb(0x96, 0x68, 0x28), rgb(0x46, 0x2c, 0x10)));
        p.rect_stroke(m, 1, Stroke::new(1.0, BRASS), StrokeKind::Inside);
    }
    for ((r, hot), (g, i)) in cells.iter().zip(gs.iter().zip(items)) {
        let color = if i.0 == *value { rgb(0xff, 0xe6, 0xb0) } else if *hot { INK } else { INK_2 };
        p.galley(r.center() - g.size() / 2.0, g.clone(), color);
    }
    corners(p, rect, 6.0, Stroke::new(1.5, LINE_2));
    changed
}

/// Lederreiter; der gewählte leuchtet, der Edelstein darunter gleitet mit. `items`: Wert, Name, Symbol, Zähler.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, art: &mut Art, value: &mut T, items: &[(T, &str, &str, usize)]) -> bool {
    let gap = 3.0;
    let n = items.len().max(1) as f32;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).floor();
    let kit = kit(ui.ctx());
    // Schmale Reiter: Symbol über dem Namen
    let stacked = w < 92.0;
    // Höhe aus dem Bild, damit der Bogen nicht verzerrt
    let h = if stacked { 46.0 } else { kit.pictures.tab.as_ref().map_or(38.0, |t| (w * t.resolution_vec2().y / t.resolution_vec2().x).clamp(30.0, 46.0)) + 3.0 };
    let (rect, group) = ui.allocate_exact_size(vec2(ui.available_width(), h + 10.0), Sense::hover());
    let mut changed = false;
    let mut mark = rect.left();
    for (i, (v, name, icon, count)) in items.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(i as f32 * (w + gap), 2.0), vec2(w, h));
        let resp = ui.interact(r, group.id.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, *v == *value, *name));
        if resp.clicked() && *v != *value {
            *value = *v;
            changed = true;
            kit.sparks(ui.ctx(), r.center_bottom(), 14, 170.0, rgb(255, 180, 80));
        }
        let on = soft(ui.ctx(), resp.id.with("an"), *v == *value, 0.2);
        let hot = soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.14);
        let r = r.translate(vec2(0.0, 2.0 - 2.0 * hot.max(on)));
        let p = ui.painter();
        let tint = rgb(118, 116, 114).lerp_to_gamma(rgb(200, 192, 182), hot).lerp_to_gamma(Color32::WHITE, on);
        kit.shine(p, r.center(), r.size() * vec2(0.65, 1.1), rgb(255, 160, 60), 0.42 * on + 0.12 * hot);
        match &kit.pictures.tab {
            Some(tex) => {
                cutout(p, tex, r, unit(), tint);
                cutout(p, tex, r, unit(), light(rgb(255, 150, 60), 0.5 * on + 0.12 * hot));
            }
            None => {
                p.add(gradient(r.shrink(1.5), rgb(0x2a, 0x1e, 0x16).lerp_to_gamma(rgb(0x86, 0x5a, 0x24), on), rgb(0x14, 0x0f, 0x0b).lerp_to_gamma(rgb(0x3a, 0x22, 0x0e), on)));
                p.add(kit.button.shape(r, 13.0, tint));
            }
        }
        let g = p.layout_no_wrap((*name).to_owned(), bold(if stacked { 11.5 } else { 15.5 }), Color32::PLACEHOLDER);
        let fg = INK_2.lerp_to_gamma(rgb(0xff, 0xe9, 0xbc), on.max(hot * 0.7));
        let c = r.center() + vec2(0.0, 2.5);
        let (icon_at, at) = if stacked {
            (pos2(c.x, c.y - 9.0), pos2(c.x - g.size().x / 2.0, c.y + 3.0))
        } else {
            let x = c.x - (g.size().x + 23.0) / 2.0;
            (pos2(x + 8.5, c.y), pos2(x + 23.0, c.y - g.size().y / 2.0))
        };
        let icon_rect = Rect::from_center_size(icon_at, Vec2::splat(17.0 + 2.0 * on));
        art.paint(p, icon, icon_rect.translate(vec2(0.0, 1.5)), Color32::from_black_alpha(190));
        art.paint(p, icon, icon_rect, fg);
        p.galley_with_override_text_color(at + vec2(0.0, 1.5), g.clone(), Color32::from_black_alpha(210));
        p.galley(at, g, fg);
        if *count > 0 {
            badge(p, r.right_top() + vec2(-11.0, 9.0), *count);
        }
        if *v == *value {
            mark = r.center().x;
        }
    }
    // Reihen ohne den gewählten Reiter bekommen keine Zierlinie
    if !items.iter().any(|i| i.0 == *value) {
        return changed;
    }
    let y = rect.bottom() - 4.0;
    let p = ui.painter();
    let m = glide(ui.ctx(), group.id.with("stein"), mark - rect.left(), 0.22) + rect.left();
    p.add(gradient_h(Rect::from_min_max(pos2(rect.left(), y - 1.0), pos2(m, y + 1.0)), BRASS.gamma_multiply(0.15), BRASS_HI));
    p.add(gradient_h(Rect::from_min_max(pos2(m, y - 1.0), pos2(rect.right(), y + 1.0)), BRASS_HI, BRASS.gamma_multiply(0.15)));
    kit.shine(p, pos2(m, y), vec2(34.0, 13.0), rgb(255, 120, 50), 0.8);
    diamond(p, pos2(m, y), 6.0, BRASS_HI);
    diamond(p, pos2(m, y), 4.0, rgb(0xc2, 0x2b, 0x1c));
    diamond(p, pos2(m - 0.8, y - 1.0), 1.6, rgb(0xff, 0xb0, 0x90));
    changed
}

/// Kleiner roter Zähler.
pub fn badge(p: &egui::Painter, c: Pos2, n: usize) {
    let g = p.layout_no_wrap(if n > 99 { "99".into() } else { n.to_string() }, bold(12.0), Color32::WHITE);
    p.circle(c, 9.0, rgb(0xb0, 0x2a, 0x1c), Stroke::new(1.5, BRASS_HI));
    p.galley(c - g.size() / 2.0, g, Color32::WHITE);
}

/// Farbsteine zum Wählen; true, wenn geändert.
pub fn swatches(ui: &mut Ui, color: &mut String, colors: &[&str]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for c in colors {
            let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::RadioButton, true, *c));
            let on = soft(ui.ctx(), resp.id.with("an"), color == c, 0.16);
            let hot = soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.12);
            gem(ui, rect.center(), 10.0 + 1.5 * hot + 1.5 * on, hex(c), on);
            if resp.clicked() {
                *color = (*c).to_owned();
                changed = true;
                kit(ui.ctx()).sparks(ui.ctx(), rect.center(), 12, 150.0, hex(c));
            }
        }
    });
    changed
}

/// Geschliffener Stein in Messingfassung.
pub fn gem(ui: &Ui, c: Pos2, r: f32, color: Color32, on: f32) {
    let p = ui.painter();
    kit(ui.ctx()).shine(p, c, Vec2::splat(r * 2.4), color, 0.6 * on);
    p.circle_filled(c, r + 2.5, rgb(0x14, 0x10, 0x0b));
    p.circle_stroke(c, r + 1.2, Stroke::new(1.6, LINE_2.lerp_to_gamma(BRASS_HI, 0.35 + 0.65 * on)));
    p.circle_filled(c, r, color.lerp_to_gamma(Color32::BLACK, 0.42));
    let mut m = Mesh::default();
    m.colored_vertex(c + vec2(r * 0.25, r * 0.4), color.lerp_to_gamma(Color32::WHITE, 0.28));
    for i in 0..=8u32 {
        let a = (i as f32 + 0.5) * std::f32::consts::TAU / 8.0;
        let dark = if i % 2 == 0 { 0.1 } else { 0.3 };
        m.colored_vertex(c + Vec2::angled(a) * r * 0.92, color.lerp_to_gamma(Color32::BLACK, dark));
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
    p.add(Shape::mesh(m));
    p.circle_filled(c - vec2(r * 0.34, r * 0.38), r * 0.2, Color32::from_white_alpha(190));
}

/// Kippschalter mit Beschriftung.
pub fn toggle(ui: &mut Ui, value: &mut bool, text: impl Into<WidgetText>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, mut resp) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
        let label = ui.add(egui::Label::new(text).sense(Sense::click()));
        if resp.clicked() || label.clicked() {
            *value = !*value;
            changed = true;
            resp.mark_changed();
        }
        let on = soft(ui.ctx(), resp.id.with("an"), *value, 0.16);
        let p = ui.painter();
        let rail = rect.shrink2(vec2(0.0, 3.0));
        p.rect(rail, 8, FIELD.lerp_to_gamma(rgb(0x80, 0x52, 0x18), on), Stroke::new(1.2, LINE_2.lerp_to_gamma(BRASS, on)), StrokeKind::Inside);
        let c = pos2(egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, on), rect.center().y);
        gem(ui, c, 7.5, rgb(0x5c, 0x5a, 0x55).lerp_to_gamma(rgb(0xff, 0xa8, 0x38), on), on);
    });
    changed
}

/// Schieberegler für ganze Zahlen.
pub fn slider(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>, text: &str) -> bool {
    let (min, max) = (*range.start(), *range.end());
    let before = *value;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(text).color(INK_2));
        let (rect, resp) = ui.allocate_exact_size(vec2((ui.available_width() - 40.0).max(60.0), 24.0), Sense::click_and_drag());
        let inner = rect.shrink2(vec2(9.0, 0.0));
        if let Some(q) = resp.interact_pointer_pos() {
            let f = ((q.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
            *value = min + (f * (max - min) as f32).round() as u32;
        }
        let f = glide(ui.ctx(), resp.id.with("wert"), (*value - min) as f32 / (max - min).max(1) as f32, 0.08);
        let x = egui::lerp(inner.x_range(), f);
        let y = rect.center().y;
        let p = ui.painter();
        p.rect(Rect::from_x_y_ranges(rect.x_range(), y - 4.0..=y + 4.0), 4, FIELD, Stroke::new(1.0, LINE_2), StrokeKind::Inside);
        p.add(gradient_h(Rect::from_min_max(pos2(rect.left() + 2.0, y - 2.0), pos2(x, y + 2.0)), rgb(0x5a, 0x36, 0x12), rgb(0xf0, 0xa8, 0x40)));
        let hot = soft(ui.ctx(), resp.id.with("heiß"), resp.hovered() || resp.dragged(), 0.12);
        gem(ui, pos2(x, y), 7.0 + hot, rgb(0xff, 0xa8, 0x38), 0.3 + 0.7 * hot);
        ui.label(egui::RichText::new(value.to_string()).font(bold(16.0)).color(BRASS_HI));
    });
    *value != before
}

/// Lebensbalken: gleitet, und Verlorenes glüht kurz nach.
pub fn bar(ui: &Ui, id: Id, r: Rect, part: f32, text: &str) {
    let part = part.clamp(0.0, 1.0);
    let ctx = ui.ctx();
    let now_at = glide(ctx, id.with("jetzt"), part, 0.18);
    let trail = glide(ctx, id.with("spur"), part, 0.7).max(now_at);
    let p = ui.painter();
    let inner = r.shrink(2.0);
    p.rect_filled(r, 2, rgb(0x08, 0x0a, 0x0a));
    let to = |f: f32| Rect::from_min_size(inner.min, vec2(inner.width() * f, inner.height()));
    p.rect_filled(to(trail), 0, rgb(0xff, 0xd0, 0x80));
    let (a, b) = if part > 0.6 { (rgb(0x7e, 0xc4, 0x62), rgb(0x23, 0x55, 0x26)) } else if part > 0.3 { (rgb(0xf0, 0xb4, 0x4a), rgb(0x7c, 0x44, 0x10)) } else { (rgb(0xf0, 0x5c, 0x40), rgb(0x68, 0x12, 0x0c)) };
    p.add(gradient(to(now_at), a, b));
    let gloss = to(now_at);
    p.add(gradient(Rect::from_min_max(gloss.min + vec2(0.0, 1.0), pos2(gloss.right(), gloss.top() + inner.height() * 0.42)), light(Color32::WHITE, 0.28), light(Color32::WHITE, 0.04)));
    p.rect_stroke(r, 2, Stroke::new(1.2, LINE_2.lerp_to_gamma(BRASS, 0.5)), StrokeKind::Inside);
    if !text.is_empty() {
        let size = (r.height() * 0.68).clamp(10.0, 15.0);
        for (d, c) in [(vec2(0.0, 1.0), Color32::from_black_alpha(220)), (Vec2::ZERO, Color32::WHITE)] {
            p.text(r.center() + d, Align2::CENTER_CENTER, text, bold(size), c);
        }
    }
}

/// Karte in einer Liste, hebt sich beim Überfahren. `accent` färbt die linke Kante.
pub fn card<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, accent: Color32, selected: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with(("karte", egui::IdSalt::new(id)));
    let under = ui.painter().add(Shape::Noop);
    let out = egui::Frame::new().inner_margin(egui::Margin { left: 13, right: 10, top: 9, bottom: 9 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let r = out.response.rect;
    let hot = soft(ui.ctx(), id, ui.rect_contains_pointer(r), 0.16);
    let kit = kit(ui.ctx());
    let on = if selected { 1.0 } else { 0.0 };
    let mut s = vec![
        Shape::rect_filled(r.translate(vec2(0.0, 2.0)), 2, Color32::from_black_alpha(110)),
        gradient(r, rgb(0x20, 0x29, 0x28).lerp_to_gamma(rgb(0x38, 0x2c, 0x17), on), rgb(0x11, 0x17, 0x17).lerp_to_gamma(rgb(0x1e, 0x17, 0x0d), on)),
        gradient_h(Rect::from_min_size(r.min, vec2(r.width() * 0.6, r.height())), light(accent, 0.10 + 0.14 * hot), Color32::TRANSPARENT),
        kit.button.shape(r, 11.0, Color32::WHITE.gamma_multiply(0.5 + 0.5 * hot.max(on))),
    ];
    let e = Rect::from_min_max(r.min + vec2(4.0, 10.0), pos2(r.left() + 7.0, r.bottom() - 10.0));
    s.push(Shape::rect_filled(e, 1, accent));
    ui.painter().set(under, Shape::Vec(s));
    out.inner
}

/// Inhalt, der beim Erscheinen hereingleitet (z. B. beim Reiterwechsel: `key` = Reiter).
pub fn slide_in<R>(ui: &mut Ui, key: impl std::hash::Hash + std::fmt::Debug, from: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = ease_out(appear(ui.ctx(), ui.scope_id().with(("gleitet", egui::IdSalt::new(key))), 0.24));
    if t >= 1.0 {
        return add(ui);
    }
    let r = ui.available_rect_before_wrap().translate(from * (1.0 - t));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
    child.multiply_opacity(t);
    let out = add(&mut child);
    ui.advance_cursor_after_rect(child.min_rect().translate(-from * (1.0 - t)));
    out
}

/// Kurzmeldungen am unteren Rand: Text, Fehler?, Alter und Restzeit in Sekunden.
pub fn toasts(ctx: &Context, art: &mut Art, list: &[(&str, bool, f32, f32, bool)]) -> Option<usize> {
    let kit = kit(ctx);
    let area = ctx.content_rect();
    let p0 = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("meldungen")));
    let mut y = area.bottom() - 22.0;
    let mut clicked = None;
    for (n, (text, error, age, left, action)) in list.iter().enumerate().rev() {
        let k = if kit.reduced() { 1.0 } else { ease_out(age / 0.28) * (left / 0.3).clamp(0.0, 1.0) };
        let g = p0.layout((*text).to_owned(), body(16.5), if *error { rgb(0x76, 0x16, 0x0a) } else { PARCH_INK }, (area.width() - 240.0).clamp(200.0, 520.0));
        let extra = if *action { 96.0 } else { 0.0 };
        let size = g.size() + vec2(86.0 + extra, if *action { 34.0 } else { 30.0 });
        let r = Rect::from_min_size(pos2(area.center().x - size.x / 2.0, y - size.y + 26.0 * (1.0 - k)), size);
        // jede Meldung in ihrer eigenen Fläche, damit „Zeigen“ über dem Pergament liegt
        let shown = egui::Area::new(Id::unique(("meldung", n))).order(Order::Tooltip).fixed_pos(r.min).constrain(false).fade_in(false).interactable(*action).show(ctx, |ui| {
            ui.set_clip_rect(area);
            ui.allocate_exact_size(size, Sense::hover());
            let mut p = ui.painter().clone();
            p.set_opacity(k);
            kit.shade(&p, r.center() + vec2(0.0, 8.0), size * 0.6, 0.75);
            p.add(parchment(&kit, r, 24.0));
            let c = pos2(r.left() + 34.0, r.center().y);
            match (&kit.pictures.seal, error) {
                (Some(seal), false) => sprite(&p, seal, c, Vec2::splat(34.0), -0.12, Color32::WHITE),
                _ => art.paint(&p, if *error { "hazard-sign" } else { "check-mark" }, Rect::from_center_size(c, Vec2::splat(26.0)), if *error { rgb(0x9a, 0x20, 0x10) } else { rgb(0x4a, 0x30, 0x10) }),
            }
            p.galley(pos2(r.left() + 60.0, r.center().y - g.size().y / 2.0), g.clone(), PARCH_INK);
            if !*action {
                return false;
            }
            let at = Rect::from_min_size(pos2(r.right() - 104.0, r.center().y - 16.0), vec2(88.0, 32.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
                ui.multiply_opacity(k);
                btn("Zeigen").small().primary().show(ui, art).clicked()
            })
            .inner
        });
        if shown.inner {
            clicked = Some(n);
        }
        y -= (size.y + 8.0) * k;
        if *age < 0.3 || *left < 0.35 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f32((left - 0.3).max(0.02)));
        }
    }
    clicked
}

/// Würfelknopf: zeigt den Körper; beim Berühren dreht er sich einmal und folgt dann dem Zeiger.
pub fn die_button(ui: &mut Ui, sides: u32, size: Vec2, color: Color32, text: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("W{sides}")));
    let ctx = ui.ctx().clone();
    let kit = kit(&ctx);
    let hot = soft(&ctx, resp.id.with("heiß"), resp.hovered(), 0.6);
    let lift = ease_out(hot * 1.6);
    let d = (size.x * 1.24).min((size.y - 14.0) * 1.3);
    let c = pos2(rect.center().x, rect.top() + (size.y - 14.0) / 2.0 - 3.0 * lift);
    let p = ui.painter();
    kit.shade(p, c + vec2(2.0, d * 0.22 + 4.0 * lift), vec2(d * 0.44, d * 0.32), 0.75);
    kit.shine(p, c, Vec2::splat(d * 0.75), color.lerp_to_gamma(BRASS_HI, 0.5), 0.5 * lift);
    let ppp = ctx.pixels_per_point();
    let top = if sides == 100 { 10 } else { i64::from(sides) };
    let shown = if sides == 100 { 10 } else { sides };
    let spinning = (hot > 0.0 && !kit.reduced()).then(|| super::spin::frame(&ctx, &kit, sides, color, super::math::ease_in_out(hot))).flatten();
    let icon = spinning.unwrap_or_else(|| if sides == 100 { kit.percent_icon(&ctx, color, d * ppp) } else { kit.die_icon(&ctx, shown, top, color, d * ppp) });
    // Der Würfel neigt sich dem Zeiger zu
    let look = resp.hover_pos().map_or(Vec2::ZERO, |m| (m - c) / size.y) * hot;
    sprite(p, &icon, c + look * 4.0, Vec2::splat(d), look.x * 0.25, Color32::WHITE);
    let fg = INK_2.lerp_to_gamma(BRASS_HI, lift);
    p.text(pos2(rect.center().x, rect.bottom() - 7.0), Align2::CENTER_CENTER, format!("W{sides}"), bold(13.0), fg);
    if resp.clicked() {
        kit.sparks(&ctx, c, 20, 220.0, color.lerp_to_gamma(BRASS_HI, 0.5));
    }
    tip(resp, text)
}

/// Bild im verzierten Porträtrahmen; `rect` ist das Außenmaß (quadratisch).
pub fn portrait(ui: &Ui, art: &mut Art, image: &str, color: &str, name: &str, rect: Rect) {
    let kit = kit(ui.ctx());
    let p = ui.painter();
    let inner = rect.shrink(rect.width() * 0.125);
    p.add(gradient(inner, hex(color).lerp_to_gamma(Color32::BLACK, 0.45), hex(color).lerp_to_gamma(Color32::BLACK, 0.8)));
    if !art.picture(p, image, inner) {
        art.paint_or_initials(p, image, name, inner.shrink(inner.width() * 0.13), INK);
    }
    p.add(inner_shadow(inner, inner.width() * 0.16, Color32::from_black_alpha(150)));
    match &kit.pictures.portrait {
        Some(tex) => cutout(p, tex, rect, unit(), Color32::WHITE),
        None => {
            p.add(kit.window.shape(rect, rect.width() * 0.36, Color32::WHITE));
        }
    }
}

/// Seitenleiste im gotischen Rahmen: zeichnet Grund und Zier und liefert die freie Fläche innen.
/// Oben bleibt neben dem Giebel Platz (`RAIL_TOP` hoch).
pub fn rail(ui: &Ui, r: Rect) -> Rect {
    let kit = kit(ui.ctx());
    let p = ui.painter();
    p.rect_filled(r, 0, PANEL);
    p.add(tile(&kit.leather, r, r.min, 460.0, Color32::WHITE));
    p.add(gradient(r, light(rgb(120, 160, 150), 0.09), Color32::from_black_alpha(80)));
    let head = Rect::from_min_size(r.min, vec2(r.width(), RAIL_TOP + 4.0));
    p.add(tile(&kit.table, head, r.min, 380.0, rgb(150, 140, 132)));
    p.add(gradient(head, Color32::from_black_alpha(150), Color32::from_black_alpha(20)));
    let Some(tex) = &kit.pictures.rail else {
        p.add(kit.window.shape(r, 48.0, Color32::WHITE));
        return r.shrink2(vec2(12.0, 14.0)).with_min_y(r.top() + RAIL_TOP);
    };
    // Bildstellen in Pixeln, gemessen an rahmen_leiste.png (401 × 1024)
    const S: f32 = 0.5;
    let size = tex.resolution_vec2() / vec2(401.0, 1024.0);
    let whole = tex.resolution_vec2();
    let put = |dst: Rect, x: f32, y: f32, w: f32, h: f32| {
        cutout(p, tex, dst, Rect::from_min_size(pos2(x * size.x / whole.x, y * size.y / whole.y), vec2(w * size.x / whole.x, h * size.y / whole.y)), Color32::WHITE);
    };
    // Lage der Bildzeile y, sodass der Querbalken (118) auf RAIL_TOP liegt; unten schließt Zeile 933 ab
    let top = r.top() + RAIL_TOP - 118.0 * S;
    let low = r.bottom() - 933.0 * S;
    let mid = r.center().x - 401.0 / 2.0 * S;
    let shadow = Rect::from_min_max(pos2(r.left() + 14.0, top + 146.0 * S), pos2(r.right() - 14.0, low + 903.0 * S));
    p.add(inner_shadow(shadow, 16.0, Color32::from_black_alpha(170)));
    // Seitenholme: verdrehte Stäbe in ganzen Stücken
    let (a, b) = (top + 268.0 * S, low + 770.0 * S);
    let n = ((b - a) / (200.0 * S)).round().max(1.0);
    for i in 0..n as i32 {
        let y = egui::lerp(a..=b, i as f32 / n)..=egui::lerp(a..=b, (i + 1) as f32 / n);
        put(Rect::from_x_y_ranges(r.left()..=r.left() + 34.0 * S, y.clone()), 0.0, 274.0, 34.0, 200.0);
        put(Rect::from_x_y_ranges(r.right() - 34.0 * S..=r.right(), y), 367.0, 274.0, 34.0, 200.0);
    }
    // Querbalken, dann Ecken und Giebel darüber
    for (y, src) in [(top, 118.0), (low, 903.0)] {
        for (x1, x2) in [(r.left() + 80.0 * S, mid + 110.0 * S), (mid + 290.0 * S, r.right() - 80.0 * S)] {
            put(Rect::from_min_max(pos2(x1, y + src * S), pos2(x2, y + (src + 30.0) * S)), 88.0, src, 9.0, 30.0);
        }
    }
    let piece = |ox: f32, oy: f32, x: f32, y: f32, w: f32, h: f32| put(Rect::from_min_size(pos2(ox + x * S, oy + y * S), vec2(w, h) * S), x, y, w, h);
    let right = r.right() - 401.0 * S;
    for (ox, x, x2) in [(r.left(), 0.0, 0.0), (right, 313.0, 264.0)] {
        piece(ox, top, if x == 0.0 { 0.0 } else { 370.0 }, 64.0, 31.0, 54.0);
        piece(ox, top, x, 118.0, 88.0, 30.0);
        piece(ox, top, x2, 148.0, 137.0, 120.0);
        piece(ox, low, x2, 770.0, 137.0, 133.0);
        piece(ox, low, x, 903.0, 88.0, 30.0);
    }
    kit.shade(p, pos2(r.center().x, top + 80.0 * S), vec2(80.0, 40.0), 0.6);
    piece(mid, top, 98.0, 0.0, 205.0, 167.0);
    piece(mid, low, 98.0, 885.0, 205.0, 48.0);
    Rect::from_min_max(pos2(r.left() + 19.0, top + 150.0 * S), pos2(r.right() - 19.0, low + 903.0 * S))
}
/// Höhe des Bereichs neben dem Giebel.
pub const RAIL_TOP: f32 = 60.0;

/// Lebendiger Lichtpunkt mit Flackern (Kerze, Laterne, Glut).
pub fn candle(ui: &Ui, kit: &Kit, c: Pos2, r: f32, seed: f32, strength: f32) {
    let t = now(ui.ctx());
    let f = super::fx::flicker(t, seed);
    let p = ui.painter();
    kit.shine(p, c, Vec2::splat(r * (0.9 + 0.1 * f)), rgb(255, 150, 60), strength * 0.5 * f);
    kit.shine(p, c, Vec2::splat(r * 0.24), rgb(255, 215, 140), strength * 0.7 * f);
}
