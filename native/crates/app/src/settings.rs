//! Was das Einstellungsmenü speichert: Grafik, Ton und Sprach-Chat, Fensteranordnung.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Wählbare Bildgrenzen; 0 = keine.
pub const FPS: [u32; 5] = [30, 60, 120, 144, 0];
/// Wählbare Oberflächengrößen in Prozent.
pub const SCALES: [u32; 6] = [80, 90, 100, 110, 125, 150];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gfx {
    pub fullscreen: bool,
    /// wirkt beim nächsten Start
    pub vsync: bool,
    pub fps: u32,
    /// Funken, Dunst, Wetter, Blitze
    pub effects: bool,
    pub scale: u32,
}

impl Default for Gfx {
    fn default() -> Self {
        Gfx { fullscreen: false, vsync: true, fps: 0, effects: true, scale: 100 }
    }
}

impl Gfx {
    /// Zoomfaktor der Oberfläche, auch bei unsinnigen Werten in der Datei brauchbar.
    pub fn zoom(&self) -> f32 {
        self.scale.clamp(60, 200) as f32 / 100.0
    }

    /// Ohne VSync darf die App nicht beliebig schnell kreiseln.
    pub fn frame_time(&self, vsync_active: bool) -> Option<std::time::Duration> {
        let fps = match self.fps {
            0 if vsync_active => return None,
            0 => 144,
            n => n.clamp(20, 360),
        };
        Some(std::time::Duration::from_secs_f64(1.0 / f64::from(fps)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Talk {
    /// Sprechtaste gedrückt halten
    #[default]
    Key,
    /// immer offen, Sprechpausen werden erkannt
    Voice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// Lautstärken in Prozent
    pub master: u32,
    pub voice: u32,
    pub effects: u32,
    pub ambience: u32,
    pub music: u32,
    /// Gerätenamen; leer = Standardgerät
    pub output: String,
    pub input: String,
    pub talk: Talk,
    /// Name der Sprechtaste (`egui::Key::name`)
    pub key: String,
    pub denoise: bool,
    /// beim Betreten des Tisches gleich in den Sprach-Chat
    pub join: bool,
    /// Schwelle fürs offene Mikrofon in Tausendsteln des Pegels
    pub gate: u32,
    /// Lautstärke und Stumm je Mitspieler (Spieler-id oder "gm")
    pub peers: BTreeMap<String, Peer>,
}

impl Default for Sound {
    fn default() -> Self {
        Sound { master: 80, voice: 100, effects: 80, ambience: 60, music: 60, output: String::new(), input: String::new(), talk: Talk::Key, key: "T".into(), denoise: true, join: true, gate: 8, peers: BTreeMap::new() }
    }
}

/// Wie laut ich eine Person höre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Peer {
    /// Prozent, 0..=200
    pub volume: u32,
    pub muted: bool,
}

impl Default for Peer {
    fn default() -> Self {
        Peer { volume: 100, muted: false }
    }
}

impl Sound {
    pub fn talk_key(&self) -> egui::Key {
        egui::Key::from_name(&self.key).unwrap_or(egui::Key::T)
    }
}

/// Lage eines Fensters in Oberflächenpunkten.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Geo {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub max: bool,
}

impl Geo {
    pub fn usable(&self) -> bool {
        [self.x, self.y, self.w, self.h].iter().all(|v| v.is_finite() && v.abs() < 30_000.0) && self.w >= 200.0 && self.h >= 150.0
    }

    /// Aktuelle Lage des gerade gezeichneten Fensters. Minimierte oder unbekannte Fenster ändern nichts.
    pub fn read(ctx: &egui::Context) -> Option<Geo> {
        ctx.input(|i| {
            let v = i.viewport();
            if v.minimized == Some(true) || v.fullscreen == Some(true) {
                return None;
            }
            let (outer, inner) = (v.outer_rect?, v.inner_rect?);
            let geo = Geo { x: outer.min.x.round(), y: outer.min.y.round(), w: inner.width().round(), h: inner.height().round(), max: v.maximized == Some(true) };
            geo.usable().then_some(geo)
        })
    }

    pub fn apply(&self, b: egui::ViewportBuilder) -> egui::ViewportBuilder {
        if !self.usable() {
            return b;
        }
        b.with_position([self.x, self.y]).with_inner_size([self.w, self.h]).with_maximized(self.max)
    }
}

/// Ein abgelöster Bereich.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Win {
    pub open: bool,
    pub geo: Option<Geo>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Schlüssel des Bereichs → eigenes Fenster
    pub windows: BTreeMap<String, Win>,
    /// Hauptfenster
    pub main: Option<Geo>,
}

impl Layout {
    pub fn any_open(&self) -> bool {
        self.windows.values().any(|w| w.open)
    }
}

/// Was die Einführung schon erzählt hat und welche Hinweise schon gezeigt wurden.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Guide {
    /// „Was ist Pen & Paper“ gehört
    pub intro: bool,
    /// Tour für Spieler bzw. Spielleitung gesehen
    pub player: bool,
    pub leader: bool,
    /// Erzählerstimme aus, nur Untertitel
    pub silent: bool,
    pub tips_off: bool,
    pub tips: std::collections::BTreeSet<String>,
}

/// Automatisches Update.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Update {
    /// beim Start nicht von selbst aktualisieren
    pub off: bool,
    /// zuletzt eingespielte Build-Nummer; 0, sobald sie läuft
    pub installed: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alte_und_kaputte_werte_bleiben_brauchbar() {
        let g: Gfx = serde_json::from_str("{}").unwrap();
        assert_eq!(g, Gfx::default());
        assert!(g.frame_time(true).is_none() && g.frame_time(false).is_some());
        assert_eq!(Gfx { scale: 0, ..g.clone() }.zoom(), 0.6);
        assert_eq!(Sound { key: "Quatsch".into(), ..Sound::default() }.talk_key(), egui::Key::T);
        assert!(!Geo { x: f32::NAN, y: 0.0, w: 800.0, h: 600.0, max: false }.usable());
    }
}
