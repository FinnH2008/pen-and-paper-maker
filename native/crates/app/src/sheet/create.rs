//! Geführte Erstellung: Reiter links, der wachsende Bogen mit Bild rechts, alles auf einem Papyrus.
//! Überall auswählen oder selbst eintragen; „Würfeln“ je Seite und für die ganze Figur.
use super::avatar::{self, Preview};
use super::model::{self, Bogen};
use super::{paper, smith, story};
use crate::art::Art;
use crate::design::{self, btn};
use crate::theme;
use egui::{vec2, Rect, Ui, UiBuilder};
use pnp_avatar::Appearance;
use pnp_rules::creation::{feat_options, free_skill_count, free_skill_options, increase_options, slots};
use pnp_rules::rng::Rng;
use pnp_rules::{autobuild, forge, validate, Ancestry, Attr, Background, Casting, Catalog, Class, Content, Draft, Feat, FeatKind, Gear, Heritage, Problem, Proposal, Sheet, Skill, Slot, SpellSpec, Step};

#[path = "quick.rs"]
mod quick;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Volk,
    Herkunft,
    Klasse,
    Attribute,
    Fertigkeiten,
    Talente,
    Zauber,
    Ausruestung,
    Aussehen,
    Geschichte,
}

pub const PAGES: [(Page, &str); 10] = [
    (Page::Volk, "Volk & Erbe"),
    (Page::Herkunft, "Hintergrund"),
    (Page::Klasse, "Klasse"),
    (Page::Attribute, "Attribute"),
    (Page::Fertigkeiten, "Fertigkeiten"),
    (Page::Talente, "Talente"),
    (Page::Zauber, "Zauber"),
    (Page::Ausruestung, "Ausrüstung"),
    (Page::Aussehen, "Aussehen"),
    (Page::Geschichte, "Name & Geschichte"),
];

fn page_of(step: Step) -> Page {
    match step {
        Step::Volk | Step::Erbe => Page::Volk,
        Step::Herkunft => Page::Herkunft,
        Step::Klasse => Page::Klasse,
        Step::Attribute => Page::Attribute,
        Step::Fertigkeiten => Page::Fertigkeiten,
        Step::Talente => Page::Talente,
        Step::Zauber => Page::Zauber,
        Step::Ausruestung => Page::Ausruestung,
        Step::Aussehen => Page::Aussehen,
        _ => Page::Geschichte,
    }
}

/// (id, Name, Erklärung) eines Ausrüstungsstücks
type Entry = (String, String, String);

/// Felder zum Selbsteintragen.
#[derive(Default)]
struct Own {
    open: bool,
    name: String,
    text: String,
    extra: String,
    hp: i32,
    speed: i32,
    attrs: Vec<Attr>,
    armor: usize,
    martial: bool,
    casting: usize,
    free: i32,
    base: String,
    heritage: String,
    heritage_text: String,
}

pub struct Creation {
    pub bogen: Bogen,
    pub look: Appearance,
    pub color: String,
    pub page: Page,
    /// Schnellstart statt der zehn Schritte
    pub quick: bool,
    pub gm: bool,
    /// ohne Grenzen (Spielleitung oder freier Bogen) bzw. höchste Startstufe
    free: bool,
    max_level: u8,
    cat: Catalog,
    /// berechneter Bogen und offene Punkte zum Entwurf `made`
    sheet: Sheet,
    problems: Vec<Problem>,
    made: Option<Draft>,
    own: Own,
    group: usize,
    slot: (u8, Option<Slot>),
    spec: SpellSpec,
    forging: bool,
    seed: u64,
    /// noch nie selbst am Aussehen gedreht: Volk und Klasse kleiden die Figur
    dressed_by_rules: bool,
    pub message: Option<String>,
}

pub fn unique_id(prefix: &str) -> String {
    pnp_core::util::uid(prefix, 8)
}

impl Creation {
    pub fn new(name: &str, gm: bool, seed: u64) -> Creation {
        let bogen = Bogen { build: Draft { level: 1, name: name.into(), ..Draft::default() }, ..Bogen::default() };
        let cat = bogen.catalog();
        let spec = smith::fresh(&cat, "arkan");
        let colors = pnp_core::util::COLORS;
        Creation {
            look: Appearance::default(),
            color: colors[(seed % colors.len() as u64) as usize].to_string(),
            page: Page::Volk,
            quick: true,
            gm,
            free: gm,
            max_level: 20,
            sheet: Sheet::default(),
            problems: Vec::new(),
            made: None,
            own: Own::default(),
            group: 0,
            slot: (1, None),
            spec,
            forging: false,
            seed: seed | 1,
            dressed_by_rules: true,
            message: None,
            cat,
            bogen,
        }
    }

    /// Grenzen des Tisches (siehe `pnp_rules::guard`).
    pub fn limit(&mut self, free: bool, max_level: u8) {
        if (self.free, self.max_level) != (free, max_level) {
            (self.free, self.max_level) = (free, max_level);
            self.made = None;
        }
        if self.bogen.build.level > max_level {
            self.set_level(max_level);
        }
    }

    fn next_seed(&mut self) -> u64 {
        self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.seed >> 7
    }

    fn recalc(&mut self) {
        if self.made.as_ref() != Some(&self.bogen.build) {
            self.sheet = self.bogen.effective(None, &[], &self.cat);
            self.problems = validate(&self.bogen.build, &self.cat);
            let cost = model::extra_cost(&self.bogen.build, &self.cat);
            if !self.free && cost > pnp_rules::character::START_SILVER {
                self.problems.push(Problem::blocking(Step::Ausruestung, format!("Dazugekauft für {cost} Silber, Startgeld sind {}.", pnp_rules::character::START_SILVER)));
            }
            self.made = Some(self.bogen.build.clone());
        }
    }

    fn catalog_changed(&mut self) {
        self.cat = self.bogen.catalog();
        self.made = None;
    }

    fn dress(&mut self) {
        if self.dressed_by_rules {
            let d = &self.bogen.build;
            let some = |s: &String| (!s.is_empty()).then(|| s.clone());
            let (a, c) = (some(&d.ancestry), some(&d.class));
            avatar::match_rules(&mut self.look, a.as_deref(), c.as_deref());
        }
    }

    fn pick_ancestry(&mut self, id: &str) {
        let d = &mut self.bogen.build;
        if d.ancestry != id {
            d.ancestry = id.into();
            d.heritage.clear();
            d.ancestry_boosts.clear();
            for c in d.choices.values_mut() {
                c.ancestry_feat = None;
            }
            self.dress();
        }
    }

