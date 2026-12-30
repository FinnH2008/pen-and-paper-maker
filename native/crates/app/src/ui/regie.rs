//! Regiehilfe am Tisch (nur Spielleitung): „Was passiert jetzt?“ mit drei Vorschlägen, Zwischenfall, Gespräch
//! zwischen zwei Figuren und der Sprung zum Rückblick. Gerechnet wird in `crate::ki::pult`; bis die Spielleitung
//! vorliest, ausführt oder abspielt, sieht niemand sonst etwas davon.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::pult::Board;
use crate::ki::regie::{self, Category, Move};
use crate::ki::Ki as Brain;
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use egui::{vec2, Align2, Color32, Context, Id, Rect, RichText, Ui};

#[derive(Default, Clone, Copy, PartialEq)]
enum View {
    #[default]
    Ideas,
    Talk,
}

#[derive(Default)]
pub struct Regie {
    open: bool,
    view: View,
    /// Fläche des Fensters im letzten Bild
    rect: Option<Rect>,
}

fn words(ui: &mut Ui, text: impl Into<String>, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(body(size)).color(color)).wrap());
}

fn color(cat: Category) -> Color32 {
    match cat {
        Category::Trouble => theme::EMBER,
        Category::Figure => theme::TEAL,
        Category::Discovery => theme::MOSS,
    }
}

