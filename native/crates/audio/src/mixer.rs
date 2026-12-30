//! Mischpult: alles, was aus den Lautsprechern kommt (48 kHz Stereo).

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use crate::clip::Clip;
use crate::codec::FRAME;
use crate::dsp::{rms, Limiter, Smooth, Speaking, SR};
use crate::fx::VoiceChain;
use crate::jitter::Jitter;
use crate::synth::Scene;

/// So lange dürfen Hall und Echo ausklingen.
const TAIL: usize = 4 * crate::RATE as usize;
const BLOCK: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bus {
    Master,
    Ambience,
    Effects,
    Music,
    Voice,
}

struct Ambience {
    scene: Scene,
    gain: Smooth,
    /// Restzeit nach dem Abschalten
    fading: Option<usize>,
}

enum ShotKind {
    Scene(Box<Scene>),
    Clip(Arc<Clip>, f64),
}

struct Shot {
    kind: ShotKind,
    gain: Smooth,
    age: usize,
    cut: Option<usize>,
}

struct Music {
    id: String,
    clip: Arc<Clip>,
    pos: f64,
    looped: bool,
    paused: bool,
    done: bool,
    gain: Smooth,
}

/// Zeitkonstante beim Überblenden der Musik (s).
const FADE: f32 = 0.6;

impl Music {
    fn add(&mut self, out: &mut [[f32; 2]]) {
        for o in out {
            if self.pos >= self.clip.len() as f64 {
                if !self.looped {
                    self.done = true;
                    break;
                }
                self.pos -= self.clip.len() as f64;
            }
            let g = self.gain.tick();
            let s = self.clip.at(self.pos);
            *o = [o[0] + s[0] * g, o[1] + s[1] * g];
            self.pos += self.clip.step();
        }
    }
}

struct Speech {
    data: Vec<f32>,
    pos: usize,
    chain: VoiceChain,
}

pub(crate) struct Peer {
    jitter: Jitter,
    frame: [f32; FRAME],
    pos: usize,
    chain: VoiceChain,
    /// alter Filter während des Überblendens (60 ms)
    old: Option<(VoiceChain, f32)>,
    speaking: Speaking,
    idle: usize,
}

impl Peer {
    fn new(effect: &str) -> Self {
        Peer {
            jitter: Jitter::new(),
            frame: [0.0; FRAME],
            pos: FRAME,
            chain: VoiceChain::new(effect),
            old: None,
            speaking: Speaking::default(),
            idle: TAIL,
        }
    }

    fn set_effect(&mut self, chain: VoiceChain) {
        if self.chain.id() != chain.id() {
            self.old = Some((std::mem::replace(&mut self.chain, chain), 1.0));
        }
    }

    #[inline]
    fn tick(&mut self) -> f32 {
        if self.pos >= FRAME {
            self.pos = 0;
            if !self.jitter.pull(&mut self.frame) {
                self.frame.fill(0.0);
            }
            let level = if self.chain.is_silent() { 0.0 } else { rms(&self.frame) };
            self.speaking.feed(level, FRAME);
            self.idle = if level > 1e-4 { 0 } else { (self.idle + FRAME).min(TAIL) };
        }
        let x = self.frame[self.pos];
        self.pos += 1;
        // Nach dem Ausklingen nichts mehr rechnen
        if self.idle >= TAIL {
            self.old = None;
            return 0.0;
        }
        let y = self.chain.tick(x);
        match &mut self.old {
            Some((chain, fade)) => {
                let mixed = y * (1.0 - *fade) + chain.tick(x) * *fade;
                *fade -= 1.0 / (0.06 * SR);
                if *fade <= 0.0 {
                    self.old = None;
                }
                mixed
            }
            None => y,
        }
    }
}

