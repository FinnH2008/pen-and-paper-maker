//! Ein Spieltisch bei Kerzenlicht: dunkles Holz, Messing, Pergamentschrift (wie css/app.css).
use egui::{epaint::Shadow, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const NIGHT: Color32 = Color32::from_rgb(0x0a, 0x0e, 0x0d);
pub const VOID: Color32 = Color32::from_rgb(0x0b, 0x12, 0x11);
pub const PANEL: Color32 = Color32::from_rgb(0x17, 0x1c, 0x1a);
pub const PANEL_2: Color32 = Color32::from_rgb(0x20, 0x27, 0x24);
pub const FIELD: Color32 = Color32::from_rgb(0x0b, 0x10, 0x0f);
pub const LINE: Color32 = Color32::from_rgb(0x3d, 0x35, 0x28);
pub const LINE_2: Color32 = Color32::from_rgb(0x5a, 0x4c, 0x35);
pub const BRASS: Color32 = Color32::from_rgb(0xc9, 0x9a, 0x4b);
pub const BRASS_HI: Color32 = Color32::from_rgb(0xf0, 0xc8, 0x74);
pub const INK: Color32 = Color32::from_rgb(0xef, 0xe6, 0xd3);
pub const INK_2: Color32 = Color32::from_rgb(0xbc, 0xb2, 0x9c);
pub const EMBER: Color32 = Color32::from_rgb(0xe0, 0x66, 0x4d);
pub const MOSS: Color32 = Color32::from_rgb(0x8c, 0xc0, 0x84);
pub const TEAL: Color32 = Color32::from_rgb(0x63, 0xb3, 0xaa);
pub const PARCH: Color32 = Color32::from_rgb(0xe6, 0xd8, 0xb5);
pub const PARCH_INK: Color32 = Color32::from_rgb(0x2a, 0x21, 0x16);

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn head(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("head".into()))
}

/// `#rrggbb` → Farbe.
pub fn hex(c: &str) -> Color32 {
    Color32::from_hex(c).unwrap_or(BRASS)
}

macro_rules! font {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../assets/fonts/", $name, ".ttf")).as_slice())
    };
}

fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let all = [
        font!("barlow-semi-condensed-latin-500-normal"),
        font!("barlow-semi-condensed-latin-ext-500-normal"),
        font!("barlow-semi-condensed-latin-700-normal"),
        font!("barlow-semi-condensed-latin-ext-700-normal"),
        font!("grenze-latin-700-normal"),
        font!("grenze-latin-ext-700-normal"),
    ];
    for (name, data) in all {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    let fallback = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut family = |family: FontFamily, names: [&str; 2]| {
        let mut list: Vec<String> = names.map(String::from).to_vec();
        list.extend(fallback.clone());
        f.families.insert(family, list);
    };
    family(FontFamily::Proportional, ["barlow-semi-condensed-latin-500-normal", "barlow-semi-condensed-latin-ext-500-normal"]);
    family(FontFamily::Name("bold".into()), ["barlow-semi-condensed-latin-700-normal", "barlow-semi-condensed-latin-ext-700-normal"]);
    family(FontFamily::Name("head".into()), ["grenze-latin-700-normal", "grenze-latin-ext-700-normal"]);
    f
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, body(13.0)),
            (TextStyle::Body, body(16.0)),
            (TextStyle::Button, bold(15.5)),
            (TextStyle::Heading, head(24.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size = egui::vec2(36.0, 30.0);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.spacing.menu_margin = egui::Margin::same(9);
        s.spacing.window_margin = egui::Margin::same(10);
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = PANEL;
        v.window_fill = Color32::from_rgb(0x19, 0x1e, 0x1d);
        v.window_stroke = Stroke::new(1.5, BRASS.gamma_multiply(0.8));
        v.window_corner_radius = CornerRadius::same(2);
        v.menu_corner_radius = CornerRadius::same(2);
        v.window_shadow = Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(150) };
        v.popup_shadow = v.window_shadow;
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = PANEL_2;
        v.override_text_color = None;
        v.selection.bg_fill = Color32::from_rgb(0x6b, 0x53, 0x26);
        v.selection.stroke = Stroke::new(1.0, BRASS_HI);
        v.hyperlink_color = BRASS_HI;
        v.text_cursor.stroke = Stroke::new(2.0, BRASS_HI);
        let r = CornerRadius::same(2);
        let w = &mut v.widgets;
        for (state, bg, line, fg) in [
            (&mut w.noninteractive, PANEL, LINE, INK),
            (&mut w.inactive, Color32::from_rgb(0x2e, 0x29, 0x22), LINE, INK),
            (&mut w.hovered, Color32::from_rgb(0x3f, 0x37, 0x2a), BRASS, Color32::from_rgb(0xff, 0xf6, 0xe0)),
            (&mut w.active, Color32::from_rgb(0x6b, 0x53, 0x26), BRASS_HI, BRASS_HI),
            (&mut w.open, Color32::from_rgb(0x3f, 0x37, 0x2a), BRASS, INK),
        ] {
            state.bg_fill = bg;
            state.weak_bg_fill = bg;
            state.bg_stroke = Stroke::new(1.0, line);
            state.fg_stroke = Stroke::new(1.3, fg);
            state.corner_radius = r;
            state.expansion = 0.0;
        }
    });
}
