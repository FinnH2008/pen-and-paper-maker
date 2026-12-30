//! Proben am Tisch: Verlangen (Spielleitung), die große Aufforderung beim Spieler, Ergebnis und Gruppenübersicht,
//! dazu Schlösser und Fallen. Gewürfelt und geprüft wird beim Gastgeber (`pnp_rules::probe`).
use super::Shell;
use crate::design::{self, btn};
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use egui::{vec2, Align2, Color32, Context, Id, Order, Pos2, Rect, RichText, Ui};
use pnp_core::proben::{self, Goal, Outcome, Probe};
use pnp_rules::play::Degree;
use pnp_rules::probe::{self, check_name, level_dc, DIFFICULTIES, TEMPLATES};
use serde_json::{json, Value};
use std::collections::HashSet;

const KINDS: [(&str, &str); 4] = [("fertigkeit", "Fertigkeit"), ("wahrnehmung", "Wahrnehmung"), ("rettung", "Rettungswurf"), ("attribut", "Attribut")];

/// Vorgaben aus dem Rechtsklick-Menü.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ask {
    pub chars: Vec<String>,
    pub kind: String,
    pub what: String,
    pub tag: String,
    pub reason: String,
    pub goal: Option<Goal>,
    /// vergleichend gegen diese Figur
    pub vs: String,
}

/// Schloss oder Falle an Tür (x, y) oder Spielstein.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LockEdit {
    pub scene: String,
    pub x: i64,
    pub y: i64,
    pub token: String,
    pub trap: bool,
    pub pick: i32,
    pub force: i32,
    pub damage: String,
    /// nur Fallen: scharf beim Betreten, Rettungswurf, Zustand, Gegenstand verbergen
    pub armed: bool,
    pub save: String,
    pub save_dc: i32,
    pub cond: String,
    pub hide: bool,
}

const SAVES: [(&str, &str); 4] = [("", "Keiner"), ("reflex", "Reflex"), ("zaeh", "Zähigkeit"), ("wille", "Wille")];
const TRAP_CONDS: [(&str, &str); 9] = [("", "Keiner"), ("liegend", "Liegend"), ("gepackt", "Gepackt"), ("gefesselt", "Gefesselt"), ("blutend", "Blutend"), ("brennend", "Brennend"), ("vergiftet", "Vergiftet"), ("benommen", "Benommen"), ("geblendet", "Geblendet")];

fn choice(ui: &mut Ui, id: &str, value: &mut String, options: &[(&str, &str)]) {
    let shown = options.iter().find(|o| o.0 == value).map_or(value.as_str(), |o| o.1).to_string();
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        for &(key, label) in options {
            ui.selectable_value(value, key.to_string(), label);
        }
    });
}

struct Form {
    ask: Ask,
    dc: i32,
    secret: bool,
    blind: bool,
    /// niemand ausgewählt heißt: alle Helden
    chosen: HashSet<String>,
    vs_what: String,
}

#[derive(Default)]
pub struct Proben {
    form: Option<Form>,
    lock: Option<LockEdit>,
    /// angeklickte Fähigkeiten
    using: HashSet<String>,
    /// weggeklickte Ergebnisse ("probe:figur:n")
    seen: HashSet<String>,
    /// Übersicht zugeklappt
    folded: bool,
    /// was beim Betreten schon entschieden war, poppt nicht mehr auf
    started: bool,
    /// Proben, an die schon erinnert wurde
    reminded: HashSet<String>,
}

pub fn degree_of(o: &Outcome) -> Option<Degree> {
    o.degree.and_then(|d| [Degree::KritFehlschlag, Degree::Fehlschlag, Degree::Erfolg, Degree::KritErfolg].get(usize::from(d)).copied())
}

pub fn degree_color(d: Degree) -> Color32 {
    match d {
        Degree::KritFehlschlag => Color32::from_rgb(0xff, 0x5a, 0x48),
        Degree::Fehlschlag => theme::EMBER,
        Degree::Erfolg => theme::MOSS,
        Degree::KritErfolg => theme::BRASS_HI,
    }
}

