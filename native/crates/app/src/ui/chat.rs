//! Protokoll, Chat, Flüstern und Würfeln (wie js/ui/chat.js).
use super::Shell;
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use crate::design::{self as widgets, btn, roll::Mood};
use egui::{vec2, Color32, Key, Rect, Ui, Vec2};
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
    /// niedriges Fenster: dann bleibt das Würfelbrett zu, damit man den Chat noch lesen kann
    low: bool,
    count: i32,
    bonus: i32,
    advantage: i8,
    hidden: Option<bool>,
    /// zuletzt gesehene Vorgabe vom Reiter „Tisch“
    hidden_default: bool,
    limit: usize,
    /// Einträge ab dieser Nummer sind neu und gleiten herein
    seen: Option<f64>,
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

pub fn mood(r: &RollResult) -> Mood {
    match (r.ok, r.crit.as_deref()) {
        (_, Some("hit")) => Mood::Triumph,
        (_, Some("miss")) => Mood::Doom,
        (Some(true), _) => Mood::Good,
        (Some(false), _) => Mood::Bad,
        _ => Mood::Plain,
    }
}

/// Alle Würfel eines Wurfs mit ihrer Seitenzahl.
pub fn dice(r: &RollResult) -> impl Iterator<Item = (&Sides, &Die)> {
    r.groups.iter().flat_map(|g| g.dice.iter().map(move |d| (&g.sides, d)))
}

fn time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

/// Die gefallenen Würfel als kleine Körper.
fn chips(ui: &mut Ui, r: &RollResult, color: Color32) {
    let kit = widgets::kit(ui.ctx());
    let ppp = ui.ctx().pixels_per_point();
    let many = dice(r).count() > 6;
    let side = if many { 27.0 } else { 34.0 };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for (sides, d) in dice(r).take(40) {
            let (n, name) = match sides {
                Sides::N(n) => (*n, format!("W{n}: {}", d.v)),
                Sides::F(_) => (0, "Fate-Würfel".to_string()),
            };
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
            let (tone, glow) = match (d.ok, n, d.v) {
                (Some(true), ..) | (_, 20, 20) if !d.drop => (color, Some(theme::MOSS)),
                (Some(false), ..) | (_, 20, 1) if !d.drop => (color, Some(theme::EMBER)),
                _ => (color, None),
            };
            if let Some(g) = glow {
                kit.shine(ui.painter(), rect.center(), rect.size() * 0.8, g, 0.75);
            }
            let tex = kit.die_icon(ui.ctx(), n, d.v, tone, side * 1.22 * ppp);
            let tint = if d.drop { Color32::from_white_alpha(80) } else { Color32::WHITE };
            widgets::sprite(ui.painter(), &tex, rect.center(), Vec2::splat(side * 1.22), 0.0, tint);
            resp.on_hover_text(if d.drop { format!("{name} (zählt nicht)") } else { name });
        }
    });
}

