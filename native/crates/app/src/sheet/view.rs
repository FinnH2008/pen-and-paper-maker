//! Der fertige Bogen: ansehen und damit spielen. Würfe aus Werten, Angriffen und Zaubern, Lebenspunkte,
//! Zustände, Inventar, Stufenaufstieg, Notizen und die Entscheidungen der Spielleitung.
use super::avatar::{self, Preview};
use super::create::{feat_field, feat_of, slot_name, unique_id};
use super::model::{self, Bogen};
use super::{paper, smith, talent};
use crate::art::Art;
use crate::design::{self, btn};
use crate::session::Session;
use crate::theme::{self, bold};
use egui::{vec2, Color32, Rect, Ui, UiBuilder};
use pnp_avatar::Appearance;
use pnp_core::state::Char;
use pnp_rules::creation::{feat_options, increase_options, slots};
use pnp_rules::play::{condition_modifier, multiple_attack_penalty, RANKS};
use pnp_rules::guard;
use pnp_rules::{assess, autobuild, forge, weaken, Attr, Catalog, Content, Feat, FeatKind, LevelChoice, Proposal, Sheet, Slot, SpellSpec, Status, Turn, Verdict};
use pnp_rules::character::Strike;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Werte,
    Fertigkeiten,
    Kampf,
    Zauber,
    Talente,
    Inventar,
    Stufe,
    Aussehen,
    Notizen,
}

pub const TABS: [(Tab, &str); 9] = [
    (Tab::Werte, "Werte"),
    (Tab::Fertigkeiten, "Fertigkeiten"),
    (Tab::Kampf, "Kampf"),
    (Tab::Zauber, "Zauber"),
    (Tab::Talente, "Talente"),
    (Tab::Inventar, "Inventar"),
    (Tab::Stufe, "Aufstieg"),
    (Tab::Aussehen, "Aussehen"),
    (Tab::Notizen, "Notizen"),
];

pub fn content_name(c: &Content, cat: &Catalog) -> String {
    match c {
        Content::Item(i) => format!("Gegenstand „{}“", i.name),
        Content::Spell(s) => format!("Zauber „{}“", forge(s, cat).name),
        Content::Feat(f) => format!("Talent „{}“", f.name),
    }
}

pub struct Reading {
    pub cid: String,
    bogen: Bogen,
    /// Spielleitung oder Spielregel „freier Bogen“; sonst gelten die Grenzen von `pnp_rules::guard`
    free: bool,
    /// gewünschter Handel (holt sich die Tischansicht ab)
    pub trade: Option<crate::ui::handel::Trade>,
    /// „geben …“ bzw. „hinlegen“
    pub wish: Option<crate::ui::geben::Wish>,
    /// Gegenstand, bei dem „wegwerfen“ gerade nachfragt
    discard: Option<String>,
    /// Stand im Spiel, den `bogen` kennt, und was davon unterwegs ist
    synced: String,
    sent: Option<String>,
    pushed_at: f64,
    dirty: bool,
    /// gewünschte Lebenspunkte, bis sie angekommen sind
    hp: Option<i32>,
    typed_at: Option<f64>,
    cat: Catalog,
    pub tab: Tab,
    turn: Turn,
    level: Option<LevelChoice>,
    spec: SpellSpec,
    forging: bool,
    seed: u64,
    new_item: String,
    own_name: String,
    own_text: String,
    blocks: talent::Blocks,
    comment: String,
    damage: i32,
    look: Appearance,
    look_changed: bool,
    group: usize,
    last_roll: String,
    pub message: Option<String>,
}

impl Reading {
    pub fn new(ch: &Char, seed: u64) -> Option<Reading> {
        let bogen = Bogen::parse(&ch.sheet)?;
        let cat = bogen.catalog();
        let tradition = cat.classes.get(&bogen.build.class).and_then(|c| c.casting.as_ref()).map_or("arkan".to_string(), |c| c.tradition.clone());
        let spec = smith::fresh(&cat, &tradition);
        let turn = Turn::start(&bogen.play.conditions, &cat);
        Some(Reading {
            cid: ch.id.clone(),
            synced: ch.sheet.clone(),
            free: false,
            trade: None,
            wish: None,
            discard: None,
            sent: None,
            pushed_at: 0.0,
            dirty: false,
            hp: None,
            typed_at: None,
            tab: Tab::Werte,
            turn,
            level: None,
            spec,
            forging: false,
            seed: seed | 1,
            new_item: String::new(),
            own_name: String::new(),
            own_text: String::new(),
            blocks: Default::default(),
            comment: String::new(),
            damage: 0,
            look: avatar::decode(&ch.art).unwrap_or_default(),
            look_changed: false,
            group: 0,
            last_roll: String::new(),
            message: None,
            cat,
            bogen,
        })
    }

    /// Änderungen von außen übernehmen (andere Seite, Spielleitung).
    fn reload(&mut self, ch: &Char) {
        if self.sent.as_deref() == Some(ch.sheet.as_str()) {
            self.synced = ch.sheet.clone();
            self.sent = None;
            self.hp = None;
        } else if ch.sheet != self.synced && !self.dirty {
            self.adopt(ch);
        }
    }

