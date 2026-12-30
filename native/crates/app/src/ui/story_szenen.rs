//! „Szene erstellen“ am Story-Abschnitt und „Alle Szenen erstellen“: Vorschau, Übernehmen, Neu erzeugen.
//! Mit geladenem Modell zeichnet die KI den Entwurf, sonst entsteht er aus Stichworten (`ki::story_scenes`).
//! `tick` läuft in jedem Bild, damit es auch in anderen Reitern weitergeht.
use super::ki::{para, preview_scene};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::story_scenes::{self as scenes, Brief};
use crate::ki::{draft, Job, Kind, SceneDraft};
use crate::session::Session;
use crate::theme;
use egui::{vec2, Ui};
use pnp_core::Node;
use serde_json::Value;
use std::collections::VecDeque;

#[derive(Default)]
pub struct Builder {
    /// noch offene Abschnitte bei „Alle Szenen erstellen“
    queue: VecDeque<String>,
    all: bool,
    total: usize,
    done: usize,
    /// Abschnitt, an dem das Modell gerade arbeitet
    current: Option<String>,
    preview: Option<(String, SceneDraft)>,
    error: Option<(String, String)>,
    /// Die Karte dieser Szene ansehen (macht der Tisch).
    pub open: Option<String>,
}

fn new_seed() -> u32 {
    ((pnp_core::util::random() * 1e9) as u32).max(1)
}

impl Builder {
    fn busy(&self) -> bool {
        self.all || self.current.is_some()
    }

    /// Entwurf beginnen: mit Modell im Hintergrund, sonst sofort aus Stichworten.
    fn start(&mut self, shell: &mut Shell, s: &Session, id: &str, out: &mut Vec<Value>) {
        let Some(node) = s.state.story.nodes.get(id) else { return };
        self.error = None;
        if self.preview.as_ref().is_some_and(|p| p.0 == id) {
            self.preview = None;
        }
        if shell.ki.info.loaded.is_none() {
            let d = scenes::section_draft(&s.state, node, None, new_seed());
            self.deliver(shell, s, id, d, out);
            return;
        }
        let brief = Brief::node(node);
        let must = brief.texts.iter().find_map(|t| scenes::place_of(t)).map(|(k, t)| (k.to_string(), t.to_string()));
        let job = Job::Scene { wish: scenes::section_wish(&s.state, node), context: scenes::plain_context(&s.state), must, taken: draft::taken_voices(&s.state) };
        shell.ki.start(Kind::StoryScene, job);
        self.current = Some(id.to_string());
    }

    /// Fertiger Entwurf: bei „Alle“ gleich übernehmen, sonst zeigen.
    fn deliver(&mut self, shell: &mut Shell, s: &Session, id: &str, d: SceneDraft, out: &mut Vec<Value>) {
        if self.all {
            self.apply(shell, s, id, &d, out);
        } else {
            self.preview = Some((id.to_string(), d));
        }
    }

    /// Übernehmen, außer der Abschnitt hat inzwischen eine Szene.
    fn apply(&mut self, shell: &mut Shell, s: &Session, id: &str, d: &SceneDraft, out: &mut Vec<Value>) {
        let Some(node) = s.state.story.nodes.get(id) else { return };
        if scenes::has_scene(&s.state, node) {
            return;
        }
        if let Some((_, actions)) = scenes::accept(&s.state, id, d) {
            out.extend(actions);
            self.done += 1;
            if !self.all {
                shell.toasts.info(format!("„{}“ ist angelegt. Die Gruppe sieht sie erst, wenn du sie zeigst.", d.name));
            }
        }
    }

    pub fn start_all(&mut self, s: &Session) {
        self.queue = scenes::story_order(&s.state).into_iter().filter(|n| !scenes::has_scene(&s.state, n)).map(|n| n.id.clone()).collect();
        (self.total, self.done) = (self.queue.len(), 0);
        self.all = !self.queue.is_empty();
        self.preview = None;
        self.error = None;
    }

    pub fn cancel(&mut self, shell: &mut Shell) {
        if self.current.take().is_some() && shell.ki.work.busy == Some(Kind::StoryScene) {
            shell.ki.cancel_work();
        }
        self.queue.clear();
        if std::mem::take(&mut self.all) {
            shell.toasts.info(format!("Abgebrochen. {} von {} Szenen sind angelegt.", self.done, self.total));
        }
    }

