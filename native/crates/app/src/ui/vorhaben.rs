//! Freie Spieleraktionen am Tisch: das Feld „Was tut deine Figur?“, die Karte der Spielleitung
//! (Annehmen · Ändern · Verwerfen) und die Erzählung, wenn etwas geschehen ist.
use super::ki::area;
use super::Shell;
use crate::art::Art;
use crate::design::{self as widgets, btn};
use crate::ki::wish::{self, Aim, Check, Effect};
use crate::ki::Card;
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use egui::{vec2, Align2, Context, Id, Pos2, Rect, RichText, Ui};
use pnp_core::wish::{self as wishes, Wish, DONE, OPEN, READY, REFUSED, ROLL};
use pnp_rules::probe::{check_name, DIFFICULTIES};
use serde_json::{json, Value};
use std::collections::HashSet;

/// So lange bleibt eine Erzählung stehen (Sekunden)
const TOLD: f64 = 18.0;
const FOCUS: u8 = 3;

/// Wo das Feld hin darf
#[derive(Clone, Copy)]
pub struct Spot {
    pub map: Rect,
    /// rechts unten steht schon die Figurenkarte
    pub crowded: bool,
    /// Ansicht „Spielen“: nur dann steht das Feld da
    pub playing: bool,
}

/// (Karte, Figur oder Ding, Feld)
type At = (String, String, Option<(i64, i64)>);

#[derive(Default)]
pub struct Vorhaben {
    text: String,
    /// Ziel aus dem Rechtsklick
    at: Option<At>,
    /// Spielleitung: Feld offen
    open: bool,
    /// Mitspieler: Feld eingeklappt
    folded: bool,
    /// mit welcher Figur
    who: String,
    /// so viele Bilder lang soll das Feld den Fokus bekommen (ein schließendes Menü nimmt ihn sonst wieder weg)
    focus: u8,
    /// Karte, die gerade geändert wird
    editing: Option<String>,
    /// Fläche der Karte im letzten Bild
    card_at: Option<Rect>,
    /// gelesene Absagen
    dismissed: HashSet<String>,
    seen: Option<HashSet<String>>,
    /// gezeigte Erzählung: (Vorhaben oder Eintrag der Spielleitung, seit)
    told: Option<(String, f64)>,
}

fn overlay(ctx: &Context, id: &str, pivot: Align2, pos: Pos2, add: impl FnOnce(&mut Ui)) {
    egui::Area::new(Id::unique(id)).order(egui::Order::Middle).pivot(pivot).fixed_pos(pos).constrain(true).show(ctx, add);
}

fn words(ui: &mut Ui, text: impl Into<String>, size: f32, color: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(body(size)).color(color)).wrap());
}

fn name_of(s: &Session, cid: &str) -> String {
    s.state.chars.get(cid).map_or_else(|| "Figur".into(), |c| c.name.clone())
}

/// Mit wem man hier handeln kann: Mitspieler mit ihren Helden, die Spielleitung mit allen auf der Karte.
fn actors(s: &Session, scene: &str) -> Vec<(String, String)> {
    let on_map: HashSet<&str> = s.state.scenes.get(scene).map(|sc| sc.tokens.values().filter(|t| t.layer != "prop").map(|t| t.char.as_str()).collect()).unwrap_or_default();
    let gm = s.is_gm();
    let mut list: Vec<_> = s
        .state
        .chars
        .values()
        .filter(|c| if gm { on_map.contains(c.id.as_str()) } else { c.kind == "pc" && c.owners.get(s.me()) == Some(&true) })
        .collect();
    list.sort_by_key(|c| (c.kind != "pc", !on_map.contains(c.id.as_str()), c.name.to_lowercase()));
    list.into_iter().map(|c| (c.id.clone(), c.name.clone())).collect()
}

impl Vorhaben {
    /// Rechtsklick „Etwas tun …“
    pub fn aim_at(&mut self, scene: &str, token: String, cell: Option<(i64, i64)>) {
        self.at = Some((scene.to_string(), token, cell));
        (self.open, self.folded, self.focus) = (true, false, FOCUS);
    }