pub(crate) struct Mixer {
    volume: [Smooth; 5],
    ambiences: HashMap<String, Ambience>,
    shots: Vec<Shot>,
    music: Option<Music>,
    /// Stücke, die gerade ausgeblendet werden, mit Restzeit
    leaving: Vec<(Music, usize)>,
    queue: VecDeque<(Vec<f32>, VoiceChain)>,
    speech: Option<Speech>,
    tails: Vec<(VoiceChain, usize)>,
    pub peers: HashMap<String, Peer>,
    pub effects: HashMap<String, String>,
    pub volumes: HashMap<String, f32>,
    pub deafened: bool,
    /// Erzählerstimme (Aufnahme) mit Abspielstelle; dämpft solange Atmosphäre und Musik
    narration: Option<(Arc<Clip>, f64)>,
    duck: Smooth,
    limiter: Limiter,
    pub level: f32,
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl Mixer {
    pub fn new() -> Self {
        Mixer {
            volume: [0.8, 0.8, 0.9, 0.7, 1.0].map(|v| Smooth::new(v, 0.05)),
            ambiences: HashMap::new(),
            shots: Vec::new(),
            music: None,
            leaving: Vec::new(),
            queue: VecDeque::new(),
            speech: None,
            tails: Vec::new(),
            peers: HashMap::new(),
            effects: HashMap::new(),
            volumes: HashMap::new(),
            deafened: false,
            narration: None,
            duck: Smooth::new(1.0, 0.25),
            limiter: Limiter::new(-8.0, 6.0, 14.0, 0.25),
            level: 0.0,
        }
    }

    pub fn set_volume(&mut self, bus: Bus, v: f32) {
        self.volume[bus as usize].target = clamp01(v);
    }

    pub fn volume(&self, bus: Bus) -> f32 {
        self.volume[bus as usize].target
    }

    pub fn has_ambience(&self, id: &str) -> bool {
        self.ambiences.get(id).is_some_and(|a| a.fading.is_none())
    }

    /// `scene` wird nur gebraucht, wenn die Atmosphäre neu startet.
    pub fn set_ambience(&mut self, id: &str, level: f32, scene: Option<Scene>) {
        let level = clamp01(level) * crate::ambience::trim(id);
        if level <= 0.0 {
            if let Some(a) = self.ambiences.get_mut(id) {
                a.gain.target = 0.0;
                a.gain.set_tau(0.3);
                a.fading.get_or_insert((1.6 * SR) as usize);
            }
            return;
        }
        if !self.ambiences.contains_key(id) {
            let Some(scene) = scene else { return };
            self.ambiences.insert(id.into(), Ambience { scene, gain: Smooth::new(0.0, 0.4), fading: None });
        }
        if let Some(a) = self.ambiences.get_mut(id) {
            a.fading = None;
            a.gain.set_tau(0.4);
            a.gain.target = level;
        }
    }

    pub fn ambience_ids(&self) -> Vec<String> {
        self.ambiences.keys().cloned().collect()
    }

    fn push_shot(&mut self, kind: ShotKind, gain: f32) {
        // Nicht unbegrenzt stapeln
        if self.shots.len() >= 24 {
            self.shots.remove(0);
        }
        self.shots.push(Shot { kind, gain: Smooth::new(gain, 0.015), age: 0, cut: None });
    }

    pub fn play_scene(&mut self, scene: Scene, gain: f32) {
        self.push_shot(ShotKind::Scene(Box::new(scene)), gain);
    }

    pub fn play_clip(&mut self, clip: Arc<Clip>, volume: f32) {
        self.push_shot(ShotKind::Clip(clip, 0.0), clamp01(volume));
    }

    /// Bricht Geräusche und einmalige Tondateien ab.
    pub fn stop_sounds(&mut self) {
        for s in &mut self.shots {
            s.gain.target = 0.0;
            s.cut.get_or_insert((0.09 * SR) as usize);
        }
    }

    pub fn set_music(&mut self, id: &str, clip: Arc<Clip>, volume: f32, looped: bool, position: f64) {
        let fresh = self.music.as_ref().is_none_or(|m| m.id != id);
        if fresh {
            self.fade_out_music();
            let gain = Smooth::new(0.0, FADE);
            self.music = Some(Music { id: id.into(), clip, pos: 0.0, looped, paused: false, done: false, gain });
        }
        let Some(m) = &mut self.music else { return };
        m.looped = looped;
        m.paused = false;
        m.gain.target = clamp01(volume);
        let len = m.clip.seconds();
        let mut at = position.max(0.0);
        if looped && len > 0.0 {
            at %= len;
        }
        // Nur springen, wenn man merklich daneben liegt
        let here = m.pos / m.clip.rate() as f64;
        if fresh || m.done || (here - at).abs() > 1.0 {
            m.pos = at * m.clip.rate() as f64;
        }
        m.done = !looped && at >= len;
    }

    pub fn pause_music(&mut self) {
        if let Some(m) = &mut self.music {
            m.paused = true;
        }
    }

    pub fn stop_music(&mut self) {
        self.fade_out_music();
    }

    /// Das laufende Stück klingt aus, während das nächste einsetzt.
    fn fade_out_music(&mut self) {
        let Some(mut old) = self.music.take().filter(|m| !m.paused && !m.done) else { return };
        old.gain.target = 0.0;
        self.leaving.push((old, (5.0 * FADE * SR) as usize));
        if self.leaving.len() > 3 {
            self.leaving.remove(0);
        }
    }

    pub fn music_id(&self) -> Option<&str> {
        self.music.as_ref().map(|m| m.id.as_str())
    }

    pub fn play_speech(&mut self, data: Vec<f32>, chain: VoiceChain) {
        self.queue.push_back((data, chain));
    }

    pub fn stop_speech(&mut self) {
        self.queue.clear();
        self.speech = None;
        self.tails.clear();
    }

    pub fn speech_playing(&self) -> bool {
        self.speech.is_some() || !self.queue.is_empty()
    }

    pub fn narrate(&mut self, clip: Option<Arc<Clip>>) {
        self.duck.target = if clip.is_some() { 0.35 } else { 1.0 };
        self.narration = clip.map(|c| (c, 0.0));
    }

    /// (gespielte, gesamte Sekunden) der laufenden Erzählung.
    pub fn narration(&self) -> Option<(f64, f64)> {
        self.narration.as_ref().map(|(c, pos)| (pos / c.rate() as f64, c.seconds()))
    }

    pub fn receive(&mut self, pid: &str, packet: &[u8]) {
        if crate::codec::parse(packet).is_none() {
            return;
        }
        if !self.peers.contains_key(pid) {
            if self.peers.len() >= 32 {
                return;
            }
            let effect = self.effects.get(pid).map_or("", String::as_str);
            self.peers.insert(pid.into(), Peer::new(effect));
        }
        if let Some(p) = self.peers.get_mut(pid) {
            p.jitter.push(packet);
            p.idle = 0;
        }
    }

    pub fn set_effect(&mut self, pid: &str, effect: &str, chain: Option<VoiceChain>) {
        if effect.is_empty() {
            self.effects.remove(pid);
        } else {
            self.effects.insert(pid.into(), effect.into());
        }
        if let (Some(p), Some(chain)) = (self.peers.get_mut(pid), chain) {
            p.set_effect(chain);
        }
    }

    pub fn speaking(&self) -> BTreeSet<String> {
        self.peers.iter().filter(|(_, p)| p.speaking.active()).map(|(id, _)| id.clone()).collect()
    }

    /// Füllt `out` mit dem fertigen Klang.
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        for block in out.chunks_mut(BLOCK) {
            self.render_block(block);
        }
    }

