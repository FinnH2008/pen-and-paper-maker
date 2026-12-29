//! Eigene Bedienelemente: gekerbte Knöpfe, Messingrahmen, Felder.
use crate::art::Art;
use crate::theme::*;
use egui::{pos2, vec2, Color32, CornerRadius, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText, Role};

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
    small: bool,
    wide: bool,
    on: bool,
    enabled: bool,
    tip: &'a str,
}

/// Knopf mit optionalem Symbol (game-icons-Name).
pub fn btn(text: &str) -> Btn<'_> {
    Btn { text, icon: "", kind: Kind::Plain, small: false, wide: false, on: false, enabled: true, tip: "" }
}

impl<'a> Btn<'a> {
    pub fn icon(mut self, i: &'a str) -> Self {
        self.icon = i;
        self
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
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
        let h = if self.small { 30.0 } else { 38.0 };
        let size = if self.small { 14.5 } else { 16.0 };
        let galley = (!self.text.is_empty()).then(|| ui.painter().layout_no_wrap(self.text.to_owned(), bold(size), Color32::PLACEHOLDER));
        let isz = if self.icon.is_empty() { 0.0 } else if self.text.is_empty() { h * 0.56 } else { size * 1.15 };
        let tw = galley.as_ref().map_or(0.0, |g| g.size().x);
        let gap = if isz > 0.0 && tw > 0.0 { 6.0 } else { 0.0 };
        let pad = if self.text.is_empty() { 0.0 } else if self.small { 10.0 } else { 15.0 };
        let mut w = (isz + gap + tw + pad * 2.0).max(h);
        if self.wide {
            w = w.max(ui.available_width());
        }
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, if self.text.is_empty() { self.tip } else { self.text }));
        let hot = resp.hovered() && self.enabled;
        let down = resp.is_pointer_button_down_on() && self.enabled;
        let c = |r, g, b| Color32::from_rgb(r, g, b);
        let (mut top, mut bottom, mut fg) = match self.kind {
            _ if self.on => (c(0x6b, 0x53, 0x26), c(0x46, 0x35, 0x1a), BRASS_HI),
            Kind::Plain if hot => (c(0x4b, 0x41, 0x31), c(0x30, 0x2a, 0x21), c(0xff, 0xf6, 0xe0)),
            Kind::Plain => (c(0x39, 0x32, 0x2a), c(0x25, 0x21, 0x1c), INK),
            Kind::Primary if hot => (c(0xff, 0xdd, 0x90), c(0xc9, 0x9a, 0x4b), c(0x12, 0x0c, 0x04)),
            Kind::Primary => (BRASS_HI, c(0xb5, 0x85, 0x3a), c(0x1c, 0x14, 0x08)),
            Kind::Danger if hot => (c(0xa8, 0x40, 0x2e), c(0x72, 0x2a, 0x1e), c(0xff, 0xf0, 0xea)),
            Kind::Danger => (c(0x8f, 0x34, 0x24), c(0x5f, 0x20, 0x16), c(0xff, 0xe7, 0xdf)),
            Kind::Ghost if hot => (Color32::from_white_alpha(16), Color32::from_white_alpha(10), BRASS_HI),
            Kind::Ghost => (Color32::TRANSPARENT, Color32::TRANSPARENT, INK),
        };
        if !self.enabled {
            top = top.gamma_multiply(0.4);
            bottom = bottom.gamma_multiply(0.4);
            fg = fg.gamma_multiply(0.45);
        }
        if down {
            std::mem::swap(&mut top, &mut bottom);
        }
        let p = ui.painter();
        notched(p, rect, 7.0, top, bottom);
        if resp.has_focus() {
            p.rect_stroke(rect.shrink(2.0), CornerRadius::same(2), Stroke::new(1.5, BRASS_HI), StrokeKind::Inside);
        }
        let mut x = rect.center().x - (isz + gap + tw) / 2.0;
        if isz > 0.0 {
            art.paint(p, self.icon, Rect::from_center_size(pos2(x + isz / 2.0, rect.center().y), vec2(isz, isz)), fg);
            x += isz + gap;
        }
        if let Some(g) = galley {
            p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, fg);
        }
        if self.tip.is_empty() {
            resp
        } else {
            resp.on_hover_text(self.tip)
        }
    }
}

/// Achteck mit senkrechtem Farbverlauf.
pub fn notched(p: &egui::Painter, r: Rect, n: f32, top: Color32, bottom: Color32) {
    if top == Color32::TRANSPARENT && bottom == Color32::TRANSPARENT {
        return;
    }
    let pts = [
        pos2(r.left() + n, r.top()),
        pos2(r.right() - n, r.top()),
        pos2(r.right(), r.top() + n),
        pos2(r.right(), r.bottom() - n),
        pos2(r.right() - n, r.bottom()),
        pos2(r.left() + n, r.bottom()),
        pos2(r.left(), r.bottom() - n),
        pos2(r.left(), r.top() + n),
    ];
    p.add(gradient_polygon(&pts, r, top, bottom));
}

