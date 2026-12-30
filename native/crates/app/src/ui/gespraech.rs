//! Das Gespräch mit einer Figur: Verlauf, Textzeile und Sprechtaste. Es spricht immer nur eine Person.
use super::ki::para;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::{life_data, Spot};
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use egui::{vec2, Align, Context, Layout, RichText, Ui};
use serde_json::{json, Value};

#[derive(Default)]
pub struct Gespraech {
    cid: Option<String>,
    text: String,
    private: bool,
    /// die Sprechtaste gilt nur dem Sprach-Chat
    key_off: bool,
    /// Spielleitung: als welche Heldenfigur sie spricht, leer: als unbekannte Person
    pub speak_as: String,
    /// Wunsch an den Tisch: diesen Laden öffnen
    pub shop: Option<String>,
    /// womit die Figur einen eben angesprochen hat (ihre Sprechblase)
    called: String,
}

/// Wer hinter einer Kennung am Tisch steckt.
fn person(s: &Session, pid: &str) -> String {
    s.state.players.get(pid).filter(|_| pid != "gm").map_or("die Spielleitung".into(), |p| p.name.clone())
}

impl Gespraech {
    pub fn open(&mut self, cid: &str) {
        self.cid = Some(cid.to_string());
        self.text.clear();
        self.called.clear();
    }

    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &mut Session, out: &mut Vec<Value>) {
        let Some(cid) = self.cid.clone() else { return };
        let Some(ch) = s.state.chars.get(&cid) else {
            self.close(shell, s);
            return;
        };
        let (name, art, color, desc) = (ch.name.clone(), ch.art.clone(), ch.color.clone(), ch.desc.clone());
        // Die Spielleitung erkennt es an den KI-Feldern, Mitspieler an `talk`
        let talk = ch.talk || (s.is_gm() && crate::ki::talkable(&s.state, &cid));
        let mut open = true;
        let t = widgets::appear(ctx, egui::Id::unique(("gespraech", &cid)), 0.25);
        egui::Window::new("Gespräch")
            .id(egui::Id::unique("gespraech"))
            .title_bar(false)
            .frame(egui::Frame::NONE)
            .default_pos(ctx.content_rect().left_top() + vec2(90.0, 90.0))
            .resizable(false)
            .show(ctx, |ui| {
                ui.multiply_opacity(t);
                widgets::frame(ui, 18, |ui| {
                    ui.set_width(380.0);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(62.0, 62.0), egui::Sense::hover());
                        widgets::portrait(ui, &mut shell.art, &art, &color, &name, rect);
                        ui.vertical(|ui| {
                            ui.set_width(260.0);
                            ui.label(RichText::new(&name).font(head(21.0)).color(theme::BRASS_HI));
                            para(ui, &desc.chars().take(140).collect::<String>(), theme::INK_2);
                            if let Some(level) = s.lage.trust.get(s.me()).filter(|_| !s.is_gm()).and_then(|t| t.get(&cid)) {
                                para(ui, &format!("{name} {}.", life_data::level_text(usize::from(*level))), theme::MOSS);
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if btn("").icon("cross-mark").ghost().small().tip("Gespräch beenden").show(ui, &mut shell.art).clicked() {
                                open = false;
                            }
                        });
                    });
                    if let Some(say) = s.lage.says.get(&cid).filter(|say| !say.stage && !s.lage.draft.contains_key(&cid)) {
                        self.called.clone_from(&say.text);
                    }
                    self.history(ui, s, &cid, &name);
                    if talk {
                        self.speak(ui, shell, s, &cid, &name, out);
                    } else {
                        widgets::hint(ui, "Mit dieser Figur kann man gerade nicht reden.");
                    }
                });
            });
        if !open {
            self.close(shell, s);
        }
    }

    fn close(&mut self, shell: &mut Shell, s: &mut Session) {
        if let Some(cid) = self.cid.take() {
            shell.ki.drop_recording(&shell.audio);
            s.floor_wish(&cid, false);
        }
    }

    fn history(&self, ui: &mut Ui, s: &Session, cid: &str, name: &str) {
        let mut lines: Vec<_> = s.state.log.values().filter(|e| e.kind == "chat" && (e.to_npc == cid || e.as_char == cid)).collect();
        lines.sort_by_key(|e| e.n);
        egui::ScrollArea::vertical().id_salt("verlauf").max_height(230.0).min_scrolled_height(120.0).stick_to_bottom(true).auto_shrink([false, true]).show(ui, |ui| {
            // die Antwort, während sie entsteht
            let coming = s.lage.draft.get(cid);
            // Antworten stehen schon im Verlauf; Zurufe nur hier
            let called = coming.is_none() && !self.called.is_empty() && !lines.iter().any(|e| e.text.starts_with(self.called.trim_end_matches('…')) || e.text.ends_with(self.called.trim_start_matches('…')));
            if lines.is_empty() && !called && coming.is_none() {
                widgets::hint(ui, format!("Sprich {name} an."));
            }
            for e in lines.iter().skip(lines.len().saturating_sub(40)) {
                let own = e.as_char == cid;
                let whisper = if e.to.is_some() { " (leise)" } else { "" };
                ui.label(RichText::new(format!("{}{whisper}", e.name)).font(bold(13.0)).color(if own { theme::BRASS_HI } else { theme::TEAL }));
                ui.add(egui::Label::new(RichText::new(&e.text).font(body(15.0)).color(theme::INK)).wrap());
            }
            if let Some(coming) = coming {
                ui.label(RichText::new(format!("{name} …")).font(bold(13.0)).color(theme::BRASS_HI));
                ui.add(egui::Label::new(RichText::new(&coming.text).font(body(15.0)).color(theme::INK)).wrap());
            }
            if called {
                ui.label(RichText::new(format!("{name} ruft")).font(bold(13.0)).color(theme::BRASS_HI));
                ui.add(egui::Label::new(RichText::new(&self.called).font(body(15.0)).color(theme::INK)).wrap());
            }
        });
    }

    fn speak(&mut self, ui: &mut Ui, shell: &mut Shell, s: &mut Session, cid: &str, name: &str, out: &mut Vec<Value>) {
        let me = s.me().to_string();
        let spot: Spot = s.lage.npcs.get(cid).cloned().unwrap_or_default();
        let ready = s.lage.ready;
        let ears = s.lage.ears;
        let mine = spot.holder == me;
        // Die Spielleitung darf immer dazwischenreden
        let free = s.is_gm() || spot.holder.is_empty() || mine;
        widgets::divider(ui);
        let phase = match spot.phase.as_str() {
            "listening" => format!("{name} hört zu …"),
            "queued" => "Wartet, bis die vorige Antwort gesprochen ist …".into(),
            "thinking" => format!("{name} überlegt …"),
            "speaking" => format!("{name} spricht …"),
            _ => String::new(),
        };
        if !phase.is_empty() {
            para(ui, &phase, theme::BRASS_HI);
        }
        if mine {
            para(ui, "Du hast das Wort.", theme::MOSS);
        } else if !spot.holder.is_empty() {
            let waiting = spot.waiting.iter().position(|w| *w == me);
            let next = waiting.map_or(String::new(), |i| format!(" Du bist als {}. dran.", i + 1));
            para(ui, &format!("Gerade spricht {} mit {name}.{next}", person(s, &spot.holder)), theme::EMBER);
        }
        if !ready {
            widgets::hint(ui, "Die KI ist gerade nicht bereit – die Spielleitung antwortet selbst.");
        }
        ui.horizontal_wrapped(|ui| {
            if !free && !spot.waiting.contains(&me) && btn("Anstellen").small().primary().show(ui, &mut shell.art).clicked() {
                s.floor_wish(cid, true);
            }
            if (mine || spot.waiting.contains(&me)) && btn("Wort abgeben").small().ghost().show(ui, &mut shell.art).clicked() {
                s.floor_wish(cid, false);
            }
            if s.is_gm() {
                if !spot.phase.is_empty() && btn("Antwort abbrechen").small().show(ui, &mut shell.art).clicked() {
                    shell.ki.skip(&shell.audio);
                }
                if !spot.holder.is_empty() && !mine && btn("Wort entziehen").small().show(ui, &mut shell.art).clicked() {
                    s.floor.pass(cid, std::time::Instant::now());
                }
            }
        });
        if pnp_core::shop::get(&s.state, cid).is_some() && btn("Zum Laden").icon("knapsack").small().show(ui, &mut shell.art).clicked() {
            self.shop = Some(cid.to_string());
        }
        if s.is_gm() {
            self.gm_setup(ui, shell, s);
            self.gm_trust(ui, shell, s, cid, out);
        }
        widgets::toggle(ui, &mut self.private, "Leise (die anderen hören weder mich noch die Antwort)");
        ui.add_enabled_ui(free, |ui| {
            let resp = widgets::field(ui, widgets::input(&mut self.text, "Was sagst du?").char_limit(600));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                let send = btn("Sagen").icon("conversation").small().primary().enabled(!self.text.trim().is_empty()).show(ui, &mut shell.art).clicked();
                if (send || enter) && !self.text.trim().is_empty() {
                    let mut say = json!({ "type": "npc.say", "char": cid, "text": self.text.trim(), "private": self.private });
                    if s.is_gm() {
                        say["as"] = self.speak_as.as_str().into();
                    }
                    out.push(say);
                    self.text.clear();
                    resp.request_focus();
                }
                let recording = shell.ki.recording.as_ref().is_some_and(|r| r.npc == cid);
                let label = if recording { "Ich höre … loslassen zum Senden" } else { "Gedrückt halten zum Sprechen" };
                let talk = btn(label).icon("microphone").small().on(recording).enabled(ears && free).show(ui, &mut shell.art);
                // auch die Sprechtaste aus den Einstellungen, solange niemand tippt
                let key = shell.prefs.sound.talk_key();
                let key = !self.key_off && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_down(key));
                let held = ears && free && (talk.is_pointer_button_down_on() || key);
                if held {
                    shell.ki.record(&shell.audio, cid, self.private);
                    if !recording {
                        s.floor_wish(cid, true);
                    }
                    widgets::keep_moving(ui.ctx());
                } else if recording {
                    shell.ki.send_recording(&shell.audio, s, &mut shell.toasts);
                }
            });
        });
        let mut with_key = !self.key_off;
        if widgets::toggle(ui, &mut with_key, "Sprechtaste spricht auch die Figur an") {
            self.key_off = !with_key;
        }
        if !self.private {
            if !shell.audio.voice_joined() || shell.voice.muted {
                widgets::hint(ui, "Die anderen hören dich dabei nicht (stumm oder nicht im Sprach-Chat).");
            } else {
                widgets::hint(ui, "Die anderen am Tisch hören dich dabei mit; an die Figur geht nur deine Stimme.");
            }
        }
        if !ears {
            widgets::hint(ui, "Zum Sprechen fehlt bei der Spielleitung die Spracherkennung.");
        }
    }

    /// Wie sehr die Figur wem traut; die Spielleitung darf nachhelfen.
    fn gm_trust(&self, ui: &mut Ui, shell: &mut Shell, s: &Session, cid: &str, out: &mut Vec<Value>) {
        let Some(ch) = s.state.chars.get(cid).filter(|c| c.ai.is_some()) else { return };
        let knows = ch.ai.as_ref().map_or("", |a| a.knows.as_str());
        let secret = !life_data::npc(ch).geheim.trim().is_empty() || !life_data::split_knows(knows).1.trim().is_empty();
        let me = match self.speak_as.as_str() {
            "" => "gm".to_string(),
            hero => format!("gm:{hero}"),
        };
        let mut people = life_data::trusted(ch);
        if !people.iter().any(|p| p.0 == me) {
            people.push((me.clone(), life_data::trust(ch, &me)));
        }
        people.sort_by_key(|p| (p.0 != me, p.0.clone()));
        widgets::label(ui, "Vertrauen");
        for (who, trust) in people.into_iter().take(8) {
            let name = match who.strip_prefix("gm:") {
                Some(hero) => s.state.chars.get(hero).map_or("?", |c| c.name.as_str()).to_string(),
                None if who == "gm" => "Unbekannte Person".into(),
                None => s.state.players.get(&who).map_or("?", |p| p.name.as_str()).to_string(),
            };
            ui.horizontal(|ui| {
                ui.add_sized([150.0, 20.0], egui::Label::new(RichText::new(name).font(body(14.0)).color(theme::INK)).truncate());
                let word = ["misstraut", "fremd", "vertraut", "verbunden"][trust.level()];
                ui.add_sized([96.0, 20.0], egui::Label::new(RichText::new(format!("{word} ({})", trust.w)).font(body(13.0)).color(theme::INK_2)));
                for (label, step) in [(" − ", -10), (" + ", 10)] {
                    if btn(label).small().ghost().show(ui, &mut shell.art).clicked() {
                        out.push(life_data::set_trust(cid, &who, life_data::Trust { w: trust.w + step, ..trust }));
                    }
                }
                if secret {
                    let tip = if trust.secret() { "Diese Person darf das Geheimnis erfahren" } else { "Geheimnis für diese Person freigeben" };
                    if btn("Geheimnis").small().on(trust.secret()).tip(tip).show(ui, &mut shell.art).clicked() {
                        // schon durch Vertrauen offen? dann nimmt der Knopf auch das zurück
                        let w = if trust.secret() { trust.w.min(life_data::SECRET_AT - 1) } else { trust.w };
                        out.push(life_data::set_trust(cid, &who, life_data::Trust { w, offen: !trust.secret() }));
                    }
                }
            });
        }
    }

    /// Als wen die Spielleitung spricht und wie sich die Figur dabei verhält.
    fn gm_setup(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        const UNKNOWN: &str = "Unbekannte Person";
        let mut heroes: Vec<(&str, &str)> = s.state.chars.values().filter(|c| c.kind == "pc").map(|c| (c.id.as_str(), c.name.as_str())).collect();
        heroes.sort_by_key(|h| h.1);
        let current = heroes.iter().find(|h| h.0 == self.speak_as).map(|h| h.1);
        if current.is_none() {
            self.speak_as.clear();
        }
        ui.horizontal(|ui| {
            widgets::label(ui, "Du sprichst als");
            widgets::combo(ui, "sprechen-als", 210.0, current.unwrap_or(UNKNOWN), |ui| {
                ui.selectable_value(&mut self.speak_as, String::new(), UNKNOWN);
                for (id, name) in &heroes {
                    ui.selectable_value(&mut self.speak_as, id.to_string(), *name);
                }
            });
        });
        let think = widgets::toggle(ui, &mut shell.prefs.npc_think, "Gründlich nachdenken (Antwort kommt etwas später)");
        let auto = widgets::toggle(ui, &mut shell.prefs.npc_auto, "Harmlose Vorschläge gleich ausführen");
        if think || auto {
            shell.save_prefs();
        }
    }
}
