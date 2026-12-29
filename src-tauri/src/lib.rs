//! Windows-App: zeigt die Web-Oberfläche und stellt ihr die lokale KI bereit.
//! Den Vertrag zwischen Oberfläche und Befehlen beschreibt docs/ARCHITEKTUR.md.

pub mod catalog;
pub mod chat;
pub mod download;
pub mod engine;
pub mod hardware;
pub mod speech;

use catalog::{Entry, SpeechKind, MODELS, SPEECH};
use chat::Message;
use engine::{Engine, LoadInfo, ModelFile, Request};
use hardware::{Fits, Specs};
use serde::{Deserialize, Serialize};
use speech::{Speech, Voice};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::webview::{PermissionKind, PermissionResponse, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl};
use tokio::sync::watch;

type Answer<T> = Result<T, String>;

#[derive(Default)]
struct App {
    models: PathBuf,
    engine: Engine,
    speech: Speech,
    /// Laufende Downloads mit ihrem Abbruch-Schalter
    downloads: Mutex<HashMap<&'static str, watch::Sender<bool>>>,
}

impl App {
    fn downloads(&self) -> MutexGuard<'_, HashMap<&'static str, watch::Sender<bool>>> {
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

/// Langsames gehört nicht auf den Hauptthread, sonst friert das Fenster ein.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("Interner Fehler: {e}"))
}

async fn specs_of(app: &App) -> Answer<Specs> {
    let dir = app.models.clone();
    blocking(move || hardware::read_specs(&dir)).await
}

#[tauri::command]
async fn ai_specs(app: State<'_, App>) -> Answer<Specs> {
    specs_of(&app).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelInfo {
    id: &'static str,
    name: &'static str,
    tier: u8,
    size_gb: f64,
    min_ram_gb: f64,
    min_vram_gb: f64,
    ctx: u32,
    license: &'static str,
    desc: &'static str,
    downloaded: bool,
    partial_bytes: u64,
    recommended: bool,
    fits: Fits,
}

#[tauri::command]
async fn ai_models(app: State<'_, App>) -> Answer<Vec<ModelInfo>> {
    let specs = specs_of(&app).await?;
    let recommended = hardware::recommend(&specs, |m| app.progress(Entry::Llm(m)).1);
    let info = |m| {
        let (downloaded, have) = app.progress(Entry::Llm(m));
        ModelInfo {
            id: m.id,
            name: m.name,
            tier: m.tier,
            size_gb: (m.size as f64 / 1e8).round() / 10.0,
            min_ram_gb: m.min_ram_gb,
            min_vram_gb: m.min_vram_gb,
            ctx: m.ctx,
            license: catalog::LICENSE,
            desc: m.desc,
            downloaded,
            partial_bytes: if downloaded { 0 } else { have },
            recommended: recommended == Some(m.id),
            fits: hardware::fits(m, &specs),
        }
    };
    Ok(MODELS.iter().map(info).collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpeechInfo {
    id: &'static str,
    kind: SpeechKind,
    name: &'static str,
    size_gb: f64,
    license: &'static str,
    desc: &'static str,
    downloaded: bool,
    partial_bytes: u64,
    recommended: bool,
}

#[tauri::command]
async fn speech_models(app: State<'_, App>) -> Answer<Vec<SpeechInfo>> {
    let ram = blocking(hardware::ram_gb).await?;
    let best = |kind| SPEECH.iter().find(|m| m.kind == kind && hardware::enough(ram, m.good_ram_gb)).map(|m| m.id);
    let recommended = [best(SpeechKind::Stt), best(SpeechKind::Tts)];
    let info = |m| {
        let (downloaded, have) = app.progress(Entry::Speech(m));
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
    Ok(SPEECH.iter().map(info).collect())
}

#[derive(Clone, Serialize)]
struct DownloadEvent {
    id: &'static str,
    done: u64,
    total: u64,
    speed: f64,
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[tauri::command]
async fn ai_download(handle: AppHandle, app: State<'_, App>, id: String) -> Answer<()> {
    let entry = Entry::find(&id)?;
    let id = entry.id();
    let emit = {
        let handle = handle.clone();
        move |done, speed, state, error| {
            let event = DownloadEvent { id, done, total: entry.size(), speed, state, error };
            let _ = handle.emit("ai://download", event);
        }
    };
    if entry.is_installed(&app.models) {
        emit(entry.size(), 0.0, "done", None);
        return Ok(());
    }
    let cancel = {
        let mut downloads = app.downloads();
        if downloads.contains_key(id) {
            return Ok(()); // läuft schon
        }
        let (tx, rx) = watch::channel(false);
        downloads.insert(id, tx);
        rx
    };
    let job = download::Job::new(entry, &app.models);
    tauri::async_runtime::spawn(async move {
        let result = download::run(job, cancel, |done, speed| emit(done, speed, "running", None)).await;
        let app = handle.state::<App>();
        app.downloads().remove(id);
        let done = app.progress(entry).1;
        match result {
            Ok(()) => emit(done, 0.0, "done", None),
            Err(download::Error::Cancelled) => emit(done, 0.0, "cancelled", None),
            Err(download::Error::Failed(e)) => emit(done, 0.0, "error", Some(e)),
        }
    });
    Ok(())
}

#[tauri::command]
fn ai_cancel_download(app: State<'_, App>, id: String) {
    if let Some(cancel) = app.downloads().get(id.as_str()) {
        let _ = cancel.send(true);
    }
}

#[tauri::command]
async fn ai_delete(app: State<'_, App>, id: String) -> Answer<()> {
    let entry = Entry::find(&id)?;
    if app.downloads().contains_key(entry.id()) {
        return Err("Dieses Modell wird gerade heruntergeladen. Bitte zuerst abbrechen.".into());
    }
    let (engine, speech, models) = (app.engine.clone(), app.speech.clone(), app.models.clone());
    blocking(move || {
        // Windows löscht keine Datei, die noch geöffnet ist
        match entry {
            Entry::Llm(m) if engine.status().0.as_deref() == Some(m.id) => engine.unload()?,
            Entry::Speech(m) => speech.unload(m.kind),
            Entry::Llm(_) => {}
        }
        remove(&entry.installed_path(&models))?;
        remove(&download::part_path(&entry.download_path(&models)))
    })
    .await?
}

fn remove(path: &Path) -> Answer<()> {
    let result = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Löschen fehlgeschlagen: {e}")),
        _ => Ok(()),
    }
}

#[tauri::command]
async fn ai_load(app: State<'_, App>, id: String) -> Answer<LoadInfo> {
    let entry = Entry::find(&id)?;
    let Entry::Llm(m) = entry else {
        return Err("Sprachmodule werden bei Bedarf von selbst geladen.".into());
    };
    if !entry.is_installed(&app.models) {
        return Err("Dieses Modell ist noch nicht heruntergeladen.".into());
    }
    let engine = app.engine.clone();
    let file = ModelFile { id: m.id.into(), path: entry.installed_path(&app.models), ctx: m.ctx };
    blocking(move || engine.load(file)).await?
}

#[tauri::command]
async fn ai_unload(app: State<'_, App>) -> Answer<()> {
    let engine = app.engine.clone();
    blocking(move || engine.unload()).await?
}

#[derive(Serialize)]
struct Status {
    loaded: Option<String>,
    busy: bool,
    backend: &'static str,
}

#[tauri::command]
async fn ai_status(app: State<'_, App>) -> Answer<Status> {
    let (loaded, busy) = app.engine.status();
    let gpu = blocking(|| engine::gpu_devices().iter().any(|g| g.dedicated)).await?;
    Ok(Status { loaded, busy, backend: if gpu { "vulkan" } else { "cpu" } })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenerateRequest {
    id: String,
    messages: Vec<Message>,
    #[serde(default = "default_max_tokens")]
    max_tokens: u32,
    #[serde(default = "default_temperature")]
    temperature: f32,
}

fn default_max_tokens() -> u32 {
    512
}
fn default_temperature() -> f32 {
    1.0
}

#[derive(Clone, Serialize)]
struct TokenEvent<'a> {
    id: &'a str,
    text: &'a str,
}

#[tauri::command]
async fn ai_generate(handle: AppHandle, app: State<'_, App>, req: GenerateRequest) -> Answer<String> {
    let engine = app.engine.clone();
    blocking(move || {
        let GenerateRequest { id, messages, max_tokens, temperature } = req;
        let event_id = id.clone();
        engine.generate(&id, Request { messages, max_tokens, temperature }, move |text| {
            let _ = handle.emit("ai://token", TokenEvent { id: &event_id, text });
        })
    })
    .await?
}

#[tauri::command]
fn ai_stop(app: State<'_, App>, id: String) {
    app.engine.stop(&id);
}

#[derive(Deserialize)]
struct TranscribeRequest {
    pcm: String,
    #[serde(default = "default_lang")]
    lang: String,
}

fn default_lang() -> String {
    "de".into()
}

#[derive(Serialize)]
struct Transcript {
    text: String,
}

#[tauri::command]
async fn stt_transcribe(app: State<'_, App>, req: TranscribeRequest) -> Answer<Transcript> {
    let (speech, dir) = (app.speech.clone(), app.models.clone());
    blocking(move || {
        let samples = speech::decode_pcm(&req.pcm)?;
        speech.transcribe(&dir, &samples, &req.lang).map(|text| Transcript { text })
    })
    .await?
}

#[tauri::command]
fn tts_voices() -> Vec<Voice> {
    speech::voices()
}

#[derive(Deserialize)]
struct SpeakRequest {
    text: String,
    #[serde(default)]
    voice: String,
    #[serde(default = "default_speed")]
    speed: f32,
}

fn default_speed() -> f32 {
    1.0
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Spoken {
    sample_rate: u32,
    pcm: String,
}

#[tauri::command]
async fn tts_speak(app: State<'_, App>, req: SpeakRequest) -> Answer<Spoken> {
    let (speech, dir) = (app.speech.clone(), app.models.clone());
    blocking(move || {
        let audio = speech.speak(&dir, &req.text, &req.voice, req.speed)?;
        Ok(Spoken { sample_rate: audio.sample_rate, pcm: speech::encode_pcm(&audio.samples) })
    })
    .await?
}

/// Alle Fenster zeigen nur die mitgelieferte Oberfläche (tauri://localhost, unter Windows http://tauri.localhost).
fn is_own_page(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => url.host_str() == Some("tauri.localhost"),
        "about" | "blob" => true,
        _ => false,
    }
}

pub fn run() {
    // Als Plugin, damit die Regel auch für Fenster gilt, die die Oberfläche selbst öffnet
    let navigation =
        tauri::plugin::Builder::<tauri::Wry>::new("navigation").on_navigation(|_, url| is_own_page(url)).build();
    tauri::Builder::default()
        .plugin(navigation)
        // Nebenfenster zeigen nur, was das Hauptfenster ihnen schickt – ohne es sind sie nutzlos
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .setup(|app| {
            // Lokaler Ordner (nicht "Roaming"): Mehrere GB sollen nicht mit dem Windows-Profil wandern
            let models = app.path().app_local_data_dir()?.join("models");
            std::fs::create_dir_all(&models)?;
            app.manage(App { models, ..App::default() });

            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Pen & Paper Maker")
                .inner_size(1360.0, 860.0)
                .min_inner_size(900.0, 600.0)
                // Mikrofon für den Sprach-Chat; gefragt wird erst, wenn jemand dort beitritt
                .on_permission_request(|_, kind| match kind {
                    PermissionKind::Microphone => PermissionResponse::Allow,
                    PermissionKind::Camera | PermissionKind::Geolocation => PermissionResponse::Deny,
                    _ => PermissionResponse::Default,
                })
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ai_specs,
            ai_models,
            ai_download,
            ai_cancel_download,
            ai_delete,
            ai_load,
            ai_unload,
            ai_status,
            ai_generate,
            ai_stop,
            speech_models,
            stt_transcribe,
            tts_voices,
            tts_speak
        ])
        .run(tauri::generate_context!())
        .expect("Die App lässt sich nicht starten");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_pages() {
        let own = |s: &str| is_own_page(&s.parse().unwrap());
        assert!(own("http://tauri.localhost/index.html") && own("tauri://localhost/"));
        assert!(!own("https://example.com/") && !own("http://localhost:80/") && !own("file:///C:/x"));
    }

    #[test]
    fn request_matches_the_contract() {
        let json = r#"{"id":"a","messages":[{"role":"system","content":"x"},{"role":"assistant","content":"y"}],"maxTokens":9,"temperature":0.5}"#;
        let r: GenerateRequest = serde_json::from_str(json).unwrap();
        assert_eq!((r.max_tokens, r.messages.len()), (9, 2));
        let info = serde_json::to_string(&LoadInfo { gpu_layers: 3, ctx: 8 }).unwrap();
        assert_eq!(info, r#"{"gpuLayers":3,"ctx":8}"#);
    }
}
