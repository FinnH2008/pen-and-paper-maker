//! Hinweise während des Spiels: beim ersten Mal, wenn etwas vorkommt, jeder nur einmal, abschaltbar.
//! Welche Anlässe gerade vorliegen, sammelt `table_fuehrung.rs`.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::theme::{self, body, head};
use egui::{pos2, Align2, Context, Id, Order};

pub struct Tip {
    pub id: &'static str,
    icon: &'static str,
    title: &'static str,
    /// Text für Spieler bzw. Spielleitung; leer = nicht für diese Rolle
    player: &'static str,
    leader: &'static str,
}

const fn tip(id: &'static str, icon: &'static str, title: &'static str, player: &'static str, leader: &'static str) -> Tip {
    Tip { id, icon, title, player, leader }
}

pub const TIPS: [Tip; 15] = [
    tip("probe", "rolling-dices", "Eine Probe", "Die Spielleitung verlangt einen Wurf. Würfle, sobald du gefragt wirst; dein Bonus wird von selbst dazugezählt.", "Die Probe läuft. Die Ergebnisse kommen nacheinander herein; einen geheimen Zielwert sehen die Spieler nicht."),
    tip("kampf", "crossed-swords", "Der erste Kampf", "Ihr handelt der Reihe nach. In deinem Zug hast du drei Aktionen: ziehen, angreifen, zaubern. Alles dazu steht im Reiter „Kampf“.", "Die Reihenfolge steht im Reiter „Kampf“. „Nächster Zug“ gibt weiter, „Rückgängig“ nimmt einen Irrtum zurück."),
    tip("kiste", "knapsack", "Kisten und Fundstücke", "Hier liegt etwas. Stell dich daneben und öffne oder hebe es mit einem Rechtsklick auf.", "Rechtsklick: Kisten füllen und öffnen; Hingelegtes aufheben lassen oder verschieben."),
    tip("haendler", "old-wagon", "Ein Händler", "Stell dich neben ihn und wähle per Rechtsklick „Handeln“. Feilschen geht einmal je Laden.", "Rechtsklick auf den Händler öffnet den Laden: Waren, Preise, Kasse und Zutritt bestimmst du."),
    tip("falle", "hazard-sign", "Eine Falle", "Steig behutsam: Entschärfen kannst du sie per Rechtsklick, wenn du daneben stehst.", "Verborgene Fallen schnappen zu, wenn ein Held darauf tritt. Entdeckte nicht. Per Rechtsklick stellst du das je Falle ein."),
    tip("handout", "scroll-unfurled", "Ein Schriftstück", "Die Spielleitung hat dir etwas gegeben. Du findest es jederzeit unter „Handouts“ wieder.", "Aufgedeckte Handouts bleiben bei den Spielern. Du bestimmst je Person, wer was sieht."),
    tip("welt", "globe", "Die Weltansicht", "Hier siehst du die Orte, die ihr kennt. Zurück geht es mit demselben Knopf.", "Jede Kachel ist ein Ort. Zieh sie zurecht und verbinde sie mit Wegen; Spieler sehen nur, was du freigibst."),
    tip("vorbereiten", "open-book", "Die Werkstatt", "", "Hier bereitest du vor. Die Spieler merken davon nichts, solange du einen Ort nicht „Für alle zeigen“ lässt."),
    tip("ki", "crystal-ball", "Die lokale KI", "", "Lade unter „KI“ zuerst ein Modell. Alles rechnet auf diesem Rechner, und nichts wird ohne dein Ja übernommen."),
    tip("nebel", "fog", "Nebel des Unbekannten", "", "Wähle rechts neben den Werkzeugen die Art des Nebels. „Automatisch nach Sicht“ deckt auf, was die Helden sehen."),
    tip("zeichnen", "pencil", "Der Stift", "Deine Striche sehen alle am Tisch.", "Deine Striche sehen alle; Spieler zeichnen nur, wenn du es unter „Tisch“ erlaubst."),
    tip("items", "knapsack", "Dein Gepäck", "Platz und Gewicht sind begrenzt. „Geben …“ reicht etwas an Gefährten neben dir, „Hinlegen“ legt es auf die Karte.", "Aus dem Vorrat: „Geben …“ wählt Figur, Kiste oder Händler, „Hinlegen“ eine Stelle auf der Karte. Vorschläge warten hier auf dein Ja."),
    tip("mitspieler", "two-shadows", "Jemand sitzt am Tisch", "", "Gib unter „Figuren“ Helden frei oder lass neue erschaffen. Das Auge oben zeigt, was die Spieler sehen."),
    tip("stimmen", "microphone", "Ihr könnt reden", "Halte die Sprechtaste, um zu sprechen. Lautstärken stellst du unter „Stimmen“ ein. Am besten mit Kopfhörern.", "Halte die Sprechtaste, um zu sprechen. Unter „Stimmen“ regelst du Lautstärken und Stimmzauber. Am besten mit Kopfhörern."),
    tip("wurf", "rolling-dices", "Der erste Wurf", "Jeder Wurf bleibt im Chat stehen. Eine 20 ist ein Triumph, eine 1 ein Unglück.", "Jeder Wurf bleibt im Chat stehen. Willst du heimlich würfeln, wähle „Verdeckt“."),
];