    fn render_block(&mut self, out: &mut [[f32; 2]]) {
        let n = out.len();
        let mut amb = [[0.0f32; 2]; BLOCK];
        let mut sfx = [[0.0f32; 2]; BLOCK];
        let mut music = [[0.0f32; 2]; BLOCK];
        let mut speech = [0.0f32; BLOCK];
        let mut scratch = [[0.0f32; 2]; BLOCK];

        self.ambiences.retain(|_, a| {
            scratch[..n].fill([0.0; 2]);
            a.scene.render(&mut scratch[..n]);
            for (o, s) in amb.iter_mut().zip(&scratch[..n]) {
                let g = a.gain.tick();
                o[0] += s[0] * g;
                o[1] += s[1] * g;
            }
            match &mut a.fading {
                Some(left) => {
                    *left = left.saturating_sub(n);
                    *left > 0
                }
                None => true,
            }
        });

        self.shots.retain_mut(|shot| {
            scratch[..n].fill([0.0; 2]);
            let over = match &mut shot.kind {
                ShotKind::Scene(scene) => {
                    scene.render(&mut scratch[..n]);
                    scene.done() || shot.age > 8 * crate::RATE as usize
                }
                ShotKind::Clip(clip, pos) => {
                    for s in &mut scratch[..n] {
                        *s = clip.at(*pos);
                        *pos += clip.step();
                    }
                    *pos >= clip.len() as f64
                }
            };
            for (o, s) in sfx.iter_mut().zip(&scratch[..n]) {
                let g = shot.gain.tick();
                o[0] += s[0] * g;
                o[1] += s[1] * g;
            }
            shot.age += n;
            let cut = shot.cut.as_mut().is_some_and(|left| {
                *left = left.saturating_sub(n);
                *left == 0
            });
            !over && !cut
        });

        if let Some(m) = self.music.as_mut().filter(|m| !m.paused && !m.done) {
            m.add(&mut music[..n]);
        }
        self.leaving.retain_mut(|(m, left)| {
            m.add(&mut music[..n]);
            *left = left.saturating_sub(n);
            *left > 0 && !m.done
        });

        for s in &mut speech[..n] {
            if self.speech.is_none() {
                self.speech = self.queue.pop_front().map(|(data, chain)| Speech { data, pos: 0, chain });
            }
            if let Some(cur) = &mut self.speech {
                *s += cur.chain.tick(cur.data.get(cur.pos).copied().unwrap_or(0.0));
                cur.pos += 1;
                if cur.pos >= cur.data.len() {
                    // Der Nächste darf sprechen, während der Hall ausklingt.
                    if let Some(done) = self.speech.take() {
                        self.tails.push((done.chain, TAIL));
                    }
                }
            }
        }
        self.tails.retain_mut(|(chain, left)| {
            for s in &mut speech[..n] {
                *s += chain.tick(0.0);
            }
            *left = left.saturating_sub(n);
            *left > 0
        });

        let mut told = [[0.0f32; 2]; BLOCK];
        if let Some((clip, pos)) = &mut self.narration {
            for s in &mut told[..n] {
                *s = clip.at(*pos);
                *pos += clip.step();
            }
            if *pos >= clip.len() as f64 {
                self.narrate(None);
            }
        }

        let mut peak_sum = 0.0;
        for (i, frame) in out.iter_mut().enumerate() {
            let [master, a, e, m, voice] = std::array::from_fn(|b| self.volume[b].tick());
            let duck = self.duck.tick();
            let mut mix = [0.0f32; 2];
            for c in 0..2 {
                mix[c] = ((amb[i][c] * a + music[i][c] * m) * duck + sfx[i][c] * e + speech[i] + told[i][c] * voice) * master;
            }
            let g = self.limiter.gain(mix[0].abs().max(mix[1].abs()));
            let mut chat = 0.0;
            for (pid, peer) in &mut self.peers {
                chat += peer.tick() * self.volumes.get(pid).copied().unwrap_or(1.0);
            }
            let chat = if self.deafened { 0.0 } else { chat * voice };
            *frame = [(mix[0] * g + chat).clamp(-1.0, 1.0), (mix[1] * g + chat).clamp(-1.0, 1.0)];
            peak_sum += frame[0] * frame[0];
        }
        self.level = (peak_sum / n.max(1) as f32).sqrt();
    }
}
