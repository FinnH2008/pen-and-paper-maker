//! Schnellstart der Schriftrolle (Untermodul von `create`): Klasse wählen, Name, fertig. Alles andere wird
//! regelgerecht vorbelegt und lässt sich unter „Ausführlich“ oder später im Bogen ändern.
use super::*;

impl Creation {
    /// Eine fertige Figur dieser Klasse mit sinnvollen Vorgaben; Name, Volk, Stufe und Geschichte bleiben.
    pub(super) fn quick_pick(&mut self, id: &str) {
        let Some(class) = self.cat.classes.get(id).cloned() else { return };
        if self.bogen.build.class == id && !validate(&self.bogen.build, &self.cat).iter().any(|p| p.blocking && p.step != Step::Geschichte) {
            return;
        }
        let old = self.bogen.build.clone();
        let ancestry = if self.cat.ancestries.contains_key(&old.ancestry) { old.ancestry.clone() } else { "mensch".into() };
        let key = class.key.first().copied().unwrap_or(Attr::Kra);
        // das Schlüsselattribut, Zähigkeit und zwei, die jedem helfen
        let mut boosts = vec![key];
        for a in [Attr::Zae, Attr::Ges, Attr::Gsp, Attr::Kra] {
            if boosts.len() < 4 && !boosts.contains(&a) {
                boosts.push(a);
            }
        }
        let background = self.cat.backgrounds.values().find(|b| b.boosts.contains(&key)).map_or(String::new(), |b| b.id.clone());
        let draft = Draft { level: old.level, class: id.into(), ancestry, background, key_attr: Some(key), free_boosts: boosts, ..Draft::default() };
        let seed = self.next_seed();
        let mut build = autobuild(draft, &self.cat, seed);
        (build.name, build.concept, build.appearance, build.story) = (old.name, old.concept, old.appearance, old.story);
        self.bogen.build = build;
        self.keep_to_book();
        if let Some(c) = &class.casting {
            self.spec.tradition = c.tradition.clone();
        }
        self.dress();
    }

    /// Was beim Fertigstellen noch fehlt; Lücken aus „Ausführlich“ werden vorher gefüllt.
    pub(super) fn quick_finish(&mut self) -> Option<String> {
        if !self.cat.classes.contains_key(&self.bogen.build.class) {
            return Some("Wähle zuerst eine Klasse.".into());
        }
        if self.bogen.build.name.trim().is_empty() {
            return Some("Gib deiner Figur noch einen Namen.".into());
        }
        self.recalc();
        if self.problems.iter().any(|p| p.blocking) {
            let seed = self.next_seed();
            self.bogen.build = autobuild(self.bogen.build.clone(), &self.cat, seed);
            self.keep_to_book();
        }
        self.blocker()
    }

    /// Seite des Schnellstarts; true = „Figur fertigstellen“ und alles in Ordnung.
    pub(super) fn quick_ui(&mut self, ui: &mut Ui, art: &mut Art, preview: &mut Preview) -> bool {
        let mut finish = false;
        let all = ui.available_rect_before_wrap();
        let foot = 44.0;
        let side = (all.width() * 0.4).clamp(240.0, 440.0);
        let left = Rect::from_min_max(all.min, egui::pos2(all.right() - side - 18.0, all.bottom() - foot));
        let right = Rect::from_min_max(egui::pos2(all.right() - side, all.top()), egui::pos2(all.right(), all.bottom() - foot));
        let bottom = Rect::from_min_max(egui::pos2(all.left(), all.bottom() - foot + 6.0), all.max);
        ui.painter().vline(left.right() + 9.0, left.y_range(), egui::Stroke::new(1.2, paper::RULE));

        let mut l = ui.new_child(UiBuilder::new().id_salt("schnell-links").max_rect(left));
        l.set_clip_rect(left.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("schnell").auto_shrink(false).show(&mut l, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            paper::heading(ui, "Wie heißt du?");
            ui.horizontal(|ui| {
                if btn("Name würfeln").icon("crystal-ball").small().show(ui, art).clicked() {
                    let seed = self.next_seed();
                    self.bogen.build.name = story::name(&mut Rng::new(seed));
                    self.message = None;
                }
                if paper::write(ui, &mut self.bogen.build.name, "Name deiner Figur", 60).changed() {
                    self.message = None;
                }
            });
            paper::heading(ui, "Was willst du sein?");
            let classes: Vec<Class> = self.cat.classes.values().cloned().collect();
            for c in &classes {
                let magic = c.casting.as_ref().map_or("", |_| " Wirkt Zauber.");
                if paper::option(ui, self.bogen.build.class == c.id, &c.name, &format!("{}{magic}", c.text)).clicked() {
                    self.quick_pick(&c.id);
                    self.message = None;
                }
            }
            ui.add_space(8.0);
        });
        let mut r = ui.new_child(UiBuilder::new().id_salt("schnell-rechts").max_rect(right));
        r.set_clip_rect(right.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("schnell-bogen").auto_shrink(false).show(&mut r, |ui| {
            ui.set_width(ui.available_width() - 8.0);
            self.summary(ui, preview, right.height());
        });
        let mut b = ui.new_child(UiBuilder::new().id_salt("schnell-fuss").max_rect(bottom).layout(egui::Layout::left_to_right(egui::Align::Center)));
        b.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if btn("Figur fertigstellen").icon("check-mark").primary().show(ui, art).clicked() {
                match self.quick_finish() {
                    Some(p) => self.message = Some(p),
                    None => finish = true,
                }
            }
            match &self.message {
                Some(t) => paper::warn(ui, t.clone()),
                None => paper::hint(ui, "Volk, Werte und Ausrüstung sind vorbelegt. Ändern kannst du alles unter „Ausführlich“ oder später."),
            }
        });
        finish
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klasse_und_name_genuegen_in_jeder_klasse() {
        for gm in [false, true] {
            let ids: Vec<String> = Creation::new("", gm, 1).cat.classes.keys().cloned().collect();
            for (i, id) in ids.iter().enumerate() {
                let mut c = Creation::new("", gm, i as u64 + 1);
                assert!(c.quick_finish().is_some(), "ohne Klasse");
                c.quick_pick(id);
                assert_eq!(c.quick_finish().as_deref(), Some("Gib deiner Figur noch einen Namen."));
                c.bogen.build.name = "Ada".into();
                assert_eq!(c.quick_finish(), None, "{id}");
                let d = &c.bogen.build;
                assert_eq!((d.class.as_str(), d.name.as_str(), d.level), (id.as_str(), "Ada", 1));
                assert!(d.free_boosts.contains(&d.key_attr.unwrap()) && !d.equipment.is_empty());
            }
        }
    }

    #[test]
    fn klassenwechsel_behaelt_den_namen() {
        let mut c = Creation::new("Ada", false, 3);
        let ids: Vec<String> = c.cat.classes.keys().cloned().collect();
        c.quick_pick(&ids[0]);
        c.quick_pick(&ids[1]);
        assert_eq!((c.bogen.build.name.as_str(), c.bogen.build.class.as_str()), ("Ada", ids[1].as_str()));
        assert_eq!(c.quick_finish(), None);
    }
}
