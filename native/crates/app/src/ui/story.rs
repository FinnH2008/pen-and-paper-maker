//! Reiter „Story“: Story-Knoten und Entscheidungen (Aktionen `story.*`, `vote`, `handout.show`; Zustand `state.story`).
//! Noch leer: Wer ihn baut, braucht nur diese Datei.
use super::Shell;
use crate::session::Session;
use egui::Ui;
use serde_json::Value;

#[derive(Default)]
pub struct Story {}

impl Story {
    /// `_view` = die Szene, die gerade zu sehen ist; Aktionen (`{"type": …}`) landen in `_out`.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, _s: &Session, _view: &str, _out: &mut Vec<Value>) {
        super::soon(ui, shell, "open-book", "Story", "Szenen, Entscheidungen und Handzettel entstehen hier.");
    }
}
