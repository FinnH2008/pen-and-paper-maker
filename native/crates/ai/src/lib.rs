//! Die lokale KI ohne Oberfläche: Modellkatalog, Download, llama.cpp, Spracherkennung, Sprachausgabe
//! und die Prompts für Figuren und Spielleitung. Einstieg ist [`Ai`]; siehe README.md.
//!
//! Alle Methoden sind gewöhnliche (nicht-async) Aufrufe. Was rechnet, blockiert – also von einem eigenen Thread rufen.

pub mod catalog;
pub mod chat;
pub mod download;
pub mod engine;
pub mod hardware;
pub mod prompts;
pub mod queue;
pub mod speech;

pub use catalog::SpeechKind;
pub use chat::{Message, Role};
pub use engine::{LoadInfo, Request};
pub use hardware::{Fits, Specs};
pub use speech::{voices, Audio, Voice};

use catalog::{Entry, MODELS, SPEECH};
use engine::{Engine, ModelFile};
use serde::Serialize;
use speech::Speech;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::watch;

/// Ein Sprachmodell des Katalogs samt Stand auf diesem Rechner
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub tier: u8,
    pub size_gb: f64,
    pub min_ram_gb: f64,
    pub min_vram_gb: f64,
    /// Vorgabe für diesen Rechner
    pub ctx: u32,
    /// Wählbare Größen für [`Ai::load_with`]
    pub ctx_options: Vec<CtxOption>,
    pub license: &'static str,
    pub desc: &'static str,
    pub downloaded: bool,
    pub partial_bytes: u64,
    pub recommended: bool,
    pub fits: Fits,
}

