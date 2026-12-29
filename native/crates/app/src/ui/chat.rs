//! Protokoll, Chat, Flüstern und Würfeln (wie js/ui/chat.js).
use super::Shell;
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use crate::widgets::{self, btn};
use egui::{pos2, vec2, Color32, Key, Ui};
use pnp_core::dice::{pretty, Die, RollResult, Sides};
use pnp_core::{Campaign, LogEntry};
use serde_json::{json, Value};

const SHOWN: usize = 150;

#[derive(Default)]
pub struct Chat {
    draft: String,
    speaker: String,
    whisper: String,
    formula: String,
    tray: bool,
    count: i32,
    bonus: i32,
    advantage: i8,
    hidden: Option<bool>,
    limit: usize,
}

fn name_of(s: &Campaign, id: &str) -> String {
    if id == "gm" {
        return "Spielleitung".into();
    }
    s.players.get(id).map_or_else(|| "jemand".into(), |p| p.name.clone())
}

pub fn num(v: f64) -> String {
    pnp_core::util::fmt_num(v).replace('.', ",")
}

pub fn verdict(r: &RollResult) -> &'static str {
    match (r.ok, r.crit.as_deref()) {
        (Some(true), _) => "Geschafft",
        (Some(false), _) => "Misslungen",
        (_, Some("hit")) => "Volltreffer!",
        (_, Some("miss")) => "Patzer!",
        _ => "",
    }
}

pub fn face(sides: &Sides, v: i64) -> String {
    match sides {
        Sides::F(_) => if v > 0 { "+" } else if v < 0 { "−" } else { "0" }.into(),
        Sides::N(_) => v.to_string(),
    }
}

/// Alle Würfel eines Wurfs mit ihrer Seitenzahl.
pub fn dice(r: &RollResult) -> impl Iterator<Item = (&Sides, &Die)> {
    r.groups.iter().flat_map(|g| g.dice.iter().map(move |d| (&g.sides, d)))
}

fn time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

fn chips(ui: &mut Ui, r: &RollResult) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for (sides, d) in dice(r).take(40) {
            let d20 = matches!(sides, Sides::N(20));
            let color = if d.drop {
                theme::INK_2.gamma_multiply(0.5)
            } else if d.ok == Some(true) || (d20 && d.v == 20) {
                theme::MOSS
            } else if d.ok == Some(false) || (d20 && d.v == 1) {
                theme::EMBER
            } else {
                theme::INK
            };
            let g = ui.painter().layout_no_wrap(face(sides, d.v), bold(13.5), color);
            let (rect, resp) = ui.allocate_exact_size(vec2((g.size().x + 8.0).max(21.0), 20.0), egui::Sense::hover());
            ui.painter().rect(rect, 3, theme::FIELD, egui::Stroke::new(1.0, theme::LINE), egui::StrokeKind::Inside);
            let at = rect.center() - g.size() / 2.0;
            if d.drop {
                ui.painter().line_segment([pos2(rect.left() + 3.0, rect.center().y), pos2(rect.right() - 3.0, rect.center().y)], egui::Stroke::new(1.0, color));
            }
            ui.painter().galley(at, g, color);
            resp.on_hover_text(match sides {
                Sides::F(_) => "Fate-Würfel".to_string(),
                Sides::N(n) => format!("W{n}"),
            });
        }
    });
}