fn entry(ui: &mut Ui, shell: &mut Shell, s: &Session, e: &LogEntry, rolling: bool) {
    let state = &s.state;
    let text = |ui: &mut Ui, t: &str, color: Color32| {
        ui.add(egui::Label::new(egui::RichText::new(t).font(body(15.5)).color(color)).wrap().selectable(true));
    };
    match e.kind.as_str() {
        "sys" => {
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(&e.text).font(body(13.5)).color(theme::INK_2).italics()).wrap());
                if let Some(show) = &e.show {
                    if btn("Zeigen").small().ghost().show(ui, &mut shell.art).clicked() {
                        shell.toasts.wanted = Some(show.clone());
                    }
                }
            });
        }
        "story" => {
            let under = ui.painter().add(egui::Shape::Noop);
            let out = egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 15)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !e.name.is_empty() {
                    ui.label(egui::RichText::new(&e.name).font(head(18.0)).color(Color32::from_rgb(0x5b, 0x2a, 0x14)));
                }
                text(ui, &e.text, theme::PARCH_INK);
            });
            let kit = widgets::kit(ui.ctx());
            ui.painter().set(under, widgets::parchment(&kit, out.response.rect, 30.0));
        }
        _ => {
            let mine = e.from == s.me();
            let who = if e.color.is_empty() { theme::BRASS } else { theme::hex(&e.color) };
            let whisper = e.to.is_some();
            let (top, bottom) = if whisper { ((0x2c, 0x24, 0x44), (0x17, 0x12, 0x26)) } else if e.hidden { ((0x26, 0x26, 0x28), (0x13, 0x13, 0x14)) } else { ((0x20, 0x2a, 0x29), (0x12, 0x18, 0x18)) };
            let under = ui.painter().add(egui::Shape::Noop);
            let out = egui::Frame::new().inner_margin(egui::Margin { left: 11, right: 8, top: 5, bottom: 6 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(c) = state.chars.get(&e.as_char).filter(|c| !c.art.is_empty()) {
                        let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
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
                            if rolling {
                                ui.label(egui::RichText::new("Die Würfel rollen …").font(body(13.5)).color(theme::BRASS_HI).italics());
                            } else {
                                chips(ui, r, who);
                            }
                        });
                        ui.vertical_centered(|ui| {
                            if rolling {
                                return;
                            }
                            let color = mood(r).glow();
                            let at = ui.next_widget_position() + vec2(0.0, 20.0);
                            widgets::kit(ui.ctx()).shine(ui.painter(), at, vec2(46.0, 34.0), color, 0.22);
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
            let c = |(r, g, b): (u8, u8, u8)| Color32::from_rgb(r, g, b);
            ui.painter().set(
                under,
                egui::Shape::Vec(vec![
                    egui::Shape::rect_filled(r.translate(vec2(0.0, 2.0)), 2, Color32::from_black_alpha(110)),
                    widgets::gradient(r, c(top), c(bottom)),
                    widgets::gradient_h(Rect::from_min_size(r.min, vec2(r.width() * 0.5, r.height())), widgets::light(who, 0.13), Color32::TRANSPARENT),
                    egui::Shape::rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), 0, who),
                ]),
            );
            widgets::corners(ui.painter(), r, 6.0, egui::Stroke::new(1.3, theme::LINE_2));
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
            if btn("").icon("rolling-dices").small().on(self.tray).tip("Würfelbrett").show(ui, &mut shell.art).clicked() {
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
        // Würfelteller aus Holz
        let color = theme::hex(if s.is_gm() || shell.prefs.color.is_empty() { "#e9b949" } else { &shell.prefs.color });
        let (tray, _) = ui.allocate_exact_size(vec2(ui.available_width(), 70.0), egui::Sense::hover());
        let kit = widgets::kit(ui.ctx());
        let p = ui.painter();
        p.add(widgets::tile(&kit.table, tray, tray.min, 300.0, Color32::from_rgb(205, 190, 178)));
        p.add(widgets::inner_shadow(tray, 16.0, Color32::from_black_alpha(190)));
        p.add(kit.button.shape(tray, 14.0, Color32::WHITE));
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(tray.shrink2(vec2(9.0, 5.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        inside.spacing_mut().item_spacing.x = 0.0;
        let w = inside.available_width() / 7.0;
        for sides in [4u32, 6, 8, 10, 12, 20, 100] {
            let text = format!("{}W{sides}{signed} würfeln", self.count);
            if widgets::die_button(&mut inside, sides, vec2(w, 60.0), color, &text).clicked() {
                let f = format!("{}d{sides}{signed}", self.count);
                self.roll(s, shell, &f, None, out);
            }
        }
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
            let r = widgets::field(ui, widgets::input(&mut self.formula, "Eigene Formel, z. B. 4W6kh3").desired_width(ui.available_width() - 104.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (btn("Würfeln").show(ui, &mut shell.art).clicked() || enter) && !self.formula.trim().is_empty() {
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
            widgets::combo(ui, "sprecher", w, &speaker, |ui| {
                ui.selectable_value(&mut self.speaker, String::new(), me);
                for c in &chars {
                    ui.selectable_value(&mut self.speaker, c.id.clone(), format!("Als {}", c.name));
                }
            });
            let target = targets.iter().find(|t| t.0 == self.whisper).map_or("An alle".to_string(), |t| format!("Flüstern: {}", t.1));
            widgets::combo(ui, "empfänger", w, &target, |ui| {
                ui.selectable_value(&mut self.whisper, String::new(), "An alle");
                for (id, name) in &targets {
                    ui.selectable_value(&mut self.whisper, id.clone(), format!("Flüstern: {name}"));
                }
            });
        });
        ui.horizontal(|ui| {
            let hint = if self.whisper.is_empty() { "Sag etwas … (/w 2W6 würfelt)" } else { "Flüstern …" };
            let r = widgets::field(ui, widgets::input(&mut self.draft, hint).char_limit(4000).desired_width(ui.available_width() - 68.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if btn("").icon("paper-plane").primary().tip("Senden").show(ui, &mut shell.art).clicked() || enter {
                self.send(s, shell, out);
                r.request_focus();
            }
        });
    }

    /// `rolling` = Eintrag, dessen Würfel noch rollen.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, rolling: Option<&str>, out: &mut Vec<Value>) {
        // Ändert sich die Vorgabe unter „Tisch“, gilt sie wieder
        let default = s.is_gm() && s.state.settings.gm_rolls_hidden;
        if default != std::mem::replace(&mut self.hidden_default, default) {
            self.hidden = None;
        }
        let low = ui.available_height() < 460.0;
        if low != std::mem::replace(&mut self.low, low) {
            self.tray = !low;
        }
        egui::Panel::bottom("eingabe").resizable(false).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 2, right: 2, top: 0, bottom: 6 })).show(ui, |ui| {
            widgets::divider(ui);
            self.tray(ui, shell, s, out);
            ui.add_space(4.0);
            self.composer(ui, shell, s, out);
        });
        egui::ScrollArea::vertical().id_salt("protokoll").auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 3, right: 9, top: 6, bottom: 6 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut all: Vec<&LogEntry> = s.state.log.values().collect();
                all.sort_by_key(|e| e.n);
                if all.len() > self.limit && btn("Ältere zeigen").small().ghost().show(ui, &mut shell.art).clicked() {
                    self.limit += SHOWN;
                }
                if all.is_empty() {
                    widgets::hint(ui, "Noch ist es still am Tisch.");
                }
                let last = all.last().map_or(0.0, |e| e.n as f64);
                let seen = *self.seen.get_or_insert(last);
                for e in &all[all.len().saturating_sub(self.limit)..] {
                    let rolling = rolling == Some(e.id.as_str());
                    ui.push_id(&e.id, |ui| {
                        if e.n as f64 > seen {
                            widgets::slide_in(ui, "neu", vec2(46.0, 0.0), |ui| entry(ui, shell, s, e, rolling));
                        } else {
                            entry(ui, shell, s, e, rolling);
                        }
                    });
                }
            });
        });
    }
}
