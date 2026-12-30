//! Fenster „Figur mit Stimme“: Charakter, Geschichte, Gedächtnis und Stimme – von Hand oder mit KI-Hilfe.
use super::ki::{area, para, status};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::{draft, Job, Ki as Brain, Kind, NpcSeed, VOICES};
use crate::session::Session;
use crate::theme::{self, bold};
use egui::{Context, RichText, Ui};
use pnp_core::persona;
use pnp_core::util::uid;
use serde_json::{json, Value};

pub struct Editor {
    /// `None`: neue Figur
    cid: Option<String>,
    seed: NpcSeed,
    shared: bool,
    on: bool,
    wish: String,
    /// Löschen des Gedächtnisses erst beim zweiten Klick
    sure: bool,
}

const SAMPLE: &str = "Seid gegrüßt. Setzt euch ans Feuer – die Nacht ist lang, und ich habe manches zu erzählen.";

impl Editor {
    pub fn new() -> Editor {
        Editor { cid: None, seed: NpcSeed { voice: "m1".into(), ..NpcSeed::default() }, shared: true, on: true, wish: String::new(), sure: false }
    }

    pub fn open(s: &Session, cid: &str) -> Editor {
        let mut e = Editor::new();
        let Some(c) = s.state.chars.get(cid) else { return e };
        let ai = c.ai.clone().unwrap_or_default();
        let voice = if ai.voice.is_empty() { "m1".to_string() } else { ai.voice };
        e.cid = Some(cid.to_string());
        e.seed = NpcSeed { name: c.name.clone(), desc: c.desc.clone(), persona: ai.persona, knows: ai.knows, goal: ai.goal, story: ai.story, voice, fx: ai.voice_fx, gender: ai.gender, age: ai.age };
        // Wer die Figur öffnet, will meist, dass man mit ihr reden kann
        e.shared = c.shared || c.ai.is_none();
        e.on = c.ai.as_ref().is_none_or(|a| a.on);
        e
    }

    fn actions(&self, s: &Session) -> Vec<Value> {
        let name = self.seed.name.trim();
        match &self.cid {
            None => {
                let mut a = draft::npc_action(&NpcSeed { name: name.into(), ..self.seed.clone() }, &uid("c", 10), self.shared);
                a["value"]["ai"]["on"] = self.on.into();
                vec![a]
            }
            Some(cid) => {
                // Gedächtnis, Haltung und Gefolgschaft kommen aus dem Spiel, nicht aus dem Formular
                let now = s.state.chars.get(cid).and_then(|c| c.ai.clone()).unwrap_or_default();
                let n = &self.seed;
                let set = |key: &str, v: Value| json!({ "type": "set", "path": ["chars", cid, key], "value": v });
                vec![
                    set("name", name.into()),
                    set("desc", n.desc.clone().into()),
                    set("shared", self.shared.into()),
                    set("ai", json!({ "on": self.on, "persona": n.persona, "knows": n.knows, "goal": n.goal, "story": n.story, "memory": now.memory, "voice": n.voice, "voiceFx": n.fx, "gender": n.gender, "age": n.age, "attitude": now.attitude, "follow": now.follow })),
                ]
            }
        }
    }

