//! Ton für die native App: Ausgabe und Mikrofon, Stimmfilter, Atmosphären, Geräusche,
//! eigene Tondateien, Sprachaufnahme und Sprach-Chat. Ohne Oberfläche und ohne Netz.

mod ambience;
mod clip;
pub mod codec;
mod device;
mod dsp;
mod fx;
mod jitter;
mod mic;
mod mixer;
mod sfx;
mod synth;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

pub use ambience::{Sound, AMBIENCES};
pub use clip::Clip;
pub use device::device_names;
pub use dsp::Resampler;
pub use fx::{VoiceChain, VoiceEffect, VOICE_FX};
pub use mic::{MAX_RECORD_SECONDS, RECORD_RATE};
pub use mixer::Bus;
pub use sfx::SFX;

/// Abtastrate, mit der intern gerechnet wird.
pub const RATE: u32 = 48_000;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) struct Shared {
    mixer: Mutex<mixer::Mixer>,
    mic: Mutex<mic::Mic>,
    errors: Mutex<VecDeque<String>>,
    own_id: Mutex<String>,
}

impl Shared {
    fn report(&self, text: &str) {
        let mut e = lock(&self.errors);
        if e.len() < 8 {
            e.push_back(text.to_string());
        }
    }
}

/// Der Griff zum Ton. `Clone` teilt denselben Zustand; alle Aufrufe sind kurz und von jedem Thread erlaubt.
#[derive(Clone)]
pub struct Audio {
    shared: Arc<Shared>,
    devices: Option<Arc<device::Devices>>,
}

impl Audio {
    /// Öffnet die Standard-Tonausgabe. Das Mikrofon wird erst bei Bedarf geöffnet.
    /// Fehlt ein Gerät, meldet [`Audio::take_error`] das, und es wird weiter versucht.
    pub fn new() -> Audio {
        let mut audio = Audio::headless();
        audio.devices = Some(Arc::new(device::Devices::start(audio.shared.clone())));
        audio
    }

    /// Ausgabe und Mikrofon wählen (Name aus [`device_names`], leer = Standardgerät).
    pub fn set_devices(&self, output: &str, input: &str) {
        if let Some(d) = &self.devices {
            d.choose(output, input);
        }
    }

    /// Ohne Soundgerät (Tests): Ton mit [`Audio::render`] abholen, Mikrofon mit [`Audio::feed_mic`] füttern.
    pub fn headless() -> Audio {
        let shared = Arc::new(Shared {
            mixer: Mutex::new(mixer::Mixer::new()),
            mic: Mutex::new(mic::Mic::new()),
            errors: Mutex::new(VecDeque::new()),
            own_id: Mutex::new(String::new()),
        });
        Audio { shared, devices: None }
    }

    /// Fertiger Mix, Stereo verschränkt bei [`RATE`]. Nur ohne Gerät benutzen.
    pub fn render(&self, out: &mut [f32]) {
        let mut frames = vec![[0.0f32; 2]; out.len() / 2];
        lock(&self.shared.mixer).render(&mut frames);
        for (o, f) in out.as_chunks_mut::<2>().0.iter_mut().zip(frames) {
            *o = f;
        }
    }

    /// Mikrofonsignal mono bei [`RATE`]. Nur ohne Gerät benutzen.
    pub fn feed_mic(&self, samples: &[f32]) {
        lock(&self.shared.mic).feed(samples);
    }

    /// Nächste Fehlermeldung für die Oberfläche (deutsch).
    pub fn take_error(&self) -> Option<String> {
        lock(&self.shared.errors).pop_front()
    }

    /// Ausgangspegel 0..1.
    pub fn level(&self) -> f32 {
        lock(&self.shared.mixer).level
    }

    pub fn set_volume(&self, bus: Bus, volume: f32) {
        lock(&self.shared.mixer).set_volume(bus, volume);
    }

    pub fn volume(&self, bus: Bus) -> f32 {
        lock(&self.shared.mixer).volume(bus)
    }

    // ---------- Atmosphären, Geräusche, Dateien ----------

    /// Lautstärke 0..1; 0 blendet aus. Unbekannte Kennungen werden ignoriert.
    pub fn set_ambience(&self, id: &str, level: f32) {
        let new = level > 0.0 && !lock(&self.shared.mixer).has_ambience(id);
        let scene = if new { ambience::build(id) } else { None };
        lock(&self.shared.mixer).set_ambience(id, level, scene);
    }

