//! Sprach-Chat am Tisch, ohne Oberfläche und damit testbar: beitreten, Sprechtaste, Lautstärken, Stimmzauber.
//! Die Pakete laufen an der Oberfläche vorbei (Mikrofon → Netz, Netz → Lautsprecher, siehe [`Session::link_voice`]);
//! hier wird nur einmal je Bild nachgestellt. Stimmfilter wirken beim Empfänger, der Sprecher kann nichts abschalten.
use crate::session::Session;
use crate::settings::{self, Talk};
use pnp_audio::{Audio, RECORD_RATE};
use pnp_core::Campaign;
use pnp_net::Wake;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// Schwelle mit Sprechtaste (und beim Reden mit Figuren): praktisch alles geht durch.
const OPEN_GATE: f32 = 0.001;
/// So oft wird die Anwesenheit im Sprach-Chat höchstens neu gemeldet.
const RETELL: Duration = Duration::from_secs(3);

/// Was je Bild von außen kommt.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    /// Sprechtaste gedrückt
    pub held: bool,
    /// läuft eine Aufnahme für eine Figur? `true` = leise
    pub npc: Option<bool>,
}

#[derive(Default)]
pub struct Voice {
    /// selbst beigetreten oder verlassen; `None` = nach Einstellung
    pub wish: Option<bool>,
    /// selbst stumm geschaltet
    pub muted: bool,
    /// niemanden hören
    pub deaf: bool,
    /// Mikrofontest im Einstellungsmenü: Mikrofon offen, nichts geht raus
    pub mic_test: bool,
    /// Probehören: (Filter, in diesem Bild noch gehalten)
    preview: Option<(String, bool)>,
    /// wer gerade spricht (Kennungen)
    pub talking: BTreeSet<String>,
    linked: bool,
    told: Option<Instant>,
    volumes: BTreeMap<String, f32>,
    present: BTreeSet<String>,
}

/// Lautstärke, mit der eine Person abgespielt wird.
fn volume(prefs: &settings::Sound, pid: &str) -> f32 {
    prefs.peers.get(pid).map_or(1.0, |p| if p.muted { 0.0 } else { p.volume.min(200) as f32 / 100.0 })
}

/// Name, Bild und Farbe einer Person: das Gesicht ihrer Figur.
pub fn face(state: &Campaign, pid: &str) -> (String, String, String) {
    if pid == "gm" {
        return ("Spielleitung".into(), "gi:crown".into(), "#c9a227".into());
    }
    let (name, color) = state.players.get(pid).map(|p| (p.name.clone(), p.color.clone())).unwrap_or_default();
    let mine = state.chars.values().find(|c| c.kind == "pc" && c.owners.get(pid) == Some(&true));
    (name, mine.map(|c| c.art.clone()).unwrap_or_default(), color)
}

impl Voice {
    /// Probehören: solange gehalten aufnehmen, danach durch den Filter abspielen. Je Bild aufrufen.
    pub fn preview(&mut self, audio: &Audio, fx: &str, held: bool) {
        match &mut self.preview {
            Some(p) if held => p.1 = true,
            None if held && !audio.is_recording() => {
                audio.start_recording();
                self.preview = Some((fx.to_string(), true));
            }
            _ => {}
        }
    }

    pub fn previewing(&self) -> bool {
        self.preview.is_some()
    }

    fn finish_preview(&mut self, audio: &Audio) {
        match &mut self.preview {
            Some(p) if p.1 => p.1 = false,
            Some(_) => {
                if let Some((fx, _)) = self.preview.take() {
                    audio.play_speech(&audio.stop_recording(), RECORD_RATE, &fx);
                }
            }
            None => {}
        }
    }

    /// Einmal je Bild; `session` ist `None` abseits des Tisches.
    pub fn tick(&mut self, session: Option<&mut Session>, audio: &Audio, prefs: &settings::Sound, input: Input, wake: &Wake) {
        self.finish_preview(audio);
        let session = session.filter(|s| s.ready && !s.me().is_empty());
        let member = session.is_some() && self.wish.unwrap_or(prefs.join);
        let wanted = self.mic_test || member;
        if wanted != audio.voice_joined() {
            if wanted {
                audio.voice_join();
            } else {
                audio.voice_leave();
            }
        }
        // Leises Reden mit einer Figur bleibt unter vier Augen
        let silent = self.muted || self.mic_test || self.preview.is_some() || input.npc == Some(true);
        let muted = silent || (prefs.talk == Talk::Key && !input.held && input.npc.is_none());
        if audio.muted() != muted {
            audio.set_muted(muted);
        }
        let open = prefs.talk == Talk::Voice && input.npc.is_none();
        audio.set_gate(if open { prefs.gate.min(200) as f32 / 1000.0 } else { OPEN_GATE });
        audio.set_deafened(self.deaf);
        let Some(session) = session else {
            self.talking.clear();
            return;
        };
        if !self.linked {
            self.linked = true;
            session.link_voice(audio, wake.clone());
        }
        let me = session.me().to_string();
        audio.set_own_id(&me);
        self.apply(&session.state, audio, prefs);
        if session.online() {
            self.tell(session, &me, member);
        }
        self.talking = audio.speaking();
    }