    fn pick_class(&mut self, id: &str) {
        let Some(class) = self.cat.classes.get(id).cloned() else { return };
        let d = &mut self.bogen.build;
        if d.class == id {
            return;
        }
        d.class = id.into();
        d.key_attr = d.key_attr.filter(|k| class.key.contains(k)).or_else(|| class.key.first().copied());
        d.equipment = class.kit.clone();
        d.spells.clear();
        d.skills.clear();
        for c in d.choices.values_mut() {
            c.class_feat = None;
        }
        if let Some(c) = &class.casting {
            self.spec.tradition = c.tradition.clone();
        }
        self.dress();
    }

    fn set_level(&mut self, level: u8) {
        let d = &mut self.bogen.build;
        d.level = level.clamp(1, 20);
        let level = d.level;
        d.choices.retain(|l, _| *l <= level);
        self.slot = (1, None);
    }

    /// Würfelt nur, was auf dieser Seite steht.
    pub fn roll(&mut self, page: Page) {
        let seed = self.next_seed();
        let mut d = self.bogen.build.clone();
        match page {
            Page::Volk => {
                d.ancestry.clear();
                d.heritage.clear();
            }
            Page::Herkunft => d.background.clear(),
            Page::Klasse => d.class.clear(),
            Page::Attribute => {
                d.ancestry_boosts.clear();
                d.background_boost = None;
                d.background_free = None;
                d.key_attr = None;
                d.free_boosts.clear();
                d.attr_fix.clear();
                d.choices.values_mut().for_each(|c| c.boosts.clear());
            }
            Page::Fertigkeiten => {
                d.skills.clear();
                d.choices.values_mut().for_each(|c| {
                    c.skill_increase = None;
                    c.extra_skills.clear();
                });
            }
            Page::Talente => d.choices.values_mut().for_each(|c| {
                c.ancestry_feat = None;
                c.class_feat = None;
                c.skill_feat = None;
                c.general_feat = None;
            }),
            Page::Zauber => d.spells.clear(),
            Page::Ausruestung => {
                self.roll_equipment(seed);
                return;
            }
            Page::Aussehen => {
                self.look = Appearance::random(seed);
                let d = &self.bogen.build;
                let (a, c) = (d.ancestry.clone(), d.class.clone());
                avatar::match_rules(&mut self.look, (!a.is_empty()).then_some(a.as_str()), (!c.is_empty()).then_some(c.as_str()));
                let mut r = Rng::new(seed);
                self.look.hair_color = pnp_avatar::Appearance::random(r.next_u64()).hair_color;
                self.dressed_by_rules = false;
                return;
            }
            Page::Geschichte => {
                let (name, concept, looks, tale) = story::roll(&mut Rng::new(seed), &self.cat, &self.bogen.build);
                let d = &mut self.bogen.build;
                (d.name, d.concept, d.appearance, d.story) = (name, concept, looks, tale);
                return;
            }
        }
        let f = autobuild(d.clone(), &self.cat, seed);
        let now = &mut self.bogen.build;
        match page {
            Page::Volk => {
                let (a, h, b) = (f.ancestry, f.heritage, f.ancestry_boosts);
                self.pick_ancestry(&a);
                let now = &mut self.bogen.build;
                now.heritage = h;
                now.ancestry_boosts = b;
            }
            Page::Herkunft => {
                now.background = f.background;
                now.background_boost = f.background_boost;
                now.background_free = f.background_free;
            }
            Page::Klasse => {
                let class = f.class.clone();
                self.pick_class(&class);
                let now = &mut self.bogen.build;
                now.key_attr = f.key_attr;
                now.spells = f.spells;
            }
            Page::Attribute => {
                now.ancestry_boosts = f.ancestry_boosts;
                now.background_boost = f.background_boost;
                now.background_free = f.background_free;
                now.key_attr = f.key_attr;
                now.free_boosts = f.free_boosts;
                now.attr_fix.clear();
                for (l, c) in f.choices {
                    now.choices.entry(l).or_default().boosts = c.boosts;
                }
            }
            Page::Fertigkeiten => {
                now.skills = f.skills;
                for (l, c) in f.choices {
                    let e = now.choices.entry(l).or_default();
                    (e.skill_increase, e.extra_skills) = (c.skill_increase, c.extra_skills);
                }
            }
            Page::Talente => {
                for (l, c) in f.choices {
                    let e = now.choices.entry(l).or_default();
                    (e.ancestry_feat, e.class_feat, e.skill_feat, e.general_feat) = (c.ancestry_feat, c.class_feat, c.skill_feat, c.general_feat);
                }
            }
            Page::Zauber => now.spells = f.spells,
            _ => {}
        }
        self.keep_to_book();
    }

    /// Gewürfelte Zauber kommen bei Mitspielern nur aus dem Zauberbuch.
    fn keep_to_book(&mut self) {
        if !self.free {
            pnp_rules::guard::book_only(&mut self.bogen.build, &self.cat);
        }
    }

    fn roll_equipment(&mut self, seed: u64) {
        let mut r = Rng::new(seed);
        let Some(class) = self.cat.classes.get(&self.bogen.build.class) else {
            self.message = Some("Wähle zuerst eine Klasse.".into());
            return;
        };
        let mut kit = class.kit.clone();
        let mut gear: Vec<String> = self.cat.gear.values().filter(|g| g.price <= 40).map(|g| g.id.clone()).collect();
        for _ in 0..3 {
            if let Some(g) = r.take(&mut gear) {
                kit.push(g);
            }
        }
        self.bogen.build.equipment = kit;
    }

    /// „Würfle mir eine Figur“: alles neu, die Stufe bleibt.
    pub fn roll_all(&mut self) {
        let seed = self.next_seed();
        let level = self.bogen.build.level;
        self.bogen.build = autobuild(Draft { level, name: " ".into(), ..Draft::default() }, &self.cat, seed);
        self.keep_to_book();
        let (name, concept, looks, tale) = story::roll(&mut Rng::new(seed ^ 0x55), &self.cat, &self.bogen.build);
        let d = &mut self.bogen.build;
        (d.name, d.concept, d.appearance, d.story) = (name, concept, looks, tale);
        self.look = Appearance::random(seed);
        let (a, c) = (d.ancestry.clone(), d.class.clone());
        avatar::match_rules(&mut self.look, Some(&a), Some(&c));
        if let Some(c) = self.cat.classes.get(&c).and_then(|c| c.casting.as_ref()) {
            self.spec.tradition = c.tradition.clone();
        }
        self.dressed_by_rules = false;
    }

    /// Erstes Hindernis; springt auf die Seite.
    pub fn blocker(&mut self) -> Option<String> {
        self.recalc();
        let p = self.problems.iter().find(|p| p.blocking)?;
        self.page = page_of(p.step);
        Some(p.text.clone())
    }

