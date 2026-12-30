//! Fenster „Figur mit Stimme“: Charakter, Geschichte, Gedächtnis und Stimme – von Hand oder mit KI-Hilfe.
use super::ki::{area, para, status};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::life_data::{self as data, Cause, NpcLife};
use crate::ki::{draft, Job, Ki as Brain, Kind, LifeJob, NpcSeed, VOICES};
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
    /// lebendige Welt: Zurufe, Tagesablauf, Geheimnis
    life: NpcLife,
    calls: String,
    friend: String,
    /// dieses Fenster wartet auf Zurufe von der KI
    asked: bool,
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).take(12).map(String::from).collect()
}

const SAMPLE: &str = "Seid gegrüßt. Setzt euch ans Feuer – die Nacht ist lang, und ich habe manches zu erzählen.";

impl Editor {
    pub fn new() -> Editor {
        Editor { cid: None, seed: NpcSeed { voice: "m1".into(), ..NpcSeed::default() }, shared: true, on: true, wish: String::new(), sure: false, life: NpcLife { tun: vec![String::new(); 4], ..NpcLife::default() }, calls: String::new(), friend: String::new(), asked: false }
    }

    fn take_life(&mut self, mut life: NpcLife) {
        life.tun.resize(4, String::new());
        (self.calls, self.friend) = (life.rufe.join("\n"), life.freund.join("\n"));
        self.life = life;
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
        e.take_life(data::npc(c));
        e
    }

    /// Was zur lebendigen Welt zu speichern ist; `None`: nichts geändert
    fn life_action(&self, s: &Session, cid: &str) -> Option<Value> {
        let now = s.state.chars.get(cid).map(data::npc).unwrap_or_default();
        let mut life = NpcLife { rufe: lines(&self.calls), freund: lines(&self.friend), heim: now.heim.clone(), ..self.life.clone() };
        if life.tun.iter().all(|t| t.trim().is_empty()) {
            life.tun.clear();
        }
        (life != now).then(|| data::set_npc(cid, &life))
    }

    fn actions(&self, s: &Session) -> Vec<Value> {
        let name = self.seed.name.trim();
        match &self.cid {
            None => {
                let cid = uid("c", 10);
                let mut a = draft::npc_action(&NpcSeed { name: name.into(), ..self.seed.clone() }, &cid, self.shared);
                a["value"]["ai"]["on"] = self.on.into();
                std::iter::once(a).chain(self.life_action(s, &cid)).collect()
            }
            Some(cid) => {
                // Gedächtnis, Haltung und Gefolgschaft kommen aus dem Spiel, nicht aus dem Formular
                let now = s.state.chars.get(cid).and_then(|c| c.ai.clone()).unwrap_or_default();
                let n = &self.seed;
                let set = |key: &str, v: Value| json!({ "type": "set", "path": ["chars", cid, key], "value": v });
                let mut list = vec![
                    set("name", name.into()),
                    set("desc", n.desc.clone().into()),
                    set("shared", self.shared.into()),
                    set("ai", json!({ "on": self.on, "persona": n.persona, "knows": n.knows, "goal": n.goal, "story": n.story, "memory": now.memory, "voice": n.voice, "voiceFx": n.fx, "gender": n.gender, "age": n.age, "attitude": now.attitude, "follow": now.follow })),
                ];
                list.extend(self.life_action(s, cid));
                list
            }
        }
    }

    /// `false`: schließen.
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) -> bool {
        if let Some(n) = shell.ki.work.npc.take() {
            self.seed = n;
        }
        if let Some(l) = shell.ki.work.life.take().filter(|_| self.asked) {
            self.asked = false;
            self.take_life(crate::ki::merge(self.life.clone(), l));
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
            ("Das weiß sie (erzählt sie auch Fremden)", &mut self.seed.knows, "Der Müller mahlt nachts. Im Wald gehen Wölfe um.", 3),
            ("Geheimnis (erst ab Vertrauen oder gelungener Probe)", &mut self.life.geheim, "Der Schlüssel liegt im Brunnen.", 2),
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
        self.living(ui, shell, s);
        self.memory(ui, shell, s, out);
    }

    /// Was die Figur von selbst tut und ruft; leere Felder zeigen, was ohne eigenen Text passiert.
    fn living(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        widgets::section(ui, "Lebendige Welt");
        let mut on = !self.life.aus;
        widgets::toggle(ui, &mut on, "Geht umher, ruft und reagiert von selbst");
        self.life.aus = !on;
        if !on {
            return;
        }
        widgets::label(ui, "Bei Gefahr");
        let chosen = data::DANGER.iter().find(|d| d.0 == self.life.gefahr).map_or("", |d| d.1);
        widgets::combo(ui, "gefahr", ui.available_width(), chosen, |ui| {
            for (key, name) in data::DANGER {
                ui.selectable_value(&mut self.life.gefahr, key.to_string(), name);
            }
        });
        if Brain::AVAILABLE && status(ui, shell, Kind::Life) {
            let named = !self.seed.name.trim().is_empty();
            if btn("Zurufe & Tagesablauf schreiben lassen").icon("crystal-ball").small().enabled(named).show(ui, &mut shell.art).clicked() {
                let place = s.state.scenes.get(&s.state.scene).map_or_else(String::new, |sc| sc.name.clone());
                let job = LifeJob { cid: String::new(), name: self.seed.name.clone(), desc: self.seed.desc.clone(), persona: self.seed.persona.clone(), place };
                self.asked = true;
                shell.ki.start(Kind::Life, Job::Life(Box::new(job)));
            }
        }
        // so klingt die Figur ohne eigenen Text
        let ai = pnp_core::Ai { persona: self.seed.persona.clone(), age: self.seed.age.clone(), ..Default::default() };
        let plain = pnp_core::Char { id: self.cid.clone().unwrap_or_default(), name: self.seed.name.clone(), desc: self.seed.desc.clone(), ai: Some(ai), ..Default::default() };
        widgets::label(ui, "Zurufe an Vorbeikommende (einer je Zeile)");
        area(ui, &mut self.calls, &format!("{}\n{}", data::call(&plain, None, 0), data::call(&plain, None, 1)), 3);
        widgets::label(ui, "An Vertraute ({name} = Gegenüber)");
        area(ui, &mut self.friend, &data::call(&plain, Some((data::Trust { w: 80, offen: false }, "{name}")), 0), 2);
        widgets::label(ui, "Tagesablauf");
        self.life.tun.resize(4, String::new());
        for (i, (_, when)) in data::TIMES.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized([92.0, 20.0], egui::Label::new(RichText::new(*when).font(theme::body(13.5)).color(theme::INK_2)));
                widgets::field(ui, widgets::input(&mut self.life.tun[i], &data::doing(&plain, i)).char_limit(80));
            });
        }
        widgets::label(ui, "Was sie ruft, wenn …");
        let l = &mut self.life;
        for (when, text, cause) in [("Waffe", &mut l.waffe, Cause::Weapon), ("Diebstahl", &mut l.dieb, Cause::Theft), ("Kampf", &mut l.kampf, Cause::Fight), ("Verletzte", &mut l.wunde, Cause::Hurt)] {
            ui.horizontal(|ui| {
                ui.add_sized([92.0, 20.0], egui::Label::new(RichText::new(when).font(theme::body(13.5)).color(theme::INK_2)));
                widgets::field(ui, widgets::input(text, &data::remark(&plain, cause, 0)).char_limit(120));
            });
        }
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
