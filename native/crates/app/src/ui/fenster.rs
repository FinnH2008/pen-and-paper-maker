//! Bereiche, Ansichten und eigene Fenster: jeder Bereich lässt sich als eigenes Fenster (egui-Viewport) ablösen,
//! auf andere Bildschirme schieben und wird mit seiner Lage gemerkt.
use super::Shell;
use crate::design;
use crate::settings::Geo;
use crate::theme;
use egui::{Context, Ui, ViewportBuilder, ViewportId};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    Map,
    Chat,
    Figures,
    Fight,
    Notes,
    Table,
    Story,
    Maps,
    Items,
    Draw,
    Ai,
    Voices,
    /// Spielersicht: angedockt ein schwebendes Fenster
    Sight,
    /// Soundboard: angedockt ebenfalls schwebend
    Sound,
    Handouts,
    Journal,
    /// Zufallstabellen
    Tables,
    Rules,
}

impl Panel {
    pub const ALL: [Panel; 18] = [
        Panel::Map,
        Panel::Chat,
        Panel::Figures,
        Panel::Fight,
        Panel::Notes,
        Panel::Table,
        Panel::Story,
        Panel::Maps,
        Panel::Items,
        Panel::Draw,
        Panel::Ai,
        Panel::Voices,
        Panel::Sight,
        Panel::Sound,
        Panel::Handouts,
        Panel::Journal,
        Panel::Tables,
        Panel::Rules,
    ];

    /// Schlüssel in der Einstellungsdatei.
    pub fn key(self) -> &'static str {
        match self {
            Panel::Map => "karte",
            Panel::Chat => "chat",
            Panel::Figures => "figuren",
            Panel::Fight => "kampf",
            Panel::Notes => "notizen",
            Panel::Table => "tisch",
            Panel::Story => "story",
            Panel::Maps => "karten",
            Panel::Items => "items",
            Panel::Draw => "zeichnen",
            Panel::Ai => "ki",
            Panel::Voices => "stimmen",
            Panel::Sight => "spielersicht",
            Panel::Sound => "klang",
            Panel::Handouts => "handouts",
            Panel::Journal => "logbuch",
            Panel::Tables => "zufall",
            Panel::Rules => "regeln",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Panel::Map => "Karte",
            Panel::Chat => "Chat",
            Panel::Figures => "Figuren",
            Panel::Fight => "Kampf",
            Panel::Notes => "Notizen",
            Panel::Table => "Tisch",
            Panel::Story => "Story",
            Panel::Maps => "Karten",
            Panel::Items => "Items",
            Panel::Draw => "Zeichnen",
            Panel::Ai => "KI",
            Panel::Voices => "Stimmen",
            Panel::Sight => "Spielersicht",
            Panel::Sound => "Soundboard",
            Panel::Handouts => "Handouts",
            Panel::Journal => "Logbuch",
            Panel::Tables => "Zufall",
            Panel::Rules => "Regeln",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Panel::Map => "treasure-map",
            Panel::Chat => "conversation",
            Panel::Figures => "meeple",
            Panel::Fight => "crossed-swords",
            Panel::Notes => "notebook",
            Panel::Table => "two-shadows",
            Panel::Story => "open-book",
            Panel::Maps => "treasure-map",
            Panel::Items => "knapsack",
            Panel::Draw => "pencil",
            Panel::Ai => "crystal-ball",
            Panel::Voices => "microphone",
            Panel::Sight => "eyeball",
            Panel::Sound => "musical-notes",
            Panel::Handouts => "scroll-unfurled",
            Panel::Journal => "quill-ink",
            Panel::Tables => "rolling-dices",
            Panel::Rules => "book-cover",
        }
    }

    pub fn gm_only(self) -> bool {
        matches!(self, Panel::Story | Panel::Maps | Panel::Ai | Panel::Sight | Panel::Sound | Panel::Tables)
    }

    fn size(self) -> [f32; 2] {
        match self {
            Panel::Map => [1100.0, 760.0],
            Panel::Sight => [760.0, 660.0],
            _ => [460.0, 780.0],
        }
    }
}

/// Die drei Ansichten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Stage {
    #[default]
    Play,
    Prepare,
    World,
}

