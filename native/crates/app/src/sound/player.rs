//! Wiedergabe bei jedem am Tisch: folgt dem Spielstand (Atmosphären, Musik) und den Ereignissen (Geräusche,
//! Soundboard). Fehlende Dateien werden beim Host erbeten und im Hintergrund entpackt.
use super::{cues, store, Files, MAX_FILE};
use crate::session::Session;
use crate::ui::Toasts;
use pnp_audio::{Audio, Clip};
use pnp_core::util::now_ms;
use pnp_core::FxHit;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So viele Sekunden entpackter Ton bleiben im Speicher.
const CACHE_SECONDS: f64 = 1500.0;
/// Ein Geräusch, dessen Datei länger braucht, ist überholt.
const STALE: Duration = Duration::from_secs(30);
const ASK_AGAIN: Duration = Duration::from_secs(10);

enum Slot {
    Loading(Receiver<Result<Clip, String>>),
    Ready(Arc<Clip>, u64),
    Broken,
}

struct Music {
    asset: String,
    at: f64,
    /// Sekunden, die das Stück bei `since` schon lief
    offset: f64,
    since: Instant,
    /// zuletzt angewandt: (Lautstärke, Schleife)
    applied: Option<(f64, bool)>,
}

/// Neu hochgeladene Datei: (Kennung, Name)
pub type Imported = (String, String);

#[derive(Default)]
pub struct Player {
    pub files: Files,
    clips: HashMap<String, Slot>,
    used: u64,
    /// Soundboard-Dateien, die noch geladen werden: (Kennung, Lautstärke, seit)
    shots: Vec<(String, f32, Instant)>,
    /// Geräusche, die gleich fällig sind
    later: Vec<(Instant, String)>,
    hush: bool,
    asked: HashMap<String, Instant>,
    music: Option<Music>,
    /// schon einmal einen Spielstand gesehen (sonst ist man gerade dazugekommen)
    seen: bool,
    imports: Vec<Receiver<Result<Imported, String>>>,
}

impl Player {
    /// Eingebautes Geräusch nach `delay` Sekunden.
    pub fn sfx(&mut self, delay: f32, id: &str) {
        if self.later.len() < 32 {
            self.later.push((Instant::now() + Duration::from_secs_f32(delay.clamp(0.0, 5.0)), id.to_string()));
        }
    }

    pub fn fx(&mut self, delay: f32, element: &str, form: &str, hits: &[FxHit]) {
        for (at, id) in cues::fx(element, form, hits) {
            self.sfx(delay + at, id);
        }
    }

    /// Eigene Datei einmal abspielen.
    pub fn shot(&mut self, asset: &str, vol: f64) {
        if store::is_sound(asset) && self.shots.len() < 8 {
            self.shots.push((asset.to_string(), vol.clamp(0.0, 1.0) as f32, Instant::now()));
        }
    }

    /// Geräusche und Dateien abbrechen.
    pub fn stop(&mut self) {
        self.shots.clear();
        self.later.clear();
        self.hush = true;
    }

