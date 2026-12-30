//! Reiter „KI“ (nur Spielleitung): Modell wählen und laden, Abenteuer schreiben lassen, Szenen bauen,
//! „Was bisher geschah“. Gerechnet wird in `crate::ki`; hier wird nur gezeigt und übernommen.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::story_scenes::{self, Brief};
use crate::ki::{draft, Adventure, Fit, Job, Ki as Brain, Kind, Row, SceneDraft};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{vec2, Color32, RichText, Ui};
use pnp_core::mapgen::{generate_map, Options};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Default)]
enum Page {
    #[default]
    Model,
    Adventure,
    Scene,
    Recap,
}

#[derive(Default)]
pub struct Ki {
    page: Page,
    /// gewählte Kontextgröße je Modell
    ctx: HashMap<String, u32>,
    topic: String,
    nodes: u32,
    wish: String,
    /// die Eingabe, zu der gerade gebaut wird, und ob mit Bezug zur Story
    asked: (String, bool),
    story_ref: bool,
    replace: bool,
    title: String,
    text: String,
    until: i64,
    share: bool,
    /// Löschen erst beim zweiten Klick
    sure: Option<String>,
    /// aus der Regie gekommen: gleich einen Entwurf anlegen
    compose: bool,
}

/// Mehrzeiliges Eingabefeld im Stil der anderen.
pub(super) fn area(ui: &mut Ui, text: &mut String, hint: &str, rows: usize) -> egui::Response {
    let edit = egui::TextEdit::multiline(text).hint_text(hint.to_owned()).desired_rows(rows).margin(egui::Margin::symmetric(11, 8)).desired_width(f32::INFINITY);
    widgets::field(ui, edit)
}

pub(super) fn para(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(theme::prose(text, 14.0, color)).wrap());
}

fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

fn ctx_label(ctx: u32) -> String {
    format!("{}k", ctx / 1024)
}

/// Laufender Auftrag oder warum keiner starten kann. `true`: der Startknopf darf erscheinen.
pub(super) fn status(ui: &mut Ui, shell: &mut Shell, kind: Kind) -> bool {
    if shell.ki.work.busy == Some(kind) {
        widgets::card(ui, "laeuft", theme::TEAL, true, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().color(theme::BRASS_HI));
                para(ui, &shell.ki.work.step, theme::INK);
            });
            if btn("Abbrechen").small().show(ui, &mut shell.art).clicked() {
                shell.ki.cancel_work();
            }
        });
        widgets::keep_moving(ui.ctx());
        return false;
    }
    if let Some((_, e)) = shell.ki.work.error.as_ref().filter(|e| e.0 == kind) {
        para(ui, e, theme::EMBER);
    }
    if let Some(why) = shell.ki.blocked() {
        widgets::hint(ui, why);
        return false;
    }
    true
}