fn name_of(session: &Session, cid: &str) -> String {
    session.state.chars.get(cid).map_or_else(|| "?".into(), |c| c.name.clone())
}

fn mine(session: &Session, cid: &str) -> bool {
    session.state.chars.get(cid).is_some_and(|c| c.owners.get(session.me()) == Some(&true))
}

fn title(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(head(size)).color(color)).wrap());
}

fn line(ui: &mut Ui, text: impl Into<String>, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(body(size)).color(color)).wrap());
}

fn parts_text(parts: &[(String, i32)]) -> String {
    parts.iter().filter(|p| p.1 != 0).map(|p| format!("{} {:+}", p.0, p.1)).collect::<Vec<_>>().join("  ·  ")
}

fn area(ctx: &Context, id: &str, pivot: Align2, pos: Pos2, add: impl FnOnce(&mut Ui)) {
    egui::Area::new(Id::unique(id)).order(Order::Middle).pivot(pivot).fixed_pos(pos).constrain(true).show(ctx, add);
}

impl Proben {
    pub fn open(&mut self, ask: Ask) {
        let chosen = ask.chars.iter().cloned().collect();
        let mut ask = ask;
        if ask.kind.is_empty() {
            (ask.kind, ask.what) = ("fertigkeit".into(), "athletik".into());
        }
        self.form = Some(Form { ask, dc: 15, secret: false, blind: false, chosen, vs_what: "wahrnehmung".into() });
    }

    pub fn edit_lock(&mut self, lock: LockEdit) {
        self.lock = Some(lock);
    }

    /// Liegt gerade ein Fenster offen, das die Tasten braucht?
    pub fn busy(&self) -> bool {
        self.form.is_some() || self.lock.is_some()
    }