/// So lange bleibt ein Hinweis, wenn niemand ihn wegklickt.
const STAY: f64 = 30.0;
/// Ruhe zwischen zwei Hinweisen.
const PAUSE: f64 = 6.0;

#[derive(Default)]
pub struct Tips {
    /// (Stelle in [`TIPS`], seit wann)
    current: Option<(usize, f64)>,
    quiet_until: f64,
}

/// Erster noch nie gezeigte Hinweis zu den Anlässen.
fn next(active: &[&str], seen: &std::collections::BTreeSet<String>, gm: bool) -> Option<usize> {
    active.iter().filter(|a| !seen.contains(**a)).find_map(|a| TIPS.iter().position(|t| t.id == *a && !if gm { t.leader } else { t.player }.is_empty()))
}

impl Tips {
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, active: &[&str], gm: bool) {
        if shell.prefs.guide.tips_off {
            self.current = None;
            return;
        }
        let now = widgets::now(ctx);
        if self.current.is_none() {
            if now < self.quiet_until {
                return;
            }
            let Some(at) = next(active, &shell.prefs.guide.tips, gm) else { return };
            shell.prefs.guide.tips.insert(TIPS[at].id.into());
            shell.save_prefs();
            self.current = Some((at, now));
        }
        let Some((at, since)) = self.current else { return };
        let tip = &TIPS[at];
        let area = super::fuehrung::anchor(ctx, "karte").filter(|r| r.width() > 300.0).unwrap_or_else(|| ctx.content_rect());
        let width = 380.0f32.min(area.width() - 40.0);
        let fade = widgets::appear(ctx, Id::unique(("tipp", tip.id)), 0.35);
        let (mut done, mut off) = (false, false);
        egui::Area::new(Id::unique("tipp")).order(Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos2(area.center().x, area.bottom() - 16.0 + (1.0 - fade) * 14.0)).show(ctx, |ui| {
            ui.multiply_opacity(fade);
            widgets::frame(ui, 14, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    shell.art.show(ui, tip.icon, 24.0, theme::BRASS_HI);
                    ui.label(egui::RichText::new(tip.title).font(head(18.0)).color(theme::BRASS_HI));
                });
                let text = if gm { tip.leader } else { tip.player };
                ui.add(egui::Label::new(egui::RichText::new(text).font(body(15.0)).color(theme::INK)).wrap());
                ui.horizontal(|ui| {
                    done = btn("Verstanden").small().primary().show(ui, &mut shell.art).clicked();
                    off = btn("Keine Hinweise mehr").small().ghost().tip("In den Einstellungen unter „Hilfe“ wieder einschaltbar").show(ui, &mut shell.art).clicked();
                });
            });
        });
        if off {
            shell.prefs.guide.tips_off = true;
            shell.save_prefs();
        }
        if done || off || now - since > STAY {
            self.current = None;
            self.quiet_until = now + PAUSE;
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((STAY - (now - since)).max(0.1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    #[test]
    fn jeder_hinweis_kommt_nur_einmal_und_passt_zur_rolle() {
        assert_eq!(TIPS.iter().map(|t| t.id).collect::<HashSet<_>>().len(), TIPS.len());
        let mut seen = BTreeSet::new();
        assert_eq!(next(&["nebel", "kampf"], &seen, false), Some(1), "Nebel ist nichts für Spieler");
        seen.insert("kampf".to_string());
        assert_eq!(next(&["nebel", "kampf"], &seen, false), None);
        assert!(next(&["nebel"], &seen, true).is_some());
    }
}
