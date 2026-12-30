//! Die Schriftrolle: Charaktererstellung und Charakterbogen auf Papyrus. Der Tisch ruft nur [`Scroll::show`].
pub mod avatar;
mod create;
mod demo;
mod model;
mod paper;
mod smith;
mod talent;
mod story;
mod view;

use crate::session::Session;
use crate::ui::Shell;
use pnp_core::state::Char;
use pnp_core::util::{now_ms, uid};
use serde_json::{json, Value};

pub use demo::heroes as demo_heroes;
pub use model::Bogen;
#[cfg(test)]
pub use model::create_action;

pub fn number(v: f64) -> String {
    pnp_core::util::fmt_num(v).replace('.', ",")
}

fn die_values(g: &pnp_core::dice::Group) -> impl Iterator<Item = String> + '_ {
    g.dice.iter().filter(|d| !d.drop).map(|d| d.v.to_string())
}

/// Offene Anträge auf eigene Zauber und Talente (Hinweis in der Figurenliste).
pub fn open_requests(ch: &Char) -> usize {
    let review = usize::from(pnp_rules::guard::under_review(ch));
    if !ch.sheet.contains("\"requests\":[{") {
        return review;
    }
    review + Bogen::parse(&ch.sheet).map_or(0, |b| b.open_requests(&view::grants_of(ch)).count())
}

/// Aktion, die dieser Figur die nächste Stufe freigibt; None ohne Bogen oder wenn schon frei.
pub fn release_level(ch: &Char) -> Option<Value> {
    let level = Bogen::parse(&ch.sheet)?.build.level;
    (level < 20 && pnp_rules::guard::released_level(ch) <= level).then(|| view::release(ch, level))
}

pub use view::release_all;

enum Open {
    Create(Box<create::Creation>),
    Read(Box<view::Reading>),
}

#[derive(Default)]
pub struct Scroll {
    open: Option<Open>,
    unroll: paper::Unroll,
    preview: Option<avatar::Preview>,
    /// eben angelegt: Bogen öffnen, sobald die Figur ankommt
    waiting: Option<(String, f64)>,
    /// angefangene Figur, falls die Rolle versehentlich zuging
    draft: Option<Box<create::Creation>>,
}

impl Scroll {
    pub fn is_open(&self) -> bool {
        self.open.is_some() || self.waiting.is_some()
    }

    /// Im Bogen wurde „weitergeben“ gewählt: die Rolle geht zu, dann öffnet der Handel.
    pub fn trade(&mut self, ctx: &egui::Context) -> Option<crate::ui::handel::Trade> {
        let Some(Open::Read(r)) = &mut self.open else { return None };
        let t = r.trade.take()?;
        self.unroll.close(ctx);
        Some(t)
    }

    /// „geben …“ bzw. „hinlegen“ im Bogen: die Rolle geht zu.
    pub fn wish(&mut self, ctx: &egui::Context) -> Option<crate::ui::geben::Wish> {
        let Some(Open::Read(r)) = &mut self.open else { return None };
        let w = r.wish.take()?;
        self.unroll.close(ctx);
        Some(w)
    }

    /// Neue Figur entwerfen. `name`: Vorschlag (leer lassen, wenn unbekannt).
    pub fn create(&mut self, ctx: &egui::Context, name: &str, gm: bool) {
        let c = self.draft.take().unwrap_or_else(|| Box::new(create::Creation::new(name, gm, now_ms() as u64)));
        self.open = Some(Open::Create(c));
        self.unroll = paper::Unroll::start(ctx);
    }

    /// Bogen einer Figur aufschlagen; false, wenn sie (noch) keinen hat.
    pub fn read(&mut self, ctx: &egui::Context, s: &Session, cid: &str) -> bool {
        let Some(r) = s.state.chars.get(cid).and_then(|c| view::Reading::new(c, now_ms() as u64)) else { return false };
        self.open = Some(Open::Read(Box::new(r)));
        self.unroll = paper::Unroll::start(ctx);
        true
    }

    /// Jedes Bild aufrufen; zeichnet nichts, solange die Rolle zu ist.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if let Some((cid, since)) = self.waiting.clone() {
            if s.state.chars.contains_key(&cid) {
                self.waiting = None;
                self.draft = None;
                self.read(ctx, s, &cid);
            } else if crate::design::now(ctx) - since > 8.0 {
                self.waiting = None;
                shell.toasts.error("Die Figur ist nicht angekommen.");
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let Some(open) = &mut self.open else { return };
        let preview = self.preview.get_or_insert_with(|| avatar::Preview::new(ctx));
        if let Open::Create(c) = open {
            let free = c.gm || pnp_rules::guard::free_sheets(&s.state);
            c.limit(free, if free { 20 } else { pnp_rules::guard::start_level(&s.state) });
        }
        let art = &mut shell.art;
        let (mut close, mut finish) = (false, false);
        let alive = self.unroll.show(ctx, "schriftrolle", |ui| match open {
            Open::Create(c) => (finish, close) = c.ui(ui, art, preview),
            Open::Read(r) => close = r.ui(ui, art, preview, s, out),
        });
        if finish {
            if let Some(Open::Create(c)) = &self.open {
                let cid = uid("c", 10);
                let mut bogen = c.bogen.clone();
                for r in &mut bogen.requests {
                    r.from = s.me().to_string();
                    r.character = cid.clone();
                }
                out.push(model::create_action(&s.state, &cid, &bogen, &avatar::encode(&c.look), &c.color, c.gm));
                if !bogen.requests.is_empty() {
                    out.push(json!({ "type": "chat", "text": format!("„{}“ wartet auf die Genehmigung eigener Zauber oder Talente.", bogen.build.name.trim()) }));
                }
                // bleibt liegen, bis die Figur da ist: lehnt der Gastgeber ab, ist nichts verloren
                if let Some(Open::Create(c)) = self.open.take() {
                    self.draft = Some(c);
                }
                self.waiting = Some((cid, crate::design::now(ctx)));
                ctx.request_repaint();
            }
            return;
        }
        if close {
            self.unroll.close(ctx);
        }
        if !alive {
            match self.open.take() {
                Some(Open::Create(c)) => self.draft = Some(c),
                // beim Zurollen (auch mit Esc) Getipptes noch festhalten
                Some(Open::Read(mut r)) => r.close(s, out),
                None => {}
            }
        }
    }
}