impl Regie {
    /// `playing`: Ansicht „Spielen“. `true`: die Spielleitung will zum Rückblick.
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &mut Session, map: Rect, playing: bool) -> bool {
        if !s.is_gm() {
            return false;
        }
        let talking = shell.ki.pult().playing();
        if playing || self.open || talking.is_some() {
            egui::Area::new(Id::unique("regie_knopf")).order(egui::Order::Middle).pivot(Align2::LEFT_BOTTOM).fixed_pos(map.left_bottom() + vec2(10.0, -140.0)).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if btn("Was passiert jetzt?").icon("crystal-ball").small().on(self.open).tip("Drei Vorschläge für die Spielleitung").show(ui, &mut shell.art).clicked() {
                        self.open = !self.open;
                        if self.open {
                            self.view = View::Ideas;
                            shell.ki.regie_suggest(s);
                        }
                    }
                    // das Gespräch lässt sich auch bei geschlossenem Fenster anhalten
                    if talking.is_some() && !self.open && btn("Gespräch stoppen").icon("stop-sign").small().danger().show(ui, &mut shell.art).clicked() {
                        shell.ki.regie_stop(s, &shell.audio);
                    }
                });
            });
        }
        if !self.open {
            self.rect = None;
            return false;
        }
        // Sätze der KI rücken von selbst nach, solange die Maus nicht gerade im Fenster ist
        if !ctx.pointer_hover_pos().zip(self.rect).is_some_and(|(p, r)| r.contains(p)) {
            shell.ki.pult().adopt();
        }
        let (mut close, mut recap) = (false, false);
        let width = (map.width() - 120.0).clamp(280.0, 380.0);
        let height = (map.height() - 190.0).max(220.0);
        let window = egui::Window::new("Regie")
            .id(Id::unique("regie_fenster"))
            .title_bar(false)
            .frame(egui::Frame::NONE)
            .default_pos(egui::pos2((map.right() - width - 36.0).max(map.left() + 70.0), map.top() + 56.0))
            .resizable(false)
            .show(ctx, |ui| {
                widgets::frame(ui, 14, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Regie").font(head(20.0)).color(theme::BRASS_HI));
                        ui.label(RichText::new("nur für dich").font(bold(12.5)).color(theme::INK_2));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            close = btn("").icon("cross-mark").ghost().small().tip("Schließen").show(ui, &mut shell.art).clicked();
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        if btn("Neue Vorschläge").small().show(ui, &mut shell.art).clicked() {
                            self.view = View::Ideas;
                            shell.ki.regie_suggest(s);
                        }
                        if btn("Zwischenfall").small().tip("Etwas Unerwartetes").show(ui, &mut shell.art).clicked() {
                            self.view = View::Ideas;
                            shell.ki.regie_incident(s);
                        }
                        if btn("Gespräch").small().on(self.view == View::Talk).tip("Zwei Figuren reden miteinander").show(ui, &mut shell.art).clicked() {
                            self.view = View::Talk;
                        }
                        recap = btn("Zusammenfassung").small().tip("Rückblick auf den Abend (Reiter „KI“)").show(ui, &mut shell.art).clicked();
                    });
                    self.state(ui, shell);
                    egui::ScrollArea::vertical().id_salt("regie").max_height(height).min_scrolled_height(height).show(ui, |ui| {
                        ui.set_width(width);
                        match self.view {
                            View::Ideas => self.ideas(ui, shell, s),
                            View::Talk => self.talk(ui, shell, s),
                        }
                    });
                });
            });
        self.rect = window.map(|w| w.response.rect);
        // der Rückblick steht in der Seitenleiste – dafür macht das Fenster Platz
        self.open &= !close && !recap;
        recap
    }

    /// Denkt die KI, oder weshalb sind es Vorlagen?
    fn state(&self, ui: &mut Ui, shell: &mut Shell) {
        if shell.ki.pult().thinking().is_some() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(theme::BRASS_HI));
                words(ui, "Die KI überlegt sich etwas …", 13.5, theme::INK_2);
                if btn("Abbrechen").small().ghost().show(ui, &mut shell.art).clicked() {
                    shell.ki.regie_cancel();
                }
            });
            widgets::keep_moving(ui.ctx());
            return;
        }
        let why = if !Brain::AVAILABLE {
            "Handgeschriebene Vorlagen (diese Fassung hat keine KI)."
        } else if shell.ki.info.loaded.is_none() {
            "Vorlagen. Mit geladenem Modell (Reiter „KI“) passen die Ideen besser zur Lage."
        } else if shell.ki.regie_why().is_some() {
            "Die KI ist gerade beschäftigt – das sind Vorlagen."
        } else {
            ""
        };
        if !why.is_empty() {
            widgets::hint(ui, why);
        }
        let note = shell.ki.pult().note.clone();
        if !note.is_empty() {
            words(ui, note, 13.0, theme::EMBER);
        }
    }

    fn ideas(&mut self, ui: &mut Ui, shell: &mut Shell, s: &mut Session) {
        let tts = shell.ki.info.tts;
        let (mut tell, mut run, mut adopt) = (None, None, false);
        let pult = shell.ki.pult();
        if pult.offered.is_some() {
            adopt = btn("Sätze der KI zeigen").icon("sparkles").small().primary().show(ui, &mut shell.art).clicked();
        }
        let pult = shell.ki.pult();
        let board = pult.board;
        let mut cards = std::mem::take(&mut pult.cards);
        if cards.is_empty() {
            widgets::hint(ui, "Noch nichts – frag mit „Neue Vorschläge“.");
        }
        for (i, card) in cards.iter_mut().enumerate() {
            let offer = card.idea.offer.clone();
            let (title, accent) = match board {
                Board::Incident => ("Zwischenfall", theme::EMBER),
                Board::Ideas => (offer.cat.name(), color(offer.cat)),
            };
            widgets::card(ui, ("regie", i), accent, false, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(title.to_uppercase()).font(bold(12.0)).color(accent));
                    if offer.mv.is_some() {
                        ui.label(RichText::new(&offer.label).font(bold(12.5)).color(theme::INK_2));
                    }
                    if card.idea.ai {
                        ui.label(RichText::new("KI").font(bold(11.0)).color(theme::BRASS));
                    }
                });
                card.edited |= crate::ui::ki::area(ui, &mut card.idea.text, "Was du vorliest", 2).changed();
                if let Some(c) = offer.speaker.as_ref().and_then(|c| s.state.chars.get(c)) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}:", c.name.split_whitespace().next().unwrap_or(""))).font(bold(13.0)).color(theme::BRASS_HI));
                        card.edited |= widgets::field(ui, widgets::input(&mut card.idea.says, "sagt nichts").char_limit(200)).changed();
                    });
                }
                ui.horizontal(|ui| {
                    let label = match (card.told, tts) {
                        (true, _) => "Noch einmal",
                        (false, true) => "Vorlesen",
                        (false, false) => "Erzählen",
                    };
                    let b = btn(label).icon("open-book").small().enabled(!card.idea.text.trim().is_empty()).tip("Jetzt sehen (und hören) es alle");
                    if b.show(ui, &mut shell.art).clicked() {
                        tell = Some(i);
                    }
                    if let Some(mv) = &offer.mv {
                        let label = if card.done { "Ausgeführt" } else { "Ausführen" };
                        let tip = match mv {
                            Move::Check { .. } => "Die Probe geht an die Spieler",
                            Move::Talk { .. } => "Gespräch vorbereiten",
                            _ => offer.label.as_str(),
                        };
                        if btn(label).icon("check-mark").small().primary().enabled(!card.done).tip(tip).show(ui, &mut shell.art).clicked() {
                            run = Some(i);
                        }
                    }
                });
            });
        }
        let pult = shell.ki.pult();
        pult.cards = cards;
        if adopt {
            pult.adopt();
        }
        if let Some(i) = tell {
            shell.ki.regie_tell(s, i);
        }
        if let Some(i) = run {
            let talk = shell.ki.pult().cards.get(i).is_some_and(|c| matches!(c.idea.offer.mv, Some(Move::Talk { .. })));
            match shell.ki.regie_run(s, i) {
                Ok(()) if talk => {
                    self.view = View::Talk;
                    if let Err(e) = shell.ki.regie_write_talk(s) {
                        shell.toasts.error(e);
                    }
                }
                Ok(()) => {}
                Err(e) => shell.toasts.error(e),
            }
        }
    }

    fn talk(&mut self, ui: &mut Ui, shell: &mut Shell, s: &mut Session) {
        let folk = regie::speakers(&s.state);
        if folk.len() < 2 {
            widgets::hint(ui, "Dafür braucht es zwei sichtbare Figuren (NPCs) auf der aktuellen Karte.");
            return;
        }
        let name = |id: &str| folk.iter().find(|f| f.0 == id).map_or("?", |f| f.1.as_str()).to_string();
        let playing = shell.ki.pult().playing();
        let pult = shell.ki.pult();
        if !folk.iter().any(|f| f.0 == pult.a) {
            pult.a.clone_from(&folk[0].0);
        }
        if !folk.iter().any(|f| f.0 == pult.b) || pult.b == pult.a {
            pult.b.clone_from(&folk[usize::from(folk[0].0 == pult.a)].0);
        }
        let half = (ui.available_width() - 40.0) / 2.0;
        ui.horizontal(|ui| {
            for (salt, who) in [("regie-a", &mut pult.a), ("regie-b", &mut pult.b)] {
                if salt == "regie-b" {
                    words(ui, "und", 13.5, theme::INK_2);
                }
                widgets::combo(ui, salt, half, &name(who), |ui| {
                    for (id, n) in &folk {
                        ui.selectable_value(who, id.clone(), n);
                    }
                });
            }
        });
        widgets::field(ui, widgets::input(&mut pult.topic, "Worüber? (frei, z. B. „der verschwundene Händler“)").char_limit(160));
        let write = btn(if pult.script.dialog.is_some() { "Neu schreiben" } else { "Gespräch schreiben" }).icon("scroll-unfurled").small().enabled(playing.is_none()).show(ui, &mut shell.art).clicked();
        if write {
            if let Err(e) = shell.ki.regie_write_talk(s) {
                shell.toasts.error(e);
            }
        }
        let pult = shell.ki.pult();
        if pult.script.offered.is_some() && playing.is_none() && btn("Neue Fassung der KI zeigen").icon("sparkles").small().primary().show(ui, &mut shell.art).clicked() {
            pult.adopt_talk();
        }
        let pult = shell.ki.pult();
        let Some(mut dialog) = pult.script.dialog.clone() else { return };
        let mut edited = false;
        widgets::card(ui, "regie-gespraech", theme::TEAL, playing.is_some(), |ui| {
            if dialog.ai {
                ui.label(RichText::new("KI").font(bold(11.0)).color(theme::BRASS));
            }
            for (i, (who, text)) in dialog.lines.iter_mut().enumerate() {
                let speaker = s.state.chars.get(who).map_or("?", |c| c.name.as_str());
                let spoken = playing.is_some_and(|p| i < p.0);
                ui.label(RichText::new(speaker).font(bold(13.0)).color(if spoken { theme::INK_2 } else { theme::BRASS_HI }));
                ui.push_id(i, |ui| {
                    ui.add_enabled_ui(playing.is_none(), |ui| edited |= crate::ui::ki::area(ui, text, "", 1).changed());
                });
            }
        });
        let pult = shell.ki.pult();
        if edited {
            (pult.script.dialog, pult.script.edited) = (Some(dialog), true);
        }
        match playing {
            Some((said, total)) => {
                ui.horizontal(|ui| {
                    words(ui, format!("Läuft: Zeile {} von {total}", (said + 1).min(total)), 13.5, theme::INK_2);
                    if btn("Stopp").icon("stop-sign").small().danger().show(ui, &mut shell.art).clicked() {
                        shell.ki.regie_stop(s, &shell.audio);
                    }
                });
            }
            None => {
                if btn("Abspielen").icon("play-button").small().primary().tip("Alle sehen die Sprechblasen und hören die Stimmen").show(ui, &mut shell.art).clicked() {
                    if let Err(e) = shell.ki.regie_play(s) {
                        shell.toasts.error(e);
                    }
                }
            }
        }
    }
}