fn entry(ui: &mut Ui, shell: &mut Shell, s: &Session, e: &LogEntry) {
    let state = &s.state;
    let text = |ui: &mut Ui, t: &str, color: Color32| {
        ui.add(egui::Label::new(egui::RichText::new(t).font(body(15.5)).color(color)).wrap().selectable(true));
    };
    match e.kind.as_str() {
        "sys" => {
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(&e.text).font(body(13.5)).color(theme::INK_2).italics()).wrap());
            });
        }
        "story" => {
            egui::Frame::new().fill(theme::PARCH).corner_radius(3).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !e.name.is_empty() {
                    ui.label(egui::RichText::new(&e.name).font(head(18.0)).color(Color32::from_rgb(0x5b, 0x2a, 0x14)));
                }
                text(ui, &e.text, theme::PARCH_INK);
            });
        }
        _ => {
            let mine = e.from == s.me();
            let who = if e.color.is_empty() { theme::BRASS } else { theme::hex(&e.color) };
            let whisper = e.to.is_some();
            let fill = if whisper { Color32::from_rgb(0x1d, 0x19, 0x2a) } else if e.hidden { Color32::from_rgb(0x1a, 0x1a, 0x1a) } else { Color32::from_rgb(0x1e, 0x24, 0x22) };
            let out = egui::Frame::new().fill(fill).corner_radius(3).inner_margin(egui::Margin { left: 11, right: 8, top: 5, bottom: 6 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(c) = state.chars.get(&e.as_char).filter(|c| !c.art.is_empty()) {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                        shell.art.face(ui.painter(), &c.art, &e.color, &e.name, rect);
                    }
                    ui.label(egui::RichText::new(&e.name).font(bold(14.5)).color(who));
                    let mut note = Vec::new();
                    if e.from == "gm" && !e.as_char.is_empty() {
                        note.push("gespielt von der Spielleitung".to_string());
                    }
                    if let Some(to) = &e.to {
                        let names: Vec<String> = to.keys().filter(|id| **id != e.from).map(|id| if id == s.me() { "dich".into() } else { name_of(state, id) }).collect();
                        note.push(format!("flüstert an {}", names.join(", ")));
                    }
                    if e.hidden {
                        note.push(if s.is_gm() && mine { "nur für dich".into() } else { "verdeckt".into() });
                    }
                    note.push(time(e.at));
                    ui.label(egui::RichText::new(note.join(" · ")).font(body(12.5)).color(theme::INK_2));
                });
                if e.kind == "table" {
                    text(ui, &e.text, theme::INK);
                } else if let Some(r) = &e.roll {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 74.0;
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            let label = if !e.text.is_empty() { e.text.as_str() } else { r.label.as_deref().unwrap_or("Wurf") };
                            ui.add(egui::Label::new(egui::RichText::new(label).font(bold(15.0)).color(theme::INK)).wrap());
                            let dc = r.dc.filter(|_| r.success.is_none()).map_or(String::new(), |d| format!(" gegen {}", num(d)));
                            ui.label(egui::RichText::new(format!("{}{dc}", pretty(&r.formula))).font(egui::FontId::monospace(12.0)).color(theme::INK_2));
                            chips(ui, r);
                        });
                        ui.vertical_centered(|ui| {
                            let color = match (r.ok, r.crit.as_deref()) {
                                (Some(true), _) | (_, Some("hit")) => theme::MOSS,
                                (Some(false), _) | (_, Some("miss")) => theme::EMBER,
                                _ => theme::BRASS_HI,
                            };
                            ui.label(egui::RichText::new(num(r.total)).font(head(32.0)).color(color));
                            if r.success.is_some() {
                                ui.label(egui::RichText::new(if r.total == 1.0 { "Erfolg" } else { "Erfolge" }).font(body(12.0)).color(theme::INK_2));
                            }
                            if !verdict(r).is_empty() {
                                ui.label(egui::RichText::new(verdict(r)).font(bold(12.0)).color(color));
                            }
                        });
                    });
                } else if e.emote {
                    ui.add(egui::Label::new(egui::RichText::new(&e.text).font(body(15.5)).color(theme::INK).italics()).wrap());
                } else {
                    text(ui, &e.text, theme::INK);
                }
            });
            let r = out.response.rect;
            ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(3.0, r.height())), 2, who);
        }
    }
}

impl Chat {
    pub fn new() -> Chat {
        Chat { count: 1, limit: SHOWN, tray: true, ..Chat::default() }
    }

    fn own_chars(s: &Session) -> impl Iterator<Item = &pnp_core::Char> {
        s.state.chars.values().filter(|c| s.is_gm() || c.owners.get(s.me()) == Some(&true))
    }

