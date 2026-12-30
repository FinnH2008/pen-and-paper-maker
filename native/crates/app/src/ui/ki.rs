//! Reiter „KI“: Geschichte und Szenen erzeugen, mit Figuren reden (`pnp-ai`; Aktionen `npc.*`).
//! Noch leer: Wer ihn baut, braucht nur diese Datei.
use super::Shell;
use crate::session::Session;
use egui::Ui;
use serde_json::Value;

#[derive(Default)]
pub struct Ki {}

impl Ki {
    /// `_view` = die Szene, die gerade zu sehen ist; Aktionen (`{"type": …}`) landen in `_out`.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, _s: &Session, _view: &str, _out: &mut Vec<Value>) {
        super::soon(ui, shell, "crystal-ball", "KI-Helfer", "Geschichten, Szenen und Figuren aus der KI entstehen hier.");
    }
}