    fn adopt(&mut self, ch: &Char) {
        if let Some(b) = Bogen::parse(&ch.sheet) {
            self.bogen = b;
            self.cat = self.bogen.catalog();
            self.synced = ch.sheet.clone();
            self.sent = None;
            self.hp = None;
        }
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn flush(&mut self, s: &Session, ch: &Char, grants: &[Proposal], now: f64, out: &mut Vec<Value>) {
        if self.sent.is_some() && now - self.pushed_at > 3.0 {
            // abgelehnt oder verloren: zurück auf den Stand des Gastgebers
            self.adopt(ch);
            self.sent = None;
        }
        if !self.dirty || self.sent.is_some() || self.typed_at.is_some_and(|t| now - t < 1.2) {
            return;
        }
        let sheet = self.bogen.effective_in(&s.state, Some(ch), grants, &self.cat);
        let hp = self.hp.unwrap_or_else(|| model::health(&s.state, &self.cid, &sheet)).min(sheet.stats.hp_max);
        self.bogen.play.hp = hp;
        let list = model::sync_actions(&s.state, ch, &self.bogen, &sheet, &self.cat, hp, self.free);
        self.dirty = false;
        self.typed_at = None;
        if !list.is_empty() {
            self.sent = Some(self.bogen.text());
            self.pushed_at = now;
            out.extend(list);
        }
    }

    /// Beim Schließen nichts Getipptes verlieren.
    pub fn close(&mut self, s: &Session, out: &mut Vec<Value>) {
        self.free = s.is_gm() || guard::free_sheets(&s.state);
        if let Some(ch) = s.state.chars.get(&self.cid) {
            self.typed_at = None;
            self.sent = None;
            let grants = grants_of(ch);
            self.flush(s, ch, &grants, 0.0, out);
        }
    }

    fn roll(&mut self, out: &mut Vec<Value>, label: String, modifier: i32) {
        out.push(json!({ "type": "roll", "formula": format!("1d20{modifier:+}"), "label": label, "char": self.cid }));
        self.last_roll = label;
    }

    fn formula(&mut self, out: &mut Vec<Value>, label: String, formula: &str) {
        if formula.is_empty() {
            return;
        }
        out.push(json!({ "type": "roll", "formula": formula, "label": label, "char": self.cid }));
        self.last_roll = label;
    }

    fn modifier(&self, target: &str, attr: Option<Attr>) -> i32 {
        condition_modifier(&self.bogen.play.conditions, &self.cat, target, attr)
    }

    /// Ganze Seite. true = schließen.
    pub fn ui(&mut self, ui: &mut Ui, art: &mut Art, preview: &mut Preview, s: &Session, out: &mut Vec<Value>) -> bool {
        let Some(ch) = s.state.chars.get(&self.cid).cloned() else {
            paper::text(ui, "Diese Figur gibt es nicht mehr.");
            return btn("Schließen").show(ui, art).clicked();
        };
        self.free = s.is_gm() || guard::free_sheets(&s.state);
        self.reload(&ch);
        let grants = grants_of(&ch);
        let sheet = self.bogen.effective_in(&s.state, Some(&ch), &grants, &self.cat);
        let hp = self.hp.unwrap_or_else(|| model::health(&s.state, &self.cid, &sheet)).min(sheet.stats.hp_max);
        let mut close = false;

        let me = s.me();
        let gm = s.is_gm();
        ui.horizontal(|ui| {
            paper::title(ui, &ch.name, 27.0);
            let d = &self.bogen.build;
            let who = [self.cat.ancestries.get(&d.ancestry).map(|a| a.name.as_str()), self.cat.classes.get(&d.class).map(|c| c.name.as_str()), self.cat.backgrounds.get(&d.background).map(|b| b.name.as_str())];
            paper::hint(ui, format!("{} · Stufe {}", who.into_iter().flatten().collect::<Vec<_>>().join(" · "), d.level));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn("Schließen").small().show(ui, art).clicked() {
                    close = true;
                }
                let placed = s.state.scenes.get(&s.state.scene).is_some_and(|sc| sc.tokens.values().any(|t| t.char == self.cid));
                if !placed && (gm || ch.owners.get(me) == Some(&true)) && btn("Auf die Karte").icon("meeple").small().show(ui, art).clicked() {
                    out.push(json!({ "type": "token.place", "char": self.cid }));
                    self.message = Some("Die Figur steht jetzt auf der Karte.".into());
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            for (tab, name) in TABS {
                let name = if tab == Tab::Zauber && gm && self.bogen.open_requests(&grants).next().is_some() { "Zauber •" } else { name };
                if paper::chip(ui, self.tab == tab, name).clicked() {
                    self.tab = tab;
                    self.message = None;
                }
            }
        });
        design::divider(ui);

        let all = ui.available_rect_before_wrap();
        let side = (all.width() * 0.27).clamp(210.0, 300.0);
        let left = Rect::from_min_max(all.min, egui::pos2(all.left() + side, all.bottom()));
        let right = Rect::from_min_max(egui::pos2(left.right() + 18.0, all.top()), all.max);
        ui.painter().vline(left.right() + 9.0, all.y_range(), egui::Stroke::new(1.2, paper::RULE));
        let mut l = ui.new_child(UiBuilder::new().id_salt("seite").max_rect(left));
        l.set_clip_rect(left.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt("seite").auto_shrink(false).show(&mut l, |ui| {
            ui.set_width(ui.available_width() - 8.0);
            self.side(ui, art, preview, &sheet, hp, left.height());
        });
        let mut r = ui.new_child(UiBuilder::new().id_salt("inhalt").max_rect(right));
        r.set_clip_rect(right.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().id_salt(("bogenseite", self.tab as u8)).auto_shrink(false).show(&mut r, |ui| {
            ui.set_width(ui.available_width() - 12.0);
            if let Some(m) = &self.message {
                paper::warn(ui, m.clone());
            }
            self.result_line(ui, s);
            if gm {
                self.approvals(ui, art, &grants, &sheet, out);
            }
            if guard::under_review(&ch) {
                self.review(ui, art, gm, out);
            }
            design::slide_in(ui, self.tab as u8, vec2(24.0, 0.0), |ui| match self.tab {
                Tab::Werte => self.werte(ui, art, &sheet, out),
                Tab::Fertigkeiten => self.fertigkeiten(ui, &sheet, out),
                Tab::Kampf => self.kampf(ui, art, &sheet, out),
                Tab::Zauber => self.zauber(ui, art, &sheet, &grants, s, out),
                Tab::Talente => self.talente(ui, art, &sheet, &grants, s, out),
                Tab::Inventar => self.inventar(ui, art, &ch, s, out),
                Tab::Stufe => self.aufstieg(ui, art, &sheet, &ch, s, out),
                Tab::Aussehen => self.aussehen(ui, art, out),
                Tab::Notizen => self.notizen(ui),
            });
            ui.add_space(12.0);
        });
        let now = design::now(ui.ctx());
        self.flush(s, &ch, &grants, now, out);
        if self.dirty || self.sent.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
        }
        close
    }

    fn result_line(&self, ui: &mut Ui, s: &Session) {
        if self.last_roll.is_empty() {
            return;
        }
        let entry = s.state.log.values().filter(|e| e.roll.as_ref().is_some_and(|r| r.label.as_deref() == Some(&self.last_roll)) || e.text == self.last_roll).max_by_key(|e| e.n);
        let Some(r) = entry.and_then(|e| e.roll.as_ref()) else { return };
        let dice: Vec<String> = r.groups.iter().flat_map(crate::sheet::die_values).collect();
        egui::Frame::new().fill(Color32::from_rgba_unmultiplied(142, 36, 24, 26)).stroke(egui::Stroke::new(1.2, paper::WAX)).corner_radius(7).inner_margin(8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                paper::title(ui, &crate::sheet::number(r.total), 28.0);
                paper::text(ui, format!("{}  ({}{})", self.last_roll, r.formula, if dice.is_empty() { String::new() } else { format!(" · {}", dice.join(", ")) }));
            });
        });
        ui.add_space(4.0);
    }