    /// `scene`: die angeschaute Karte
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &mut Session, scene: &str, spot: Spot) {
        let map = spot.map;
        if self.at.as_ref().is_some_and(|a| a.0 != scene) {
            self.at = None;
        }
        // ein Rechtsklick öffnet das Feld auch beim Vorbereiten
        let shown = (spot.playing || self.at.is_some()) && self.bar(ctx, shell, s, scene, map, spot.crowded);
        // das Feld ist weg: eine laufende Aufnahme dafür verfällt
        if !shown && shell.ki.recording.as_ref().is_some_and(|r| r.act.is_some()) {
            shell.ki.drop_recording(&shell.audio);
        }
        self.narration(ctx, shell, s, map);
        if s.is_gm() {
            self.card(ctx, shell, s, map);
        }
    }

    /// Das Eingabefeld samt Stand des eigenen Vorhabens; `true`, wenn es zu sehen ist.
    fn bar(&mut self, ctx: &Context, shell: &mut Shell, s: &mut Session, scene: &str, map: Rect, crowded: bool) -> bool {
        let gm = s.is_gm();
        let actors = actors(s, scene);
        if gm {
            overlay(ctx, "vorhaben_knopf", Align2::LEFT_BOTTOM, map.left_bottom() + vec2(10.0, -104.0), |ui| {
                if btn("Aktion").icon("sparkles").small().on(self.open).tip("Frei beschreiben, was eine Figur tut (oder Rechtsklick auf der Karte)").show(ui, &mut shell.art).clicked() {
                    self.open = !self.open;
                    self.focus = if self.open { FOCUS } else { 0 };
                    self.at = None;
                }
            });
        }
        if actors.is_empty() || (gm && !self.open) {
            return false;
        }
        if !actors.iter().any(|a| a.0 == self.who) {
            self.who.clone_from(&actors[0].0);
        }
        // zwischen den Knöpfen unten links und der Figurenkarte unten rechts, sonst darüber
        let (left, right) = (150.0, if crowded { 280.0 } else { 10.0 });
        let free = map.width() - left - right;
        let (width, pos) = if free >= 380.0 {
            (free.min(540.0) - 24.0, egui::pos2(map.left() + left + free / 2.0, map.bottom() - 10.0))
        } else {
            ((map.width() - 40.0).clamp(240.0, 516.0), egui::pos2(map.center().x, map.bottom() - 58.0))
        };
        if !gm && self.folded {
            overlay(ctx, "vorhaben", Align2::CENTER_BOTTOM, pos, |ui| {
                if btn("Was tut deine Figur?").icon("sparkles").small().primary().show(ui, &mut shell.art).clicked() {
                    (self.folded, self.focus) = (false, FOCUS);
                }
            });
            return false;
        }
        let list = wishes::list(&s.state);
        let ears = s.lage.ears;
        overlay(ctx, "vorhaben", Align2::CENTER_BOTTOM, pos, |ui| {
            widgets::frame(ui, 12, |ui| {
                ui.set_width(width);
                if !gm {
                    self.status(ui, shell, s, &list);
                }
                let target = self.at.as_ref().map(|(sid, token, cell)| {
                    let w = Wish { scene: sid.clone(), char: self.who.clone(), ..Wish::default() };
                    let aim = match (token.is_empty(), cell) {
                        (false, _) => Aim::Token(token.clone()),
                        (true, Some((x, y))) => Aim::Cell(*x, *y),
                        (true, None) => Aim::Nothing,
                    };
                    wish::aim_label(&s.state, &w, &aim)
                });
                ui.horizontal(|ui| {
                    if actors.len() > 1 {
                        let name = actors.iter().find(|a| a.0 == self.who).map_or("", |a| a.1.as_str());
                        widgets::combo(ui, "vorhaben-figur", 130.0_f32.min(width * 0.3), name, |ui| {
                            for (id, name) in &actors {
                                ui.selectable_value(&mut self.who, id.clone(), name);
                            }
                        });
                    }
                    if let Some(target) = &target {
                        ui.label(RichText::new(format!("Ziel: {}", pnp_core::util::cut(target, 24))).font(bold(13.5)).color(theme::BRASS_HI));
                        if btn("").icon("cross-mark").small().ghost().tip("Ziel entfernen").show(ui, &mut shell.art).clicked() {
                            self.at = None;
                        }
                    }
                    if actors.len() <= 1 && target.is_none() {
                        ui.label(RichText::new(format!("{} …", actors[0].1)).font(bold(13.5)).color(theme::BRASS_HI));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close = btn("").icon("cross-mark").ghost().small().tip(if gm { "Schließen" } else { "Einklappen" });
                        if close.show(ui, &mut shell.art).clicked() {
                            if gm {
                                self.open = false;
                            } else {
                                self.folded = true;
                            }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let buttons = if ears { 118.0 } else { 80.0 };
                    let hint = match (gm, width < 420.0) {
                        (true, true) => "Was tut die Figur?",
                        (true, false) => "Was tut die Figur? z. B. „Ich trete die Tür ein“",
                        (false, true) => "Was tut deine Figur?",
                        (false, false) => "Was tut deine Figur? z. B. „Ich trete die Tür ein“",
                    };
                    let resp = ui.scope(|ui| {
                        ui.set_width((ui.available_width() - buttons).max(120.0));
                        widgets::field(ui, widgets::input(&mut self.text, hint).id(Id::unique("vorhaben-text")).char_limit(300))
                    });
                    let resp = resp.inner;
                    if self.focus > 0 {
                        self.focus -= 1;
                        resp.request_focus();
                        ui.ctx().request_repaint();
                    }
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    // erst würfeln, dann Neues: das Getippte bleibt so lange stehen
                    let open_roll = list.iter().any(|w| w.char == self.who && (w.status == ROLL || w.status == READY));
                    let ready = self.text.trim().chars().count() >= 3 && !open_roll;
                    let send = btn("Tun").small().primary().enabled(ready).show(ui, &mut shell.art).clicked();
                    if (send || enter) && ready {
                        let mut act = self.act(scene);
                        act["text"] = self.text.trim().into();
                        self.send(s, act);
                        self.text.clear();
                        self.at = None;
                        resp.request_focus();
                    }
                    if ears {
                        let recording = shell.ki.recording.as_ref().is_some_and(|r| r.act.is_some());
                        let talk = btn("").icon("microphone").small().on(recording).tip("Gedrückt halten und sagen, was deine Figur tut").show(ui, &mut shell.art);
                        if talk.is_pointer_button_down_on() {
                            shell.ki.record_action(&shell.audio, self.act(scene));
                            widgets::keep_moving(ui.ctx());
                        } else if recording {
                            shell.ki.send_recording(&shell.audio, s, &mut shell.toasts);
                            self.at = None;
                        }
                    }
                });
                if shell.ki.recording.as_ref().is_some_and(|r| r.act.is_some()) {
                    widgets::hint(ui, "Ich höre … loslassen zum Senden");
                }
            });
        });
        true
    }

    /// Angaben zu `wish.ask`, ohne Text
    fn act(&self, scene: &str) -> Value {
        let mut act = json!({ "char": self.who, "scene": scene });
        if let Some((_, token, cell)) = &self.at {
            if !token.is_empty() {
                act["token"] = token.as_str().into();
            }
            if let Some((x, y)) = cell {
                (act["x"], act["y"]) = ((*x).into(), (*y).into());
            }
        }
        act
    }

    fn send(&mut self, s: &mut Session, mut act: Value) {
        act["type"] = "wish.ask".into();
        s.dispatch(act);
    }

    /// Was aus dem eigenen Vorhaben gerade wird
    fn status(&mut self, ui: &mut Ui, shell: &mut Shell, s: &mut Session, list: &[Wish]) {
        let own: Vec<&Wish> = list.iter().filter(|w| s.state.chars.get(&w.char).is_some_and(|c| c.owners.get(s.me()) == Some(&true))).collect();
        for w in own {
            let (line, button, color) = match w.status.as_str() {
                OPEN => (format!("Die Spielleitung überlegt: „{}“", w.text), "Zurückziehen", theme::INK_2),
                ROLL => (format!("Jetzt würfeln: „{}“", w.text), "", theme::BRASS_HI),
                REFUSED if !self.dismissed.contains(&w.id) => (format!("Die Spielleitung sagt Nein: „{}“", w.text), "Gut", theme::EMBER),
                _ => continue,
            };
            let id = w.id.clone();
            ui.horizontal_wrapped(|ui| {
                words(ui, line, 14.5, color);
                if !button.is_empty() && btn(button).small().ghost().show(ui, &mut shell.art).clicked() {
                    if w.status == OPEN {
                        s.dispatch(json!({ "type": "wish.cancel", "id": id }));
                    } else {
                        self.dismissed.insert(id);
                    }
                }
            });
        }
    }

    /// Was geschehen ist, für alle oben auf der Karte
    fn narration(&mut self, ctx: &Context, shell: &mut Shell, s: &Session, map: Rect) {
        if !s.ready {
            return;
        }
        let list = wishes::list(&s.state);
        let now = ctx.input(|i| i.time);
        let done = || list.iter().filter(|w| w.status == DONE);
        // was schon vorher geschehen war, bleibt still
        let spoken = || s.state.log.values().filter(|e| e.kind == "story" && e.name == pnp_core::NARRATOR && !e.hidden);
        let seen = self.seen.get_or_insert_with(|| done().map(|w| w.id.clone()).chain(spoken().map(|e| e.id.clone())).collect());
        for w in done() {
            if seen.insert(w.id.clone()) && !w.result.is_empty() && (s.is_gm() || w.scene == s.state.scene) {
                self.told = Some((w.id.clone(), now));
            }
        }
        // Erzählungen der Spielleitung: die jüngste zählt
        if let Some(e) = spoken().max_by_key(|e| e.n) {
            if seen.insert(e.id.clone()) {
                self.told = Some((e.id.clone(), now));
            }
        }
        let Some((id, since)) = self.told.clone() else { return };
        let wish = list.iter().find(|w| w.id == id);
        let tale = spoken().find(|e| e.id == id);
        // lange Erzählungen bleiben länger stehen
        let stay = tale.map_or(TOLD, |e| (e.text.chars().count() as f64 * 0.09).clamp(TOLD, 40.0));
        if (wish.is_none() && tale.is_none()) || now - since >= stay {
            self.told = None;
            return;
        }
        let t = widgets::appear(ctx, Id::unique(("erzaehlung", &id)), 0.35);
        let width = (map.width() - 190.0).clamp(240.0, 520.0);
        let mut close = false;
        overlay(ctx, "vorhaben_erzaehlung", Align2::CENTER_TOP, egui::pos2(map.center().x, map.top() + 60.0), |ui| {
            ui.multiply_opacity(t);
            widgets::frame(ui, 16, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    match wish {
                        Some(w) => {
                            let (verdict, color) = match w.success {
                                Some(false) => ("Misslungen", theme::EMBER),
                                _ => ("Gelungen", theme::MOSS),
                            };
                            ui.label(RichText::new(name_of(s, &w.char)).font(head(18.0)).color(theme::BRASS_HI));
                            ui.label(RichText::new(verdict).font(bold(13.0)).color(color));
                        }
                        None => drop(ui.label(RichText::new(pnp_core::NARRATOR).font(head(18.0)).color(theme::BRASS_HI))),
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = btn("Weiter").small().ghost().show(ui, &mut shell.art).clicked();
                    });
                });
                if let Some(w) = wish {
                    words(ui, format!("„{}“", w.text), 13.5, theme::INK_2);
                    words(ui, w.result.as_str(), 17.0, theme::INK);
                } else if let Some(e) = tale {
                    words(ui, e.text.as_str(), 17.0, theme::INK);
                }
            });
        });
        if close {
            self.told = None;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((since + stay - now).max(0.1)));
    }

    /// Die Karte der Spielleitung: ältestes offenes Vorhaben zuerst.
    fn card(&mut self, ctx: &Context, shell: &mut Shell, s: &mut Session, map: Rect) {
        let waiting = shell.ki.wishes().len();
        if waiting == 0 {
            return;
        }
        let ready = s.lage.ready;
        let (mut accept, mut discard, mut again) = (false, false, false);
        let mut id = String::new();
        // der Vorschlag der KI rückt von selbst nach, solange niemand auf der Karte liest oder ändert
        let busy = ctx.pointer_hover_pos().zip(self.card_at).is_some_and(|(p, r)| r.contains(p));
        if let Some(card) = shell.ki.wishes().first_mut() {
            if !busy && !card.edited && self.editing.as_deref() != Some(card.wish.id.as_str()) {
                card.take_offer();
            }
        }
        let window = egui::Window::new("Vorhaben")
            .id(Id::unique("vorhaben_karte"))
            .title_bar(false)
            .frame(egui::Frame::NONE)
            // rechts oben, damit ein offenes Gespräch links frei bleibt
            .default_pos(egui::pos2((map.right() - 440.0).max(map.left() + 90.0), map.top() + 56.0))
            .resizable(false)
            .show(ctx, |ui| {
                widgets::frame(ui, 16, |ui| {
                    ui.set_width(390.0_f32.min((map.width() - 130.0).max(280.0)));
                    let Some(card) = shell.ki.wishes().first_mut() else { return };
                    id.clone_from(&card.wish.id);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} will:", name_of(s, &card.wish.char))).font(head(18.0)).color(theme::BRASS_HI));
                        if waiting > 1 {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                widgets::hint(ui, format!("+{} weitere", waiting - 1));
                            });
                        }
                    });
                    words(ui, format!("„{}“", card.wish.text), 16.0, theme::INK);
                    if card.thinking {
                        words(ui, "Die KI überlegt … (du kannst auch schon selbst entscheiden)", 13.5, theme::BRASS);
                        widgets::keep_moving(ui.ctx());
                    } else if card.offered.is_some() {
                        if btn("Vorschlag der KI übernehmen").icon("sparkles").small().show(ui, &mut shell.art).clicked() {
                            card.take_offer();
                        }
                    } else if card.ai {
                        widgets::hint(ui, "Vorschlag der KI");
                    } else {
                        widgets::hint(ui, "Vorschlag nach Stichwörtern");
                    }
                    widgets::divider(ui);
                    let editing = self.editing.as_deref() == Some(card.wish.id.as_str());
                    let height = (ui.ctx().content_rect().height() - 360.0).max(160.0);
                    egui::ScrollArea::vertical().id_salt("vorhaben-plan").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                        if editing {
                            form(ui, &mut shell.art, s, card);
                        } else {
                            summary(ui, s, card);
                        }
                        if let Some(warning) = wish::warning(&s.state, &card.wish, &card.plan.aim) {
                            words(ui, warning, 13.5, theme::EMBER);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        accept = btn("Annehmen").icon("check-mark").small().primary().show(ui, &mut shell.art).clicked();
                        if btn(if editing { "Fertig" } else { "Ändern" }).small().show(ui, &mut shell.art).clicked() {
                            self.editing = (!editing).then(|| card.wish.id.clone());
                        }
                        discard = btn("Verwerfen").small().ghost().show(ui, &mut shell.art).clicked();
                        if ready && !card.thinking && card.offered.is_none() {
                            again = btn("KI fragen").small().ghost().tip("Noch einen Vorschlag holen").show(ui, &mut shell.art).clicked();
                        }
                    });
                });
            });
        self.card_at = window.map(|w| w.response.rect);
        if accept {
            shell.ki.accept_wish(&id, s);
        }
        if discard {
            shell.ki.discard_wish(&id, s);
        }
        if again {
            shell.ki.ask_wish_again(&id, s);
        }
    }
}

