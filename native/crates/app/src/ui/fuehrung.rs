//! Die Einführung: erzählt, was Pen & Paper ist, und führt danach durch die Oberfläche (abgedunkelt bis auf den
//! besprochenen Bereich). Texte und Aufnahmen liegen in `assets/stimme`; Dateien gleichen Namens im Ordner
//! `stimme` neben der exe ersetzen sie. Die Kontext-Hinweise danach stehen in `tipps.rs`.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::theme::{self, body, head};
use egui::{pos2, vec2, Align2, Color32, Context, Id, Key, Modifiers, Order, Rect, Sense, Stroke, StrokeKind, Vec2};
use pnp_audio::Clip;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

const TEXTS: &str = include_str!("../../assets/stimme/sprechertexte.txt");

macro_rules! recordings {
    ($($id:literal)*) => { &[$(($id, include_bytes!(concat!("../../assets/stimme/", $id, ".ogg")) as &[u8])),*] };
}

/// Eingebaute Aufnahmen (KI-Stimme, siehe README).
const RECORDINGS: &[(&str, &[u8])] = recordings!(
    "willkommen" "spiel" "wuerfel" "abend"
    "s-karte" "s-werkzeuge" "s-reiter" "s-figur" "s-chat" "s-proben" "s-kampf" "s-items" "s-haendler" "s-buecher" "s-tisch" "s-ende"
    "l-ansichten" "l-szene" "l-karte" "l-werkzeuge" "l-vorbereiten" "l-figuren" "l-haendler" "l-kampf" "l-chat" "l-proben" "l-kopf" "l-einladung" "l-ende"
);

/// Endungen eigener Aufnahmen, in dieser Reihenfolge gesucht.
const OWN: [&str; 5] = ["wav", "mp3", "ogg", "flac", "m4a"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    All,
    Player,
    Leader,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub id: String,
    pub who: Who,
    /// hervorgehobener Bereich (siehe [`mark`]), leer = keiner
    pub target: String,
    pub title: String,
    pub text: String,
}

/// `== id | wer | Ziel | Überschrift`, darunter der Text; `#` Kommentar, `~` nur für den Sprachgenerator.
pub fn parse(source: &str) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for line in source.lines().map(|l| l.trim().trim_start_matches('\u{feff}')) {
        if let Some(head) = line.strip_prefix("==") {
            let mut parts = head.split('|').map(str::trim);
            let id = parts.next().unwrap_or_default().to_string();
            let who = match parts.next() {
                Some("spieler") => Who::Player,
                Some("leitung") => Who::Leader,
                _ => Who::All,
            };
            let target = parts.next().filter(|t| *t != "-").unwrap_or_default().to_string();
            out.push(Step { id, who, target, title: parts.next().unwrap_or_default().to_string(), text: String::new() });
        } else if let Some(step) = out.last_mut() {
            if !line.is_empty() && !line.starts_with(['#', '~']) {
                if !step.text.is_empty() {
                    step.text.push(' ');
                }
                step.text.push_str(line);
            }
        }
    }
    out
}

/// Ordner für eigene Aufnahmen.
fn own_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("stimme"))
}

fn own_file(dir: &Path, id: &str) -> Option<PathBuf> {
    OWN.iter().map(|end| dir.join(format!("{id}.{end}"))).find(|p| p.is_file())
}

/// Eigene Aufnahme, sonst die eingebaute. Entpacken, also nicht im GUI-Thread.
fn recording(dir: Option<PathBuf>, id: &str) -> Result<Clip, String> {
    let own = dir.and_then(|d| own_file(&d, id)).and_then(|p| std::fs::read(p).ok()).and_then(|b| Clip::decode(b).ok());
    match own {
        Some(clip) => Ok(clip),
        None => Clip::decode(RECORDINGS.iter().find(|r| r.0 == id).ok_or("keine Aufnahme")?.1.to_vec()),
    }
}

/// Alle Schritte mit den Texten, die auch neben der exe überschrieben sein dürfen.
fn steps() -> Vec<Step> {
    let mut steps = parse(TEXTS);
    if let Some(own) = own_dir().and_then(|d| std::fs::read_to_string(d.join("sprechertexte.txt")).ok()) {
        for new in parse(&own) {
            if let Some(s) = steps.iter_mut().find(|s| s.id == new.id && !new.text.is_empty()) {
                s.text = new.text;
            }
        }
    }
    steps
}

/// Die Schritte einer Führung: die Einleitung und/oder die Tour für diese Rolle.
fn chosen(all: Vec<Step>, intro: bool, role: Option<Who>) -> Vec<Step> {
    all.into_iter().filter(|s| if s.who == Who::All { intro } else { Some(s.who) == role }).collect()
}

fn anchor_id(name: &str) -> Id {
    Id::unique(("fuehrung-anker", name))
}