    /// Datei im Hintergrund prüfen und in die Ablage kopieren.
    pub fn import(&mut self, path: PathBuf, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let (files, ctx) = (self.files.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(import(&files, &path));
            ctx.request_repaint();
        });
        self.imports.push(rx);
    }

    pub fn importing(&self) -> bool {
        !self.imports.is_empty()
    }

    /// Je Bild. Liefert die Dateien, die neu in der Ablage liegen.
    pub fn tick(&mut self, ctx: &egui::Context, audio: &Audio, session: &mut Session, toasts: &mut Toasts) -> Vec<Imported> {
        if std::mem::take(&mut self.hush) {
            audio.stop_effects();
        }
        let mut done = Vec::new();
        self.imports.retain(|rx| match rx.try_recv() {
            Err(TryRecvError::Empty) => true,
            Ok(Ok(file)) => {
                done.push(file);
                false
            }
            Ok(Err(e)) => {
                toasts.error(e);
                false
            }
            Err(TryRecvError::Disconnected) => {
                toasts.error("Die Tondatei kann nicht gelesen werden.");
                false
            }
        });
        let now = Instant::now();
        let mut next = None::<Duration>;
        self.later.retain(|(at, id)| {
            if *at > now {
                next = Some(next.map_or(*at - now, |n| n.min(*at - now)));
                return true;
            }
            audio.play_sfx(id);
            false
        });
        self.follow_music(ctx, audio, session);
        for (id, vol, since) in std::mem::take(&mut self.shots) {
            match self.clip(ctx, &id, session) {
                Some(clip) => audio.play_clip(clip, vol),
                None if since.elapsed() < STALE && !matches!(self.clips.get(&id), Some(Slot::Broken)) => self.shots.push((id, vol, since)),
                None => {}
            }
        }
        if !self.shots.is_empty() || self.music.as_ref().is_some_and(|m| m.applied.is_none()) {
            next = Some(next.map_or(Duration::from_millis(400), |n| n.min(Duration::from_millis(400))));
        }
        if let Some(wait) = next {
            ctx.request_repaint_after(wait);
        }
        done
    }

    fn follow_music(&mut self, ctx: &egui::Context, audio: &Audio, session: &mut Session) {
        if !session.ready {
            return;
        }
        let joining = !std::mem::replace(&mut self.seen, true);
        let wanted = session.state.audio.music.as_ref().filter(|m| m.on && store::is_sound(&m.asset));
        let Some(wanted) = wanted else {
            if self.music.take().is_some() {
                audio.stop_music();
            }
            return;
        };
        let (asset, at, vol, looped) = (wanted.asset.clone(), wanted.at, wanted.vol, wanted.looped);
        if self.music.as_ref().is_none_or(|m| m.asset != asset || m.at != at) {
            // Uhren gehen verschieden: nur wer dazukommt, rechnet aus der Startzeit
            let offset = if joining { ((now_ms() as f64 - at) / 1000.0).max(0.0) } else { 0.0 };
            self.music = Some(Music { asset: asset.clone(), at, offset, since: Instant::now(), applied: None });
        }
        if self.music.as_ref().is_some_and(|m| m.applied == Some((vol, looped))) {
            return;
        }
        let Some(clip) = self.clip(ctx, &asset, session) else {
            // das alte Stück nicht weiterspielen, während das neue lädt
            if audio.music_id().is_some_and(|id| id != asset) {
                audio.stop_music();
            }
            return;
        };
        if let Some(m) = &mut self.music {
            audio.set_music(&asset, clip, vol as f32, looped, m.offset + m.since.elapsed().as_secs_f64());
            m.applied = Some((vol, looped));
        }
    }

    /// Entpackte Datei, falls schon da; sonst wird sie beschafft.
    fn clip(&mut self, ctx: &egui::Context, id: &str, session: &mut Session) -> Option<Arc<Clip>> {
        self.used += 1;
        match self.clips.get_mut(id) {
            Some(Slot::Ready(clip, at)) => {
                *at = self.used;
                return Some(clip.clone());
            }
            Some(Slot::Broken) => return None,
            Some(Slot::Loading(rx)) => {
                let slot = match rx.try_recv() {
                    Err(TryRecvError::Empty) => return None,
                    Ok(Ok(clip)) => Slot::Ready(Arc::new(clip), self.used),
                    _ => Slot::Broken,
                };
                self.clips.insert(id.to_string(), slot);
                self.evict(id);
                return self.clip(ctx, id, session);
            }
            None => {}
        }
        if self.files.has(id) {
            let (tx, rx) = channel();
            let (files, ctx, key) = (self.files.clone(), ctx.clone(), id.to_string());
            std::thread::spawn(move || {
                let _ = tx.send(files.read(&key).ok_or_else(String::new).and_then(Clip::decode));
                ctx.request_repaint();
            });
            self.clips.insert(id.to_string(), Slot::Loading(rx));
        } else if self.asked.get(id).is_none_or(|t| t.elapsed() >= ASK_AGAIN) {
            self.asked.insert(id.to_string(), Instant::now());
            session.request_sound(id);
        }
        None
    }

    fn evict(&mut self, keep: &str) {
        loop {
            let ready = self.clips.iter().filter_map(|(k, s)| match s {
                Slot::Ready(c, at) => Some((k, c.seconds(), *at)),
                _ => None,
            });
            if ready.clone().map(|r| r.1).sum::<f64>() <= CACHE_SECONDS {
                return;
            }
            let Some(oldest) = ready.filter(|r| r.0 != keep).min_by_key(|r| r.2).map(|r| r.0.clone()) else { return };
            self.clips.remove(&oldest);
        }
    }
}