/// Spracherkennung oder Sprachausgabe
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CtxOption {
    pub ctx: u32,
    /// `Gpu`, `Cpu` (langsamer) oder `No` (passt nicht)
    pub fits: Fits,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechInfo {
    pub id: &'static str,
    pub kind: SpeechKind,
    pub name: &'static str,
    pub size_gb: f64,
    pub license: &'static str,
    pub desc: &'static str,
    pub downloaded: bool,
    pub partial_bytes: u64,
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    Done,
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct DownloadEvent {
    pub id: &'static str,
    /// Geladene Bytes
    pub done: u64,
    pub total: u64,
    /// Bytes pro Sekunde
    pub speed: f64,
    pub state: DownloadState,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub loaded: Option<String>,
    pub busy: bool,
    /// "vulkan" oder "cpu"
    pub backend: &'static str,
}

type Downloads = HashMap<&'static str, watch::Sender<bool>>;

#[derive(Default)]
struct Inner {
    models: PathBuf,
    engine: Engine,
    speech: Speech,
    /// Laufende Downloads mit ihrem Abbruch-Schalter
    downloads: Mutex<Downloads>,
}

impl Inner {
    fn downloads(&self) -> MutexGuard<'_, Downloads> {
        self.downloads.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// (fertig, bisher geladene Bytes)
    fn progress(&self, entry: Entry) -> (bool, u64) {
        if entry.is_installed(&self.models) {
            (true, entry.size())
        } else {
            (false, download::file_size(&download::part_path(&entry.download_path(&self.models))))
        }
    }
}

/// Gemeinsamer Griff auf die KI; Klone teilen sich Modelle und Downloads.
#[derive(Clone)]
pub struct Ai {
    inner: Arc<Inner>,
}

impl Ai {
    /// `models`: Ordner für die Modelldateien, wird bei Bedarf angelegt. Unter Windows gehört er nach
    /// `%LOCALAPPDATA%` (mehrere GB sollen nicht mit dem Profil wandern).
    pub fn new(models: impl Into<PathBuf>) -> Result<Self, String> {
        let models = models.into();
        std::fs::create_dir_all(&models).map_err(|e| format!("Modellordner lässt sich nicht anlegen: {e}"))?;
        Ok(Ai { inner: Arc::new(Inner { models, ..Inner::default() }) })
    }

    pub fn model_dir(&self) -> &Path {
        &self.inner.models
    }

    pub fn specs(&self) -> Specs {
        hardware::read_specs(&self.inner.models)
    }

    pub fn models(&self) -> Vec<ModelInfo> {
        let specs = self.specs();
        let recommended = hardware::recommend(&specs, |m| self.inner.progress(Entry::Llm(m)).1);
        let info = |m| {
            let (downloaded, have) = self.inner.progress(Entry::Llm(m));
            ModelInfo {
                id: m.id,
                name: m.name,
                tier: m.tier,
                size_gb: (m.size as f64 / 1e8).round() / 10.0,
                min_ram_gb: m.min_ram_gb,
                min_vram_gb: m.min_vram_gb,
                ctx: hardware::default_ctx(m, &specs),
                ctx_options: hardware::CTX_SIZES
                    .into_iter()
                    .filter(|&ctx| ctx <= m.max_ctx)
                    .map(|ctx| CtxOption { ctx, fits: hardware::ctx_fits(m, &specs, ctx) })
                    .collect(),
                license: catalog::LICENSE,
                desc: m.desc,
                downloaded,
                partial_bytes: if downloaded { 0 } else { have },
                recommended: recommended == Some(m.id),
                fits: hardware::fits(m, &specs),
            }
        };
        MODELS.iter().map(info).collect()
    }

    pub fn speech_models(&self) -> Vec<SpeechInfo> {
        let ram = hardware::ram_gb();
        let best = |kind| SPEECH.iter().find(|m| m.kind == kind && hardware::enough(ram, m.good_ram_gb)).map(|m| m.id);
        let recommended = [best(SpeechKind::Stt), best(SpeechKind::Tts)];
        let info = |m| {
            let (downloaded, have) = self.inner.progress(Entry::Speech(m));
            SpeechInfo {
                id: m.id,
                kind: m.kind,
                name: m.name,
                size_gb: (m.size as f64 / 1e7).round() / 100.0,
                license: m.license,
                desc: m.desc,
                downloaded,
                partial_bytes: if downloaded { 0 } else { have },
                recommended: recommended.contains(&Some(m.id)),
            }
        };
        SPEECH.iter().map(info).collect()
    }

    /// Startet den Download im Hintergrund und kehrt sofort zurück. `on_event` läuft auf dem Download-Thread und
    /// bekommt zuletzt `Done`, `Cancelled` oder `Failed`. Läuft dieses Modell schon, passiert nichts.
    pub fn download(&self, id: &str, on_event: impl Fn(DownloadEvent) + Send + Sync + 'static) -> Result<(), String> {
        let entry = Entry::find(id)?;
        if entry.is_installed(&self.inner.models) {
            on_event(event(entry, entry.size(), 0.0, DownloadState::Done));
            return Ok(());
        }
        self.spawn(entry, download::Job::new(entry, &self.inner.models), on_event)
    }

    fn spawn(
        &self,
        entry: Entry,
        job: download::Job,
        on_event: impl Fn(DownloadEvent) + Send + Sync + 'static,
    ) -> Result<(), String> {
        let id = entry.id();
        let cancel = {
            let mut downloads = self.inner.downloads();
            if downloads.contains_key(id) {
                return Ok(()); // läuft schon
            }
            let (tx, rx) = watch::channel(false);
            downloads.insert(id, tx);
            rx
        };
        let inner = self.inner.clone();
        let run = move || {
            let result = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => runtime.block_on(download::run(job, cancel, |done, speed| {
                    on_event(event(entry, done, speed, DownloadState::Running));
                })),
                Err(e) => Err(download::Error::Failed(format!("Interner Fehler: {e}"))),
            };
            // Erst austragen, dann melden: Wer die Meldung sieht, darf neu starten oder löschen
            inner.downloads().remove(id);
            let state = match result {
                Ok(()) => DownloadState::Done,
                Err(download::Error::Cancelled) => DownloadState::Cancelled,
                Err(download::Error::Failed(e)) => DownloadState::Failed(e),
            };
            on_event(event(entry, inner.progress(entry).1, 0.0, state));
        };
        std::thread::Builder::new().name("download".into()).spawn(run).map(drop).map_err(|e| {
            self.inner.downloads().remove(id);
            format!("Interner Fehler: {e}")
        })
    }

    pub fn cancel_download(&self, id: &str) {
        if let Some(cancel) = self.inner.downloads().get(id) {
            let _ = cancel.send(true);
        }
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let entry = Entry::find(id)?;
        let Inner { models, engine, speech, .. } = &*self.inner;
        if self.inner.downloads().contains_key(entry.id()) {
            return Err("Dieses Modell wird gerade heruntergeladen. Bitte zuerst abbrechen.".into());
        }
        // Windows löscht keine Datei, die noch geöffnet ist
        match entry {
            Entry::Llm(m) if engine.status().0.as_deref() == Some(m.id) => engine.unload()?,
            Entry::Speech(m) => speech.unload(m.kind),
            Entry::Llm(_) => {}
        }
        remove(&entry.installed_path(models))?;
        remove(&download::part_path(&entry.download_path(models)))
    }

    /// Lädt ein heruntergeladenes Sprachmodell mit dem Kontext, der zum Rechner passt. Blockiert; `unload` bricht ab.
    pub fn load(&self, id: &str) -> Result<LoadInfo, String> {
        self.load_with(id, None)
    }

    /// Wie [`Ai::load`], aber mit gewählter Kontextgröße (siehe `ModelInfo::ctx_options`).
    pub fn load_with(&self, id: &str, ctx: Option<u32>) -> Result<LoadInfo, String> {
        let entry = Entry::find(id)?;
        let Entry::Llm(m) = entry else {
            return Err("Sprachmodule werden bei Bedarf von selbst geladen.".into());
        };
        if !entry.is_installed(&self.inner.models) {
            return Err("Dieses Modell ist noch nicht heruntergeladen.".into());
        }
        let specs = self.specs();
        let ctx = ctx.map_or_else(|| hardware::default_ctx(m, &specs), |c| c.clamp(2048, m.max_ctx));
        let full_cache = hardware::full_cache(m, &specs, ctx);
        let file = ModelFile { id: m.id.into(), path: entry.installed_path(&self.inner.models), ctx, full_cache };
        self.inner.engine.load(file)
    }

    pub fn unload(&self) -> Result<(), String> {
        self.inner.engine.unload()
    }

    pub fn status(&self) -> Status {
        let (loaded, busy) = self.inner.engine.status();
        let gpu = engine::gpu_devices().iter().any(|g| g.dedicated);
        Status { loaded, busy, backend: if gpu { "vulkan" } else { "cpu" } }
    }

    /// Antwort erzeugen; `on_token` bekommt jedes neue Textstück (auf dem KI-Thread). `id` dient zum Abbrechen
    /// mit [`Ai::stop`]; dann kommt der bis dahin erzeugte Text zurück. Nur ein Auftrag zur Zeit.
    pub fn generate(
        &self,
        id: &str,
        request: Request,
        on_token: impl FnMut(&str) + Send + 'static,
    ) -> Result<String, String> {
        self.inner.engine.generate(id, request, on_token)
    }

    /// Wie [`Ai::generate`], abgebrochen wird über den mitgegebenen Schalter.
    pub fn generate_with(
        &self,
        id: &str,
        request: Request,
        cancel: Arc<AtomicBool>,
        on_token: impl FnMut(&str) + Send + 'static,
    ) -> Result<String, String> {
        self.inner.engine.generate_with(id, request, cancel, on_token)
    }

    pub fn stop(&self, id: &str) {
        self.inner.engine.stop(id);
    }

    /// Sprache zu Text. `samples`: 16 kHz mono; `lang`: "de", "en", "es" oder "fr".
    pub fn transcribe(&self, samples: &[f32], lang: &str) -> Result<String, String> {
        self.inner.speech.transcribe(&self.inner.models, samples, lang)
    }

    /// Text zu Sprache mit einer Stimme aus [`voices`]; `speed` 1.0 ist normal.
    pub fn speak(&self, text: &str, voice: &str, speed: f32) -> Result<Audio, String> {
        self.inner.speech.speak(&self.inner.models, text, voice, speed)
    }
}

fn event(entry: Entry, done: u64, speed: f64, state: DownloadState) -> DownloadEvent {
    DownloadEvent { id: entry.id(), done, total: entry.size(), speed, state }
}

fn remove(path: &Path) -> Result<(), String> {
    let result = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Löschen fehlgeschlagen: {e}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    fn ai(name: &str) -> Ai {
        let dir = std::env::temp_dir().join(format!("pnp-ai-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Ai::new(dir).unwrap()
    }

    #[test]
    fn refuses_what_is_not_there() {
        let ai = ai("empty");
        assert!(ai.download("../x", |_| {}).is_err());
        assert!(ai.load("gemma4-e2b").is_err() && ai.load(catalog::SUPERTONIC).is_err());
        assert!(ai.generate("a", Request { messages: vec![], max_tokens: 1, temperature: 0.0, followup: false }, |_| {}).is_err());
        assert!(ai.transcribe(&[0.0; 16_000], "de").is_err() && ai.speak("Hallo", "f1", 1.0).is_err());
        assert_eq!(ai.delete("gemma4-e2b"), Ok(()));
        assert!(ai.models().iter().all(|m| !m.downloaded));
        assert_eq!(ai.status().loaded, None);
    }

    #[test]
    fn reports_installed_without_downloading() {
        let ai = ai("installed");
        std::fs::create_dir_all(ai.model_dir().join(catalog::SUPERTONIC)).unwrap();
        let (tx, rx) = channel();
        ai.download(catalog::SUPERTONIC, move |e| tx.send(e.state).unwrap()).unwrap();
        assert_eq!(rx.try_recv(), Ok(DownloadState::Done));
        assert!(ai.speech_models().iter().any(|m| m.id == catalog::SUPERTONIC && m.downloaded));
    }

    #[test]
    fn background_download_can_be_cancelled() {
        let ai = ai("cancel");
        // Server nimmt an, antwortet aber nie
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let entry = Entry::find(catalog::CANARY).unwrap();
        let mut job = download::Job::new(entry, ai.model_dir());
        job.sources = vec![catalog::Source::Plain { url: format!("http://{}/", listener.local_addr().unwrap()) }];
        job.size = 10;
        let (tx, rx) = channel();
        ai.spawn(entry, job, move |e| tx.send(e.state).unwrap()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(DownloadState::Running));
        assert!(ai.delete(catalog::CANARY).is_err());
        ai.cancel_download(catalog::CANARY);
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(DownloadState::Cancelled));
        assert_eq!(ai.delete(catalog::CANARY), Ok(()));
    }
}
