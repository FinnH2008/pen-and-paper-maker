//! Was die Einführung und die Hinweise vom Tisch wissen müssen (Untermodul von `table`).
use super::Table;
use crate::map::Tool;
use crate::ui::fenster::{Panel, Stage};

impl Table {
    pub fn ready(&self) -> bool {
        self.session.ready && !self.closed
    }

    pub fn sheet_open(&self) -> bool {
        self.sheet.is_open()
    }

    /// Während der Führung die passende Ansicht aufschlagen; danach (None und `running` false) zurück.
    pub fn guide_to(&mut self, running: bool, target: Option<&str>) {
        if !running {
            if let Some((stage, tab, prep)) = self.before_tour.take() {
                (self.stage, self.tab, self.prep) = (stage, tab, prep);
            }
            return;
        }
        self.before_tour.get_or_insert((self.stage, self.tab, self.prep));
        let Some(target) = target else { return };
        self.stage = Stage::Play;
        self.tab = match target {
            "tab-figuren" => Panel::Figures,
            "tab-kampf" => Panel::Fight,
            "tab-items" => Panel::Items,
            "tab-notizen" => Panel::Notes,
            "tab-tisch" => Panel::Table,
            "vorbereiten-story" => {
                (self.stage, self.prep) = (Stage::Prepare, Panel::Story);
                self.tab
            }
            _ => Panel::Chat,
        };
    }

    /// Anlässe für Hinweise, die gerade vorliegen; die dringlichsten zuerst.
    pub fn tip_facts(&self) -> Vec<&'static str> {
        if !self.ready() || self.sheet.is_open() || self.dialogs.busy() || self.generator.is_some() || self.roll.is_some() {
            return Vec::new();
        }
        let state = &self.session.state;
        let gm = self.session.is_gm();
        let mut out = Vec::new();
        let mut when = |on: bool, id: &'static str| {
            if on {
                out.push(id);
            }
        };
        when(pnp_core::proben::list(state).iter().any(|p| p.by == "gm"), "probe");
        when(state.combat.on, "kampf");
        when(self.stage == Stage::World, "welt");
        when(self.stage == Stage::Prepare && self.prep == Panel::Ai, "ki");
        when(self.stage == Stage::Prepare, "vorbereiten");
        when(self.map.opts.tool == Tool::Fog, "nebel");
        when(self.map.opts.tool == Tool::Draw, "zeichnen");
        when(self.stage == Stage::Play && self.tab == Panel::Items, "items");
        when(!state.handouts.is_empty() && !gm, "handout");
        when(self.stage != Stage::World && self.tab == Panel::Handouts, "handout");
        when(state.scenes.get(&self.view).is_some_and(|s| s.tokens.values().any(|t| t.loot.is_some() && (gm || !t.hidden))), "kiste");
        let shown = state.scenes.get(&self.view);
        when(shown.is_some_and(|s| s.tokens.values().any(|t| (gm || !t.hidden) && pnp_core::shop::get(state, &t.char).is_some())), "haendler");
        let traps = pnp_core::proben::traps(state);
        when(shown.is_some_and(|s| s.tokens.keys().any(|k| traps.contains(k))), "falle");
        when(gm && state.players.values().any(|p| p.online && p.id != "gm"), "mitspieler");
        when(state.log.values().any(|e| e.roll.is_some()), "wurf");
        when(self.stage == Stage::Play && self.tab == Panel::Voices, "stimmen");
        out
    }
}