    /// Ganze Seite. true = „Figur fertigstellen“ gedrückt und alles in Ordnung.
    pub fn ui(&mut self, ui: &mut Ui, art: &mut Art, preview: &mut Preview) -> (bool, bool) {
        self.recalc();
        let (mut finish, mut close) = (false, false);
        ui.horizontal(|ui| {
            paper::title(ui, if self.gm { "Deine Spielfigur" } else { "Neue Figur" }, 26.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn("Schließen").small().show(ui, art).clicked() {
                    close = true;
                }
                if btn("Alles würfeln").icon("crystal-ball").small().primary().show(ui, art).clicked() {
                    self.roll_all();
                }
            });
        });
        ui.horizontal(|ui| {
            if paper::chip(ui, self.quick, "Schnellstart").clicked() {
                (self.quick, self.message) = (true, None);
            }
            if paper::chip(ui, !self.quick, "Ausführlich (10 Schritte)").clicked() {
                (self.quick, self.message) = (false, None);
            }
        });
        if self.quick {
            design::divider(ui);
            finish = self.quick_ui(ui, art, preview);
            return (finish, close);
        }
        ui.horizontal_wrapped(|ui| {
            for (i, (page, name)) in PAGES.iter().enumerate() {
                let open = self.problems.iter().any(|p| p.blocking && page_of(p.step) == *page);
                let label = format!("{} {name}{}", i + 1, if open { " •" } else { "" });
                if paper::chip(ui, self.page == *page, &label).clicked() {
                    self.page = *page;
                    self.own = Own::default();
                }
            }
        });
        design::divider(ui);
        let all = ui.available_rect_before_wrap();
        let foot = 44.0;
        let side = (all.width() * 0.34).clamp(230.0, 380.0);
        let left = Rect::from_min_max(all.min, egui::pos2(all.right() - side - 18.0, all.bottom() - foot));
        let right = Rect::from_min_max(egui::pos2(all.right() - side, all.top()), egui::pos2(all.right(), all.bottom() - foot));
        let bottom = Rect::from_min_max(egui::pos2(all.left(), all.bottom() - foot + 6.0), all.max);
        let line = egui::Stroke::new(1.2, paper::RULE);
        ui.painter().vline(left.right() + 9.0, left.y_range(), line);