    fn side(&mut self, ui: &mut Ui, art: &mut Art, preview: &mut Preview, sheet: &Sheet, hp: i32, height: f32) {
        preview.show(ui, &self.look, (height * 0.46).max(180.0));
        let st = &sheet.stats;
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), egui::Sense::hover());
        let temp = self.bogen.play.temp_hp;
        let label = format!("{hp} / {} LP{}", st.hp_max, if temp > 0 { format!("  (+{temp})") } else { String::new() });
        design::bar(ui, egui::Id::unique(("bogen_lp", &self.cid)), r, hp as f32 / st.hp_max.max(1) as f32, &label);
        ui.horizontal_wrapped(|ui| {
            for d in [-5, -1, 1, 5] {
                if (d < 0 || self.free) && paper::chip(ui, false, &format!("{d:+}")).clicked() {
                    self.change_hp(d, hp, st.hp_max);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            paper::stepper(ui, "", &mut self.damage, 0..=999);
            if paper::chip(ui, false, "Schaden").clicked() && self.damage > 0 {
                self.change_hp(-self.damage, hp, st.hp_max);
                self.damage = 0;
            }
            if self.free && paper::chip(ui, false, "Heilen").clicked() && self.damage > 0 {
                self.change_hp(self.damage, hp, st.hp_max);
                self.damage = 0;
            }
        });
        let mut temp = self.bogen.play.temp_hp;
        let most = if self.free { 999 } else { temp };
        if paper::stepper(ui, "Vorläufig", &mut temp, 0..=most) {
            self.bogen.play.temp_hp = temp;
            self.touch();
        }
        let mut hero = i32::from(self.bogen.play.hero_points);
        let most = if self.free { 3 } else { hero };
        if paper::stepper(ui, "Heldenpunkte", &mut hero, 0..=most) {
            self.bogen.play.hero_points = hero as u8;
            self.touch();
        }
        ui.horizontal(|ui| {
            if self.free && btn("Ausruhen").icon("check-mark").small().tip("Lebenspunkte, Zauberplätze und Zustände zurücksetzen").show(ui, art).clicked() {
                self.hp = Some(st.hp_max);
                self.bogen.play.temp_hp = 0;
                self.bogen.play.slots_used = [0; 11];
                self.bogen.play.focus_used = 0;
                self.bogen.play.conditions.retain(|k, _| matches!(k.as_str(), "gezeichnet" | "verzaubert"));
                self.message = Some("Ausgeschlafen.".into());
                self.touch();
            }
        });
        paper::heading(ui, "Zustände");
        let list: Vec<(String, String, String, bool)> = self.cat.conditions.values().map(|c| (c.id.clone(), c.name.clone(), c.text.clone(), c.valued)).collect();
        ui.horizontal_wrapped(|ui| {
            for (id, name, text, valued) in list {
                let stage = self.bogen.play.conditions.get(&id).copied().unwrap_or(0);
                let label = if stage > 0 && valued { format!("{name} {stage}") } else { name };
                let r = design::tip(paper::chip(ui, stage > 0, &label), &format!("{text}{}", if valued { "\nKlick: höher, Rechtsklick: niedriger" } else { "" }));
                let next = if r.clicked() {
                    Some(if valued { (stage + 1) % 5 } else { u8::from(stage == 0) })
                } else if r.secondary_clicked() {
                    Some(stage.saturating_sub(1))
                } else {
                    None
                };
                if let Some(n) = next {
                    if n == 0 {
                        self.bogen.play.conditions.shift_remove(&id);
                    } else {
                        self.bogen.play.conditions.insert(id.clone(), n);
                    }
                    self.touch();
                }
            }
        });
    }

    fn change_hp(&mut self, delta: i32, hp: i32, max: i32) {
        let mut delta = delta;
        // vorläufige Lebenspunkte fangen Schaden zuerst ab
        if delta < 0 {
            let soak = self.bogen.play.temp_hp.min(-delta);
            self.bogen.play.temp_hp -= soak;
            delta += soak;
        }
        self.hp = Some((hp + delta).clamp(0, max));
        self.touch();
    }

    fn werte(&mut self, ui: &mut Ui, art: &mut Art, sheet: &Sheet, out: &mut Vec<Value>) {
        let st = &sheet.stats;
        paper::heading(ui, "Attribute – antippen würfelt");
        let w = ((ui.available_width() - 48.0) / 6.0).floor().max(80.0);
        ui.horizontal_wrapped(|ui| {
            for a in Attr::ALL {
                let v = st.attrs[a as usize];
                if paper::stat(ui, a.name(), &format!("{v:+}"), "Attributsprobe", w).clicked() {
                    let m = v + self.modifier("", Some(a));
                    self.roll(out, a.name().to_string(), m);
                }
            }
        });
        paper::heading(ui, "Proben");
        ui.horizontal_wrapped(|ui| {
            let checks = [
                ("Wahrnehmung", st.perception.total, "wahrnehmung", Attr::Gsp),
                ("Zähigkeit", st.fortitude.total, "zaeh", Attr::Zae),
                ("Reflex", st.reflex.total, "reflex", Attr::Ges),
                ("Wille", st.will.total, "wille", Attr::Gsp),
                ("Initiative", st.initiative, "initiative", Attr::Gsp),
            ];
            for (name, total, target, attr) in checks {
                let m = self.modifier(target, Some(attr));
                if paper::stat(ui, name, &format!("{:+}", total + m), "würfeln", w.max(100.0)).clicked() {
                    self.roll(out, name.to_string(), total + m);
                }
            }
        });
        paper::heading(ui, "Verteidigung und Weiteres");
        ui.horizontal_wrapped(|ui| {
            let ac = st.ac + self.modifier("rk", Some(Attr::Ges));
            paper::stat(ui, "Rüstungsklasse", &ac.to_string(), "Wert, den Angreifer erreichen müssen", w.max(110.0));
            paper::stat(ui, "Tempo (Felder)", &(st.speed + self.modifier("tempo", None)).max(0).to_string(), "", w.max(110.0));
            paper::stat(ui, "Klassen-SG", &st.class_dc.total.to_string(), "", w.max(100.0));
            if st.spell.rank > 0 {
                paper::stat(ui, "Zauber-SG", &st.spell_dc.to_string(), "Rettungswurf gegen deine Zauber", w.max(100.0));
                if paper::stat(ui, "Zauberangriff", &format!("{:+}", st.spell_attack), "würfeln", w.max(110.0)).clicked() {
                    let m = st.spell_attack + self.modifier("angriff", None);
                    self.roll(out, "Zauberangriff".into(), m);
                }
            }
        });
        if !st.sources.is_empty() {
            paper::heading(ui, "Woher deine Boni kommen");
            for (target, from) in &st.sources {
                let list: Vec<String> = from.iter().map(|(name, v)| if *v == 0 { name.clone() } else { format!("{name} {v:+}") }).collect();
                paper::hint(ui, format!("{}: {}", pnp_rules::talent::target_name(target, &self.cat), list.join(", ")));
            }
        }
        if !st.senses.is_empty() {
            paper::hint(ui, format!("Sinne: {}", st.senses));
        }
        if !st.resistances.is_empty() {
            let r: Vec<String> = st.resistances.iter().map(|(k, v)| format!("{} {v}", self.cat.elements.get(k).map_or(k.as_str(), |e| e.name.as_str()))).collect();
            paper::hint(ui, format!("Widerstände: {}", r.join(", ")));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if btn("W20").icon("crystal-ball").small().show(ui, art).clicked() {
                self.roll(out, "Freier Wurf".into(), 0);
            }
            if self.bogen.play.conditions.contains_key("sterbend") && btn("Erholungswurf").small().danger().show(ui, art).clicked() {
                self.formula(out, "Erholungswurf".into(), "1d20");
            }
        });
    }

    fn fertigkeiten(&mut self, ui: &mut Ui, sheet: &Sheet, out: &mut Vec<Value>) {
        paper::heading(ui, "Fertigkeiten – antippen würfelt");
        let list: Vec<(String, String, Attr, i32, u8, String)> = self
            .cat
            .skills
            .values()
            .filter_map(|k| sheet.stats.skills.get(&k.id).map(|v| (k.id.clone(), k.name.clone(), k.attr, v.total, v.rank, k.text.clone())))
            .collect();
        let w = ((ui.available_width() - 8.0) / 2.0).max(220.0);
        ui.horizontal_wrapped(|ui| {
            for (id, name, attr, total, rank, text) in list {
                let m = total + self.modifier(&model::skill_key(&id), Some(attr));
                let (r, resp) = ui.allocate_exact_size(vec2(w, 34.0), egui::Sense::click());
                let hot = design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.12);
                let p = ui.painter();
                p.rect_filled(r.shrink(1.0), 5, Color32::from_rgba_unmultiplied(150, 98, 40, (14.0 + 34.0 * hot) as u8));
                for i in 0..4u8 {
                    let c = egui::pos2(r.left() + 11.0 + f32::from(i) * 9.0, r.center().y);
                    p.circle(c, 3.2, if i < rank { paper::WAX } else { Color32::TRANSPARENT }, egui::Stroke::new(1.0, paper::INK_SOFT));
                }
                p.text(egui::pos2(r.left() + 50.0, r.center().y), egui::Align2::LEFT_CENTER, format!("{name}  ({})", &attr.name()[..3]), bold(14.5), paper::INK);
                p.text(egui::pos2(r.right() - 10.0, r.center().y), egui::Align2::RIGHT_CENTER, format!("{m:+}"), theme::head(19.0), paper::INK);
                if design::tip(resp, &format!("{} · {text}", RANKS[usize::from(rank.min(4))])).clicked() {
                    self.roll(out, name, m);
                }
            }
        });
    }

    fn kampf(&mut self, ui: &mut Ui, art: &mut Art, sheet: &Sheet, out: &mut Vec<Value>) {
        paper::heading(ui, "Dein Zug");
        ui.horizontal(|ui| {
            for i in 0..3.max(self.turn.actions) {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 26.0), egui::Sense::hover());
                design::diamond(ui.painter(), r.center(), 9.0, if i < self.turn.actions { paper::WAX } else { paper::RULE.gamma_multiply(0.5) });
            }
            paper::text(ui, format!("{} Aktionen · Reaktion {}", self.turn.actions, if self.turn.reaction { "bereit" } else { "verbraucht" }));
            if paper::chip(ui, false, "1 Aktion nutzen").clicked() {
                self.message = self.turn.spend("1").err();
            }
            if paper::chip(ui, false, "Reaktion").clicked() {
                self.message = self.turn.spend("R").err();
            }
            if btn("Neuer Zug").small().show(ui, art).clicked() {
                self.turn = Turn::start(&self.bogen.play.conditions, &self.cat);
                self.message = None;
            }
        });
        paper::heading(ui, "Angriffe");
        if self.turn.attacks > 0 {
            paper::hint(ui, format!("Schon {} Angriff(e) in diesem Zug: der Abzug ist eingerechnet.", self.turn.attacks));
        }
        for strike in &sheet.stats.strikes {
            self.strike(ui, art, strike, out);
        }
        paper::heading(ui, "Alle Aktionen");
        let actions: Vec<(String, String, String, String)> = self.cat.actions.values().map(|a| (a.name.clone(), a.cost.clone(), a.skill.clone(), a.text.clone())).collect();
        ui.horizontal_wrapped(|ui| {
            for (name, cost, skill, text) in actions {
                if design::tip(paper::chip(ui, false, &format!("{name} ({cost})")), &text).clicked() {
                    self.message = self.turn.spend(&cost).err();
                    if self.message.is_none() {
                        let total = if skill == "wahrnehmung" { Some(sheet.stats.perception.total) } else { sheet.stats.skills.get(&skill).map(|s| s.total) };
                        if let Some(t) = total {
                            let m = t + self.modifier(&model::skill_key(&skill), self.cat.skills.get(&skill).map(|k| k.attr));
                            self.roll(out, name, m);
                        }
                    }
                }
            }
        });
    }

    fn strike(&mut self, ui: &mut Ui, art: &mut Art, st: &Strike, out: &mut Vec<Value>) {
        egui::Frame::new().fill(Color32::from_rgba_unmultiplied(150, 98, 40, 20)).corner_radius(7).inner_margin(8).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                paper::title(ui, &st.name, 19.0);
                let range = if st.range > 0 { format!(" · {} Felder", st.range) } else { String::new() };
                paper::hint(ui, format!("{} {}{range} {}", st.damage, st.damage_type, st.traits.join(", ")));
            });
            ui.horizontal_wrapped(|ui| {
                let base = st.attack + self.modifier("angriff", None);
                let penalty = multiple_attack_penalty(self.turn.attacks, st.agile);
                if btn(&format!("Angreifen {:+}", base + penalty)).icon("crossed-swords").small().primary().show(ui, art).clicked() {
                    match self.turn.strike(st.agile) {
                        Ok(p) => {
                            self.message = None;
                            self.roll(out, format!("Angriff: {}", st.name), base + p);
                        }
                        Err(e) => self.message = Some(e),
                    }
                }
                let bonus = self.modifier("schaden", None);
                let formula = if bonus == 0 { st.damage.clone() } else { format!("{}{bonus:+}", st.damage) };
                if btn(&format!("Schaden {formula}")).small().show(ui, art).clicked() {
                    self.formula(out, format!("Schaden: {}", st.name), &formula);
                }
                if btn("Kritisch ×2").small().show(ui, art).clicked() {
                    self.formula(out, format!("Kritischer Schaden: {}", st.name), &format!("({formula})*2"));
                }
            });
        });
        ui.add_space(4.0);
    }

    fn cast(&mut self, sheet: &Sheet, spec: &SpellSpec, out: &mut Vec<Value>) {
        let spell = forge(spec, &self.cat);
        let casting = self.cat.classes.get(&self.bogen.build.class).and_then(|c| c.casting.clone());
        if spell.rank > 0 {
            if casting.as_ref().is_some_and(|c| c.slots) {
                // niedrigster freier Platz ab dem Rang
                let slot = (usize::from(spell.rank)..11).find(|&r| self.bogen.play.slots_used[r] < sheet.stats.slots[r]);
                let Some(r) = slot else {
                    self.message = Some(format!("Kein Zauberplatz ab Rang {} mehr frei.", spell.rank));
                    return;
                };
                self.bogen.play.slots_used[r] += 1;
            } else if sheet.stats.focus > 0 {
                if self.bogen.play.focus_used >= sheet.stats.focus {
                    self.message = Some("Kein Fokuspunkt mehr.".into());
                    return;
                }
                self.bogen.play.focus_used += 1;
            }
            self.touch();
        }
        self.message = None;
        let cost = spell.spec.actions.clone();
        if cost != "ritual" {
            let _ = self.turn.spend(&cost);
        }
        let rank = if spell.rank == 0 { "Kniff".to_string() } else { format!("Rang {}", spell.rank) };
        out.push(json!({ "type": "chat", "as": self.cid, "emote": true, "text": format!("wirkt „{}“ ({rank}): {}", spell.name, spell.description) }));
        if spell.spec.save == "angriff" {
            let m = sheet.stats.spell_attack + self.modifier("angriff", None);
            self.roll(out, format!("Zauberangriff: {}", spell.name), m);
        }
        self.formula(out, format!("Zauber: {}", spell.name), &model::concrete(&spell.formula, sheet.build.level));
    }

    fn zauber(&mut self, ui: &mut Ui, art: &mut Art, sheet: &Sheet, grants: &[Proposal], s: &Session, out: &mut Vec<Value>) {
        let casting = self.cat.classes.get(&self.bogen.build.class).and_then(|c| c.casting.clone());
        let level = self.bogen.build.level;
        let max = pnp_rules::character::max_spell_rank(level);
        if casting.is_some() {
            paper::heading(ui, "Zauberplätze");
            ui.horizontal_wrapped(|ui| {
                for r in 1..11 {
                    let total = sheet.stats.slots[r];
                    if total == 0 {
                        continue;
                    }
                    paper::text(ui, format!("Rang {r}"));
                    for i in 0..total {
                        let used = i >= total - self.bogen.play.slots_used[r].min(total);
                        let (rect, resp) = ui.allocate_exact_size(vec2(17.0, 22.0), egui::Sense::click());
                        design::diamond(ui.painter(), rect.center(), 7.5, if used { paper::RULE.gamma_multiply(0.4) } else { paper::WAX });
                        let tip = if self.free { "Klick: verbrauchen oder zurückholen" } else { "Klick: verbrauchen" };
                        if design::tip(resp, tip).clicked() && (self.free || !used) {
                            let u = &mut self.bogen.play.slots_used[r];
                            *u = if used { u.saturating_sub(1) } else { (*u + 1).min(total) };
                            self.touch();
                        }
                    }
                    ui.add_space(8.0);
                }
                if sheet.stats.focus > 0 {
                    paper::text(ui, format!("Fokus {}/{}", sheet.stats.focus.saturating_sub(self.bogen.play.focus_used), sheet.stats.focus));
                }
            });
        }
        paper::heading(ui, "Deine Zauber");
        if sheet.build.spells.is_empty() {
            paper::hint(ui, "Noch keine Zauber aufgeschrieben.");
        }
        let spells = sheet.build.spells.clone();
        for (i, spec) in spells.iter().enumerate() {
            let spell = forge(spec, &self.cat);
            let color = theme::hex(&spell.color);
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(255, 244, 214, 90)).stroke(egui::Stroke::new(1.3, color)).corner_radius(7).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(18.0, 22.0), egui::Sense::hover());
                    design::gem(ui, r.center(), 7.0, color, 1.0);
                    paper::title(ui, &spell.name, 19.0);
                    paper::hint(ui, format!("{}{}", if spell.rank == 0 { "Kniff".to_string() } else { format!("Rang {}", spell.rank) }, if spell.formula.is_empty() { String::new() } else { format!(" · {}", model::concrete(&spell.formula, level)) }));
                });
                paper::hint(ui, &spell.description);
                ui.horizontal(|ui| {
                    if btn("Wirken").icon("crystal-ball").small().primary().show(ui, art).clicked() {
                        self.cast(sheet, spec, out);
                    }
                    // nur selbst aufgeschriebene lassen sich streichen
                    if i < self.bogen.build.spells.len() && paper::chip(ui, false, "streichen").clicked() {
                        self.bogen.build.spells.remove(i);
                        self.touch();
                    }
                });
            });
            ui.add_space(4.0);
        }
        self.request_list(ui, grants, |c| matches!(c, Content::Spell(_)));
        if casting.is_none() {
            paper::hint(ui, "Deine Klasse wirkt keine Zauber – vorschlagen kannst du trotzdem welche.");
        }
        ui.horizontal(|ui| {
            if paper::chip(ui, self.forging, "Zauberschmiede öffnen").clicked() {
                self.forging = !self.forging;
            }
        });
        if !self.forging {
            let tradition = casting.as_ref().map(|c| c.tradition.clone()).unwrap_or_default();
            let have: Vec<String> = sheet.build.spells.iter().map(|x| forge(x, &self.cat).name).collect();
            let book: Vec<SpellSpec> = self.cat.spells.values().filter(|x| x.tradition == tradition).cloned().collect();
            if !book.is_empty() {
                paper::heading(ui, "Aus dem Zauberbuch lernen");
            }
            ui.horizontal_wrapped(|ui| {
                for spec in book {
                    let spell = forge(&spec, &self.cat);
                    if spell.rank <= max && !have.contains(&spell.name) && design::tip(paper::chip(ui, false, &spell.name), &spell.description).clicked() {
                        self.bogen.build.spells.push(spec);
                        self.touch();
                    }
                }
            });
            return;
        }
        smith::ui(ui, art, &mut self.spec, &self.cat, max, &mut self.seed);
        ui.add_space(6.0);
        let gm = s.is_gm();
        if btn(if gm { "Aufschreiben" } else { "Zur Genehmigung schicken" }).icon("check-mark").primary().show(ui, art).clicked() {
            let spell = forge(&self.spec, &self.cat);
            let mut spec = spell.spec;
            spec.name = spell.name.clone();
            if gm {
                self.bogen.build.spells.push(spec);
            } else {
                self.submit(Content::Spell(spec), s, out);
            }
            self.forging = false;
            self.touch();
        }
    }

    fn submit(&mut self, content: Content, s: &Session, out: &mut Vec<Value>) {
        let name = content_name(&content, &self.cat);
        if self.bogen.requests.len() >= 20 {
            // Entschiedenes und Ältestes zuerst vergessen
            self.bogen.requests.remove(0);
        }
        self.bogen.requests.push(Proposal::new(&unique_id("antrag"), s.me(), &self.cid, self.bogen.build.level, content, ""));
        out.push(json!({ "type": "chat", "as": self.cid, "emote": true, "text": format!("bittet die Spielleitung um Genehmigung: {name}") }));
        self.message = Some(format!("{name} wurde eingereicht."));
        self.touch();
    }

    fn request_list(&mut self, ui: &mut Ui, grants: &[Proposal], want: impl Fn(&Content) -> bool) {
        let mut remove = None;
        for (i, r) in self.bogen.requests.iter().enumerate().filter(|(_, r)| want(&r.content)) {
            let name = content_name(&r.content, &self.cat);
            let (state, comment) = match Bogen::decision(grants, &r.id) {
                None => ("wartet auf die Spielleitung", String::new()),
                Some(g) => (
                    match g.status {
                        Status::Genehmigt => "genehmigt",
                        Status::Geaendert => "genehmigt, aber geändert",
                        _ => "abgelehnt",
                    },
                    g.gm_comment.clone(),
                ),
            };
            ui.horizontal_wrapped(|ui| {
                paper::hint(ui, format!("{name}: {state}{}", if comment.is_empty() { String::new() } else { format!(" – „{comment}“") }));
                if Bogen::decision(grants, &r.id).is_none() && paper::chip(ui, false, "zurückziehen").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.bogen.requests.remove(i);
            self.touch();
        }
    }

    /// Spielleitung: offene Anträge dieser Figur.
    fn approvals(&mut self, ui: &mut Ui, art: &mut Art, grants: &[Proposal], sheet: &Sheet, out: &mut Vec<Value>) {
        let open: Vec<Proposal> = self.bogen.open_requests(grants).cloned().collect();
        for p in open {
            let level = sheet.build.level;
            let a = assess(&p.content, level, &self.cat);
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(142, 36, 24, 24)).stroke(egui::Stroke::new(1.6, paper::WAX)).corner_radius(8).inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                paper::title(ui, &format!("Antrag: {}", content_name(&p.content, &self.cat)), 20.0);
                match &p.content {
                    Content::Spell(s) => paper::text(ui, forge(s, &self.cat).description),
                    Content::Feat(f) => {
                        paper::text(ui, f.text.clone());
                        // was es wirklich tut, egal was im Text steht
                        let what = pnp_rules::talent::summary(&f.effects, &f.wirkungen, &self.cat);
                        if !what.is_empty() {
                            paper::title(ui, &format!("Wirkt: {what}"), 16.0);
                        }
                    }
                    Content::Item(i) => paper::text(ui, i.text.clone()),
                }
                let verdict = match a.verdict {
                    Verdict::Schwach => "eher schwach",
                    Verdict::Passend => "passend",
                    Verdict::Stark => "stark",
                    Verdict::ZuStark => "viel zu stark",
                };
                paper::hint(ui, format!("Einschätzung: {verdict}. {}", a.hints.join(" ")));
                paper::write(ui, &mut self.comment, "Kommentar (optional)", 200);
                ui.horizontal(|ui| {
                    let mut decision = None;
                    if btn("Genehmigen").icon("check-mark").small().primary().show(ui, art).clicked() {
                        decision = Some(0);
                    }
                    if btn("Abgeschwächt genehmigen").small().show(ui, art).clicked() {
                        decision = Some(1);
                    }
                    if btn("Ablehnen").small().danger().show(ui, art).clicked() {
                        decision = Some(2);
                    }
                    if let Some(d) = decision {
                        let mut g = p.clone();
                        let comment = std::mem::take(&mut self.comment);
                        let done = match d {
                            0 => g.approve(&comment),
                            1 => g.modify(weaken(&p.content, level, &self.cat), &comment),
                            _ => g.reject(&comment),
                        };
                        if done.is_ok() {
                            let mut all = grants.to_vec();
                            all.push(g);
                            self.set_grants(ui.ctx(), &all, out);
                        }
                    }
                });
            });
            ui.add_space(6.0);
        }
    }

    fn talente(&mut self, ui: &mut Ui, art: &mut Art, sheet: &Sheet, grants: &[Proposal], s: &Session, out: &mut Vec<Value>) {
        let d = &sheet.build;
        let abilities = pnp_rules::talent::abilities(d, &self.cat, &sheet.play);
        let scene = s.state.scene.clone();
        if let Some(class) = self.cat.classes.get(&d.class) {
            paper::heading(ui, &format!("Fähigkeiten: {}", class.name));
            for f in class.features.iter().filter(|f| f.level <= d.level) {
                paper::text(ui, format!("{} (Stufe {}): {}", f.name, f.level, f.text));
                talent::extras(ui, &self.cat, &self.cid, &scene, &pnp_rules::talent::feature_id(&class.id, &f.name), &[], &f.wirkungen, &abilities, out);
            }
        }
        if let Some(h) = d.heritage(&self.cat) {
            paper::heading(ui, "Erbe");
            paper::text(ui, format!("{}: {}", h.name, h.text));
        }
        paper::heading(ui, "Talente");
        let feats: Vec<&Feat> = d.feat_ids(&self.cat, d.level).iter().filter_map(|id| self.cat.feats.get(id)).chain(&sheet.play.granted_feats).collect();
        for f in feats {
            let cost = match f.actions.as_str() {
                "" => "",
                "R" => " · Reaktion",
                "F" => " · freie Aktion",
                "1" => " · 1 Aktion",
                "2" => " · 2 Aktionen",
                _ => " · 3 Aktionen",
            };
            paper::title(ui, &format!("{}{cost}", f.name), 17.0);
            paper::hint(ui, &f.text);
            talent::extras(ui, &self.cat, &self.cid, &scene, &f.id, &f.effects, &f.wirkungen, &abilities, out);
        }
        self.request_list(ui, grants, |c| matches!(c, Content::Feat(_)));
        let gm = s.is_gm();
        paper::heading(ui, if gm { "Eigenes Talent verleihen" } else { "Eigenes Talent vorschlagen" });
        paper::write(ui, &mut self.own_name, "Name des Talents", 40);
        paper::write_lines(ui, &mut self.own_text, "Was kann es?", 2, 400);
        self.blocks.ui(ui, &self.cat);
        if btn(if gm { "Verleihen" } else { "Zur Genehmigung schicken" }).icon("check-mark").small().enabled(!self.own_name.trim().is_empty()).show(ui, art).clicked() {
            let f = Feat { id: unique_id("talent"), name: self.own_name.trim().into(), text: self.own_text.trim().into(), kind: FeatKind::Allgemein, owner: "*".into(), level: 1, wirkungen: std::mem::take(&mut self.blocks.list), ..Feat::default() };
            self.own_name.clear();
            self.own_text.clear();
            if gm {
                // gilt sofort: als schon genehmigter Antrag
                let mut p = Proposal::new(&unique_id("antrag"), "gm", &self.cid, d.level, Content::Feat(f), "");
                let _ = p.approve("");
                self.bogen.requests.push(p.clone());
                let mut all = grants.to_vec();
                all.push(p);
                self.set_grants(ui.ctx(), &all, out);
            } else {
                self.submit(Content::Feat(f), s, out);
            }
        }
    }

    fn set_grants(&mut self, ctx: &egui::Context, grants: &[Proposal], out: &mut Vec<Value>) {
        // nur Entscheidungen zu noch vorhandenen Anträgen behalten
        let all: Vec<&Proposal> = grants.iter().filter(|x| self.bogen.requests.iter().any(|r| r.id == x.id)).collect();
        out.push(json!({ "type": "char.set", "id": self.cid, "path": ["grants"], "value": serde_json::to_string(&all).unwrap_or_default() }));
        // Werte erst nachziehen, wenn die Entscheidung angekommen ist
        self.typed_at = Some(design::now(ctx) - 0.9);
        self.touch();
    }

    fn inventar(&mut self, ui: &mut Ui, art: &mut Art, ch: &Char, s: &Session, out: &mut Vec<Value>) {
        paper::heading(ui, "Geld");
        let mut silver = self.bogen.play.silver as i32;
        ui.horizontal(|ui| {
            paper::title(ui, &format!("{silver} Silber"), 18.0);
            for step in [-10, -1, 1, 10] {
                if (step < 0 || self.free) && paper::chip(ui, false, &format!("{step:+}")).clicked() {
                    silver = (silver + step).max(0);
                    self.bogen.play.silver = silver as u32;
                    self.touch();
                }
            }
        });
        if paper::chip(ui, false, "weitergeben oder handeln …").clicked() {
            self.trade = Some(crate::ui::handel::Trade { from: self.cid.clone(), ..Default::default() });
        }
        paper::heading(ui, "Gegenstände");
        crate::ui::gepaeck::meter(ui, &s.state, &self.cid, paper::INK);
        let mode = pnp_core::carry::mode(&s.state);
        let items: Vec<_> = ch.items.values().filter(|i| i.cat != "skill").cloned().collect();
        if items.is_empty() {
            paper::hint(ui, "Die Taschen sind leer.");
        }
        for i in &items {
            let worn = self.cat.weapons.values().any(|w| w.name == i.name) || self.cat.armors.values().any(|a| a.name == i.name) || i.props.as_ref().is_some_and(|p| p.kind == "waffe" || p.kind == "ruestung" || !p.effects.is_empty()) || i.powers().iter().any(|p| p.when == "anlegen");
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(150, 98, 40, 18)).corner_radius(6).inner_margin(6).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    paper::title(ui, &if i.qty == 1.0 { i.name.clone() } else { format!("{}× {}", crate::sheet::number(i.qty), i.name) }, 17.0);
                    paper::hint(ui, crate::ui::gepaeck::cost_label(mode, i));
                    let why = pnp_rules::usable::blocked(&s.state, ch, i);
                    let mine = crate::ui::geben::What::Own { from: self.cid.clone(), item: i.id.clone() };
                    if paper::chip(ui, false, "geben …").clicked() {
                        self.wish = Some(crate::ui::geben::Wish::Give(mine.clone()));
                    }
                    if paper::chip(ui, false, "hinlegen").clicked() {
                        self.wish = crate::ui::geben::place_wish(s, &mine);
                    }
                    if let Some(why) = &why {
                        paper::warn(ui, why);
                    } else if let Some(hint) = pnp_rules::usable::lacks(ch, i) {
                        paper::hint(ui, hint);
                    }
                    if worn && why.is_none() {
                        let on = !self.bogen.off.contains(&i.name);
                        if paper::chip(ui, on, if on { "angelegt" } else { "abgelegt" }).clicked() {
                            if on {
                                self.bogen.off.push(i.name.clone());
                            } else {
                                self.bogen.off.retain(|n| n != &i.name);
                            }
                            self.touch();
                        }
                    }
                    let usable = !i.roll.is_empty() || pnp_rules::consume::consumable(i).is_some();
                    let verb = match i.verb() {
                        "essen" => "essen",
                        "trinken" => "trinken",
                        _ => "benutzen",
                    };
                    if usable && why.is_none() && paper::chip(ui, false, verb).clicked() {
                        out.push(json!({ "type": "item.use", "char": self.cid, "item": i.id }));
                        self.last_roll = format!("{} benutzt {}", ch.name, i.name);
                    }
                    if i.props.is_none() {
                        if self.free && paper::chip(ui, false, "+1").clicked() {
                            out.push(json!({ "type": "char.set", "id": self.cid, "path": ["items", i.id, "qty"], "value": i.qty + 1.0 }));
                        }
                        if paper::chip(ui, false, "−1").clicked() && i.qty > 0.0 {
                            out.push(json!({ "type": "char.set", "id": self.cid, "path": ["items", i.id, "qty"], "value": i.qty - 1.0 }));
                        }
                    }
                    if self.discard.as_ref() == Some(&i.id) {
                        paper::warn(ui, "Wirklich wegwerfen?");
                        if paper::chip(ui, true, "ja, weg damit").clicked() {
                            out.push(json!({ "type": "char.del", "id": self.cid, "path": ["items", i.id] }));
                            self.discard = None;
                            self.touch();
                        }
                        if paper::chip(ui, false, "behalten").clicked() {
                            self.discard = None;
                        }
                    } else if paper::chip(ui, false, "wegwerfen").clicked() {
                        self.discard = Some(i.id.clone());
                    }
                });
                if !i.text.is_empty() {
                    paper::hint(ui, &i.text);
                }
                for p in i.powers() {
                    paper::hint(ui, crate::ui::power_text(i, p));
                }
            });
        }
        ui.add_space(6.0);
        if !self.free {
            paper::hint(ui, "Neues bekommst du aus Kisten, von der Spielleitung oder über einen Antrag (Schatzfenster).");
            return;
        }
        paper::write(ui, &mut self.new_item, "Neuer Gegenstand, z. B. Seil oder Langschwert", 80);
        if btn("Einpacken").icon("check-mark").small().enabled(!self.new_item.trim().is_empty()).show(ui, art).clicked() {
            let name = std::mem::take(&mut self.new_item);
            out.push(json!({ "type": "char.set", "id": self.cid, "path": ["items", pnp_core::util::uid("i", 10)], "value": { "name": name.trim(), "qty": 1, "cat": "item" } }));
            self.touch();
        }
    }

    /// Eigene Inhalte einer neuen Figur: die Spielleitung sieht sie durch.
    fn review(&mut self, ui: &mut Ui, art: &mut Art, gm: bool, out: &mut Vec<Value>) {
        if !gm {
            paper::warn(ui, "Die Spielleitung prüft deine eigenen Inhalte. Bis dahin kommt die Figur nicht auf die Karte.");
            return;
        }
        let (own, d) = (&self.bogen.own, &self.bogen.build);
        let mut list: Vec<String> = Vec::new();
        list.extend(own.ancestries.iter().map(|a| format!("Volk „{}“ ({} LP, Tempo {})", a.name, a.hp, a.speed)));
        list.extend(own.classes.iter().map(|c| format!("Klasse „{}“ ({} LP je Stufe)", c.name, c.hp)));
        list.extend(own.backgrounds.iter().map(|b| format!("Herkunft „{}“", b.name)));
        list.extend(own.skills.iter().map(|s| format!("Fertigkeit „{}“", s.name)));
        list.extend(own.equipment.gear.iter().map(|g| format!("Gegenstand „{}“", g.name)));
        if d.attr_fix.len() == 6 {
            list.push(format!("frei eingetragene Attribute {:?}", d.attr_fix));
        }
        list.extend(d.spells.iter().filter(|x| !self.cat.spells.values().any(|y| y == *x)).map(|x| format!("Zauber „{}“: {}", forge(x, &self.cat).name, forge(x, &self.cat).description)));
        paper::title(ui, "Eigene Inhalte prüfen", 20.0);
        paper::text(ui, list.join(" · "));
        if btn("Genehmigen").icon("check-mark").small().primary().show(ui, art).clicked() {
            out.push(json!({ "type": "set", "path": ["chars", self.cid, guard::REVIEW_KEY], "value": false }));
        }
        paper::hint(ui, "Nicht einverstanden? Dann die Figur entfernen und neu anlegen lassen.");
        ui.add_space(6.0);
    }

    fn aufstieg(&mut self, ui: &mut Ui, art: &mut Art, sheet: &Sheet, ch: &Char, s: &Session, out: &mut Vec<Value>) {
        let level = self.bogen.build.level;
        if s.is_gm() && level < 20 {
            ui.horizontal_wrapped(|ui| {
                let open = guard::released_level(ch) > level;
                if btn("Stufe freigeben").icon("check-mark").small().enabled(!open).tip("Diese Figur darf eine Stufe aufsteigen").show(ui, art).clicked() {
                    out.push(release(ch, level));
                }
                if btn("Allen freigeben").small().tip("Jede Heldenfigur darf eine Stufe aufsteigen").show(ui, art).clicked() {
                    out.extend(release_all(s));
                }
                if open {
                    paper::hint(ui, "Der Aufstieg ist freigegeben.");
                }
            });
        }
        if !self.free && level < 20 && level >= guard::released_level(ch) {
            paper::text(ui, "Noch keine neue Stufe: die Spielleitung gibt den Aufstieg frei.");
            return;
        }
        if level >= 20 {
            paper::text(ui, "Stufe 20 – höher geht es nicht. Legendär.");
            return;
        }
        let next = level + 1;
        paper::heading(ui, &format!("Aufstieg auf Stufe {next}"));
        let mut choice = self.level.clone().unwrap_or_default();
        let mut draft = self.bogen.build.clone();
        draft.level = next;
        draft.choices.insert(next, choice.clone());
        for slot in slots(&draft, &self.cat, next) {
            match slot {
                Slot::Boosts => {
                    paper::heading(ui, &format!("Vier Stärken ({}/4)", choice.boosts.len()));
                    ui.horizontal_wrapped(|ui| {
                        for a in Attr::ALL {
                            let on = choice.boosts.contains(&a);
                            if paper::chip(ui, on, a.name()).clicked() {
                                if on {
                                    choice.boosts.retain(|x| *x != a);
                                } else if choice.boosts.len() < 4 {
                                    choice.boosts.push(a);
                                }
                            }
                        }
                    });
                }
                Slot::SkillIncrease => {
                    paper::heading(ui, "Fertigkeit steigern");
                    ui.horizontal_wrapped(|ui| {
                        for id in increase_options(&draft, &self.cat, next) {
                            let name = self.cat.skills.get(&id).map_or(id.clone(), |s| s.name.clone());
                            if paper::chip(ui, choice.skill_increase.as_ref() == Some(&id), &name).clicked() {
                                choice.skill_increase = Some(id);
                            }
                        }
                    });
                }
                _ => {
                    paper::heading(ui, slot_name(slot).unwrap_or(""));
                    let current = feat_of(&choice, slot).cloned();
                    for f in feat_options(&draft, &self.cat, next, slot) {
                        if paper::option(ui, current.as_ref() == Some(&f.id), &f.name, &f.text).clicked() {
                            *feat_field(&mut choice, slot) = Some(f.id.clone());
                        }
                    }
                }
            }
        }
        // Talente, die eine Fertigkeit schenken
        let wanted = [&choice.ancestry_feat, &choice.class_feat, &choice.skill_feat, &choice.general_feat]
            .into_iter()
            .flatten()
            .filter_map(|id| self.cat.feats.get(id))
            .filter(|f| f.effects.iter().any(|e| e.target == "wahlfertigkeit"))
            .count();
        choice.extra_skills.truncate(wanted);
        if wanted > 0 {
            paper::heading(ui, "Zusatzfertigkeit aus dem Talent");
            ui.horizontal_wrapped(|ui| {
                for (id, rank) in draft.skill_ranks(&self.cat, next) {
                    let on = choice.extra_skills.contains(&id);
                    if (rank == 0 || on) && paper::chip(ui, on, self.cat.skills.get(&id).map_or(&id, |s| &s.name)).clicked() {
                        choice.extra_skills = vec![id];
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if btn("Würfeln").icon("crystal-ball").small().show(ui, art).clicked() {
                self.seed = self.seed.wrapping_add(0x9e37_79b9);
                let mut d = self.bogen.build.clone();
                d.level = next;
                d.choices.remove(&next);
                choice = autobuild(d, &self.cat, self.seed).choices.remove(&next).unwrap_or_default();
            }
            if btn(&format!("Auf Stufe {next} aufsteigen")).icon("check-mark").primary().show(ui, art).clicked() {
                let mut up = Sheet { build: self.bogen.build.clone(), stats: sheet.stats.clone(), play: sheet.play.clone() };
                up.play.hp = self.hp.unwrap_or(up.play.hp);
                let before = up.stats.hp_max;
                match up.level_up(choice.clone(), &self.cat) {
                    Ok(()) => {
                        self.bogen.build = up.build;
                        self.hp = Some(self.hp.unwrap_or(sheet.play.hp) + up.stats.hp_max - before);
                        self.message = Some(format!("Stufe {next} erreicht!"));
                        choice = LevelChoice::default();
                        self.touch();
                    }
                    Err(p) => self.message = Some(p.first().map_or_else(|| "Da fehlt noch etwas.".into(), |p| p.text.clone())),
                }
            }
        });
        self.level = Some(choice);
    }

    fn aussehen(&mut self, ui: &mut Ui, art: &mut Art, out: &mut Vec<Value>) {
        ui.horizontal(|ui| {
            if btn("Aussehen übernehmen").icon("check-mark").small().primary().enabled(self.look_changed).show(ui, art).clicked() {
                out.push(json!({ "type": "char.set", "id": self.cid, "path": ["art"], "value": avatar::encode(&self.look) }));
                self.look_changed = false;
                self.message = Some("Neues Aussehen übernommen.".into());
            }
            if btn("Würfeln").icon("crystal-ball").small().show(ui, art).clicked() {
                self.seed = self.seed.wrapping_add(0x9e37_79b9);
                self.look = Appearance::random(self.seed);
                self.look_changed = true;
            }
        });
        self.look_changed |= avatar::editor(ui, art, &mut self.look, &mut self.group);
    }

    fn notizen(&mut self, ui: &mut Ui) {
        paper::heading(ui, "Deine Notizen");
        paper::hint(ui, "Nur du und die Spielleitung sehen sie.");
        let mut typed = paper::write_lines(ui, &mut self.bogen.play.notes, "Spuren, Namen, offene Rechnungen …", 12, 3000).changed();
        paper::heading(ui, "Geschichte");
        typed |= paper::write_lines(ui, &mut self.bogen.build.story, "Woher kommst du?", 6, 3000).changed();
        paper::heading(ui, "Aussehen und Auftreten");
        typed |= paper::write_lines(ui, &mut self.bogen.build.appearance, "Was fällt anderen auf?", 3, 600).changed();
        if typed {
            self.typed_at = Some(design::now(ui.ctx()));
            self.touch();
        }
    }
}

/// Die Spielleitung gibt dieser Figur die nächste Stufe frei.
pub fn release(ch: &Char, level: u8) -> Value {
    json!({ "type": "set", "path": ["chars", ch.id, guard::RELEASE_KEY], "value": level.saturating_add(1).min(20) })
}

/// … und allen Helden mit Bogen.
pub fn release_all(s: &Session) -> Vec<Value> {
    s.state.chars.values().filter(|c| c.kind == "pc").filter_map(|c| Bogen::parse(&c.sheet).map(|b| release(c, b.build.level))).collect()
}

pub fn grants_of(ch: &Char) -> Vec<Proposal> {
    serde_json::from_str(&ch.grants).unwrap_or_default()
}