    /// Würfelt; braucht die Formel @Werte, wird die gewählte (oder einzige eigene) Figur genommen.
    fn roll(&mut self, s: &Session, shell: &mut Shell, formula: &str, label: Option<&str>, out: &mut Vec<Value>) -> bool {
        let mut f = formula.trim().to_string();
        if self.advantage != 0 {
            let keep = if self.advantage > 0 { "2d20kh1" } else { "2d20kl1" };
            for one in ["1d20", "1w20", "d20", "w20"] {
                if f.to_lowercase().starts_with(one) && !f[one.len()..].starts_with(|c: char| c.is_ascii_digit() || c == 'k') {
                    f = format!("{keep}{}", &f[one.len()..]);
                    break;
                }
            }
        }
        if let Some(error) = pnp_core::dice::check(&f) {
            shell.toasts.error(error);
            return false;
        }
        let mut who = self.speaker.clone();
        if who.is_empty() && f.contains('@') {
            if !s.is_gm() {
                who = Self::own_chars(s).next().map(|c| c.id.clone()).unwrap_or_default();
            }
            if who.is_empty() {
                shell.toasts.error("Wähle zuerst, mit welcher Figur du würfelst.");
                return false;
            }
        }
        let hidden = self.hidden.unwrap_or(s.is_gm() && s.state.settings.gm_rolls_hidden);
        let mut a = json!({ "type": "roll", "formula": f, "hidden": hidden });
        if !who.is_empty() {
            a["char"] = who.into();
        }
        if let Some(l) = label.filter(|l| !l.is_empty()) {
            a["label"] = l.into();
        }
        self.advantage = 0;
        out.push(a);
        true
    }

    fn send(&mut self, s: &Session, shell: &mut Shell, out: &mut Vec<Value>) {
        let raw = self.draft.trim().to_string();
        if raw.is_empty() {
            return;
        }
        let chat = |text: &str, to: Option<&str>, speaker: &str, emote: bool| {
            let mut a = json!({ "type": "chat", "text": text });
            if let Some(id) = to.filter(|t| !t.is_empty()) {
                let mut m = serde_json::Map::new();
                m.insert(id.to_string(), true.into());
                a["to"] = m.into();
            }
            if !speaker.is_empty() {
                a["as"] = speaker.into();
            }
            if emote {
                a["emote"] = true.into();
            }
            a
        };
        let mut ok = true;
        if let Some(cmd) = raw.strip_prefix('/') {
            let (name, rest) = cmd.split_once(char::is_whitespace).map_or((cmd, ""), |(a, b)| (a, b.trim()));
            match name.to_lowercase().as_str() {
                "r" | "w" | "wurf" => {
                    let (f, label) = rest.split_once('#').map_or((rest, ""), |(a, b)| (a, b.trim()));
                    ok = self.roll(s, shell, f, Some(label), out);
                }
                "me" => out.push(chat(rest, Some(&self.whisper), &self.speaker, true)),
                "gm" | "sl" => out.push(chat(rest, Some("gm"), &self.speaker, false)),
                "f" | "fl" => {
                    let low = rest.to_lowercase();
                    let hit = s.state.players.values().filter(|p| low.starts_with(&format!("{} ", p.name.to_lowercase()))).max_by_key(|p| p.name.len());
                    match hit {
                        Some(p) => {
                            let text: String = rest.chars().skip(p.name.chars().count() + 1).collect();
                            out.push(chat(&text, Some(&p.id), &self.speaker, false));
                        }
                        None => {
                            shell.toasts.error("So geht es: /f Name Nachricht");
                            ok = false;
                        }
                    }
                }
                _ => {
                    shell.toasts.info("/w 2W6+1 würfelt · /me lacht · /sl geheim an die Spielleitung · /f Name flüstert");
                    ok = false;
                }
            }
        } else {
            out.push(chat(&raw, Some(&self.whisper), &self.speaker, false));
        }
        if ok {
            self.draft.clear();
        }
    }