        let mut l = ui.new_child(UiBuilder::new().id_salt("links").max_rect(left));
        l.set_clip_rect(left.intersect(ui.clip_rect()));
        let page = self.page;
        egui::ScrollArea::vertical().id_salt(("seite", page as u8)).auto_shrink(false).show(&mut l, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            design::slide_in(ui, page as u8, vec2(24.0, 0.0), |ui| self.page_ui(ui, art));
        });
        let mut r = ui.new_child(UiBuilder::new().id_salt("rechts").max_rect(right));
        r.set_clip_rect(right.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("bogen").auto_shrink(false).show(&mut r, |ui| {
            ui.set_width(ui.available_width() - 8.0);
            self.summary(ui, preview, right.height());
        });
        let mut b = ui.new_child(UiBuilder::new().id_salt("fuss").max_rect(bottom).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let at = PAGES.iter().position(|p| p.0 == self.page).unwrap_or(0);
        if btn("‹ Zurück").small().enabled(at > 0).show(&mut b, art).clicked() {
            self.page = PAGES[at - 1].0;
        }
        if btn("Weiter ›").small().enabled(at + 1 < PAGES.len()).show(&mut b, art).clicked() {
            self.page = PAGES[at + 1].0;
        }
        if btn("Diese Seite würfeln").icon("crystal-ball").small().show(&mut b, art).clicked() {
            self.roll(self.page);
        }
        b.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let open = self.problems.iter().filter(|p| p.blocking).count();
            if btn("Figur fertigstellen").icon("check-mark").primary().show(ui, art).clicked() {
                match self.blocker() {
                    Some(p) => self.message = Some(p),
                    None => finish = true,
                }
            }
            let note = self.message.clone().or_else(|| self.problems.iter().find(|p| page_of(p.step) == self.page).map(|p| p.text.clone()));
            match note {
                Some(t) => paper::warn(ui, t),
                None if open > 0 => paper::hint(ui, format!("Noch {open} Punkte offen.")),
                None => paper::hint(ui, "Alles beisammen."),
            }
        });
        (finish, close)
    }

    /// Rechte Spalte: so sieht der Bogen gerade aus.
    fn summary(&mut self, ui: &mut Ui, preview: &mut Preview, height: f32) {
        preview.show(ui, &self.look, (height * 0.56).max(200.0));
        let d = &self.bogen.build;
        let name = if d.name.trim().is_empty() { "Namenlos" } else { d.name.trim() };
        ui.vertical_centered(|ui| {
            paper::title(ui, name, 24.0);
            let who = [self.cat.ancestries.get(&d.ancestry).map(|a| a.name.as_str()), self.cat.classes.get(&d.class).map(|c| c.name.as_str()), self.cat.backgrounds.get(&d.background).map(|b| b.name.as_str())];
            let who = who.into_iter().flatten().collect::<Vec<_>>().join(" · ");
            paper::hint(ui, format!("Stufe {}{}{who}", d.level, if who.is_empty() { "" } else { " · " }));
        });
        let s = &self.sheet.stats;
        let w = (ui.available_width() - 14.0) / 3.0;
        ui.horizontal(|ui| {
            for a in &Attr::ALL[..3] {
                paper::stat(ui, a.name(), &format!("{:+}", s.attrs[*a as usize]), "", w);
            }
        });
        ui.horizontal(|ui| {
            for a in &Attr::ALL[3..] {
                paper::stat(ui, a.name(), &format!("{:+}", s.attrs[*a as usize]), "", w);
            }
        });
        ui.horizontal(|ui| {
            paper::stat(ui, "Lebenspunkte", &s.hp_max.to_string(), "", w);
            paper::stat(ui, "Rüstung", &s.ac.to_string(), "", w);
            paper::stat(ui, "Tempo", &s.speed.to_string(), "", w);
        });
        let trained: Vec<&str> = s.skills.iter().filter(|(_, v)| v.rank > 0).filter_map(|(id, _)| self.cat.skills.get(id)).map(|k| k.name.as_str()).collect();
        if !trained.is_empty() {
            paper::hint(ui, format!("Geübt: {}", trained.join(", ")));
        }
        let feats: Vec<&str> = d.feat_ids(&self.cat, d.level).iter().filter_map(|i| self.cat.feats.get(i)).map(|f| f.name.as_str()).collect();
        if !feats.is_empty() {
            paper::hint(ui, format!("Talente: {}", feats.join(", ")));
        }
        if !d.spells.is_empty() {
            let spells: Vec<String> = d.spells.iter().map(|x| forge(x, &self.cat).name).collect();
            paper::hint(ui, format!("Zauber: {}", spells.join(", ")));
        }
        let gear: Vec<String> = self.sheet.play.inventory.iter().map(|i| if i.qty > 1 { format!("{}× {}", i.qty, i.name) } else { i.name.clone() }).collect();
        if !gear.is_empty() {
            paper::hint(ui, format!("Dabei: {}", gear.join(", ")));
        }
        for r in &self.bogen.requests {
            paper::hint(ui, format!("Wartet auf die Spielleitung: {}", super::view::content_name(&r.content, &self.cat)));
        }
    }

    fn page_ui(&mut self, ui: &mut Ui, art: &mut Art) {
        match self.page {
            Page::Volk => self.volk(ui, art),
            Page::Herkunft => self.herkunft(ui, art),
            Page::Klasse => self.klasse(ui, art),
            Page::Attribute => self.attribute(ui),
            Page::Fertigkeiten => self.fertigkeiten(ui, art),
            Page::Talente => self.talente(ui, art),
            Page::Zauber => self.zauber(ui, art),
            Page::Ausruestung => self.ausruestung(ui, art),
            Page::Aussehen => self.aussehen(ui, art),
            Page::Geschichte => self.geschichte(ui, art),
        }
        ui.add_space(12.0);
    }

    fn own_toggle(&mut self, ui: &mut Ui, label: &str) -> bool {
        ui.add_space(6.0);
        if paper::chip(ui, self.own.open, label).clicked() {
            self.own = Own { open: !self.own.open, hp: 8, speed: 5, free: 3, base: "klingenmeister".into(), ..Own::default() };
        }
        if self.own.open && !self.free {
            paper::hint(ui, "Eigenes muss die Spielleitung genehmigen, bevor die Figur mitspielt.");
        }
        self.own.open
    }

    fn own_name(&mut self, ui: &mut Ui, what: &str) {
        paper::heading(ui, what);
        paper::write(ui, &mut self.own.name, "Name", 40);
        paper::write_lines(ui, &mut self.own.text, "Beschreibung", 2, 300);
    }

    fn attr_chips(ui: &mut Ui, chosen: &mut Vec<Attr>, max: usize, blocked: Option<Attr>) {
        ui.horizontal_wrapped(|ui| {
            for a in Attr::ALL {
                if Some(a) == blocked {
                    continue;
                }
                let on = chosen.contains(&a);
                if paper::chip(ui, on, a.name()).clicked() {
                    if on {
                        chosen.retain(|x| *x != a);
                    } else {
                        if chosen.len() >= max {
                            chosen.remove(0);
                        }
                        chosen.push(a);
                    }
                }
            }
        });
    }

    fn volk(&mut self, ui: &mut Ui, art: &mut Art) {
        paper::heading(ui, "Volk");
        let ids: Vec<Ancestry> = self.cat.ancestries.values().cloned().collect();
        for a in &ids {
            let boost = parse_attr(&a.boost).map_or("zwei freie Stärken".to_string(), |x| format!("+{}", x.name()));
            let flaw = parse_attr(&a.flaw).map_or(String::new(), |x| format!(", −{}", x.name()));
            let note = format!("{} {} LP, Tempo {}, {boost}{flaw}.", a.text, a.hp, a.speed);
            if paper::option(ui, self.bogen.build.ancestry == a.id, &a.name, &note).clicked() {
                self.pick_ancestry(&a.id);
            }
        }
        if self.own_toggle(ui, "+ Eigenes Volk eintragen") {
            self.own_name(ui, "Dein Volk");
            paper::stepper(ui, "Lebenspunkte", &mut self.own.hp, 4..=14);
            paper::stepper(ui, "Tempo (Felder)", &mut self.own.speed, 3..=10);
            paper::text(ui, "Feste Stärke (sonst zwei freie)");
            Self::attr_chips(ui, &mut self.own.attrs, 1, None);
            paper::write(ui, &mut self.own.extra, "Sinne, z. B. Dämmersicht", 60);
            if btn("Volk übernehmen").icon("check-mark").small().primary().enabled(!self.own.name.trim().is_empty()).show(ui, art).clicked() {
                let id = unique_id("eigen");
                let a = Ancestry {
                    id: id.clone(),
                    name: self.own.name.trim().into(),
                    text: self.own.text.trim().into(),
                    hp: self.own.hp,
                    speed: self.own.speed,
                    boost: self.own.attrs.first().map_or(String::new(), |a| a.key().into()),
                    senses: self.own.extra.trim().into(),
                    ..Ancestry::default()
                };
                self.bogen.own.ancestries.push(a);
                self.catalog_changed();
                self.pick_ancestry(&id);
                self.own = Own::default();
            }
        }
        let Some(a) = self.cat.ancestries.get(&self.bogen.build.ancestry).cloned() else { return };
        paper::heading(ui, &format!("Erbe ({})", a.name));
        for h in &a.heritages {
            if paper::option(ui, self.bogen.build.heritage == h.id, &h.name, &h.text).clicked() {
                self.bogen.build.heritage = h.id.clone();
            }
        }
        paper::hint(ui, "Eigenes Erbe:");
        paper::write(ui, &mut self.own.heritage, "Name des Erbes", 40);
        if !self.own.heritage.trim().is_empty() {
            paper::write(ui, &mut self.own.heritage_text, "Was macht es aus?", 200);
            if btn("Erbe übernehmen").icon("check-mark").small().show(ui, art).clicked() {
                let id = unique_id("erbe");
                let mut copy = a.clone();
                copy.heritages.push(Heritage { id: id.clone(), name: self.own.heritage.trim().into(), text: self.own.heritage_text.trim().into(), effects: Vec::new() });
                self.bogen.own.ancestries.retain(|x| x.id != copy.id);
                self.bogen.own.ancestries.push(copy);
                self.catalog_changed();
                self.bogen.build.heritage = id;
                self.own = Own::default();
            }
        }
    }

    fn herkunft(&mut self, ui: &mut Ui, art: &mut Art) {
        paper::heading(ui, "Hintergrund");
        if self.own_toggle(ui, "+ Eigenen Hintergrund eintragen") {
            self.own_name(ui, "Deine Herkunft");
            paper::text(ui, "Zwei Attribute, aus denen du eines wählst");
            Self::attr_chips(ui, &mut self.own.attrs, 2, None);
            paper::text(ui, "Geübte Fertigkeit");
            let skills: Vec<(String, String)> = self.cat.skills.values().map(|s| (s.id.clone(), s.name.clone())).collect();
            ui.horizontal_wrapped(|ui| {
                for (id, name) in &skills {
                    if paper::chip(ui, self.own.extra == *id, name).clicked() {
                        self.own.extra = id.clone();
                    }
                }
            });
            if btn("Hintergrund übernehmen").icon("check-mark").small().primary().enabled(!self.own.name.trim().is_empty() && !self.own.extra.is_empty()).show(ui, art).clicked() {
                let id = unique_id("eigen");
                self.bogen.own.backgrounds.push(Background { id: id.clone(), name: self.own.name.trim().into(), text: self.own.text.trim().into(), boosts: self.own.attrs.clone(), skill: self.own.extra.clone(), ..Background::default() });
                self.catalog_changed();
                let d = &mut self.bogen.build;
                (d.background, d.background_boost, d.background_free) = (id, self.own.attrs.first().copied(), None);
                self.own = Own::default();
            }
        }
        let all: Vec<Background> = self.cat.backgrounds.values().cloned().collect();
        for b in &all {
            let skill = self.cat.skills.get(&b.skill).map_or("", |s| s.name.as_str());
            let note = format!("{} Geübt: {skill}. Stärke: {}.", b.text, b.boosts.iter().map(|a| a.name()).collect::<Vec<_>>().join(" oder "));
            if paper::option(ui, self.bogen.build.background == b.id, &b.name, &note).clicked() && self.bogen.build.background != b.id {
                let d = &mut self.bogen.build;
                d.background = b.id.clone();
                d.background_boost = b.boosts.first().copied();
                d.background_free = None;
            }
        }
    }

    fn klasse(&mut self, ui: &mut Ui, art: &mut Art) {
        paper::heading(ui, "Stufe");
        let mut level = i32::from(self.bogen.build.level);
        if paper::stepper(ui, "Beginnt auf Stufe", &mut level, 1..=i32::from(self.max_level)) {
            self.set_level(level as u8);
        }
        paper::heading(ui, "Klasse");
        if self.own_toggle(ui, "+ Eigene Klasse eintragen") {
            self.own_class(ui, art);
        }
        let all: Vec<Class> = self.cat.classes.values().cloned().collect();
        for c in &all {
            let key = c.key.iter().map(|a| a.name()).collect::<Vec<_>>().join(" oder ");
            let magic = c.casting.as_ref().map_or("", |_| " Wirkt Zauber.");
            let note = format!("{} {} LP je Stufe, Schlüssel: {key}.{magic}", c.text, c.hp);
            if paper::option(ui, self.bogen.build.class == c.id, &c.name, &note).clicked() {
                self.pick_class(&c.id);
            }
        }
        if let Some(c) = self.cat.classes.get(&self.bogen.build.class) {
            if !c.features.is_empty() {
                paper::heading(ui, "Fähigkeiten");
                for f in &c.features {
                    paper::text(ui, format!("Stufe {} · {}: {}", f.level, f.name, f.text));
                }
            }
        }
    }

    fn own_class(&mut self, ui: &mut Ui, art: &mut Art) {
        self.own_name(ui, "Deine Klasse");
        paper::stepper(ui, "Lebenspunkte je Stufe", &mut self.own.hp, 6..=12);
        paper::stepper(ui, "Freie Fertigkeiten", &mut self.own.free, 2..=6);
        paper::text(ui, "Schlüsselattribut (eines oder mehrere)");
        Self::attr_chips(ui, &mut self.own.attrs, 6, None);
        const ARMOR: [&str; 4] = ["keine", "leicht", "mittel", "schwer"];
        ui.horizontal_wrapped(|ui| {
            paper::text(ui, "Rüstung:");
            for (i, a) in ARMOR.iter().enumerate() {
                if paper::chip(ui, self.own.armor == i, a).clicked() {
                    self.own.armor = i;
                }
            }
            if paper::chip(ui, self.own.martial, "Kriegswaffen").clicked() {
                self.own.martial = !self.own.martial;
            }
        });
        const CAST: [(&str, &str); 5] = [("", "keine Zauber"), ("arkan", "Arkan"), ("heilig", "Heilig"), ("seele", "Verborgen"), ("natur", "Wildwuchs")];
        ui.horizontal_wrapped(|ui| {
            for (i, (_, n)) in CAST.iter().enumerate() {
                if paper::chip(ui, self.own.casting == i, n).clicked() {
                    self.own.casting = i;
                }
            }
        });
        paper::text(ui, "Talente und Startausrüstung wie bei");
        let bases: Vec<(String, String)> = self.cat.classes.values().filter(|c| !c.feats.is_empty()).map(|c| (c.id.clone(), c.name.clone())).collect();
        ui.horizontal_wrapped(|ui| {
            for (id, name) in &bases {
                if paper::chip(ui, self.own.base == *id, name).clicked() {
                    self.own.base = id.clone();
                }
            }
        });
        if btn("Klasse übernehmen").icon("check-mark").small().primary().enabled(!self.own.name.trim().is_empty()).show(ui, art).clicked() {
            let id = unique_id("eigen");
            let mut c = pnp_rules::catalog::class_template(self.own.name.trim());
            c.id = id.clone();
            c.text = self.own.text.trim().into();
            c.hp = self.own.hp;
            c.free_skills = self.own.free as u8;
            if !self.own.attrs.is_empty() {
                c.key = self.own.attrs.clone();
            }
            c.armor = ARMOR[self.own.armor].into();
            c.weapons = if self.own.martial { "krieg" } else { "einfach" }.into();
            if let Some(base) = self.cat.classes.get(&self.own.base) {
                c.kit = base.kit.clone();
                c.feats = base.feats.iter().map(|f| Feat { id: format!("{id}-{}", f.id), owner: id.clone(), ..f.clone() }).collect();
            }
            if self.own.casting > 0 {
                let attr = c.key.first().copied().unwrap_or(Attr::Ver);
                c.casting = Some(Casting { tradition: CAST[self.own.casting].0.into(), attr, slots: true, focus: 0 });
                c.prof.insert("zauber".into(), vec![[1, 1], [7, 2], [15, 3]]);
            }
            self.bogen.own.classes.push(c);
            self.catalog_changed();
            self.pick_class(&id);
            self.own = Own::default();
        }
    }

    fn attribute(&mut self, ui: &mut Ui) {
        let free = !self.bogen.build.attr_fix.is_empty();
        ui.horizontal(|ui| {
            if paper::chip(ui, !free, "Aus Stärken").clicked() {
                self.bogen.build.attr_fix.clear();
            }
            if paper::chip(ui, free, "Frei eintragen").clicked() && !free {
                self.bogen.build.attr_fix = self.sheet.stats.attrs.to_vec();
            }
        });
        if self.bogen.build.attr_fix.len() == 6 {
            paper::hint(ui, if self.free { "Hausregel: die Werte gelten genau so." } else { "Hausregel: die Spielleitung muss die Werte erst genehmigen." });
            for a in Attr::ALL {
                paper::stepper(ui, a.name(), &mut self.bogen.build.attr_fix[a as usize], -5..=10);
            }
        }
        let cat = &self.cat;
        let d = &mut self.bogen.build;
        if let Some(a) = cat.ancestries.get(&d.ancestry) {
            let n = if a.boost.is_empty() { 2 } else { 1 };
            paper::heading(ui, &format!("Volk: {n} freie Stärke{}", if n == 2 { "n" } else { "" }));
            Self::attr_chips(ui, &mut d.ancestry_boosts, n, parse_attr(&a.boost));
        } else {
            paper::hint(ui, "Für Volksstärken zuerst ein Volk wählen.");
        }
        if let Some(b) = cat.backgrounds.get(&d.background) {
            paper::heading(ui, &format!("Herkunft ({}): eine von beiden", b.name));
            ui.horizontal_wrapped(|ui| {
                for a in if b.boosts.is_empty() { Attr::ALL.to_vec() } else { b.boosts.clone() } {
                    if paper::chip(ui, d.background_boost == Some(a), a.name()).clicked() {
                        d.background_boost = Some(a);
                    }
                }
            });
            paper::text(ui, "und eine weitere freie");
            ui.horizontal_wrapped(|ui| {
                for a in Attr::ALL.into_iter().filter(|a| Some(*a) != d.background_boost) {
                    if paper::chip(ui, d.background_free == Some(a), a.name()).clicked() {
                        d.background_free = Some(a);
                    }
                }
            });
        }
        if let Some(c) = cat.classes.get(&d.class) {
            paper::heading(ui, &format!("Schlüsselattribut ({})", c.name));
            ui.horizontal_wrapped(|ui| {
                for &a in &c.key {
                    if paper::chip(ui, d.key_attr == Some(a), a.name()).clicked() {
                        d.key_attr = Some(a);
                    }
                }
            });
        }
        paper::heading(ui, &format!("Vier freie Stärken ({}/4)", d.free_boosts.len()));
        Self::attr_chips(ui, &mut d.free_boosts, 4, None);
        for level in [5u8, 10, 15, 20] {
            if level <= d.level {
                let c = d.choices.entry(level).or_default();
                paper::heading(ui, &format!("Stufe {level}: vier Stärken ({}/4)", c.boosts.len()));
                Self::attr_chips(ui, &mut c.boosts, 4, None);
            }
        }
    }

    fn fertigkeiten(&mut self, ui: &mut Ui, art: &mut Art) {
        let cat = &self.cat;
        let d = &mut self.bogen.build;
        let name = |id: &String| cat.skills.get(id).map_or(id.clone(), |s| s.name.clone());
        let fixed: Vec<String> = cat
            .classes
            .get(&d.class)
            .map(|c| c.skills.clone())
            .unwrap_or_default()
            .into_iter()
            .chain(cat.backgrounds.get(&d.background).map(|b| b.skill.clone()))
            .filter(|s| !s.is_empty())
            .collect();
        if !fixed.is_empty() {
            paper::hint(ui, format!("Schon geübt: {}", fixed.iter().map(name).collect::<Vec<_>>().join(", ")));
        }
        if cat.classes.contains_key(&d.class) {
            let free = free_skill_options(d, cat);
            let n = free_skill_count(d, cat);
            d.skills.retain(|s| free.contains(s));
            d.skills.truncate(n);
            paper::heading(ui, &format!("Freie Wahl ({}/{n})", d.skills.len()));
            for id in free {
                let Some(s) = cat.skills.get(&id) else { continue };
                let on = d.skills.contains(&id);
                if paper::option(ui, on, &format!("{} ({})", s.name, s.attr.name()), &s.text).clicked() {
                    if on {
                        d.skills.retain(|x| *x != id);
                    } else if d.skills.len() < n {
                        d.skills.push(id.clone());
                    } else if n > 0 {
                        d.skills.remove(0);
                        d.skills.push(id.clone());
                    }
                }
            }
        } else {
            paper::hint(ui, "Wähle zuerst eine Klasse.");
        }
        for level in 1..=d.level {
            if !slots(d, cat, level).contains(&Slot::SkillIncrease) {
                continue;
            }
            let options = increase_options(d, cat, level);
            let c = d.choices.entry(level).or_default();
            paper::heading(ui, &format!("Stufe {level}: eine Fertigkeit steigern"));
            ui.horizontal_wrapped(|ui| {
                for id in &options {
                    if paper::chip(ui, c.skill_increase.as_ref() == Some(id), &name(id)).clicked() {
                        c.skill_increase = Some(id.clone());
                    }
                }
            });
        }
        for level in 1..=d.level {
            let wanted = d.choices.get(&level).map_or(0, |c| {
                [&c.ancestry_feat, &c.class_feat, &c.skill_feat, &c.general_feat].into_iter().flatten().filter_map(|id| cat.feats.get(id)).filter(|f| f.effects.iter().any(|e| e.target == "wahlfertigkeit")).count()
            });
            if wanted == 0 {
                continue;
            }
            let ranks = d.skill_ranks(cat, level);
            let c = d.choices.entry(level).or_default();
            paper::heading(ui, &format!("Stufe {level}: Zusatzfertigkeit aus Talent ({}/{wanted})", c.extra_skills.len()));
            ui.horizontal_wrapped(|ui| {
                for (id, rank) in &ranks {
                    let on = c.extra_skills.contains(id);
                    if (*rank == 0 || on) && paper::chip(ui, on, &name(id)).clicked() {
                        if on {
                            c.extra_skills.retain(|x| x != id);
                        } else {
                            if c.extra_skills.len() >= wanted {
                                c.extra_skills.remove(0);
                            }
                            c.extra_skills.push(id.clone());
                        }
                    }
                }
            });
        }
        if self.own_toggle(ui, "+ Eigene Fertigkeit eintragen") {
            self.own_name(ui, "Deine Fertigkeit");
            Self::attr_chips(ui, &mut self.own.attrs, 1, None);
            if btn("Fertigkeit übernehmen").icon("check-mark").small().enabled(!self.own.name.trim().is_empty()).show(ui, art).clicked() {
                let id = unique_id("fertig").replace('-', "_");
                self.bogen.own.skills.push(Skill { id: id.clone(), name: self.own.name.trim().into(), attr: self.own.attrs.first().copied().unwrap_or(Attr::Ver), text: self.own.text.trim().into() });
                self.catalog_changed();
                self.bogen.build.skills.insert(0, id);
                self.own = Own::default();
            }
        }
    }

    fn talente(&mut self, ui: &mut Ui, art: &mut Art) {
        let level = self.bogen.build.level;
        let open: Vec<(u8, Slot)> = (1..=level).flat_map(|l| slots(&self.bogen.build, &self.cat, l).into_iter().map(move |s| (l, s))).filter(|(_, s)| slot_name(*s).is_some()).collect();
        if open.is_empty() {
            paper::hint(ui, "Wähle zuerst Volk und Klasse.");
            return;
        }
        if !open.iter().any(|(l, s)| (*l, Some(*s)) == self.slot) {
            self.slot = (open[0].0, Some(open[0].1));
        }
        ui.horizontal_wrapped(|ui| {
            for &(l, s) in &open {
                let chosen = self.bogen.build.choices.get(&l).and_then(|c| feat_of(c, s)).and_then(|id| self.cat.feats.get(id)).map(|f| f.name.clone());
                let text = format!("{l} · {}{}", slot_name(s).unwrap_or(""), chosen.map_or(" ?".to_string(), |n| format!(": {n}")));
                if paper::chip(ui, self.slot == (l, Some(s)), &text).clicked() {
                    self.slot = (l, Some(s));
                }
            }
        });
        let (l, Some(slot)) = self.slot else { return };
        paper::heading(ui, &format!("Stufe {l}: {}", slot_name(slot).unwrap_or("")));
        let options: Vec<Feat> = feat_options(&self.bogen.build, &self.cat, l, slot).into_iter().cloned().collect();
        if options.is_empty() {
            paper::hint(ui, "Hierfür gibt es noch nichts – wähle erst Volk, Klasse oder Fertigkeiten, oder trage ein eigenes Talent ein.");
        }
        let current = self.bogen.build.choices.get(&l).and_then(|c| feat_of(c, slot)).cloned();
        for f in options {
            let cost = match f.actions.as_str() {
                "" => String::new(),
                "R" => " (Reaktion)".into(),
                "F" => " (frei)".into(),
                n => format!(" ({n} Aktion)"),
            };
            if paper::option(ui, current.as_ref() == Some(&f.id), &format!("{}{cost}", f.name), &f.text).clicked() {
                let c = self.bogen.build.choices.entry(l).or_default();
                *feat_field(c, slot) = Some(f.id.clone());
                // gleich zur nächsten offenen Wahl
                let next = open.iter().find(|&&(x, s)| (x, s) != (l, slot) && self.bogen.build.choices.get(&x).and_then(|c| feat_of(c, s)).is_none());
                if let Some(&(x, s)) = next {
                    self.slot = (x, Some(s));
                }
            }
        }
        let label = if self.gm { "+ Eigenes Talent eintragen" } else { "+ Eigenes Talent vorschlagen" };
        if self.own_toggle(ui, label) {
            self.own_name(ui, "Dein Talent");
            if !self.gm {
                paper::hint(ui, "Die Spielleitung prüft es; genehmigt kommt es zusätzlich auf den Bogen.");
            }
            if btn(if self.gm { "Talent übernehmen" } else { "Zur Genehmigung vormerken" }).icon("check-mark").small().enabled(!self.own.name.trim().is_empty()).show(ui, art).clicked() {
                let kind = match slot {
                    Slot::AncestryFeat => FeatKind::Volk,
                    Slot::ClassFeat => FeatKind::Klasse,
                    Slot::SkillFeat => FeatKind::Fertigkeit,
                    _ => FeatKind::Allgemein,
                };
                let f = Feat { id: unique_id("talent"), name: self.own.name.trim().into(), text: self.own.text.trim().into(), kind, owner: "*".into(), level: 1, ..Feat::default() };
                if self.gm {
                    let id = f.id.clone();
                    self.bogen.own.feats.push(f);
                    self.catalog_changed();
                    *feat_field(self.bogen.build.choices.entry(l).or_default(), slot) = Some(id);
                } else {
                    self.bogen.requests.push(Proposal::new(&unique_id("antrag"), "", "", level, Content::Feat(f), ""));
                }
                self.own = Own::default();
            }
        }
    }

    fn zauber(&mut self, ui: &mut Ui, art: &mut Art) {
        let Some(casting) = self.cat.classes.get(&self.bogen.build.class).and_then(|c| c.casting.clone()) else {
            paper::hint(ui, "Diese Klasse wirkt keine Zauber. Mit einer zaubernden Klasse (oder einer eigenen) geht es hier weiter.");
            return;
        };
        let level = self.bogen.build.level;
        let max = pnp_rules::character::max_spell_rank(level);
        let room: u32 = if casting.slots { pnp_rules::character::spell_slots(level)[1..].iter().map(|&s| u32::from(s)).sum() } else { u32::from(casting.focus) };
        let ranks: Vec<u8> = self.bogen.build.spells.iter().map(|s| forge(s, &self.cat).rank).collect();
        paper::hint(ui, format!("Kniffe {}/5 · Zauber {}/{room} · höchster Rang {max}", ranks.iter().filter(|r| **r == 0).count(), ranks.iter().filter(|r| **r > 0).count()));
        let mine: Vec<(usize, String)> = self.bogen.build.spells.iter().enumerate().map(|(i, s)| (i, forge(s, &self.cat).name)).collect();
        if !mine.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let mut remove = None;
                for (i, n) in &mine {
                    if paper::chip(ui, true, &format!("{n}  ×")).clicked() {
                        remove = Some(*i);
                    }
                }
                if let Some(i) = remove {
                    self.bogen.build.spells.remove(i);
                }
            });
        }
        ui.horizontal(|ui| {
            if paper::chip(ui, !self.forging, "Zauberbuch").clicked() {
                self.forging = false;
            }
            if paper::chip(ui, self.forging, "Zauberschmiede").clicked() {
                self.forging = true;
                self.spec.tradition = casting.tradition.clone();
            }
        });
        if self.forging {
            smith::ui(ui, art, &mut self.spec, &self.cat, max, &mut self.seed);
            ui.add_space(6.0);
            let label = if self.gm { "Zauber übernehmen" } else { "Zur Genehmigung vormerken" };
            if btn(label).icon("check-mark").primary().show(ui, art).clicked() {
                let spell = forge(&self.spec, &self.cat);
                let mut spec = spell.spec;
                spec.name = spell.name;
                if self.gm {
                    self.bogen.build.spells.push(spec);
                } else {
                    self.bogen.requests.push(Proposal::new(&unique_id("antrag"), "", "", level, Content::Spell(spec), ""));
                }
                self.forging = false;
                self.message = Some(if self.gm { "Zauber aufgeschrieben." } else { "Vorgemerkt: die Spielleitung prüft ihn." }.into());
            }
            return;
        }
        let book: Vec<SpellSpec> = self.cat.spells.values().filter(|s| s.tradition == casting.tradition).cloned().collect();
        for s in book {
            let spell = forge(&s, &self.cat);
            if spell.rank > max {
                continue;
            }
            let on = self.bogen.build.spells.iter().any(|x| forge(x, &self.cat).name == spell.name);
            let rank = if spell.rank == 0 { "Kniff".to_string() } else { format!("Rang {}", spell.rank) };
            if paper::option(ui, on, &format!("{} · {rank}", spell.name), &spell.description).clicked() {
                if on {
                    let cat = &self.cat;
                    self.bogen.build.spells.retain(|x| forge(x, cat).name != spell.name);
                } else {
                    self.bogen.build.spells.push(s);
                }
            }
        }
    }

    fn ausruestung(&mut self, ui: &mut Ui, art: &mut Art) {
        let spent = model::extra_cost(&self.bogen.build, &self.cat);
        paper::hint(ui, format!("Die Ausrüstung deiner Klasse ist geschenkt. Dazugekauft: {spent} von {} Silber.", pnp_rules::character::START_SILVER));
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, id) in self.bogen.build.equipment.iter().enumerate() {
                let name = model::item_name(&self.cat, id).unwrap_or_else(|| id.clone());
                if paper::chip(ui, true, &format!("{name}  ×")).clicked() {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            self.bogen.build.equipment.remove(i);
        }
        if self.own_toggle(ui, "+ Eigenen Gegenstand eintragen") {
            self.own_name(ui, "Dein Gegenstand");
            paper::hint(ui, "Besondere Werte schlägst du später im Inventar vor, die Spielleitung bestätigt sie.");
            if btn("Einpacken").icon("check-mark").small().enabled(!self.own.name.trim().is_empty()).show(ui, art).clicked() {
                let id = unique_id("ding");
                self.bogen.own.equipment.gear.push(Gear { id: id.clone(), name: self.own.name.trim().into(), text: self.own.text.trim().into(), ..Gear::default() });
                self.catalog_changed();
                self.bogen.build.equipment.push(id);
                self.own = Own::default();
            }
        }
        let groups: [(&str, Vec<Entry>); 3] = [
            ("Waffen", self.cat.weapons.values().filter(|w| w.id != "faust").map(|w| (w.id.clone(), w.name.clone(), format!("{} {} · {} Silber", w.damage, w.damage_type, w.price))).collect()),
            ("Rüstungen und Schilde", self.cat.armors.values().map(|a| (a.id.clone(), a.name.clone(), format!("Rüstung +{} · {} · {} Silber", a.ac, a.category, a.price))).collect()),
            ("Sachen", self.cat.gear.values().map(|g| (g.id.clone(), g.name.clone(), format!("{} · {} Silber", g.text, g.price))).collect()),
        ];
        for (title, list) in groups {
            paper::heading(ui, title);
            ui.horizontal_wrapped(|ui| {
                for (id, name, note) in list {
                    let n = self.bogen.build.equipment.iter().filter(|x| **x == id).count();
                    let label = if n > 0 { format!("{name} ({n})") } else { name };
                    if design::tip(paper::chip(ui, n > 0, &label), &note).clicked() {
                        self.bogen.build.equipment.push(id);
                    }
                }
            });
        }
    }

    fn aussehen(&mut self, ui: &mut Ui, art: &mut Art) {
        ui.horizontal(|ui| {
            if btn("Passend zu Volk und Klasse").icon("meeple").small().show(ui, art).clicked() {
                self.dressed_by_rules = true;
                self.dress();
            }
        });
        if avatar::editor(ui, art, &mut self.look, &mut self.group) {
            self.dressed_by_rules = false;
        }
    }

    fn geschichte(&mut self, ui: &mut Ui, art: &mut Art) {
        paper::heading(ui, "Name");
        ui.horizontal(|ui| {
            if btn("Name würfeln").icon("crystal-ball").small().show(ui, art).clicked() {
                let seed = self.next_seed();
                self.bogen.build.name = story::name(&mut Rng::new(seed));
            }
        });
        paper::write(ui, &mut self.bogen.build.name, "Wie heißt du?", 60);
        paper::heading(ui, "Farbe der Figur");
        ui.horizontal_wrapped(|ui| {
            for c in pnp_core::util::COLORS {
                if paper::blot(ui, theme::hex(c), self.color == c, c).clicked() {
                    self.color = c.to_string();
                }
            }
        });
        paper::heading(ui, "In einem Satz");
        paper::write(ui, &mut self.bogen.build.concept, "z. B. eine Kartografin, die ihre eigene Karte sucht", 160);
        paper::heading(ui, "Aussehen und Auftreten");
        paper::write_lines(ui, &mut self.bogen.build.appearance, "Was fällt anderen zuerst auf?", 3, 600);
        paper::heading(ui, "Geschichte");
        paper::write_lines(ui, &mut self.bogen.build.story, "Woher kommst du, was treibt dich um?", 7, 3000);
    }
}