    /// Einmal je Bild: Ergebnisse abholen und den nächsten Abschnitt beginnen.
    pub fn tick(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if !s.is_gm() {
            return;
        }
        let drawn = shell.ki.work.story_scene.take();
        if let Some(id) = self.current.clone() {
            match (drawn, s.state.story.nodes.get(&id)) {
                (Some(d), Some(node)) => {
                    self.current = None;
                    let d = scenes::section_draft(&s.state, node, Some(d), new_seed());
                    self.deliver(shell, s, &id, d, out);
                }
                // gescheitert (oder die Story wurde inzwischen geändert)
                (_, node) if shell.ki.work.busy != Some(Kind::StoryScene) => {
                    self.current = None;
                    let why = shell.ki.work.error.take().filter(|e| e.0 == Kind::StoryScene).map(|e| e.1);
                    match node {
                        // beim Durchlauf springt der Generator ein
                        Some(node) if self.all => {
                            let d = scenes::section_draft(&s.state, node, None, new_seed());
                            self.apply(shell, s, &id, &d, out);
                        }
                        Some(_) => self.error = why.map(|w| (id, w)),
                        None => {}
                    }
                }
                _ => {}
            }
        }
        if !self.all {
            return;
        }
        // ein laufender anderer Auftrag geht vor
        let waiting = shell.ki.info.loaded.is_some() && shell.ki.blocked().is_some();
        if self.current.is_none() && !waiting {
            match self.queue.pop_front() {
                Some(id) => self.start(shell, s, &id, out),
                None => {
                    self.all = false;
                    shell.toasts.info(format!("{} Szenen angelegt und in der Welt verbunden.", self.done));
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// Oberhalb der Abschnitte: alle auf einmal, Fortschritt, Hinweis ohne Modell.
    pub fn header(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        let open = s.state.story.nodes.values().filter(|n| !scenes::has_scene(&s.state, n)).count();
        if self.all {
            widgets::card(ui, "alle", theme::TEAL, true, |ui| {
                let at = (self.done + 1).min(self.total);
                para(ui, &format!("Szene {at} von {} wird gebaut … {}", self.total, shell.ki.work.step), theme::INK);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), egui::Sense::hover());
                widgets::bar(ui, egui::Id::unique("alle-szenen"), r, self.done as f32 / self.total.max(1) as f32, &format!("{} / {}", self.done, self.total));
                if btn("Abbrechen").small().show(ui, &mut shell.art).clicked() {
                    self.cancel(shell);
                }
            });
            widgets::keep_moving(ui.ctx());
            return;
        }
        if open == 0 {
            return;
        }
        if shell.ki.info.loaded.is_none() {
            widgets::hint(ui, "Kein Modell geladen: Die Szenen entstehen aus dem Kartengenerator nach den Stichworten im Text. Für KI-Szenen: Reiter „KI“, Seite „Modell“.");
        }
        let label = format!("Alle Szenen erstellen ({open})");
        let ready = self.current.is_none() && shell.ki.loading.is_none() && shell.ki.work.busy.is_none();
        if btn(&label).icon("treasure-map").primary().wide().enabled(ready).show(ui, &mut shell.art).clicked() {
            self.start_all(s);
        }
    }

    /// Knöpfe und Vorschau an einem Abschnitt.
    pub fn section(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, n: &Node, out: &mut Vec<Value>) {
        if scenes::has_scene(&s.state, n) {
            let name = s.state.scenes.get(&n.scene).map_or("", |sc| sc.name.as_str());
            widgets::hint(ui, format!("Szene: {name}"));
            if btn("Szene öffnen").icon("treasure-map").small().primary().tip("Ansehen, ohne sie der Gruppe zu zeigen").show(ui, &mut shell.art).clicked() {
                self.open = Some(n.scene.clone());
            }
            return;
        }
        if self.current.as_deref() == Some(n.id.as_str()) {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().color(theme::BRASS_HI));
                para(ui, &shell.ki.work.step, theme::INK);
            });
            if !self.all && btn("Abbrechen").small().show(ui, &mut shell.art).clicked() {
                self.cancel(shell);
            }
            widgets::keep_moving(ui.ctx());
            return;
        }
        if let Some((_, e)) = self.error.as_ref().filter(|e| e.0 == n.id) {
            para(ui, e, theme::EMBER);
        }
        if let Some((_, mut d)) = self.preview.take_if(|p| p.0 == n.id) {
            preview_scene(ui, shell, &mut d);
            let mut keep = true;
            ui.horizontal_wrapped(|ui| {
                if btn("Übernehmen").icon("check-mark").primary().small().show(ui, &mut shell.art).clicked() {
                    self.apply(shell, s, &n.id, &d, out);
                    keep = false;
                }
                if btn("Neu erzeugen").icon("rolling-dices").small().enabled(!self.busy() && shell.ki.work.busy.is_none()).show(ui, &mut shell.art).clicked() {
                    self.start(shell, s, &n.id, out);
                    keep = false;
                }
                if btn("Verwerfen").ghost().small().show(ui, &mut shell.art).clicked() {
                    keep = false;
                }
            });
            // „Neu erzeugen“ ohne Modell hat schon eine neue Vorschau gesetzt
            if keep {
                self.preview = Some((n.id.clone(), d));
            }
            return;
        }
        let ready = !self.busy() && shell.ki.loading.is_none() && shell.ki.work.busy.is_none();
        if btn("Szene erstellen").icon("treasure-map").small().enabled(ready).tip("Karte, Figuren, Gegner und Funde passend zum Abschnitt").show(ui, &mut shell.art).clicked() {
            self.start(shell, s, &n.id, out);
        }
    }
}