impl Ki {
    /// `_view` = die Szene, die gerade zu sehen ist; Aktionen (`{"type": …}`) landen in `out`.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, _view: &str, out: &mut Vec<Value>) {
        if !Brain::AVAILABLE && self.page != Page::Recap {
            super::soon(ui, shell, "crystal-ball", "Ohne KI gebaut", "Diese Fassung enthält keine KI. Story und Figuren kannst du von Hand anlegen.");
            if btn("Zum Rückblick").icon("scroll-unfurled").wide().show(ui, &mut shell.art).clicked() {
                self.page = Page::Recap;
            }
            return;
        }
        if !s.is_gm() {
            widgets::hint(ui, "Die KI läuft nur bei der Spielleitung.");
            return;
        }
        egui::ScrollArea::vertical().id_salt("ki").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::segmented(ui, &mut self.page, &[(Page::Model, "Modell"), (Page::Adventure, "Abenteuer"), (Page::Scene, "Szene"), (Page::Recap, "Rückblick")]);
                ui.add_space(6.0);
                match self.page {
                    Page::Model => self.models(ui, shell),
                    Page::Adventure => self.adventure(ui, shell, s, out),
                    Page::Scene => self.scene(ui, shell, s, out),
                    Page::Recap => self.recap(ui, shell, s, out),
                }
            });
        });
    }

    /// Aus der Regiehilfe: die Seite „Rückblick“ öffnen.
    pub fn show_recap(&mut self) {
        (self.page, self.compose) = (Page::Recap, true);
    }

    /// Die KI fasst zusammen; offene Aufgaben gehen als lose Fäden mit.
    fn summarise(&mut self, shell: &mut Shell, s: &Session, mut lines: Vec<String>, until: i64) {
        lines.extend(draft::open_threads(&s.state));
        let previous = s.state.journal.values().filter(|j| j.by.is_empty()).max_by(|a, b| a.n.total_cmp(&b.n)).map(|j| j.text.clone()).unwrap_or_default();
        self.until = until;
        shell.ki.start(Kind::Chronicle, Job::Chronicle { lines, previous });
    }

    fn models(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let info = shell.ki.info.clone();
        if info.models.is_empty() {
            widgets::hint(ui, "Der Rechner wird untersucht …");
            widgets::keep_moving(ui.ctx());
            return;
        }
        widgets::section(ui, "Dein Rechner");
        for line in &info.hardware {
            widgets::hint(ui, line.clone());
        }
        if !info.gpu {
            para(ui, "Keine nutzbare Grafikkarte: Die KI rechnet auf dem Prozessor und antwortet langsamer.", theme::EMBER);
        }
        if let Some(m) = info.models.iter().find(|m| m.recommended) {
            para(ui, &format!("Empfehlung für diesen Rechner: {} mit {} Kontext. Mehr Kontext = die Figuren erinnern sich an mehr.", m.name, ctx_label(m.ctx)), theme::BRASS_HI);
        }
        match &info.loaded {
            Some((id, ctx)) => {
                let name = info.models.iter().find(|m| &m.id == id).map_or(id.as_str(), |m| m.name.as_str());
                widgets::card(ui, "geladen", theme::MOSS, true, |ui| {
                    para(ui, &format!("Bereit: {name}, Kontext {}", ctx_label(*ctx)), theme::MOSS);
                    if btn("Entladen").small().tip("Grafikspeicher freigeben").show(ui, &mut shell.art).clicked() {
                        shell.ki.unload();
                    }
                });
            }
            None => widgets::hint(ui, "Noch ist kein Modell geladen. Ohne geladenes Modell antworten Figuren nicht von selbst – alles andere geht trotzdem."),
        }
        widgets::section(ui, "Sprachmodell (Geschichten und Figuren)");
        for m in &info.models {
            self.row(ui, shell, m, info.loaded.as_ref().map(|l| l.0.as_str()));
        }
        widgets::section(ui, "Hören und Sprechen");
        widgets::hint(ui, "Spracherkennung für die Sprechtaste, Sprachausgabe für die Stimmen der Figuren. Wird bei Bedarf von selbst geladen.");
        for m in &info.speech {
            self.row(ui, shell, m, None);
        }
        widgets::hint(ui, "Alles läuft auf deinem Rechner. Heruntergeladen wird nur, was du hier anklickst.");
    }

    fn row(&mut self, ui: &mut Ui, shell: &mut Shell, m: &Row, loaded: Option<&str>) {
        let active = loaded == Some(m.id.as_str());
        widgets::card(ui, &m.id, if m.recommended { theme::BRASS_HI } else { theme::TEAL }, active, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&m.name).font(bold(15.5)).color(theme::INK));
                ui.label(RichText::new(format!("{:.1} GB", m.size_gb)).font(body(13.0)).color(theme::INK_2));
                if m.recommended {
                    ui.label(RichText::new("empfohlen").font(body(13.0)).color(theme::BRASS_HI));
                }
            });
            widgets::hint(ui, m.desc.clone());
            if let Some(p) = shell.ki.downloads.get(&m.id) {
                let part = if p.total > 0 { p.done as f32 / p.total as f32 } else { 0.0 };
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), egui::Sense::hover());
                widgets::bar(ui, egui::Id::unique(("laden", &m.id)), r, part, &format!("{} / {} · {:.1} MB/s", gb(p.done), gb(p.total), p.speed / 1e6));
                if btn("Abbrechen").small().show(ui, &mut shell.art).clicked() {
                    shell.ki.cancel_download(&m.id);
                }
                widgets::keep_moving(ui.ctx());
                return;
            }
            if !m.downloaded {
                let label = if m.partial > 0 { "Weiterladen" } else { "Herunterladen" };
                if btn(label).icon("open-book").small().primary().enabled(m.fits != Fit::No).show(ui, &mut shell.art).clicked() {
                    shell.ki.download(&m.id);
                }
                if m.fits == Fit::No {
                    para(ui, "Passt nicht auf diesen Rechner.", theme::EMBER);
                }
                return;
            }
            if !m.ctx_options.is_empty() {
                let ctx = self.ctx.entry(m.id.clone()).or_insert(m.ctx);
                widgets::label(ui, "Kontextgröße");
                ui.horizontal_wrapped(|ui| {
                    for &(size, fits) in &m.ctx_options {
                        let tip = match fits {
                            Fit::Gpu => "passt auf die Grafikkarte",
                            Fit::Cpu => "passt nur mit Arbeitsspeicher, langsamer",
                            Fit::No => "zu groß für diesen Rechner",
                        };
                        if btn(&ctx_label(size)).small().on(*ctx == size).enabled(fits != Fit::No).tip(tip).show(ui, &mut shell.art).clicked() {
                            *ctx = size;
                        }
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if !m.ctx_options.is_empty() {
                    let ctx = self.ctx.get(&m.id).copied().unwrap_or(m.ctx);
                    let busy = shell.ki.loading.as_deref() == Some(m.id.as_str());
                    let label = if busy { "Wird geladen …" } else if active { "Neu laden" } else { "Laden" };
                    if btn(label).small().primary().enabled(shell.ki.loading.is_none()).show(ui, &mut shell.art).clicked() {
                        shell.ki.load(&m.id, ctx);
                    }
                } else {
                    ui.label(RichText::new("bereit").font(body(13.0)).color(theme::MOSS));
                }
                let sure = self.sure.as_deref() == Some(m.id.as_str());
                let b = if sure { btn("Wirklich löschen").danger() } else { btn("Löschen").ghost() };
                if b.small().show(ui, &mut shell.art).clicked() {
                    if sure {
                        shell.ki.delete(&m.id);
                        self.sure = None;
                    } else {
                        self.sure = Some(m.id.clone());
                    }
                }
            });
        });
    }

    fn adventure(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::section(ui, "Abenteuer schreiben lassen");
        widgets::label(ui, "Worum soll es gehen?");
        area(ui, &mut self.topic, "Ein versunkenes Dorf im Moor, dessen Glocke nachts noch läutet …", 3);
        if self.nodes == 0 {
            self.nodes = 6;
        }
        widgets::slider(ui, &mut self.nodes, 3..=12, "Abschnitte");
        if status(ui, shell, Kind::Adventure) && btn("Schreiben lassen").icon("open-book").primary().wide().enabled(!self.topic.trim().is_empty()).show(ui, &mut shell.art).clicked() {
            let topic = self.topic.chars().take(600).collect();
            shell.ki.start(Kind::Adventure, Job::Adventure { topic, nodes: self.nodes as usize, context: draft::context(&s.state), skills: draft::skills(&s.state) });
        }
        let Some(a) = shell.ki.work.adventure.take() else { return };
        let keep = self.preview_adventure(ui, shell, s, &a, out);
        if keep {
            shell.ki.work.adventure = Some(a);
        }
    }

    fn preview_adventure(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, a: &Adventure, out: &mut Vec<Value>) -> bool {
        let mut keep = true;
        widgets::section(ui, &a.title);
        for n in &a.nodes {
            widgets::card(ui, n.key, theme::BRASS, false, |ui| {
                ui.label(RichText::new(format!("{}. {}", n.key, n.title)).font(bold(15.0)).color(theme::INK));
                para(ui, &n.text, theme::INK_2);
                if !n.gm.is_empty() {
                    para(ui, &format!("Geheim: {}", n.gm), theme::TEAL);
                }
                for c in &n.choices {
                    let check = c.check.as_ref().map_or_else(String::new, |k| format!(" (Probe {} gegen {})", k.0, k.1));
                    para(ui, &format!("→ {}{check} → {}", c.text, c.to), theme::BRASS_HI);
                }
                let names: Vec<&str> = n.npcs.iter().map(|p| p.name.as_str()).collect();
                if !names.is_empty() {
                    para(ui, &format!("Figuren: {}", names.join(", ")), theme::INK_2);
                }
                if !n.handouts.is_empty() || !n.items.is_empty() {
                    let things: Vec<&str> = n.handouts.iter().map(|h| h.0.as_str()).chain(n.items.iter().map(String::as_str)).collect();
                    para(ui, &format!("Funde: {}", things.join(", ")), theme::INK_2);
                }
            });
        }
        if !s.state.story.nodes.is_empty() {
            widgets::toggle(ui, &mut self.replace, "Bisherige Story ersetzen");
        }
        ui.horizontal(|ui| {
            if btn("In die Story übernehmen").icon("check-mark").primary().show(ui, &mut shell.art).clicked() {
                out.extend(draft::adventure_actions(a, &s.state, self.replace));
                shell.toasts.info("Übernommen: Reiter „Story“. Die Figuren stehen unter „NPCs“.");
                keep = false;
            }
            if btn("Verwerfen").ghost().show(ui, &mut shell.art).clicked() {
                keep = false;
            }
        });
        keep
    }

    fn scene(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::section(ui, "Szene bauen lassen");
        widgets::label(ui, "Was für ein Ort?");
        area(ui, &mut self.wish, "Ein Gewölbekeller unter der Taverne mit Fässern, einer verschlossenen Truhe und Ratten", 3);
        widgets::hint(ui, "Deine Eingabe hat Vorrang. Die KI wählt Karte, Gegenstände, Kisteninhalte und Bewohner aus den vorhandenen Bausteinen.");
        widgets::toggle(ui, &mut self.story_ref, "Bezug zur Story");
        let mut again = false;
        if status(ui, shell, Kind::Scene) && btn("Szene bauen").icon("treasure-map").primary().wide().enabled(!self.wish.trim().is_empty()).show(ui, &mut shell.art).clicked() {
            self.build(shell, s);
        }
        let Some(mut d) = shell.ki.work.scene.take() else { return };
        // frisch vom Modell: an der Eingabe ausrichten
        if d.basis.is_empty() {
            let brief = Brief::wish(&self.asked.0);
            d.seed = (pnp_core::util::now_ms() as u32).max(1);
            d.veiled = true;
            let seed = d.seed;
            story_scenes::fit(&mut d, &brief, &s.state, seed);
            let story = if self.asked.1 { "mit Bezug zur Story" } else { "ohne Bezug zur Story" };
            d.basis = vec![format!("Grundlage: deine Eingabe „{}“, {story}.", self.asked.0)];
            d.basis.extend(story_scenes::basis(&d, &brief, story_scenes::party(&s.state).1));
        }
        preview_scene(ui, shell, &mut d);
        let mut keep = true;
        ui.horizontal_wrapped(|ui| {
            if btn("Übernehmen").icon("check-mark").primary().tip("Legt die Szene an; die Gruppe sieht sie erst mit „Für alle zeigen“").show(ui, &mut shell.art).clicked() {
                let (_, actions) = draft::scene_actions(&d, &s.state, d.seed);
                out.extend(actions);
                shell.toasts.info(format!("„{}“ ist angelegt – oben in der Szenenliste.", d.name));
                keep = false;
            }
            again = btn("Neu erzeugen").icon("rolling-dices").enabled(shell.ki.blocked().is_none()).show(ui, &mut shell.art).clicked();
            if btn("Verwerfen").ghost().show(ui, &mut shell.art).clicked() {
                keep = false;
            }
        });
        if again {
            self.build(shell, s);
        } else if keep {
            shell.ki.work.scene = Some(d);
        }
    }

    fn build(&mut self, shell: &mut Shell, s: &Session) {
        let wish: String = self.wish.trim().chars().take(600).collect();
        let must = story_scenes::place_of(&wish).map(|(k, t)| (k.to_string(), t.to_string()));
        let mut context = story_scenes::plain_context(&s.state);
        if self.story_ref {
            context = format!("{context}\n{}", draft::context(&s.state));
        }
        self.asked = (wish.clone(), self.story_ref);
        shell.ki.start(Kind::Scene, Job::Scene { wish, context, must, taken: draft::taken_voices(&s.state) });
    }

    fn recap(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::section(ui, "Was bisher geschah");
        let (lines, until) = draft::unrecorded(&s.state);
        widgets::hint(ui, format!("{} neue Einträge im Protokoll seit dem letzten Rückblick. Geheimes und Geflüstertes bleibt außen vor.", lines.len()));
        if std::mem::take(&mut self.compose) && self.text.trim().is_empty() && !lines.is_empty() {
            match shell.ki.blocked() {
                None => self.summarise(shell, s, lines.clone(), until),
                Some(_) => (self.text, self.until) = (draft::digest(&s.state), until),
            }
        }
        if status(ui, shell, Kind::Chronicle) && btn("Zusammenfassen lassen").icon("scroll-unfurled").primary().wide().enabled(!lines.is_empty()).show(ui, &mut shell.art).clicked() {
            self.summarise(shell, s, lines.clone(), until);
        }
        let plain = btn("Ohne KI zusammenstellen").icon("scroll-quill").small().wide().enabled(!lines.is_empty()).tip("Stationen, Begegnungen und Aufgaben aus dem Protokoll – zum Nachbessern");
        if plain.show(ui, &mut shell.art).clicked() {
            (self.text, self.until) = (draft::digest(&s.state), until);
        }
        if let Some(text) = shell.ki.work.chronicle.take() {
            self.text = text;
        }
        widgets::label(ui, "Neuer Eintrag");
        widgets::field(ui, widgets::input(&mut self.title, "Titel, z. B. „Erster Abend“").char_limit(200));
        area(ui, &mut self.text, "Hier landet die Zusammenfassung – du kannst auch selbst schreiben.", 6);
        widgets::toggle(ui, &mut self.share, "Für die Spieler sichtbar");
        if btn("Ins Tagebuch").icon("check-mark").enabled(!self.text.trim().is_empty()).show(ui, &mut shell.art).clicked() {
            let title = if self.title.trim().is_empty() { "Was bisher geschah" } else { self.title.trim() };
            let until = if self.until > 0 { self.until } else { until };
            out.push(draft::journal_entry(&s.state, title, self.text.trim(), until, self.share, pnp_core::util::now_ms()));
            (self.title, self.text, self.until) = (String::new(), String::new(), 0);
        }
        let mut entries: Vec<_> = s.state.journal.values().collect();
        entries.sort_by(|a, b| b.n.total_cmp(&a.n));
        for j in entries {
            widgets::card(ui, &j.id, theme::BRASS, false, |ui| {
                ui.label(RichText::new(&j.title).font(bold(15.0)).color(theme::INK));
                para(ui, &j.text, theme::INK_2);
                ui.horizontal(|ui| {
                    let label = if j.shared { "Verbergen" } else { "Den Spielern zeigen" };
                    if btn(label).small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "set", "path": ["journal", j.id, "shared"], "value": !j.shared }));
                    }
                    let sure = self.sure.as_deref() == Some(j.id.as_str());
                    let b = if sure { btn("Wirklich löschen").danger() } else { btn("Löschen").ghost() };
                    if b.small().show(ui, &mut shell.art).clicked() {
                        if sure {
                            out.push(json!({ "type": "del", "path": ["journal", j.id] }));
                        }
                        self.sure = (!sure).then(|| j.id.clone());
                    }
                });
            });
        }
    }
}