fn gradient_polygon(pts: &[Pos2], r: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut m = Mesh::default();
    for q in pts {
        let t = ((q.y - r.top()) / r.height()).clamp(0.0, 1.0);
        m.colored_vertex(*q, top.lerp_to_gamma(bottom, t));
    }
    for i in 1..pts.len() as u32 - 1 {
        m.add_triangle(0, i, i + 1);
    }
    Shape::mesh(m)
}

/// Senkrechter Verlauf als Fläche.
pub fn gradient(r: Rect, top: Color32, bottom: Color32) -> Shape {
    gradient_polygon(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], r, top, bottom)
}

/// Rahmen wie bei einem Spielbrett: Messingkante mit innerer Linie.
pub fn frame<R>(ui: &mut Ui, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    let under = ui.painter().add(Shape::Noop);
    let out = egui::Frame::new().inner_margin(margin).show(ui, add);
    let r = out.response.rect;
    let mut shapes = vec![
        egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, CornerRadius::same(4)).into(),
        gradient(r, Color32::from_rgb(0x1c, 0x21, 0x1f), Color32::from_rgb(0x14, 0x19, 0x18)),
    ];
    shapes.push(Shape::rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0, LINE_2), StrokeKind::Inside));
    shapes.push(Shape::rect_stroke(r.shrink(1.0), CornerRadius::same(3), Stroke::new(3.0, Color32::from_rgb(0x12, 0x10, 0x0d)), StrokeKind::Inside));
    shapes.push(Shape::rect_stroke(r.shrink(4.0), CornerRadius::same(2), Stroke::new(1.0, BRASS.gamma_multiply(0.22)), StrokeKind::Inside));
    ui.painter().set(under, Shape::Vec(shapes));
    out.inner
}

/// Kleine Messing-Überschrift über einem Feld.
pub fn label(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text.to_uppercase()).font(bold(12.5)).color(BRASS).extra_letter_spacing(0.8));
}

pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(13.5)).color(INK_2)).wrap());
}

pub fn title(ui: &mut Ui, art: &mut Art, icon: &str, text: &str) {
    ui.horizontal(|ui| {
        if !icon.is_empty() {
            art.show(ui, icon, 24.0, BRASS_HI);
        }
        ui.label(egui::RichText::new(text).font(head(25.0)).color(BRASS_HI));
    });
}

pub fn input<'a>(text: &'a mut String, hint: &str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text)
        .hint_text(hint.to_owned())
        .margin(egui::Margin::symmetric(9, 7))
        .desired_width(f32::INFINITY)
}

/// Umschalter aus mehreren Möglichkeiten; true, wenn geändert.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new().fill(FIELD).stroke(Stroke::new(1.0, LINE)).corner_radius(4).inner_margin(2).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for &(v, name) in items {
                let on = *value == v;
                let color = if on { BRASS_HI } else { INK_2 };
                let b = egui::Button::new(egui::RichText::new(name).font(bold(14.0)).color(color))
                    .fill(if on { Color32::from_rgb(0x57, 0x43, 0x20) } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE);
                if ui.add(b).clicked() && !on {
                    *value = v;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Farbfelder zum Wählen; true, wenn geändert.
pub fn swatches(ui: &mut Ui, color: &mut String, colors: &[&str]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
        for c in colors {
            let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::RadioButton, true, *c));
            let p = ui.painter();
            p.circle(rect.center(), 12.0, hex(c), Stroke::new(2.0, Color32::from_black_alpha(150)));
            if color == c {
                p.circle_stroke(rect.center(), 14.0, Stroke::new(2.0, INK));
            }
            if resp.clicked() {
                *color = (*c).to_owned();
                changed = true;
            }
        }
    });
    changed
}

/// Schalter mit Beschriftung.
pub fn toggle(ui: &mut Ui, value: &mut bool, text: impl Into<WidgetText>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
        let label = ui.add(egui::Label::new(text).sense(Sense::click()));
        if resp.clicked() || label.clicked() {
            *value = !*value;
            changed = true;
            resp.mark_changed();
        }
        let p = ui.painter();
        p.rect(rect, CornerRadius::same(10), if *value { Color32::from_rgb(0x6b, 0x53, 0x26) } else { FIELD }, Stroke::new(1.0, LINE_2), StrokeKind::Inside);
        let x = if *value { rect.right() - 10.0 } else { rect.left() + 10.0 };
        p.circle_filled(pos2(x, rect.center().y), 7.0, if *value { BRASS_HI } else { INK_2 });
    });
    changed
}