fn parse_attr(s: &str) -> Option<Attr> {
    Attr::ALL.into_iter().find(|a| a.key() == s)
}

pub fn slot_name(s: Slot) -> Option<&'static str> {
    match s {
        Slot::AncestryFeat => Some("Volkstalent"),
        Slot::ClassFeat => Some("Klassentalent"),
        Slot::SkillFeat => Some("Fertigkeitstalent"),
        Slot::GeneralFeat => Some("Allgemeines Talent"),
        Slot::SkillIncrease | Slot::Boosts => None,
    }
}

pub fn feat_of(c: &pnp_rules::LevelChoice, s: Slot) -> Option<&String> {
    match s {
        Slot::AncestryFeat => c.ancestry_feat.as_ref(),
        Slot::ClassFeat => c.class_feat.as_ref(),
        Slot::SkillFeat => c.skill_feat.as_ref(),
        Slot::GeneralFeat => c.general_feat.as_ref(),
        _ => None,
    }
}

pub fn feat_field(c: &mut pnp_rules::LevelChoice, s: Slot) -> &mut Option<String> {
    match s {
        Slot::AncestryFeat => &mut c.ancestry_feat,
        Slot::ClassFeat => &mut c.class_feat,
        Slot::SkillFeat => &mut c.skill_feat,
        _ => &mut c.general_feat,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alles_und_jede_seite_wuerfeln_ergibt_eine_fertige_figur() {
        for seed in 1..25 {
            let mut c = Creation::new("", false, seed);
            c.roll_all();
            assert_eq!(c.blocker(), None, "Saat {seed}");
            for (p, _) in PAGES {
                c.roll(p);
            }
            assert_eq!(c.blocker(), None, "Saat {seed} nach Einzelwürfen");
        }
    }

    #[test]
    fn seitenweise_wuerfeln_von_leer_an() {
        let mut c = Creation::new("Ada", true, 9);
        for (p, _) in PAGES {
            c.roll(p);
        }
        // Stärken und Talente hängen an Volk und Klasse und sind jetzt gewürfelt
        c.roll(Page::Attribute);
        c.roll(Page::Fertigkeiten);
        assert_eq!(c.blocker(), None);
    }
}