impl Stage {
    pub const NAMES: [(Stage, &'static str); 3] = [(Stage::Play, "Spielen"), (Stage::Prepare, "Vorbereiten"), (Stage::World, "Welt")];

    /// Reiter der Seitenleiste in dieser Ansicht; die ersten [`TAB_ROW`] in der oberen Reihe, der Rest darunter.
    pub fn tabs(self, gm: bool) -> &'static [Panel] {
        use Panel::*;
        match (self, gm) {
            (Stage::Prepare, true) => &[Story, Maps, Items, Draw, Figures, Ai, Voices, Handouts, Journal, Tables, Rules],
            (_, true) => &[Chat, Figures, Fight, Items, Draw, Notes, Table, Handouts, Journal, Tables, Rules, Voices],
            _ => &[Chat, Figures, Fight, Items, Draw, Notes, Table, Handouts, Journal, Rules, Voices],
        }
    }
}

/// Reiter je Reihe.
pub const TAB_ROW: usize = 7;

#[derive(Default)]
pub struct Fenster {
    /// Lage beim Öffnen: bleibt unverändert, sonst würde egui das Fenster ständig zurücksetzen
    spawn: HashMap<Panel, Option<Geo>>,
    /// geänderte Lagen, noch nicht gespeichert
    dirty: Option<Instant>,
    icon: Option<Arc<egui::IconData>>,
}

/// Kennung des eigenen Fensters eines Bereichs.
pub fn viewport(panel: Panel) -> ViewportId {
    ViewportId::from_hash_of(("bereich", panel.key()))
}

pub fn is_open(shell: &Shell, panel: Panel) -> bool {
    shell.prefs.layout.windows.get(panel.key()).is_some_and(|w| w.open)
}

pub fn set_open(shell: &mut Shell, panel: Panel, open: bool) {
    shell.prefs.layout.windows.entry(panel.key().to_string()).or_default().open = open;
    shell.save_prefs();
}

impl Fenster {
    /// Ein abgelöstes Fenster zeichnen; muss in jedem Bild aufgerufen werden, solange es offen sein soll.
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, panel: Panel, add: impl FnOnce(&mut Ui, &mut Shell)) {
        let stored = shell.prefs.layout.windows.get(panel.key()).copied().unwrap_or_default();
        let spawn = *self.spawn.entry(panel).or_insert(stored.geo);
        let icon = self.icon.get_or_insert_with(|| Arc::new(crate::app_icon())).clone();
        let mut builder = ViewportBuilder::default()
            .with_title(format!("{} – Pen & Paper Maker", panel.title()))
            .with_app_id("penandpaper")
            .with_inner_size(panel.size())
            .with_min_inner_size([360.0, 320.0])
            .with_icon(icon);
        if let Some(geo) = spawn {
            builder = geo.apply(builder);
        }
        let mut add = Some(add);
        let mut geo = None;
        let mut close = false;
        ctx.show_viewport_immediate(viewport(panel), builder, |ui, _class| {
            let ctx = ui.ctx().clone();
            close = ui.input(|i| i.viewport().close_requested());
            geo = Geo::read(&ctx);
            shell.listen(&ctx);
            egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::NIGHT)).show(ui, |ui| {
                if let Some(add) = add.take() {
                    add(ui, shell);
                }
            });
            shell.toasts.show(&ctx, &mut shell.art);
            design::kit(&ctx).paint_fx(&ctx);
        });
        let entry = shell.prefs.layout.windows.entry(panel.key().to_string()).or_default();
        if let Some(g) = geo {
            if entry.geo != Some(g) {
                entry.geo = Some(g);
                self.dirty = Some(Instant::now());
            }
        }
        if close {
            self.spawn.remove(&panel);
            set_open(shell, panel, false);
        }
    }

    /// Geschlossene Fenster vergessen und neue Lagen nach kurzer Ruhe speichern.
    pub fn tick(&mut self, ctx: &Context, shell: &mut Shell) {
        self.spawn.retain(|p, _| is_open(shell, *p));
        if let Some(at) = self.dirty {
            let wait = Duration::from_millis(900);
            if at.elapsed() >= wait {
                self.dirty = None;
                shell.save_prefs();
            } else {
                ctx.request_repaint_after(wait - at.elapsed());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn bereiche_sind_eindeutig_und_spieler_sehen_nichts_der_leitung() {
        assert_eq!(Panel::ALL.iter().map(|p| p.key()).collect::<HashSet<_>>().len(), Panel::ALL.len());
        for stage in Stage::NAMES.map(|s| s.0) {
            assert!(stage.tabs(false).iter().all(|p| !p.gm_only()), "{stage:?}");
            assert!(stage.tabs(true).iter().all(|p| Panel::ALL.contains(p)));
        }
    }
}
