//! Belegung des Gepäcks: ein Raster aus Plätzen bzw. ein Gewichtsbalken. Im Bogen und im Schatzfenster.
use egui::{vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use pnp_core::carry::{self, Mode};
use pnp_core::state::Campaign;

const FILL: [Color32; 4] = [Color32::from_rgb(0x9a, 0x6b, 0x2e), Color32::from_rgb(0x6f, 0x7f, 0x4a), Color32::from_rgb(0x55, 0x74, 0x8c), Color32::from_rgb(0x86, 0x55, 0x6e)];
const FULL: Color32 = Color32::from_rgb(0xb0, 0x3a, 0x2a);

/// Zahl mit höchstens einer Nachkommastelle
pub fn short(v: f64) -> String {
    crate::sheet::number((v * 10.0).round() / 10.0)
}

/// Zeile zu einem Stapel: „2 Plätze“ bzw. „3,5 kg“; leer ohne Grenze.
pub fn cost_label(mode: Mode, item: &pnp_core::state::Item) -> String {
    let c = carry::cost(item, mode);
    match mode {
        Mode::Slots => format!("{} {}", short(c), if c == 1.0 { "Platz" } else { "Plätze" }),
        Mode::Weight => format!("{} kg", short(c)),
        Mode::Free => String::new(),
    }
}

/// Zeichnet die Belegung; `ink` ist die Schriftfarbe des Untergrunds.
pub fn meter(ui: &mut Ui, state: &Campaign, cid: &str, ink: Color32) {
    let Some((used, max)) = carry::usage(state, cid) else { return };
    let mode = carry::mode(state);
    let Some(ch) = state.chars.get(cid) else { return };
    let over = used > max + 1e-9;
    let title = match mode {
        Mode::Slots => format!("Gepäck: {} von {} Plätzen", short(used), short(max)),
        _ => format!("Gepäck: {} von {} kg", short(used), short(max)),
    };
    ui.label(egui::RichText::new(title).strong().color(if over { FULL } else { ink }));
    // Stapel in der Reihenfolge des Bogens: (Name, Anteil)
    let parts: Vec<(&str, f64)> = ch.items.values().filter(|i| i.cat != "skill").map(|i| (i.name.as_str(), carry::cost(i, mode))).filter(|p| p.1 > 0.0).collect();
    if mode == Mode::Slots {
        // die getragene Tasche zählt nicht mit, deshalb nur so viele Felder wie `used`
        let mut cells: Vec<(usize, &str)> = parts.iter().enumerate().flat_map(|(n, p)| std::iter::repeat_n((n, p.0), p.1.min(200.0) as usize)).collect();
        cells.truncate(used.min(200.0) as usize);
        let total = cells.len().max(max.max(0.0) as usize);
        let side = 22.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for i in 0..total {
                let (r, resp) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                let beyond = i >= max as usize;
                match cells.get(i) {
                    Some(&(n, name)) => {
                        ui.painter().rect_filled(r.shrink(1.0), 4, if beyond { FULL } else { FILL[n % FILL.len()] });
                        let first = name.chars().next().map(String::from).unwrap_or_default();
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, first, egui::FontId::proportional(13.0), Color32::WHITE);
                        resp.on_hover_text(name);
                    }
                    None => {
                        ui.painter().rect_stroke(r.shrink(1.0), 4, Stroke::new(1.2, ink.gamma_multiply(0.45)), StrokeKind::Inside);
                    }
                }
            }
        });
    } else {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(520.0), 20.0), Sense::hover());
        let scale = f64::from(r.width()) / used.max(max).max(1.0);
        let mut x = r.left();
        for (n, p) in parts.iter().enumerate() {
            let w = (p.1 * scale) as f32;
            ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x, r.top()), vec2(w, r.height())), 0, if over { FULL } else { FILL[n % FILL.len()] });
            x += w;
        }
        ui.painter().rect_stroke(r, 4, Stroke::new(1.2, ink.gamma_multiply(0.6)), StrokeKind::Inside);
        let list: Vec<String> = parts.iter().map(|p| format!("{}: {} kg", p.0, short(p.1))).collect();
        if !list.is_empty() {
            resp.on_hover_text(list.join("\n"));
        }
    }
    if over {
        ui.label(egui::RichText::new(format!("Überladen: Tempo −{} Felder.", carry::OVERLOAD_PENALTY)).color(FULL));
    } else if used >= max - 1e-9 {
        ui.label(egui::RichText::new("Das Gepäck ist voll.").color(FULL));
    }
}