fn check_label(check: Option<&Check>) -> String {
    check.map_or_else(|| "keine Probe".into(), |c| check_name(&c.kind, &c.what))
}

fn dc_label(dc: i32) -> String {
    let name = DIFFICULTIES.iter().find(|d| d.1 == dc).map(|d| d.0);
    name.map_or_else(|| format!("Zielwert {dc}"), |n| format!("{n} ({dc})"))
}

/// Die Karte zum Lesen
fn summary(ui: &mut Ui, s: &Session, card: &Card) {
    let (plan, w) = (&card.plan, &card.wish);
    words(ui, format!("Ziel: {}", wish::aim_label(&s.state, w, &plan.aim)), 14.0, theme::INK_2);
    let check = match &plan.check {
        Some(c) => format!("Probe: {}, {}{}", check_label(Some(c)), dc_label(c.dc), if c.secret { ", geheim" } else { "" }),
        None => "Keine Probe – es gelingt einfach.".into(),
    };
    words(ui, check, 15.5, theme::INK);
    let side = |ui: &mut Ui, title: &str, color, effects: &[Effect], told: &str| {
        ui.add_space(3.0);
        ui.label(RichText::new(title).font(bold(13.5)).color(color));
        if effects.is_empty() {
            words(ui, "• nur Erzählung", 14.0, theme::INK_2);
        }
        for effect in effects {
            words(ui, format!("• {}", wish::label(&s.state, w, &plan.aim, effect)), 14.5, theme::INK);
        }
        if !told.is_empty() {
            words(ui, format!("„{told}“"), 13.5, theme::INK_2);
        }
    };
    let title = if plan.check.is_some() { "Bei Erfolg" } else { "Es geschieht" };
    side(ui, title, theme::MOSS, &plan.success, &plan.ok_text);
    if plan.check.is_some() {
        side(ui, "Bei Fehlschlag", theme::EMBER, &plan.failure, &plan.fail_text);
    }
}