    /// Gleicht alle Atmosphären mit dem Spielstand (`audio.amb`) ab.
    pub fn apply_ambiences<'a>(&self, wanted: impl IntoIterator<Item = (&'a str, f32)>) {
        let wanted: HashMap<&str, f32> = wanted.into_iter().collect();
        // Erst holen, dann die Sperre freigeben
        let running = lock(&self.shared.mixer).ambience_ids();
        for id in running {
            if !wanted.contains_key(id.as_str()) {
                self.set_ambience(&id, 0.0);
            }
        }
        for (id, level) in wanted {
            self.set_ambience(id, level);
        }
    }

    pub fn play_sfx(&self, id: &str) {
        if let Some(scene) = sfx::build(id) {
            lock(&self.shared.mixer).play_scene(scene, sfx::trim(id));
        }
    }

    /// Eigene Tondatei einmal abspielen (Soundboard), über die Effekt-Lautstärke.
    pub fn play_clip(&self, clip: Arc<Clip>, volume: f32) {
        lock(&self.shared.mixer).play_clip(clip, volume);
    }

    /// Bricht Geräusche, Tondateien und NPC-Stimmen ab. Atmosphären und Musik laufen weiter.
    pub fn stop_sounds(&self) {
        let mut m = lock(&self.shared.mixer);
        m.stop_sounds();
        m.stop_speech();
    }

    /// Bricht nur Geräusche und einmalige Tondateien ab; Stimmen reden weiter.
    pub fn stop_effects(&self) {
        lock(&self.shared.mixer).stop_sounds();
    }

    /// Musik ab `position` Sekunden. Derselbe `id` läuft weiter und springt erst ab 1 s Abweichung.
    pub fn set_music(&self, id: &str, clip: Arc<Clip>, volume: f32, looped: bool, position: f64) {
        lock(&self.shared.mixer).set_music(id, clip, volume, looped, position);
    }

    pub fn pause_music(&self) {
        lock(&self.shared.mixer).pause_music();
    }

    pub fn stop_music(&self) {
        lock(&self.shared.mixer).stop_music();
    }

    /// Kennung der geladenen Musik; so muss die Datei nur einmal entpackt werden.
    pub fn music_id(&self) -> Option<String> {
        lock(&self.shared.mixer).music_id().map(str::to_string)
    }

    // ---------- NPC-Stimmen ----------

    /// Erzeugte Stimme (mono) durch den Stimmfilter abspielen. Mehrere Aufrufe folgen nacheinander.
    pub fn play_speech(&self, samples: &[f32], sample_rate: u32, effect: &str) {
        if samples.is_empty() || !(8_000..=96_000).contains(&sample_rate) {
            return;
        }
        let mut data = Vec::new();
        Resampler::new(sample_rate, RATE).process(samples, &mut data);
        let chain = VoiceChain::new(effect);
        lock(&self.shared.mixer).play_speech(data, chain);
    }

    pub fn stop_speech(&self) {
        lock(&self.shared.mixer).stop_speech();
    }

    pub fn speech_playing(&self) -> bool {
        lock(&self.shared.mixer).speech_playing()
    }

    // ---------- Erzähler ----------

    /// Fertige Sprachaufnahme erzählen (Lautstärke „Stimmen“); eine laufende wird abgelöst.
    pub fn narrate(&self, clip: Arc<Clip>) {
        lock(&self.shared.mixer).narrate(Some(clip));
    }

    pub fn stop_narration(&self) {
        lock(&self.shared.mixer).narrate(None);
    }

    /// (gespielte, gesamte Sekunden), solange erzählt wird.
    pub fn narration(&self) -> Option<(f64, f64)> {
        lock(&self.shared.mixer).narration()
    }

    // ---------- Sprach-Chat ----------

    /// Öffnet das Mikrofon und beginnt zu senden.
    pub fn voice_join(&self) {
        lock(&self.shared.mic).joined = true;
        self.update_mic();
    }

    /// Hört auf zu senden und vergisst alle Sprecher.
    pub fn voice_leave(&self) {
        {
            let mut mic = lock(&self.shared.mic);
            mic.joined = false;
            mic.queue.clear();
            mic.speaking.reset();
        }
        lock(&self.shared.mixer).peers.clear();
        self.update_mic();
    }

    pub fn voice_joined(&self) -> bool {
        lock(&self.shared.mic).joined
    }

    pub fn set_muted(&self, muted: bool) {
        let mut mic = lock(&self.shared.mic);
        mic.muted = muted;
        if muted {
            mic.speaking.reset();
            mic.queue.clear();
        }
    }

    pub fn muted(&self) -> bool {
        lock(&self.shared.mic).muted
    }

    /// Taub: Der Sprach-Chat ist nicht zu hören (Geräusche schon).
    pub fn set_deafened(&self, deafened: bool) {
        lock(&self.shared.mixer).deafened = deafened;
    }

    pub fn deafened(&self) -> bool {
        lock(&self.shared.mixer).deafened
    }

    /// Rauschunterdrückung (an, solange nicht abgeschaltet).
    pub fn set_noise_suppression(&self, on: bool) {
        lock(&self.shared.mic).denoise = on;
    }

    /// Schwelle fürs offene Mikrofon, gemessen wie [`Audio::mic_level`]; leiser wird nicht gesendet.
    pub fn set_gate(&self, level: f32) {
        let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
        lock(&self.shared.mic).gate = level;
    }

    /// Entfernt den Empfänger aus [`Audio::set_packet_sink`].
    pub fn clear_packet_sink(&self) {
        let mut mic = lock(&self.shared.mic);
        mic.sink = None;
        mic.queue.clear();
    }

    /// Empfänger für eigene Pakete, z. B. `move |p| client.send_voice(&p)`.
    /// Läuft im Audio-Thread: nicht blockieren und keine `Audio`-Methoden rufen.
    /// Ohne Empfänger sammeln sie sich für [`Audio::poll_packets`].
    pub fn set_packet_sink(&self, sink: impl FnMut(Vec<u8>) + Send + 'static) {
        let mut mic = lock(&self.shared.mic);
        mic.sink = Some(Box::new(sink));
        mic.queue.clear();
    }

    pub fn poll_packets(&self) -> Vec<Vec<u8>> {
        lock(&self.shared.mic).queue.drain(..).collect()
    }

    /// Paket eines anderen. Ungültige Daten werden verworfen, ebenso alles, solange man nicht beigetreten ist.
    pub fn receive(&self, pid: &str, packet: &[u8]) {
        if !self.voice_joined() {
            return;
        }
        lock(&self.shared.mixer).receive(pid, packet);
    }

    pub fn remove_peer(&self, pid: &str) {
        lock(&self.shared.mixer).peers.remove(pid);
    }

    /// Stimmfilter einer Person; `""` entfernt ihn.
    pub fn set_voice_effect(&self, pid: &str, effect: &str) {
        let chain = VoiceChain::new(effect);
        lock(&self.shared.mixer).set_effect(pid, effect, Some(chain));
    }

    /// Alle wirksamen Filter (`voiceFx` aus der Spielersicht); nicht genannte Personen klingen unverändert.
    pub fn set_voice_effects<'a>(&self, effects: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let wanted: HashMap<&str, &str> = effects.into_iter().filter(|e| !e.1.is_empty()).collect();
        let old = lock(&self.shared.mixer).effects.clone();
        for pid in old.keys().filter(|p| !wanted.contains_key(p.as_str())) {
            self.set_voice_effect(pid, "");
        }
        for (pid, effect) in wanted {
            if old.get(pid).map(String::as_str) != Some(effect) {
                self.set_voice_effect(pid, effect);
            }
        }
    }

    /// Lautstärke einer Person 0..2.
    pub fn set_peer_volume(&self, pid: &str, volume: f32) {
        let v = if volume.is_finite() { volume.clamp(0.0, 2.0) } else { 0.0 };
        lock(&self.shared.mixer).volumes.insert(pid.to_string(), v);
    }

    pub fn peer_volume(&self, pid: &str) -> f32 {
        lock(&self.shared.mixer).volumes.get(pid).copied().unwrap_or(1.0)
    }

    /// Eigene Kennung, unter der man selbst in [`Audio::speaking`] erscheint.
    pub fn set_own_id(&self, pid: &str) {
        *lock(&self.shared.own_id) = pid.to_string();
    }

    /// Wer gerade spricht (einschließlich einem selbst, siehe [`Audio::set_own_id`]).
    pub fn speaking(&self) -> std::collections::BTreeSet<String> {
        let mut set = lock(&self.shared.mixer).speaking();
        let own = lock(&self.shared.own_id).clone();
        if !own.is_empty() && lock(&self.shared.mic).speaking.active() {
            set.insert(own);
        }
        set
    }

    /// Pegel des eigenen Mikrofons 0..1.
    pub fn mic_level(&self) -> f32 {
        lock(&self.shared.mic).level
    }

    // ---------- Aufnahme für die Spracherkennung ----------

    /// Nimmt auf, auch wenn man im Sprach-Chat stumm ist. Höchstens [`MAX_RECORD_SECONDS`].
    pub fn start_recording(&self) {
        lock(&self.shared.mic).start_recording();
        self.update_mic();
    }

    pub fn is_recording(&self) -> bool {
        lock(&self.shared.mic).is_recording()
    }

    /// Ende der Aufnahme: mono bei [`RECORD_RATE`].
    pub fn stop_recording(&self) -> Vec<f32> {
        let data = lock(&self.shared.mic).take_recording();
        self.update_mic();
        data
    }

    pub fn cancel_recording(&self) {
        self.stop_recording();
    }

    fn update_mic(&self) {
        let wanted = lock(&self.shared.mic).wanted();
        if let Some(d) = &self.devices {
            d.set_mic(wanted);
        }
    }
}

impl Default for Audio {
    /// Wie [`Audio::new`].
    fn default() -> Self {
        Audio::new()
    }
}