/// Zeile mit Knopf zum Weglassen
fn entry(ui: &mut Ui, shell: &mut Shell, text: String) -> bool {
    ui.horizontal(|ui| {
        let gone = btn("").icon("cross-mark").ghost().small().tip("Weglassen").show(ui, &mut shell.art).clicked();
        para(ui, &text, theme::INK_2);
        gone
    })
    .inner
}

fn prune<T>(ui: &mut Ui, shell: &mut Shell, title: &str, list: &mut Vec<T>, text: impl Fn(&T) -> String) {
    if list.is_empty() {
        return;
    }
    widgets::label(ui, title);
    let mut gone = None;
    for (i, x) in list.iter().enumerate() {
        ui.push_id((title, i), |ui| {
            if entry(ui, shell, text(x)) {
                gone = Some(i);
            }
        });
    }
    if let Some(i) = gone {
        list.remove(i);
    }
}

/// Karte des Entwurfs im Kleinen (einmal erzeugt und gemerkt).
fn minimap(ui: &mut Ui, d: &SceneDraft) {
    let id = egui::Id::unique(("karte", d.seed, &d.kind, &d.theme, d.w, d.h));
    let rows = ui.data(|m| m.get_temp::<std::sync::Arc<Vec<String>>>(id)).unwrap_or_else(|| {
        let map = generate_map(&Options { kind: d.kind.clone(), theme: d.theme.clone(), w: d.w, h: d.h, seed: Some(d.seed), fill: 0.7 });
        let rows = std::sync::Arc::new(map.rows);
        ui.data_mut(|m| m.insert_temp(id, rows.clone()));
        rows
    });
    let width = ui.available_width().min(360.0);
    let cell = width / d.w.max(1) as f32;
    let (r, _) = ui.allocate_exact_size(vec2(width, cell * rows.len() as f32), egui::Sense::hover());
    let mut mesh = egui::Mesh::default();
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let color = pnp_core::data::terrain().get(&ch).and_then(|t| Color32::from_hex(&t.c[0]).ok()).unwrap_or(theme::VOID);
            let min = r.min + vec2(x as f32, y as f32) * cell;
            mesh.add_colored_rect(egui::Rect::from_min_size(min, vec2(cell, cell)), color);
        }
    }
    ui.painter().add(mesh);
}