/// Beim Zeichnen aufrufen: hier liegt der Bereich `name` (mehrfach im selben Bild = zusammen).
pub fn mark(ctx: &Context, name: &str, rect: Rect) {
    if ctx.viewport_id() != egui::ViewportId::ROOT {
        return;
    }
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let slot = d.get_temp_mut_or_insert_with(anchor_id(name), || (pass, rect));
        *slot = if slot.0 == pass { (pass, slot.1.union(rect)) } else { (pass, rect) };
    });
}

/// Nur, wenn der Bereich gerade eben gezeichnet wurde.
pub fn anchor(ctx: &Context, name: &str) -> Option<Rect> {
    let (pass, rect) = ctx.data(|d| d.get_temp::<(u64, Rect)>(anchor_id(name)))?;
    (ctx.cumulative_pass_nr() <= pass + 1).then_some(rect)
}

/// Erster freier Platz neben dem hervorgehobenen Bereich, sonst unten in der Mitte.
fn place(screen: Rect, target: Option<Rect>, size: Vec2) -> Rect {
    let gap = 18.0;
    let inner = screen.shrink(12.0);
    let clamp_x = |x: f32| x.min(inner.right() - size.x).max(inner.left());
    let clamp_y = |y: f32| y.min(inner.bottom() - size.y).max(inner.top());
    if let Some(t) = target {
        let (cx, cy) = (clamp_x(t.center().x - size.x / 2.0), clamp_y(t.center().y - size.y / 2.0));
        let sides = [
            (t.left() - gap - size.x >= inner.left()).then(|| pos2(t.left() - gap - size.x, cy)),
            (t.right() + gap + size.x <= inner.right()).then(|| pos2(t.right() + gap, cy)),
            (t.bottom() + gap + size.y <= inner.bottom()).then(|| pos2(cx, t.bottom() + gap)),
            (t.top() - gap - size.y >= inner.top()).then(|| pos2(cx, t.top() - gap - size.y)),
        ];
        // große Flächen wie die Karte: die Tafel liegt darauf, unten in der Mitte
        let at = sides.into_iter().flatten().next().unwrap_or_else(|| pos2(cx, inner.bottom() - size.y - 40.0));
        return Rect::from_min_size(pos2(at.x, clamp_y(at.y)), size);
    }
    Rect::from_center_size(screen.center(), size)
}

struct Tour {
    steps: Vec<Step>,
    at: usize,
    role: Option<Who>,
    intro: bool,
    /// Schritt, dessen Aufnahme schon angestoßen ist
    told: Option<usize>,
    loading: Option<Receiver<Result<Clip, String>>>,
    /// Größe der Tafel im letzten Bild
    size: Vec2,
}

#[derive(Default)]
pub struct Guide {
    tour: Option<Tour>,
}

enum Choice {
    Back,
    Next,
    Skip,
    Voice,
    Again,
}

impl Guide {
    pub fn running(&self) -> bool {
        self.tour.is_some()
    }

    /// Rolle, deren Tisch gerade erklärt wird.
    pub fn role(&self) -> Option<Who> {
        self.tour.as_ref().and_then(|t| t.role)
    }

    /// Bereich, den der Tisch gerade zeigen soll.
    pub fn target(&self) -> Option<&str> {
        self.tour.as_ref().map(|t| t.steps[t.at].target.as_str()).filter(|t| !t.is_empty())
    }

    pub fn start(&mut self, intro: bool, role: Option<Who>) {
        let steps = chosen(steps(), intro, role);
        if !steps.is_empty() {
            self.tour = Some(Tour { steps, at: 0, role, intro, told: None, loading: None, size: vec2(480.0, 300.0) });
        }
    }

    /// Ohne sie als gesehen zu merken (Tisch ist weg).
    pub fn cancel(&mut self, shell: &mut Shell) {
        if self.tour.take().is_some() {
            shell.audio.stop_narration();
        }
    }

    fn finish(&mut self, shell: &mut Shell) {
        let Some(t) = &self.tour else { return };
        let seen = &mut shell.prefs.guide;
        seen.intro |= t.intro;
        seen.player |= t.role == Some(Who::Player);
        seen.leader |= t.role == Some(Who::Leader);
        shell.save_prefs();
        self.cancel(shell);
    }

    /// Aufnahme zum Schritt laden und abspielen.
    fn tell(tour: &mut Tour, ctx: &Context, shell: &mut Shell) {
        if tour.told != Some(tour.at) {
            tour.told = Some(tour.at);
            tour.loading = None;
            shell.audio.stop_narration();
            if !shell.prefs.guide.silent {
                let (send, receive) = std::sync::mpsc::channel();
                let (id, dir, ctx) = (tour.steps[tour.at].id.clone(), own_dir(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = send.send(recording(dir, &id));
                    ctx.request_repaint();
                });
                tour.loading = Some(receive);
            }
        }
        if let Some(Ok(done)) = tour.loading.as_ref().map(Receiver::try_recv) {
            tour.loading = None;
            match done {
                Ok(clip) => shell.audio.narrate(Arc::new(clip)),
                Err(e) => shell.toasts.error(e),
            }
        }
    }

