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

/// Eine Zeile einfaches Markdown in Abschnitte (Text, fett, kursiv) zerlegen.
fn marks(line: &str) -> Vec<(&str, bool, bool)> {
    let (mut out, mut rest, mut done) = (Vec::new(), line, 0);
    while let Some(at) = rest[done..].find('*').map(|i| i + done) {
        let mark = if rest[at..].starts_with("**") { "**" } else { "*" };
        let from = at + mark.len();
        // „2*3“ oder ein einzelnes Sternchen bleiben stehen: zwischen den Zeichen darf am Rand kein Leerraum sein
        let inner = |n: &usize| *n > 0 && !rest[from..from + n].starts_with(' ') && !rest[from..from + n].ends_with(' ');
        match rest[from..].find(mark).filter(inner) {
            Some(n) => {
                out.push((&rest[..at], false, false));
                out.push((&rest[from..from + n], mark == "**", mark == "*"));
                (rest, done) = (&rest[from + n + mark.len()..], 0);
            }
            None => done = from,
        }
    }
    out.push((rest, false, false));
    out.retain(|p| !p.0.is_empty());
    out
}

/// Vorlesetexte, Handouts und Logbuch dürfen einfaches Markdown enthalten (**fett**, *kursiv*, #, >, -).
pub fn prose(text: &str, size: f32, color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (n, mut line) in text.lines().enumerate() {
        if n > 0 {
            job.append("\n", 0.0, egui::TextFormat::simple(body(size), color));
        }
        let title = line.starts_with('#');
        let quote = line.starts_with('>');
        if title {
            line = line.trim_start_matches('#').trim_start();
        } else if quote {
            line = line[1..].trim_start();
        } else if let Some(item) = line.strip_prefix("- ") {
            job.append("•  ", 0.0, egui::TextFormat::simple(body(size), color));
            line = item;
        }
        // schräge Buchstaben ragen ins nächste Wort: dahinter etwas Luft
        let mut air = 0.0;
        for (part, strong, slanted) in marks(line) {
            let font = if title { head(size + 3.0) } else if strong { bold(size) } else { body(size) };
            job.append(part, air, egui::TextFormat { italics: slanted || quote, ..egui::TextFormat::simple(font, color) });
            air = if slanted && !quote { size * 0.16 } else { 0.0 };
        }
    }
    job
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

#[cfg(test)]
mod prosa_tests {
    #[test]
    fn markdown_zeichen_verschwinden() {
        let job = super::prose("# Titel\n> **Trude**, 2*3 und *leise*\n- eins", 14.0, super::INK);
        assert_eq!(job.text, "Titel\nTrude, 2*3 und leise\n•  eins");
    }
}