    /// Stimmzauber und eigene Lautstärken auf alle anderen.
    fn apply(&mut self, state: &Campaign, audio: &Audio, prefs: &settings::Sound) {
        let ids = || std::iter::once("gm").chain(state.players.keys().map(String::as_str).filter(|p| *p != "gm"));
        let effects: Vec<(&str, String)> = ids().map(|p| (p, pnp_core::voice_effect_for(state, p))).collect();
        audio.set_voice_effects(effects.iter().map(|(p, e)| (*p, e.as_str())));
        for pid in ids() {
            let v = volume(prefs, pid);
            if self.volumes.get(pid) != Some(&v) {
                audio.set_peer_volume(pid, v);
                self.volumes.insert(pid.to_string(), v);
            }
        }
        let present: BTreeSet<String> = ids().filter(|p| *p == "gm" || state.players.get(*p).is_some_and(|p| p.online)).map(String::from).collect();
        for gone in self.present.difference(&present) {
            audio.remove_peer(gone);
        }
        self.present = present;
    }

    /// Am Tisch bekannt machen, wer im Sprach-Chat ist und wer sich stumm geschaltet hat.
    fn tell(&mut self, session: &mut Session, me: &str, inside: bool) {
        let entry = session.state.vc.get(me).map(|v| v.muted);
        let want = inside.then_some(self.muted);
        if entry == want || self.told.is_some_and(|t| t.elapsed() < RETELL) {
            return;
        }
        self.told = (!session.is_gm()).then(Instant::now);
        session.dispatch(match want {
            Some(muted) => json!({ "type": "voice.set", "peer": "app", "muted": muted }),
            None => json!({ "type": "voice.leave" }),
        });
    }

    /// Eigene Änderung sofort melden.
    pub fn changed(&mut self) {
        self.told = None;
    }