/// Inhalt eines Entwurfs; Einträge lassen sich weglassen.
pub(super) fn preview_scene(ui: &mut Ui, shell: &mut Shell, d: &mut SceneDraft) {
    widgets::section(ui, &d.name);
    for line in &d.basis {
        para(ui, line, theme::TEAL);
    }
    if !d.description.is_empty() {
        para(ui, &d.description, theme::INK_2);
    }
    if d.seed != 0 {
        minimap(ui, d);
    }
    let amb = pnp_audio::AMBIENCES.iter().find(|a| a.id == d.amb).map_or("", |a| a.name);
    let mut facts = format!("{}, {} × {} Felder", story_scenes::theme_name(&d.kind, &d.theme), d.w, d.h);
    for (label, value) in [("Wetter", weather_name(&d.weather)), ("Klang", amb)] {
        if !value.is_empty() {
            facts += &format!(" · {label}: {value}");
        }
    }
    widgets::hint(ui, facts);
    prune(ui, shell, "Gegner", &mut d.beasts, draft::beast_text);
    prune(ui, shell, "Fallen (verborgen)", &mut d.traps, |t| t.clone());
    prune(ui, shell, "Gegenstände", &mut d.objects, |o| format!("{} × {}", o.count, o.name));
    prune(ui, shell, "Kisten", &mut d.chests, |c| {
        let items: Vec<String> = c.items.iter().map(|(n, q)| if *q > 1 { format!("{q} {n}") } else { n.clone() }).collect();
        format!("{}{}: {}", c.name, if c.locked { " (verschlossen)" } else { "" }, items.join(", "))
    });
    prune(ui, shell, "Figuren", &mut d.npcs, |n| format!("{} – {}", n.name, n.desc));
    prune(ui, shell, "Händler", &mut d.merchants, |m| format!("{} – {}", pnp_rules::shop::kind(&m.0).name, m.1.name));
    if d.market && d.merchants.is_empty() {
        widgets::toggle(ui, &mut d.market, "Ein Händler zieht ein");
    }
    prune(ui, shell, "Monster", &mut d.monsters, |m| format!("{} × {}", m.count, m.name));
}

fn weather_name(id: &str) -> &'static str {
    match id {
        "rain" => "Regen",
        "storm" => "Sturm",
        "snow" => "Schnee",
        "fog" => "Nebel",
        "embers" => "Funken",
        "leaves" => "Blätter",
        "stars" => "Sterne",
        _ => "",
    }
}