    /// Der Bogen verdeckt die Aufforderung zum Würfeln: einmal Bescheid sagen.
    pub fn remind(&mut self, shell: &mut Shell, session: &Session) {
        for p in proben::list(&session.state) {
            if p.chars.iter().any(|c| p.pending(c) && mine(session, c)) && self.reminded.insert(p.id.clone()) {
                shell.toasts.info(format!("Eine Probe wartet: {}. Schließ den Bogen zum Würfeln.", p.reason));
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, session: &Session, map: Rect, rolling: bool, out: &mut Vec<Value>) {
        let list = proben::list(&session.state);
        if !self.started && session.ready {
            self.started = true;
            for p in &list {
                for (cid, o) in &p.results {
                    self.seen.insert(format!("{}:{cid}:{}", p.id, o.n));
                }
            }
        }
        if map.width() >= 50.0 {
            if session.is_gm() {
                area(ctx, "probe_verlangen", Align2::LEFT_BOTTOM, map.left_bottom() + vec2(10.0, -68.0), |ui| {
                    let ask = btn("Probe verlangen").icon("dice-twenty-faces-twenty").small().show(ui, &mut shell.art);
                    super::fuehrung::mark(ui.ctx(), "proben", ask.rect);
                    if ask.clicked() {
                        self.open(Ask::default());
                    }
                });
            }
            if !rolling && !self.busy() && !self.prompt(ctx, shell, session, map, &list, out) {
                self.result(ctx, shell, session, map, &list, out);
            }
            self.overview(ctx, shell, session, map, &list, out);
        }
        self.form_window(ctx, shell, session, out);
        self.lock_window(ctx, shell, session, out);
    }

    /// Die große Aufforderung: „Du bist gefragt“.
    fn prompt(&mut self, ctx: &Context, shell: &mut Shell, session: &Session, map: Rect, list: &[Probe], out: &mut Vec<Value>) -> bool {
        let gm = session.is_gm();
        // die Spielleitung würfelt nur, was sie selbst begonnen hat; der Rest liegt in der Übersicht
        let found = list.iter().find_map(|p| {
            let cid = p.chars.iter().find(|c| !p.results.contains_key(*c) && if gm { p.by == "gm" && p.goal.is_some() && p.chars.len() == 1 && !session.state.chars.get(*c).is_some_and(|ch| ch.owners.keys().any(|o| session.state.players.get(o).is_some_and(|x| x.online && x.id != "gm"))) } else { mine(session, c) })?;
            Some((p, cid.clone()))
        });
        let Some((p, cid)) = found else { return false };
        let check = probe::check(&session.state, &cid, &crate::fight::sheet_of, &p.kind, &p.what, &p.tag);
        // mittig, damit die Hinweise am unteren Rand nichts verdecken
        area(ctx, "probe_frage", Align2::CENTER_CENTER, map.center() + vec2(0.0, -20.0), |ui| {
            design::frame(ui, 22, |ui| {
                ui.set_width(400.0_f32.min(map.width() - 60.0));
                ui.vertical_centered(|ui| {
                    line(ui, format!("{} ist gefragt", name_of(session, &cid)), 14.0, theme::INK_2);
                    title(ui, &p.reason, 30.0, theme::BRASS_HI);
                    let goal = match (p.dc, p.vs.is_empty()) {
                        (_, false) => format!("gegen {}", p.vs_name),
                        (Some(dc), _) => format!("Zielwert {dc}"),
                        _ => "Zielwert geheim".into(),
                    };
                    line(ui, format!("{}  ·  {goal}", check_name(&p.kind, &p.what)), 17.0, theme::INK);
                    if p.blind {
                        line(ui, "Verdeckt: Das Ergebnis sieht nur die Spielleitung.", 13.5, theme::TEAL);
                    }
                    let mut bonus = check.as_ref().map_or(0, |c| c.bonus);
                    if let Some(c) = &check {
                        for m in c.mods.iter().filter(|m| m.art.is_empty() && (m.auto || self.using.contains(&m.key))) {
                            bonus += m.w;
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("{bonus:+}")).font(head(46.0)).color(theme::INK));
                        line(ui, parts_text(&c.parts), 13.0, theme::INK_2);
                        if !c.mods.is_empty() {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for m in &c.mods {
                                    let what = match m.art.as_str() {
                                        "vorteil" => "zweimal würfeln".into(),
                                        "hoch" => "Erfolg wird kritisch".into(),
                                        "netz" => "kein Patzer".into(),
                                        "neu" => "wiederholen".into(),
                                        _ => format!("{:+}", m.w),
                                    };
                                    let left = m.left.map_or_else(String::new, |n| format!(" ({n}×)"));
                                    let label = format!("{} · {what}{left}", m.name);
                                    let on = m.auto || self.using.contains(&m.key);
                                    let usable = !m.auto && m.left != Some(0) && m.art != "neu";
                                    if btn(&label).small().on(on).enabled(usable).show(ui, &mut shell.art).clicked() && !self.using.remove(&m.key) {
                                        self.using.insert(m.key.clone());
                                    }
                                }
                            });
                        }
                    }
                    ui.add_space(10.0);
                    if btn("Würfeln").icon("dice-twenty-faces-twenty").primary().big().show(ui, &mut shell.art).clicked() {
                        let used: Vec<&String> = self.using.iter().filter(|k| check.as_ref().is_some_and(|c| c.mods.iter().any(|m| &m.key == *k))).collect();
                        out.push(json!({ "type": "probe.roll", "id": p.id, "char": cid, "use": used }));
                        self.using.clear();
                    }
                    if (p.by == session.me() || (gm && p.by == "gm")) && btn("Doch nicht").ghost().small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "probe.cancel", "id": p.id }));
                    }
                });
            });
        });
        true
    }

    /// Das Ergebnis meines Wurfs, groß und farbig.
    fn result(&mut self, ctx: &Context, shell: &mut Shell, session: &Session, map: Rect, list: &[Probe], out: &mut Vec<Value>) {
        if session.is_gm() {
            return;
        }
        let found = list.iter().rev().find_map(|p| p.results.iter().find(|(c, o)| mine(session, c) && !self.seen.contains(&format!("{}:{c}:{}", p.id, o.n))).map(|(c, o)| (p, c.clone(), o.clone())));
        let Some((p, cid, o)) = found else { return };
        let key = format!("{}:{cid}:{}", p.id, o.n);
        let degree = degree_of(&o);
        let t = design::appear(ctx, Id::unique(("probe_ergebnis", &key)), 0.35);
        let color = degree.map_or(theme::INK, degree_color);
        let mut fresh = false;
        area(ctx, "probe_ergebnis", Align2::CENTER_CENTER, map.center() + vec2(0.0, 24.0 * (1.0 - t)), |ui| {
            ui.multiply_opacity(t);
            design::frame(ui, 22, |ui| {
                ui.set_width(340.0_f32.min(map.width() - 60.0));
                ui.vertical_centered(|ui| {
                    line(ui, &*p.reason, 15.0, theme::INK_2);
                    if p.blind {
                        title(ui, "Gewürfelt", 34.0, theme::TEAL);
                        line(ui, "Ob es geklappt hat, weiß nur die Spielleitung.", 14.0, theme::INK_2);
                    } else {
                        let head_line = degree.map_or_else(|| o.total.to_string(), |d| d.name().to_string());
                        title(ui, &head_line, 36.0, color);
                        let vs = if o.dc != 0 { format!(" gegen {}", o.dc) } else { String::new() };
                        let dice = if o.other > 0 { format!("{} (statt {})", o.die, o.other) } else { o.die.to_string() };
                        line(ui, format!("Würfel {dice} {:+} = {}{vs}", o.bonus, o.total), 17.0, theme::INK);
                        if !o.used.is_empty() {
                            line(ui, o.used.join(", "), 13.0, theme::INK_2);
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        // ein Wurf gegen eine zugeschnappte Falle lässt sich nicht wiederholen
                        let again = degree.is_some_and(|d| d < Degree::Erfolg) && !p.blind && !p.once && !(p.kind == "rettung" && p.tag == "falle");
                        let retry = again.then(|| probe::check(&session.state, &cid, &crate::fight::sheet_of, &p.kind, &p.what, &p.tag)).flatten().and_then(|c| c.mods.into_iter().find(|m| m.art == "neu" && m.left != Some(0)));
                        if let Some(m) = retry {
                            if btn("Wiederholen").small().tip(&m.name).show(ui, &mut shell.art).clicked() {
                                out.push(json!({ "type": "probe.reroll", "id": p.id, "char": cid, "use": [m.key] }));
                                fresh = true;
                            }
                        }
                        if btn("Weiter").small().primary().show(ui, &mut shell.art).clicked() {
                            fresh = true;
                        }
                    });
                });
            });
        });
        // beim kritischen Erfolg sprühen einmal die Funken
        if degree == Some(Degree::KritErfolg) && t < 0.2 {
            design::kit(ctx).sparks(ctx, map.center(), 40, 260.0, theme::BRASS_HI);
        }
        if t < 1.0 {
            design::keep_moving(ctx);
        }
        if fresh {
            self.seen.insert(key);
        }
    }

    /// Wer schon gewürfelt hat (oben rechts).
    fn overview(&mut self, ctx: &Context, shell: &mut Shell, session: &Session, map: Rect, list: &[Probe], out: &mut Vec<Value>) {
        let gm = session.is_gm();
        // Mitspieler sehen Gruppenproben, die Spielleitung alle
        let shown: Vec<&Probe> = list.iter().rev().filter(|p| gm || p.chars.len() > 1).take(if gm { 4 } else { 1 }).collect();
        if shown.is_empty() || map.width() < 640.0 {
            return;
        }
        area(ctx, "proben_uebersicht", Align2::RIGHT_TOP, map.right_top() + vec2(-10.0, 62.0), |ui| {
            design::frame(ui, 14, |ui| {
                ui.set_width(250.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Proben").font(head(19.0)).color(theme::BRASS_HI));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn(if self.folded { "zeigen" } else { "zuklappen" }).ghost().small().show(ui, &mut shell.art).clicked() {
                            self.folded = !self.folded;
                        }
                    });
                });
                if self.folded {
                    return;
                }
                let room = (map.height() - 260.0).max(120.0);
                egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
                    for p in &shown {
                        design::section(ui, &p.reason);
                        let dc = match (p.dc, p.vs.is_empty()) {
                            (_, false) => format!(" gegen {}", p.vs_name),
                            (Some(dc), _) => format!(" · SG {dc}"),
                            _ => String::new(),
                        };
                        let how = match (p.blind, p.secret) {
                            (true, _) => " · verdeckt",
                            (_, true) => " · geheim",
                            _ => "",
                        };
                        line(ui, format!("{}{dc}{how}", check_name(&p.kind, &p.what)), 12.5, theme::INK_2);
                        for cid in &p.chars {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(name_of(session, cid)).font(body(14.0)).color(theme::INK));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match p.results.get(cid) {
                                    None => {
                                        ui.label(RichText::new("wartet …").font(body(13.0)).color(theme::INK_2));
                                    }
                                    Some(o) if p.blind && !gm => {
                                        let _ = o;
                                        ui.label(RichText::new("gewürfelt").font(body(13.0)).color(theme::TEAL));
                                    }
                                    Some(o) => {
                                        let d = degree_of(o);
                                        let text = d.map_or_else(|| o.total.to_string(), |d| format!("{} · {}", o.total, d.name()));
                                        ui.label(RichText::new(text).font(bold(13.0)).color(d.map_or(theme::INK, degree_color))).on_hover_text(parts_text(&o.parts));
                                    }
                                });
                            });
                        }
                        if gm {
                            ui.horizontal(|ui| {
                                if !p.done() && btn("Für alle würfeln").small().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "probe.rollall", "id": p.id }));
                                }
                                if btn(if p.done() { "Wegräumen" } else { "Abbrechen" }).ghost().small().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "probe.cancel", "id": p.id }));
                                }
                            });
                        }
                    }
                });
            });
        });
    }

    fn form_window(&mut self, ctx: &Context, shell: &mut Shell, session: &Session, out: &mut Vec<Value>) {
        let Some(f) = &mut self.form else { return };
        if !session.is_gm() {
            self.form = None;
            return;
        }
        let state = &session.state;
        let heroes: Vec<(String, String)> = state.chars.values().filter(|c| c.kind == "pc").map(|c| (c.id.clone(), c.name.clone())).collect();
        let level = heroes.iter().filter_map(|(id, _)| crate::fight::fighter(state, id).map(|x| x.level)).max().unwrap_or(1).clamp(1, 20) as u8;
        let others: Vec<(String, String)> = state.scenes.get(&state.scene).map(|s| s.tokens.values().filter_map(|t| state.chars.get(&t.char)).filter(|c| c.kind != "pc").map(|c| (c.id.clone(), c.name.clone())).collect()).unwrap_or_default();
        let skills = &pnp_rules::Catalog::builtin().skills;
        let mut done = false;
        let open = design::window(ctx, "probe_form", 620.0_f32.min(ctx.content_rect().width() - 90.0), "Probe verlangen", |ui| {
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 190.0).max(220.0)).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for t in &TEMPLATES {
                        let on = f.ask.reason == t.name;
                        if btn(t.name).small().on(on).show(ui, &mut shell.art).clicked() {
                            (f.ask.kind, f.ask.what, f.ask.tag, f.ask.reason, f.dc) = (t.kind.into(), t.what.into(), t.tag.into(), t.name.into(), t.dc);
                        }
                    }
                });
                design::section(ui, "Worum geht es?");
                design::field(ui, design::input(&mut f.ask.reason, "z. B. Gitter hochstemmen"));
                ui.horizontal(|ui| {
                    let kind_name = KINDS.iter().find(|k| k.0 == f.ask.kind).map_or("?", |k| k.1);
                    design::combo(ui, "probe_art", 170.0, kind_name, |ui| {
                        for (k, name) in KINDS {
                            if ui.selectable_label(f.ask.kind == k, name).clicked() && f.ask.kind != k {
                                f.ask.kind = k.into();
                                f.ask.what = match k {
                                    "wahrnehmung" => "wahrnehmung",
                                    "rettung" => "reflex",
                                    "attribut" => "kra",
                                    _ => "athletik",
                                }
                                .into();
                                f.ask.tag.clear();
                            }
                        }
                    });
                    let options: Vec<(String, String)> = match f.ask.kind.as_str() {
                        "rettung" => ["zaeh", "reflex", "wille"].map(|w| (w.to_string(), check_name("rettung", w))).to_vec(),
                        "attribut" => pnp_rules::Attr::ALL.map(|a| (a.key().to_string(), a.name().to_string())).to_vec(),
                        "fertigkeit" => skills.values().map(|s| (s.id.clone(), s.name.clone())).collect(),
                        _ => Vec::new(),
                    };
                    if !options.is_empty() {
                        design::combo(ui, "probe_was", 210.0, &check_name(&f.ask.kind, &f.ask.what), |ui| {
                            for (id, name) in &options {
                                if ui.selectable_label(&f.ask.what == id, name).clicked() {
                                    f.ask.what = id.clone();
                                    f.ask.tag.clear();
                                }
                            }
                        });
                    }
                });
                design::section(ui, "Gegen was?");
                if !others.is_empty() {
                    let vs_name = others.iter().find(|o| o.0 == f.ask.vs).map_or("einen festen Zielwert", |o| o.1.as_str()).to_string();
                    ui.horizontal(|ui| {
                        design::combo(ui, "probe_gegen", 220.0, &vs_name, |ui| {
                            if ui.selectable_label(f.ask.vs.is_empty(), "einen festen Zielwert").clicked() {
                                f.ask.vs.clear();
                            }
                            for (id, name) in &others {
                                if ui.selectable_label(&f.ask.vs == id, format!("gegen {name}")).clicked() {
                                    f.ask.vs = id.clone();
                                }
                            }
                        });
                        if !f.ask.vs.is_empty() {
                            let theirs: [(&str, &str); 4] = [("wahrnehmung", "Wahrnehmung"), ("wille", "Wille"), ("reflex", "Reflex"), ("zaeh", "Zähigkeit")];
                            let now = theirs.iter().find(|t| t.0 == f.vs_what).map_or("?", |t| t.1);
                            design::combo(ui, "probe_gegenwert", 170.0, now, |ui| {
                                for (k, name) in theirs {
                                    if ui.selectable_label(f.vs_what == k, name).clicked() {
                                        f.vs_what = k.into();
                                    }
                                }
                            });
                        }
                    });
                }
                if f.ask.vs.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (name, dc) in DIFFICULTIES {
                            if btn(&format!("{name} {dc}")).small().on(f.dc == dc).show(ui, &mut shell.art).clicked() {
                                f.dc = dc;
                            }
                        }
                        let own = level_dc(level);
                        if btn(&format!("Stufe {level}: {own}")).small().on(f.dc == own).show(ui, &mut shell.art).clicked() {
                            f.dc = own;
                        }
                        ui.add(egui::DragValue::new(&mut f.dc).range(1..=60).prefix("SG "));
                    });
                    design::toggle(ui, &mut f.secret, "Zielwert geheim halten");
                }
                design::toggle(ui, &mut f.blind, "Verdeckt würfeln (nur ich sehe das Ergebnis)");
                design::section(ui, "Wer würfelt?");
                ui.horizontal_wrapped(|ui| {
                    if btn("Alle Spieler").small().on(f.chosen.is_empty()).show(ui, &mut shell.art).clicked() {
                        f.chosen.clear();
                    }
                    for (id, name) in &heroes {
                        if btn(name).small().on(f.chosen.contains(id)).show(ui, &mut shell.art).clicked() && !f.chosen.remove(id) {
                            f.chosen.insert(id.clone());
                        }
                    }
                });
                if heroes.is_empty() {
                    design::hint(ui, "Noch keine Heldenfiguren am Tisch.");
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if btn("Verlangen").icon("dice-twenty-faces-twenty").primary().big().enabled(!heroes.is_empty()).show(ui, &mut shell.art).clicked() {
                    let chars = if f.chosen.is_empty() { json!("all") } else { json!(heroes.iter().filter(|h| f.chosen.contains(&h.0)).map(|h| &h.0).collect::<Vec<_>>()) };
                    out.push(json!({ "type": "probe.ask", "chars": chars, "kind": f.ask.kind, "what": f.ask.what, "tag": f.ask.tag, "reason": f.ask.reason,
                        "dc": f.dc, "secret": f.secret, "blind": f.blind, "vs": f.ask.vs, "vsWhat": f.vs_what, "goal": f.ask.goal }));
                    done = true;
                }
                if btn("Abbrechen").ghost().show(ui, &mut shell.art).clicked() {
                    done = true;
                }
            });
        });
        if done || !open {
            self.form = None;
        }
    }

    fn lock_window(&mut self, ctx: &Context, shell: &mut Shell, session: &Session, out: &mut Vec<Value>) {
        let Some(l) = &mut self.lock else { return };
        if !session.is_gm() {
            self.lock = None;
            return;
        }
        let mut done = false;
        let banner = if l.trap { "Falle" } else { "Schloss" };
        let open = design::window(ctx, "schloss_form", 400.0, banner, |ui| {
            design::hint(ui, "0 = passend zur Stufe dessen, der es versucht. Die Zahlen sehen die Spieler nie.");
            ui.add_space(6.0);
            egui::Grid::new("schloss_werte").num_columns(2).spacing(vec2(14.0, 8.0)).show(ui, |ui| {
                ui.label(if l.trap { "Entschärfen (Fingerfertigkeit)" } else { "Knacken (Fingerfertigkeit)" });
                ui.add(egui::DragValue::new(&mut l.pick).range(0..=60).prefix("SG "));
                ui.end_row();
                if !l.trap {
                    ui.label("Aufbrechen (Athletik)");
                    ui.add(egui::DragValue::new(&mut l.force).range(0..=60).prefix("SG "));
                    ui.end_row();
                } else {
                    ui.label("Rettungswurf beim Auslösen");
                    choice(ui, "falle_rettung", &mut l.save, &SAVES);
                    ui.end_row();
                    if !l.save.is_empty() {
                        ui.label("Zielwert des Rettungswurfs");
                        ui.add(egui::DragValue::new(&mut l.save_dc).range(0..=60).prefix("SG "));
                        ui.end_row();
                    }
                    ui.label("Zustand");
                    choice(ui, "falle_zustand", &mut l.cond, &TRAP_CONDS);
                    ui.end_row();
                }
            });
            if l.trap {
                design::hint(ui, "Schaden (leer = 2d6, 0 = keiner):");
                design::field(ui, design::input(&mut l.damage, "2d6"));
                ui.add_space(6.0);
                ui.checkbox(&mut l.armed, "Löst aus, wenn ein Held darauf tritt");
                ui.checkbox(&mut l.hide, "Vor den Spielern verbergen");
                design::hint(ui, "Sichtbare Fallen gelten als entdeckt: Die Helden steigen darüber.");
            }
            ui.add_space(10.0);
            let mut msg = json!({ "type": "probe.lock", "scene": l.scene, "x": l.x, "y": l.y, "token": l.token });
            ui.horizontal(|ui| {
                if btn("Festlegen").primary().show(ui, &mut shell.art).clicked() {
                    (msg["pick"], msg["force"], msg["trap"], msg["damage"]) = (l.pick.into(), l.force.into(), l.trap.into(), l.damage.clone().into());
                    if l.trap {
                        (msg["off"], msg["save"], msg["saveDc"]) = ((!l.armed).into(), l.save.clone().into(), l.save_dc.into());
                        (msg["cond"], msg["hide"]) = (l.cond.clone().into(), l.hide.into());
                    }
                    out.push(msg.clone());
                    done = true;
                }
                if btn("Entfernen").danger().show(ui, &mut shell.art).clicked() {
                    msg["clear"] = true.into();
                    out.push(msg);
                    done = true;
                }
            });
        });
        if done || !open {
            self.lock = None;
        }
    }
}