    /// Den Tisch verlassen.
    pub fn leave(&mut self, session: &Session, audio: &Audio) {
        if self.preview.take().is_some() {
            audio.cancel_recording();
        }
        session.unlink_voice(audio);
        audio.voice_leave();
        audio.set_voice_effects([]);
        *self = Voice::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_net::{Mode, Profile};
    use std::sync::Arc;

    struct Seat {
        session: Session,
        audio: Audio,
        voice: Voice,
    }

    impl Seat {
        fn new(session: Session) -> Seat {
            let audio = Audio::headless();
            audio.set_noise_suppression(false);
            Seat { session, audio, voice: Voice::default() }
        }

        fn step(&mut self) {
            let prefs = settings::Sound { talk: Talk::Voice, ..settings::Sound::default() };
            self.session.poll();
            let wake: Wake = Arc::new(|| {});
            self.voice.tick(Some(&mut self.session), &self.audio, &prefs, Input::default(), &wake);
        }

        /// Eine halbe Sekunde Ton ins Mikrofon.
        fn speak(&self) {
            let tone: Vec<f32> = (0..24_000).map(|i| (i as f32 * 0.06).sin() * 0.3).collect();
            self.audio.feed_mic(&tone);
        }

        /// Lautester Wert der nächsten Sekunde am Lautsprecher.
        fn listen(&self) -> f32 {
            let mut out = vec![0.0; 2 * 48_000];
            self.audio.render(&mut out);
            out.iter().fold(0.0, |m, v| m.max(v.abs()))
        }
    }

    fn run(seats: &mut [&mut Seat], mut done: impl FnMut(&[&mut Seat]) -> bool) {
        for _ in 0..500 {
            seats.iter_mut().for_each(|s| s.step());
            if done(seats) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("Zeit abgelaufen");
    }

    /// Spricht `from`, kommt der Ton bei allen anderen an; liefert die Lautstärke je Platz.
    fn say(seats: &mut [&mut Seat], from: usize) -> Vec<f32> {
        seats.iter().for_each(|s| {
            s.listen();
        });
        seats[from].speak();
        std::thread::sleep(Duration::from_millis(300));
        seats.iter_mut().for_each(|s| s.step());
        seats.iter().map(|s| s.listen()).collect()
    }

    #[test]
    fn ton_kommt_uebers_netz_bei_den_anderen_an() {
        let wake: Wake = Arc::new(|| {});
        let mut host = Session::host(pnp_core::data::demo_campaign(), "", None, Mode::Loopback, wake.clone()).unwrap();
        for _ in 0..600 {
            host.poll();
            if host.ticket().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let ticket = host.ticket().unwrap().to_string();
        let join = |name: &str| {
            let profile = Profile { name: name.into(), color: "#5b9bd5".into(), secret: format!("geheim-{name}") };
            Seat::new(Session::join(&ticket, profile, "", Mode::Loopback, wake.clone()).unwrap())
        };
        let (mut gm, mut ada, mut ben) = (Seat::new(host), join("Ada"), join("Ben"));
        run(&mut [&mut gm, &mut ada, &mut ben], |s| s[0].session.state.vc.len() == 3 && s[1].session.state.vc.len() == 3 && s[2].session.ready);
        let a = ada.session.me().to_string();

        // Spielerin → Spielleitung und (weitergeleitet) der andere Spieler, nicht sie selbst
        let heard = say(&mut [&mut gm, &mut ada, &mut ben], 1);
        assert!(heard[0] > 0.02 && heard[2] > 0.02 && heard[1] == 0.0, "{heard:?}");
        // Spielleitung → beide
        let heard = say(&mut [&mut gm, &mut ada, &mut ben], 0);
        assert!(heard[1] > 0.02 && heard[2] > 0.02 && heard[0] == 0.0, "{heard:?}");

        // Verhext zum Schweigen: beim Empfänger, die Sprecherin ändert daran nichts
        gm.session.dispatch(json!({ "type": "voice.fx", "id": a, "effect": "silence", "secs": 60 }));
        run(&mut [&mut gm, &mut ada, &mut ben], |s| s[2].session.state.voice_fx.get(&a).is_some());
        std::thread::sleep(Duration::from_millis(600));
        let heard = say(&mut [&mut gm, &mut ada, &mut ben], 1);
        assert!(heard[0] < 0.005 && heard[2] < 0.005, "{heard:?}");

        // Abgelaufen: der Zauber fällt von selbst
        pnp_core::set_voice_fx(&mut gm.session.state, &a, "silence", 1, pnp_core::util::now_ms() - 5_000);
        run(&mut [&mut gm, &mut ada, &mut ben], |s| s[0].session.state.voice_fx.get(&a).is_none() && s[2].session.state.voice_fx.get(&a).is_none());
        std::thread::sleep(Duration::from_millis(600));
        let heard = say(&mut [&mut gm, &mut ada, &mut ben], 1);
        assert!(heard[0] > 0.02 && heard[2] > 0.02, "{heard:?}");

        // Selbst stumm: nichts geht raus
        ada.voice.muted = true;
        ada.voice.changed();
        run(&mut [&mut gm, &mut ada, &mut ben], |s| s[0].session.state.vc.get(&a).is_some_and(|v| v.muted));
        let heard = say(&mut [&mut gm, &mut ada, &mut ben], 1);
        assert!(heard[0] < 0.005, "{heard:?}");

        for s in [&mut ada, &mut ben, &mut gm] {
            s.voice.leave(&s.session, &s.audio);
            s.session.stop();
        }
    }

    #[test]
    fn sprechtaste_leises_reden_und_probehoeren() {
        let (mut v, audio, wake): (Voice, Audio, Wake) = (Voice { mic_test: false, ..Voice::default() }, Audio::headless(), Arc::new(|| {}));
        let prefs = settings::Sound::default();
        let tick = |v: &mut Voice, held, npc| v.tick(None, &audio, &prefs, Input { held, npc }, &wake);
        tick(&mut v, false, None);
        assert!(audio.muted() && !audio.voice_joined());
        // Taste oder offenes Reden mit einer Figur macht das Mikrofon hörbar, leises Reden nicht
        tick(&mut v, true, None);
        assert!(!audio.muted());
        tick(&mut v, false, Some(false));
        assert!(!audio.muted());
        tick(&mut v, true, Some(true));
        assert!(audio.muted());
        v.preview(&audio, "demon", true);
        tick(&mut v, true, None);
        assert!(audio.muted() && audio.is_recording());
        audio.feed_mic(&vec![0.2; 48_000]);
        // losgelassen: beim nächsten Bild wird abgespielt
        tick(&mut v, false, None);
        assert!(!v.previewing() && !audio.is_recording() && audio.speech_playing());
    }
}
