//! Reiter „Kampf“: Reihenfolge und Runden (Aktionen `combat.*`, `init.roll`, `turn.end` in pnp-core).
//! Noch leer: Wer ihn baut, braucht nur diese Datei.
use super::Shell;
use crate::session::Session;
use egui::Ui;
use serde_json::Value;

#[derive(Default)]
pub struct Kampf {}

impl Kampf {
    /// `_view` = die Szene, die gerade zu sehen ist; Aktionen (`{"type": …}`) landen in `_out`.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, _s: &Session, _view: &str, _out: &mut Vec<Value>) {
        super::soon(ui, shell, "crossed-swords", "Kampf", "Reihenfolge, Runden und Treffer entstehen hier.");
    }
}