/// Die Karte zum Ändern: alles nur aus dem, was das Spiel anbietet.
fn form(ui: &mut Ui, art: &mut Art, s: &Session, card: &mut Card) {
    let before = card.plan.clone();
    let w = &card.wish;
    let plan = &mut card.plan;
    widgets::label(ui, "Ziel");
    let aims = wish::aims(&s.state, w);
    let current = wish::aim_label(&s.state, w, &plan.aim);
    let mut aim = plan.aim.clone();
    widgets::combo(ui, "vorhaben-ziel", 250.0, &current, |ui| {
        for (value, label) in &aims {
            ui.selectable_value(&mut aim, value.clone(), label);
        }
    });
    if aim != plan.aim {
        plan.aim = aim;
        let offered: Vec<Effect> = wish::offer(&s.state, w, &plan.aim).into_iter().map(|c| c.effect).collect();
        plan.success.retain(|e| offered.contains(e));
        plan.failure.retain(|e| offered.contains(e));
    }
    widgets::label(ui, "Probe");
    ui.horizontal(|ui| {
        let checks = wish::checks();
        widgets::combo(ui, "vorhaben-probe", 160.0, &check_label(plan.check.as_ref()), |ui| {
            if ui.selectable_label(plan.check.is_none(), "keine Probe").clicked() {
                plan.check = None;
            }
            for (kind, what, name) in &checks {
                let on = plan.check.as_ref().is_some_and(|c| c.what == *what && c.kind == *kind);
                if ui.selectable_label(on, name).clicked() && !on {
                    let (dc, secret) = plan.check.as_ref().map_or((15, false), |c| (c.dc, c.secret));
                    plan.check = Some(Check { kind: kind.clone(), what: what.clone(), tag: String::new(), dc, secret });
                }
            }
        });
        if let Some(c) = &mut plan.check {
            widgets::combo(ui, "vorhaben-schwer", 160.0, &dc_label(c.dc), |ui| {
                for (name, dc) in DIFFICULTIES {
                    ui.selectable_value(&mut c.dc, dc, format!("{name} ({dc})"));
                }
            });
        }
    });
    if let Some(c) = &mut plan.check {
        widgets::toggle(ui, &mut c.secret, "Zielwert verdeckt");
    }
    let offers = wish::offer(&s.state, w, &plan.aim);
    let labels: Vec<(Effect, String)> = offers.iter().map(|c| (c.effect.clone(), c.label.clone())).collect();
    let mut side = |ui: &mut Ui, id: &str, title: &str, effects: &mut Vec<Effect>, told: &mut String| {
        ui.add_space(4.0);
        widgets::label(ui, title);
        let mut remove = None;
        for (i, effect) in effects.iter().enumerate() {
            ui.horizontal(|ui| {
                if btn("").icon("cross-mark").ghost().small().tip("Folge streichen").show(ui, art).clicked() {
                    remove = Some(i);
                }
                words(ui, wish::label(&s.state, w, &plan.aim, effect), 14.5, theme::INK);
            });
        }
        if let Some(i) = remove {
            effects.remove(i);
        }
        if effects.len() < 4 {
            widgets::combo(ui, id, 250.0, "Folge hinzufügen …", |ui| {
                for (effect, label) in labels.iter().filter(|l| !effects.contains(&l.0)).collect::<Vec<_>>() {
                    if ui.selectable_label(false, label).clicked() {
                        effects.push(effect.clone());
                    }
                }
            });
        }
        area(ui, told, "Eigener Erzähltext (leer: erzählt wird, was eintritt)", 2);
    };
    let checked = plan.check.is_some();
    let (mut success, mut ok_text) = (std::mem::take(&mut plan.success), std::mem::take(&mut plan.ok_text));
    side(ui, "vorhaben-erfolg", if checked { "Bei Erfolg" } else { "Es geschieht" }, &mut success, &mut ok_text);
    (plan.success, plan.ok_text) = (success, ok_text);
    if checked {
        let (mut failure, mut fail_text) = (std::mem::take(&mut plan.failure), std::mem::take(&mut plan.fail_text));
        side(ui, "vorhaben-fehlschlag", "Bei Fehlschlag", &mut failure, &mut fail_text);
        (plan.failure, plan.fail_text) = (failure, fail_text);
    }
    if card.plan != before {
        card.edited = true;
    }
}