    fn tray(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            if btn("").icon("rolling-dices").ghost().small().on(self.tray).tip("Würfelbrett").show(ui, &mut shell.art).clicked() {
                self.tray = !self.tray;
            }
            for q in &s.state.system.quick {
                if btn(&pretty(q)).small().show(ui, &mut shell.art).clicked() {
                    self.roll(s, shell, q, None, out);
                }
            }
        });
        if !self.tray {
            return;
        }
        let signed = match self.bonus {
            0 => String::new(),
            b if b > 0 => format!("+{b}"),
            b => b.to_string(),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let w = (ui.available_width() - 18.0) / 7.0;
            for sides in [4u32, 6, 8, 10, 12, 20, 100] {
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), egui::Sense::click());
                let hot = resp.hovered();
                die_shape(ui.painter(), rect.center(), 21.0, sides, &sides.to_string(), if hot { theme::BRASS_HI } else { theme::BRASS }, if hot { 1.0 } else { 0.75 });
                if resp.on_hover_text(format!("{}W{sides}{signed} würfeln", self.count)).clicked() {
                    let f = format!("{}d{sides}{signed}", self.count);
                    self.roll(s, shell, &f, None, out);
                }
            }
        });
        ui.horizontal(|ui| {
            for (label, value, min, max) in [("Anzahl", &mut self.count, 1, 30), ("Bonus", &mut self.bonus, -50, 50)] {
                ui.label(egui::RichText::new(label).color(theme::INK_2));
                if btn("−").small().show(ui, &mut shell.art).clicked() {
                    *value = (*value - 1).max(min);
                }
                ui.label(egui::RichText::new(if label == "Bonus" && *value > 0 { format!("+{value}") } else { value.to_string() }).font(bold(16.0)));
                if btn("+").small().show(ui, &mut shell.art).clicked() {
                    *value = (*value + 1).min(max);
                }
                ui.add_space(6.0);
            }
        });
        ui.horizontal(|ui| {
            widgets::segmented(ui, &mut self.advantage, &[(-1, "Nachteil"), (0, "Normal"), (1, "Vorteil")]);
            let hidden = self.hidden.unwrap_or(s.is_gm() && s.state.settings.gm_rolls_hidden);
            let tip = if s.is_gm() { "Ergebnis siehst nur du" } else { "Ergebnis sehen nur du und die Spielleitung" };
            if btn("Verdeckt").icon(if hidden { "sight-disabled" } else { "eyeball" }).small().on(hidden).tip(tip).show(ui, &mut shell.art).clicked() {
                self.hidden = Some(!hidden);
            }
        });
        ui.horizontal(|ui| {
            let r = ui.add(widgets::input(&mut self.formula, "Eigene Formel, z. B. 4W6kh3").desired_width(ui.available_width() - 90.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (btn("Würfeln").small().show(ui, &mut shell.art).clicked() || enter) && !self.formula.trim().is_empty() {
                let f = self.formula.clone();
                self.roll(s, shell, &f, None, out);
            }
        });
    }

    fn composer(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let mut chars: Vec<_> = Self::own_chars(s).collect();
        chars.sort_by_key(|c| c.name.to_lowercase());
        if !chars.iter().any(|c| c.id == self.speaker) {
            self.speaker.clear();
        }
        let mut targets: Vec<(String, String)> = Vec::new();
        if !s.is_gm() {
            targets.push(("gm".into(), "Spielleitung".into()));
        }
        targets.extend(s.state.players.values().filter(|p| p.id != s.me()).map(|p| (p.id.clone(), p.name.clone())));
        if !targets.iter().any(|t| t.0 == self.whisper) {
            self.whisper.clear();
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 8.0) / 2.0;
            let me = if s.is_gm() { "Als Spielleitung" } else { "Als ich selbst" };
            let speaker = chars.iter().find(|c| c.id == self.speaker).map_or(me.to_string(), |c| format!("Als {}", c.name));
            egui::ComboBox::from_id_salt("sprecher").width(w).truncate().selected_text(speaker).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.speaker, String::new(), me);
                for c in &chars {
                    ui.selectable_value(&mut self.speaker, c.id.clone(), format!("Als {}", c.name));
                }
            });
            let target = targets.iter().find(|t| t.0 == self.whisper).map_or("An alle".to_string(), |t| format!("Flüstern: {}", t.1));
            egui::ComboBox::from_id_salt("empfänger").width(w).truncate().selected_text(target).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.whisper, String::new(), "An alle");
                for (id, name) in &targets {
                    ui.selectable_value(&mut self.whisper, id.clone(), format!("Flüstern: {name}"));
                }
            });
        });
        ui.horizontal(|ui| {
            let hint = if self.whisper.is_empty() { "Sag etwas … (/w 2W6 würfelt)" } else { "Flüstern …" };
            let r = ui.add(widgets::input(&mut self.draft, hint).char_limit(4000).desired_width(ui.available_width() - 48.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if btn("").icon("paper-plane").primary().tip("Senden").show(ui, &mut shell.art).clicked() || enter {
                self.send(s, shell, out);
                r.request_focus();
            }
        });
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        egui::Panel::bottom("eingabe").resizable(false).show_separator_line(true).frame(egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 10 })).show(ui, |ui| {
            self.tray(ui, shell, s, out);
            ui.separator();
            self.composer(ui, shell, s, out);
        });
        egui::ScrollArea::vertical().id_salt("protokoll").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            egui::Frame::new().inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut all: Vec<&LogEntry> = s.state.log.values().collect();
                all.sort_by_key(|e| e.n);
                if all.len() > self.limit && btn("Ältere zeigen").small().ghost().show(ui, &mut shell.art).clicked() {
                    self.limit += SHOWN;
                }
                if all.is_empty() {
                    widgets::hint(ui, "Noch ist es still am Tisch.");
                }
                for e in &all[all.len().saturating_sub(self.limit)..] {
                    ui.push_id(&e.id, |ui| entry(ui, shell, s, e));
                }
            });
        });
    }
}