    /// `false`: schließen.
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) -> bool {
        if let Some(n) = shell.ki.work.npc.take() {
            self.seed = n;
        }
        let mut close = false;
        let banner = if self.cid.is_some() { "Figur mit Stimme" } else { "Neue Figur" };
        let height = (ctx.content_rect().height() - 190.0).max(220.0);
        let open = widgets::window(ctx, "npc-editor", 480.0, banner, |ui| {
            egui::ScrollArea::vertical().max_height(height - 60.0).auto_shrink([false, true]).show(ui, |ui| self.form(ui, shell, s, out));
            widgets::divider(ui);
            ui.horizontal(|ui| {
                if btn("Speichern").icon("check-mark").primary().enabled(!self.seed.name.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                    out.extend(self.actions(s));
                    close = true;
                }
                if btn("Schließen").ghost().show(ui, &mut shell.art).clicked() {
                    close = true;
                }
            });
        });
        open && !close
    }

    fn form(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if Brain::AVAILABLE {
            widgets::label(ui, "Mit KI-Hilfe erschaffen");
            area(ui, &mut self.wish, "Eine alte Fährfrau, die jeden Ertrunkenen beim Namen kennt …", 2);
            if status(ui, shell, Kind::Npc) && btn("Erfinden lassen").icon("crystal-ball").enabled(!self.wish.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                let others = s.state.chars.values().filter(|c| c.kind == "npc").take(20).map(|c| (c.name.clone(), c.desc.chars().take(80).collect())).collect();
                let wish = self.wish.chars().take(600).collect();
                shell.ki.start(Kind::Npc, Job::Npc { wish, context: draft::context(&s.state), others, taken: draft::taken_voices(&s.state) });
            }
        }
        widgets::label(ui, "Name");
        widgets::field(ui, widgets::input(&mut self.seed.name, "Wie heißt die Figur?").char_limit(80));
        for (label, text, hint, rows) in [
            ("Aussehen (sehen alle)", &mut self.seed.desc, "Was man auf den ersten Blick sieht", 2),
            ("Charakter und Sprechweise", &mut self.seed.persona, "Mürrisch, spricht in Sprichwörtern …", 3),
            ("Geschichte", &mut self.seed.story, "Woher sie kommt, was sie erlebt hat", 3),
            ("Das weiß sie (auch Geheimnisse)", &mut self.seed.knows, "Der Müller lügt. Der Schlüssel liegt im Brunnen.", 3),
            ("Ziel", &mut self.seed.goal, "Was sie will", 1),
        ] {
            widgets::label(ui, label);
            area(ui, text, hint, rows);
        }
        widgets::section(ui, "Stimme");
        ui.horizontal_wrapped(|ui| {
            const GENDERS: [(&str, &str); 4] = [("", "nach Aussehen"), ("f", "Frau"), ("m", "Mann"), ("x", "egal")];
            const AGES: [(&str, &str); 4] = [("", "erwachsen"), ("kind", "Kind"), ("jung", "jung"), ("alt", "alt")];
            for (id, width, list, value) in [("geschlecht", 160.0, GENDERS, &mut self.seed.gender), ("alter", 130.0, AGES, &mut self.seed.age)] {
                let label = list.iter().find(|x| x.0 == value.as_str()).map_or("", |x| x.1);
                widgets::combo(ui, id, width, label, |ui| {
                    for (key, name) in list {
                        ui.selectable_value(value, key.to_string(), name);
                    }
                });
            }
        });
        // Die Stimme passt zur Figur: Wer als Frau zu sehen ist, bekommt eine Frauenstimme
        let gender = match self.seed.gender.as_str() {
            "" => persona::guess_gender(&[&self.seed.name, &self.seed.desc]),
            "f" => "f",
            "m" => "m",
            _ => "",
        };
        self.seed.voice = persona::voice_for(&self.seed.voice, gender);
        let mut voices = VOICES();
        voices.retain(|v| v.0.starts_with(gender));
        let (id, speed) = draft::split_voice(&self.seed.voice);
        let (mut id, mut percent) = (id.to_string(), (speed * 100.0).round() as u32);
        let current = voices.iter().find(|v| v.0 == id).map_or_else(|| id.clone(), |v| v.1.clone());
        ui.horizontal_wrapped(|ui| {
            widgets::combo(ui, "stimme", 210.0, &current, |ui| {
                for (v, name) in &voices {
                    ui.selectable_value(&mut id, v.clone(), name);
                }
            });
            let fx = pnp_audio::VOICE_FX.iter().find(|f| f.id == self.seed.fx).map_or("ohne Effekt", |f| f.name);
            widgets::combo(ui, "stimmfilter", 150.0, fx, |ui| {
                ui.selectable_value(&mut self.seed.fx, String::new(), "ohne Effekt");
                for f in pnp_audio::VOICE_FX.iter().filter(|f| f.id != "silence") {
                    ui.selectable_value(&mut self.seed.fx, f.id.to_string(), f.name);
                }
            });
        });
        widgets::slider(ui, &mut percent, 60..=160, "Sprechtempo %");
        self.seed.voice = draft::join_voice(&id, percent as f32 / 100.0);
        if Brain::AVAILABLE {
            let tts = shell.ki.info.tts;
            if btn("Probehören").icon("conversation").small().enabled(tts).show(ui, &mut shell.art).clicked() {
                shell.ki.preview(SAMPLE, &self.seed.voice, &self.seed.fx);
            }
            if !tts {
                widgets::hint(ui, "Zum Probehören erst die Sprachausgabe laden: Reiter „KI“ → Modell.");
            }
        }
        widgets::section(ui, "Gespräche");
        widgets::toggle(ui, &mut self.on, "Figur antwortet selbst (KI)");
        widgets::toggle(ui, &mut self.shared, "Spieler sehen sie und dürfen sie ansprechen");
        self.memory(ui, shell, s, out);
    }

    fn memory(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let Some(cid) = &self.cid else { return };
        let memory = s.state.chars.get(cid).and_then(|c| c.ai.as_ref()).map(|a| a.memory.clone()).unwrap_or_default();
        widgets::section(ui, "Gedächtnis");
        if memory.trim().is_empty() {
            widgets::hint(ui, "Noch keine Erinnerungen.");
            return;
        }
        for (who, text) in remembered(s, &memory) {
            widgets::card(ui, &who, theme::TEAL, false, |ui| {
                ui.label(RichText::new(&who).font(bold(14.0)).color(theme::INK));
                para(ui, &text, theme::INK_2);
            });
        }
        let b = if self.sure { btn("Wirklich alles vergessen").danger() } else { btn("Alles vergessen").ghost() };
        if b.small().show(ui, &mut shell.art).clicked() {
            if self.sure {
                out.push(json!({ "type": "set", "path": ["chars", cid, "ai", "memory"], "value": "" }));
            }
            self.sure = !self.sure;
        }
    }
}

/// Das gespeicherte Gedächtnis lesbar: (mit wem, Zusammenfassung und letzte Sätze).
fn remembered(s: &Session, memory: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(memory) else { return vec![("Notiz".into(), memory.to_string())] };
    let text = |thread: &Value| {
        let mut out = vec![thread["summary"].as_str().unwrap_or("").to_string()];
        let recent = thread["recent"].as_array().map_or(&[][..], Vec::as_slice);
        out.extend(recent[recent.len().saturating_sub(8)..].iter().map(|l| format!("{}: {}", l["who"].as_str().unwrap_or(""), l["text"].as_str().unwrap_or(""))));
        out.retain(|l| !l.is_empty());
        out.join("\n")
    };
    let name = |pid: &str| match pid.strip_prefix("gm:").and_then(|cid| s.state.chars.get(cid)) {
        Some(c) => format!("{} (Spielleitung)", c.name),
        None => s.state.players.get(pid).map_or("Unbekannten".to_string(), |p| p.name.clone()),
    };
    let mut list = vec![("Am Tisch".to_string(), text(&v["general"]))];
    if let Some(players) = v["players"].as_object() {
        list.extend(players.iter().map(|(pid, t)| (format!("Mit {}", name(pid)), text(t))));
    }
    list.retain(|l| !l.1.is_empty());
    list
}