    /// Jedes Bild nach der Oberfläche aufrufen.
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell) {
        let Some(tour) = &mut self.tour else { return };
        Self::tell(tour, ctx, shell);
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        let mut choice = ctx.input_mut(|i| {
            let mut key = |k| i.consume_key(Modifiers::NONE, k);
            if key(Key::Escape) {
                Some(Choice::Skip)
            } else if key(Key::ArrowLeft) {
                Some(Choice::Back)
            } else if key(Key::ArrowRight) || key(Key::Enter) {
                Some(Choice::Next)
            } else {
                None
            }
        });
        let step = tour.steps[tour.at].clone();
        let (at, len) = (tour.at, tour.steps.len());
        let screen = ctx.content_rect();
        // alles in der Seitenleiste hebt dieselbe Fläche hervor; der Tisch schlägt nur den passenden Reiter auf
        let spotlit = if step.target.starts_with("tab-") || step.target.starts_with("vorbereiten-") { "leiste" } else { step.target.as_str() };
        let hole = anchor(ctx, spotlit).map(|r| r.expand(5.0).intersect(screen.shrink(2.0)));
        let width = 480.0f32.min(screen.width() - 40.0);
        let spot = place(screen, hole, vec2(width, tour.size.y.min(screen.height() - 40.0)));
        let fade = widgets::appear(ctx, Id::unique("fuehrung-auf"), 0.3);
        let silent = shell.prefs.guide.silent;
        let own = own_dir().is_some_and(|d| own_file(&d, &step.id).is_some());
        let told = shell.audio.narration();
        let mut size = tour.size;
        let area = egui::Area::new(Id::unique("fuehrung")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            ui.set_clip_rect(screen);
            // schluckt alle Klicks auf den Tisch darunter
            ui.allocate_rect(screen, Sense::click_and_drag());
            let p = ui.painter();
            let dark = Color32::from_black_alpha((180.0 * fade) as u8);
            match hole {
                Some(h) => {
                    for r in [
                        Rect::from_min_max(screen.min, pos2(screen.right(), h.top())),
                        Rect::from_min_max(pos2(screen.left(), h.bottom()), screen.max),
                        Rect::from_min_max(pos2(screen.left(), h.top()), pos2(h.left(), h.bottom())),
                        Rect::from_min_max(pos2(h.right(), h.top()), pos2(screen.right(), h.bottom())),
                    ] {
                        p.rect_filled(r, 0, dark);
                    }
                    p.rect_stroke(h.expand(3.0), 8, Stroke::new(5.0, theme::BRASS_HI.gamma_multiply(0.25 * fade)), StrokeKind::Outside);
                    p.rect_stroke(h, 6, Stroke::new(2.0, theme::BRASS_HI.gamma_multiply(fade)), StrokeKind::Outside);
                }
                None => {
                    p.rect_filled(screen, 0, dark);
                }
            }
            let mut card = ui.new_child(egui::UiBuilder::new().id_salt("tafel").max_rect(Rect::from_min_size(spot.min, vec2(width, screen.height()))));
            card.multiply_opacity(fade);
            let kit = widgets::kit(card.ctx());
            let under = card.painter().add(egui::Shape::Noop);
            let drawn = egui::Frame::new().inner_margin(24).show(&mut card, |ui| {
                ui.set_width(width - 48.0);
                ui.label(egui::RichText::new(&step.title).font(head(25.0)).color(theme::BRASS_HI));
                widgets::divider(ui);
                let max = (screen.height() - 250.0).max(100.0);
                egui::ScrollArea::vertical().id_salt(("untertitel", at)).max_height(max).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&step.text).font(body(17.5)).color(theme::INK).line_height(Some(24.0))).wrap());
                });
                ui.add_space(8.0);
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
                ui.painter().rect_filled(bar, 1, Color32::from_white_alpha(20));
                if let Some((pos, total)) = told {
                    let part = (pos / total.max(0.1)).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * part), 1, theme::BRASS);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if btn("‹ Zurück").small().enabled(at > 0).show(ui, &mut shell.art).clicked() {
                        choice = Some(Choice::Back);
                    }
                    let next = if at + 1 < len { "Weiter ›" } else { "Los geht’s" };
                    if btn(next).small().primary().show(ui, &mut shell.art).clicked() {
                        choice = Some(Choice::Next);
                    }
                    ui.label(egui::RichText::new(format!("{} / {len}", at + 1)).font(body(14.0)).color(theme::INK_2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn("Überspringen").small().ghost().tip("Lässt sich in den Einstellungen wiederholen (Esc)").show(ui, &mut shell.art).clicked() {
                            choice = Some(Choice::Skip);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if btn("Stimme").icon("ringing-bell").small().ghost().on(!silent).tip("Erzähler an oder aus").show(ui, &mut shell.art).clicked() {
                        choice = Some(Choice::Voice);
                    }
                    if !silent && btn("Nochmal hören").small().ghost().show(ui, &mut shell.art).clicked() {
                        choice = Some(Choice::Again);
                    }
                    if !silent && !own {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("KI-Stimme").font(body(12.5)).color(theme::INK_2));
                        });
                    }
                });
            });
            let r = drawn.response.rect;
            size = r.size();
            card.painter().set(under, widgets::panel(&kit, r, 40.0));
        });
        ctx.move_to_top(area.response.layer_id);
        if (size - tour.size).length() > 1.0 {
            tour.size = size;
            ctx.request_repaint();
        }
        if told.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        match choice {
            Some(Choice::Back) => tour.at = tour.at.saturating_sub(1),
            Some(Choice::Next) if tour.at + 1 < len => tour.at += 1,
            Some(Choice::Next | Choice::Skip) => self.finish(shell),
            Some(Choice::Voice) => {
                shell.prefs.guide.silent = !silent;
                shell.save_prefs();
                tour.told = None;
            }
            Some(Choice::Again) => tour.told = None,
            None => return,
        }
        ctx.request_repaint();
    }
}