/// Würfelkörper wie im Web: Vieleck mit Zahl.
pub fn die_shape(p: &egui::Painter, c: egui::Pos2, r: f32, sides: u32, value: &str, color: Color32, alpha: f32) {
    let shape: (&[(f32, f32)], f32) = match sides {
        4 => (&[(50.0, 6.0), (96.0, 88.0), (4.0, 88.0)], 66.0),
        6 => (&[(14.0, 14.0), (86.0, 14.0), (86.0, 86.0), (14.0, 86.0)], 52.0),
        8 => (&[(50.0, 3.0), (93.0, 50.0), (50.0, 97.0), (7.0, 50.0)], 52.0),
        10 => (&[(50.0, 3.0), (95.0, 40.0), (50.0, 97.0), (5.0, 40.0)], 50.0),
        12 => (&[(50.0, 4.0), (96.0, 38.0), (79.0, 93.0), (21.0, 93.0), (4.0, 38.0)], 56.0),
        20 => (&[(50.0, 3.0), (92.0, 26.0), (92.0, 74.0), (50.0, 97.0), (8.0, 74.0), (8.0, 26.0)], 55.0),
        _ => (&[(50.0, 4.0), (73.0, 10.0), (90.0, 27.0), (96.0, 50.0), (90.0, 73.0), (73.0, 90.0), (50.0, 96.0), (27.0, 90.0), (10.0, 73.0), (4.0, 50.0), (10.0, 27.0), (27.0, 10.0)], 52.0),
    };
    let at = |x: f32, y: f32| c + vec2(x - 50.0, y - 50.0) * (r / 50.0);
    let pts: Vec<egui::Pos2> = shape.0.iter().map(|&(x, y)| at(x, y)).collect();
    p.add(egui::Shape::convex_polygon(pts, Color32::from_rgb(0x2c, 0x25, 0x1a).gamma_multiply(alpha), egui::Stroke::new(1.5, color)));
    if sides == 20 {
        p.add(egui::Shape::closed_line(vec![at(50.0, 20.0), at(80.0, 71.0), at(20.0, 71.0)], egui::Stroke::new(1.0, color.gamma_multiply(0.45))));
    }
    let size = if value.len() > 2 { r * 0.55 } else { r * 0.72 };
    p.text(at(50.0, shape.1), egui::Align2::CENTER_CENTER, value, head(size), theme::INK);
}