fn import(files: &Files, path: &std::path::Path) -> Result<Imported, String> {
    let gone = "Die Datei kann nicht gelesen werden.";
    let size = std::fs::metadata(path).map_err(|_| gone)?.len();
    if size > MAX_FILE as u64 {
        return Err(format!("Die Tondatei ist zu groß (höchstens {} MB).", MAX_FILE / 1024 / 1024));
    }
    let data = std::fs::read(path).map_err(|_| gone)?;
    let id = store::id_of(&data);
    Clip::decode(data.clone())?;
    if !files.write(&id, &data) {
        return Err("Die Tondatei wurde nicht angenommen.".into());
    }
    let name = path.file_stem().map(|n| n.to_string_lossy().chars().take(60).collect()).unwrap_or_else(|| "Klang".to_string());
    Ok((id, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Note, Side};
    use pnp_core::EventKind;
    use pnp_net::{Mode, Profile, Wake};
    use serde_json::json;

    /// Eine Sekunde Rechteckton als WAV.
    fn wav() -> Vec<u8> {
        let samples: Vec<u8> = (0..8000).flat_map(|i| if i / 20 % 2 == 0 { 9000i16 } else { -9000 }.to_le_bytes()).collect();
        let mut out = b"RIFF".to_vec();
        out.extend((36 + samples.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend([16u32.to_le_bytes(), [1, 0, 1, 0], 8000u32.to_le_bytes(), 16000u32.to_le_bytes(), [2, 0, 16, 0]].concat());
        out.extend(b"data");
        out.extend((samples.len() as u32).to_le_bytes());
        out.extend(samples);
        out
    }

    fn loud(audio: &Audio) -> bool {
        let mut buf = vec![0.0; 9600];
        audio.render(&mut buf);
        buf.iter().any(|s| s.abs() > 0.01)
    }

    #[test]
    fn datei_und_musik_kommen_beim_mitspieler_an() {
        let wake: Wake = Arc::new(|| {});
        let dir = std::env::temp_dir().join(pnp_core::util::uid("pnp-board-", 8));
        let mut host = Session::host(pnp_core::data::demo_campaign(), "", None, Mode::Loopback, wake.clone()).unwrap();
        for _ in 0..600 {
            host.poll();
            if matches!(&host.side, Side::Host(h) if !h.ticket.is_empty()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let Side::Host(h) = &host.side else { unreachable!() };
        let ticket = h.ticket.clone();
        let profile = Profile { name: "Mira".into(), color: "#5b9bd5".into(), secret: "geheimnis123".into() };
        let mut client = Session::join(&ticket, profile, "", Mode::Loopback, wake).unwrap();
        host.sounds = Files::new(dir.join("h"));
        client.sounds = Files::new(dir.join("c"));
        let data = wav();
        let id = store::id_of(&data);
        assert!(host.sounds.write(&id, &data));

        let mut ears = Player { files: client.sounds.clone(), ..Player::default() };
        let (audio, ctx, mut toasts) = (Audio::headless(), egui::Context::default(), Toasts::default());
        let mut run = |host: &mut Session, client: &mut Session, ears: &mut Player, done: &dyn Fn(&Player, &Session) -> bool| {
            for _ in 0..600 {
                host.poll();
                for note in client.poll() {
                    match note {
                        Note::Event(EventKind::Sound { asset, vol }) => ears.shot(&asset, vol),
                        Note::Event(EventKind::SoundStop) => ears.stop(),
                        _ => {}
                    }
                }
                ears.tick(&ctx, &audio, client, &mut toasts);
                if done(ears, client) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        };
        assert!(run(&mut host, &mut client, &mut ears, &|_, c| c.ready));
        // vor dem ersten Abspielen gibt der Host die Datei nicht heraus
        client.request_sound(&id);
        for _ in 0..30 {
            run(&mut host, &mut client, &mut ears, &|_, _| true);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!client.sounds.has(&id) && !loud(&audio));

        host.dispatch(json!({ "type": "set", "path": ["board", "b1"], "value": { "id": "b1", "name": "Ton", "asset": id, "vol": 1.0 } }));
        host.dispatch(json!({ "type": "board.play", "id": "b1" }));
        assert!(run(&mut host, &mut client, &mut ears, &|e, c| c.sounds.has(&id) && e.shots.is_empty() && matches!(e.clips.get(&id), Some(Slot::Ready(..)))));
        assert!(loud(&audio));

        host.dispatch(json!({ "type": "set", "path": ["audio", "music"], "value": { "asset": id, "name": "Ton", "vol": 0.9, "loop": true, "at": now_ms(), "on": true } }));
        assert!(run(&mut host, &mut client, &mut ears, &|e, _| e.music.as_ref().is_some_and(|m| m.applied.is_some())));
        assert_eq!(audio.music_id().as_deref(), Some(id.as_str()));
        host.dispatch(json!({ "type": "del", "path": ["audio", "music"] }));
        assert!(run(&mut host, &mut client, &mut ears, &|e, _| e.music.is_none()));
        assert!(audio.music_id().is_none());
        client.stop();
        host.stop();
        let _ = std::fs::remove_dir_all(dir);
    }
}