/// Unsichtbar mittig oben anheften, damit auch die Startseite den Knopf zeigt.
pub fn start_button(ctx: &Context, shell: &mut Shell) -> bool {
    let mut clicked = false;
    egui::Area::new(Id::unique("einfuehrung-knopf")).anchor(Align2::RIGHT_TOP, vec2(-70.0, 14.0)).show(ctx, |ui| {
        clicked = btn("").icon("open-book").tip("Einführung: Was ist Pen & Paper?").show(ui, &mut shell.art).clicked();
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeder_schritt_hat_eine_aufnahme_und_text() {
        let steps = parse(TEXTS);
        assert_eq!(steps.len(), RECORDINGS.len());
        for s in &steps {
            assert!(!s.title.is_empty() && s.text.len() > 40, "{}", s.id);
            assert!(!s.text.contains('~'), "{}", s.id);
            let clip = recording(None, &s.id).unwrap_or_else(|e| panic!("{}: {e}", s.id));
            assert!((5.0..40.0).contains(&clip.seconds()), "{}: {}", s.id, clip.seconds());
        }
        assert!(RECORDINGS.iter().map(|r| r.1.len()).sum::<usize>() < 6_000_000);
    }

    #[test]
    fn beide_rollen_haben_eine_eigene_tour() {
        let ids = |intro, role| chosen(parse(TEXTS), intro, role).into_iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(true, None), ["willkommen", "spiel", "wuerfel", "abend"]);
        assert!(ids(false, Some(Who::Player)).iter().all(|i| i.starts_with("s-")));
        assert!(ids(false, Some(Who::Leader)).iter().all(|i| i.starts_with("l-")));
        assert_eq!(ids(true, Some(Who::Player))[0], "willkommen");
    }

    #[test]
    fn eigene_dateien_ersetzen_die_eingebauten() {
        let dir = std::env::temp_dir().join(format!("pnp-stimme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 0,5 s Stille als WAV
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data".to_vec();
        wav.extend(8000u32.to_le_bytes());
        wav.extend([0u8; 8000]);
        let len = (wav.len() as u32 - 8).to_le_bytes();
        wav[4..8].copy_from_slice(&len);
        std::fs::write(dir.join("willkommen.wav"), wav).unwrap();
        assert!(recording(Some(dir.clone()), "willkommen").unwrap().seconds() < 1.0);
        // kaputte Dateien fallen auf die eingebaute Aufnahme zurück
        std::fs::write(dir.join("spiel.mp3"), b"kein Ton").unwrap();
        assert!(recording(Some(dir.clone()), "spiel").unwrap().seconds() > 5.0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn die_tafel_verdeckt_den_bereich_nicht() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1360.0, 860.0));
        let size = vec2(480.0, 320.0);
        for target in [Rect::from_min_size(pos2(964.0, 0.0), vec2(396.0, 860.0)), Rect::from_min_size(pos2(10.0, 70.0), vec2(60.0, 310.0)), Rect::from_min_size(pos2(60.0, 10.0), vec2(200.0, 34.0))] {
            let card = place(screen, Some(target), size);
            assert!(!card.intersects(target) && screen.contains_rect(card), "{target:?} {card:?}");
        }
    }
}
