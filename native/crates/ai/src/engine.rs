//! Die KI: ein eigener Thread besitzt Modell und Kontext von llama.cpp und arbeitet Aufträge der Reihe nach ab.

use crate::chat::{fit_messages, normalize, ChatFormat, Message, Piece, Utf8Stream};
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::session::{LlamaStateSeqFlags, SeqState};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::{list_llama_ggml_backend_devices, LlamaBackendDeviceType};
use serde::Serialize;
use std::ffi::CString;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

const BUSY: &str = "Die KI ist gerade beschäftigt.";
const CRASHED: &str = "Die KI wurde unerwartet beendet. Bitte das Modell neu laden.";
/// So viel Grafikspeicher bleibt für Windows und die Oberfläche frei
const GPU_MARGIN: usize = 1 << 30;

// ---------- Geräte ----------

#[derive(Debug, Clone)]
pub struct GpuDevice {
    index: usize,
    pub name: String,
    pub memory: u64,
    pub dedicated: bool,
}

/// Der Rechenkern ist mit AVX2 übersetzt. Ältere CPUs würden sonst mit „illegal instruction“ abstürzen.
pub fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// vulkan-1.dll wird verzögert geladen (build.rs). Fehlt sie, muss ggml Vulkan überspringen,
/// sonst stürzt der erste Aufruf ab. Muss vor jedem anderen Aufruf in llama.cpp laufen.
fn prepare_backends() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        #[cfg(windows)]
        {
            use windows::core::w;
            use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
            extern "C" {
                // ggml liest mit getenv() aus der C-Laufzeit; std::env::set_var käme dort nicht an
                fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
            }
            // SAFETY: konstante, nullterminierte Zeichenketten; die DLL bleibt absichtlich geladen.
            unsafe {
                if LoadLibraryExW(w!("vulkan-1.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_err() {
                    _putenv_s(c"GGML_DISABLE_VULKAN".as_ptr(), c"1".as_ptr());
                }
            }
        }
    });
}

/// GPUs, die llama.cpp benutzen kann. Leer ohne das Feature `vulkan`.
pub fn gpu_devices() -> Vec<GpuDevice> {
    if !cpu_supported() {
        return Vec::new();
    }
    prepare_backends();
    list_llama_ggml_backend_devices()
        .into_iter()
        .filter(|d| matches!(d.device_type, LlamaBackendDeviceType::Gpu | LlamaBackendDeviceType::IntegratedGpu))
        .map(|d| GpuDevice {
            index: d.index,
            name: d.description.trim().to_string(),
            memory: d.memory_total as u64,
            dedicated: d.device_type == LlamaBackendDeviceType::Gpu,
        })
        .collect()
}

// ---------- Aufträge ----------

pub struct ModelFile {
    pub id: String,
    pub path: PathBuf,
    pub ctx: u32,
    /// Vollen Cache auch auf der GPU halten (braucht mehr Grafikspeicher, spart Neurechnen)
    pub full_cache: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadInfo {
    pub gpu_layers: u32,
    pub ctx: u32,
}

pub struct Request {
    pub messages: Vec<Message>,
    pub max_tokens: u32,
    pub temperature: f32,
    /// Nachfrage zum eben geführten Gespräch: kein eigener Zwischenstand, der andere verdrängen würde
    pub followup: bool,
}

type Reply<T> = Sender<Result<T, String>>;
type OnText = Box<dyn FnMut(&str) + Send>;

enum Command {
    Load { file: ModelFile, cancel: Arc<AtomicBool>, reply: Reply<LoadInfo> },
    Unload { reply: Reply<()> },
    Generate { request: Request, cancel: Arc<AtomicBool>, on_text: OnText, reply: Reply<String> },
}

#[derive(Default)]
struct State {
    worker: Option<Sender<Command>>,
    loaded: Option<(String, LoadInfo)>,
    /// Laufender Auftrag: id der Anfrage und Abbruch-Schalter
    active: Option<(String, Arc<AtomicBool>)>,
}

/// Griff auf den KI-Thread. Alle Methoden blockieren, bis der Auftrag fertig ist (außer `stop` und `status`).
#[derive(Clone, Default)]
pub struct Engine {
    state: Arc<Mutex<State>>,
}

/// Gibt die KI wieder frei, egal wie der Auftrag endet.
struct Active<'a>(&'a Engine);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.lock().active = None;
    }
}

impl Engine {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin(&self, id: &str, cancel: &Arc<AtomicBool>) -> Result<Active<'_>, String> {
        let mut state = self.lock();
        if state.active.is_some() {
            return Err(BUSY.into());
        }
        state.active = Some((id.into(), cancel.clone()));
        Ok(Active(self))
    }

    fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Command) -> Result<T, String> {
        let (reply, answer) = channel();
        {
            let mut state = self.lock();
            let worker = state.worker.get_or_insert_with(|| {
                let (tx, rx) = channel();
                let shared = self.state.clone();
                std::thread::Builder::new()
                    .name("ki".into())
                    .spawn(move || worker(&rx, &shared))
                    .expect("Thread lässt sich nicht starten");
                tx
            });
            if worker.send(make(reply)).is_err() {
                state.worker = None;
            }
        }
        answer.recv().unwrap_or_else(|_| {
            let mut state = self.lock();
            state.worker = None;
            state.loaded = None;
            Err(CRASHED.into())
        })
    }

    pub fn load(&self, file: ModelFile) -> Result<LoadInfo, String> {
        if !cpu_supported() {
            return Err("Dieser Prozessor ist zu alt für die eingebaute KI (AVX2 fehlt).".into());
        }
        let cancel = Arc::default();
        let _active = self.begin("", &cancel)?;
        if let Some((id, info)) = &self.lock().loaded {
            // Andere Kontextgröße: neu laden
            if *id == file.id && info.ctx == file.ctx {
                return Ok(*info);
            }
        }
        self.call(|reply| Command::Load { file, cancel, reply })
    }

    /// Bricht einen laufenden Auftrag ab und gibt den Speicher frei.
    pub fn unload(&self) -> Result<(), String> {
        {
            let state = self.lock();
            if let Some((_, cancel)) = &state.active {
                cancel.store(true, Ordering::Relaxed);
            }
            if state.worker.is_none() {
                return Ok(());
            }
        }
        self.call(|reply| Command::Unload { reply })
    }

    /// `on_text` bekommt jedes neue Textstück. Nach `stop` kommt der bis dahin erzeugte Text zurück.
    pub fn generate(
        &self,
        id: &str,
        request: Request,
        on_text: impl FnMut(&str) + Send + 'static,
    ) -> Result<String, String> {
        self.generate_with(id, request, Arc::default(), on_text)
    }

    /// Wie [`Engine::generate`], der Abbruch-Schalter gehört dem Aufrufer. Steht er schon, wird nichts gerechnet –
    /// so geht kein Abbruch verloren, der kurz vor dem Start kam.
    pub fn generate_with(
        &self,
        id: &str,
        request: Request,
        cancel: Arc<AtomicBool>,
        on_text: impl FnMut(&str) + Send + 'static,
    ) -> Result<String, String> {
        let _active = self.begin(id, &cancel)?;
        if self.lock().loaded.is_none() {
            return Err("Es ist kein KI-Modell geladen.".into());
        }
        self.call(|reply| Command::Generate { request, cancel, on_text: Box::new(on_text), reply })
    }

    pub fn stop(&self, id: &str) {
        if let Some((active, cancel)) = &self.lock().active {
            if active == id && !id.is_empty() {
                cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    /// (geladenes Modell, beschäftigt)
    pub fn status(&self) -> (Option<String>, bool) {
        let state = self.lock();
        (state.loaded.as_ref().map(|(id, _)| id.clone()), state.active.is_some())
    }
}

// ---------- KI-Thread ----------

fn worker(rx: &Receiver<Command>, shared: &Mutex<State>) {
    let set_loaded = |v| shared.lock().unwrap_or_else(PoisonError::into_inner).loaded = v;
    prepare_backends();
    #[allow(unused_mut)]
    let mut backend = match LlamaBackend::init() {
        Ok(b) => b,
        Err(_) => return, // Die Gegenseite meldet CRASHED
    };
    #[cfg(not(debug_assertions))]
    backend.void_logs();

    let mut next = rx.recv().ok();
    while let Some(command) = next.take() {
        match command {
            Command::Load { file, cancel, reply } => {
                match load_model(&backend, &file, &cancel) {
                    Ok(loaded) => next = serve(&backend, &loaded, &file.id, rx, reply, &set_loaded),
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
                set_loaded(None);
            }
            Command::Unload { reply } => {
                let _ = reply.send(Ok(()));
            }
            Command::Generate { reply, .. } => {
                let _ = reply.send(Err("Es ist kein KI-Modell geladen.".into()));
            }
        }
        if next.is_none() {
            next = rx.recv().ok();
        }
    }
}

struct Loaded {
    model: LlamaModel,
    format: ChatFormat,
    ctx_params: LlamaContextParams,
    /// Der Cache hält alle Positionen (auch bei Sliding-Window-Modellen)
    full: bool,
    gpu_layers: u32,
}

fn threads() -> i32 {
    // Ein Kern bleibt für Oberfläche, Ton und Netzwerk frei
    let cores = crate::hardware::physical_cores();
    i32::try_from(cores.saturating_sub(1).clamp(2, 16)).unwrap_or(2)
}

/// Der volle Cache erlaubt es, den gemeinsamen Anfang zweier Anfragen wiederzuverwenden. Ohne GPU zählt jede
/// gesparte Neuberechnung (bis 16k, darüber wird er zu groß); auf der GPU nur, wenn Platz ist.
fn keeps_all(ctx: u32, gpu: bool, full_cache: bool) -> bool {
    full_cache && gpu || !gpu && ctx <= 16_384
}

fn context_params(ctx: u32, gpu: bool, full: bool) -> LlamaContextParams {
    // Auf der CPU in kleinen Portionen, damit ein Abbruch schnell greift
    let batch = if gpu { 512 } else { 128 };
    LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(ctx))
        .with_n_batch(batch)
        .with_n_ubatch(batch)
        .with_n_threads(threads())
        .with_n_threads_batch(threads())
        .with_swa_full(full)
}

fn load_model(backend: &LlamaBackend, file: &ModelFile, cancel: &Arc<AtomicBool>) -> Result<Loaded, String> {
    let attempt = |gpu: Option<&[usize]>| -> Option<Loaded> {
        let full = keeps_all(file.ctx, gpu.is_some(), file.full_cache);
        let mut ctx_params = context_params(file.ctx, gpu.is_some(), full);
        let stop = cancel.clone();
        let mut params = Box::pin(
            LlamaModelParams::default()
                .with_devices(gpu.unwrap_or_default())
                .ok()?
                .with_progress_callback(move |_| !stop.load(Ordering::Relaxed)),
        );
        if gpu.is_some() {
            // Legt so viel wie möglich auf die GPU, bei MoE-Modellen notfalls die Experten in den Arbeitsspeicher
            let path = CString::new(file.path.to_str()?).ok()?;
            let mut margins = vec![GPU_MARGIN; llama_cpp_2::max_devices()];
            // 4 = GGML_LOG_LEVEL_ERROR; die Konstante selbst exportiert llama-cpp-2 nicht
            params.as_mut().fit_params(&path, &mut ctx_params, &mut margins, file.ctx, 4).ok()?;
        } else {
            params = Box::pin(std::mem::take(&mut *params).with_n_gpu_layers(0));
        }
        let wanted = params.n_gpu_layers();
        let model = LlamaModel::load_from_file(backend, &file.path, &params).ok()?;
        let layers = model.n_layer() + 1;
        let gpu_layers = u32::try_from(wanted).map_or(layers, |n| n.min(layers));
        let format = ChatFormat::detect(&model.meta_val_str("tokenizer.chat_template").ok()?)?;
        Some(Loaded { model, format, ctx_params, full, gpu_layers })
    };

    let gpus: Vec<usize> = gpu_devices().iter().filter(|d| d.dedicated).map(|d| d.index).collect();
    let mut loaded = None;
    if !gpus.is_empty() {
        loaded = attempt(Some(&gpus));
    }
    if loaded.is_none() && !cancel.load(Ordering::Relaxed) {
        loaded = attempt(None);
    }
    loaded.ok_or_else(|| {
        if cancel.load(Ordering::Relaxed) {
            "Laden abgebrochen.".into()
        } else {
            "Das Modell lässt sich nicht laden. Reicht der Arbeitsspeicher?".into()
        }
    })
}

/// Bedient Anfragen, solange dieses Modell geladen ist. Gibt den Befehl zurück, der es ablöst.
fn serve(
    backend: &LlamaBackend,
    loaded: &Loaded,
    id: &str,
    rx: &Receiver<Command>,
    reply: Reply<LoadInfo>,
    set_loaded: &impl Fn(Option<(String, LoadInfo)>),
) -> Option<Command> {
    let ctx = match loaded.model.new_context(backend, loaded.ctx_params.clone()) {
        Ok(ctx) => ctx,
        Err(_) => {
            let _ = reply
                .send(Err("Für dieses Modell reicht der Speicher nicht. Bitte eine kleinere Stufe wählen.".into()));
            return None;
        }
    };
    let info = LoadInfo { gpu_layers: loaded.gpu_layers, ctx: ctx.n_ctx() };
    let mut session = Session::new(loaded, ctx, loaded.full);
    set_loaded(Some((id.to_string(), info)));
    let _ = reply.send(Ok(info));

    while let Ok(command) = rx.recv() {
        match command {
            Command::Generate { request, cancel, mut on_text, reply } => {
                let _ = reply.send(session.generate(request, &cancel, &mut on_text));
            }
            other => return Some(other),
        }
    }
    None
}

struct Session<'a> {
    model: &'a LlamaModel,
    format: ChatFormat,
    ctx: LlamaContext<'a>,
    /// Tokens, die gerade im Cache des Kontexts stehen
    cached: Vec<LlamaToken>,
    /// Beginn und Ende eines Denk-Blocks, falls das Modell so etwas kennt
    thinking: Option<(LlamaToken, LlamaToken)>,
    /// Der Cache hält alle Positionen, lässt sich also hinten kürzen
    full: bool,
    /// Kürzer als so lässt sich der Cache nicht mehr machen (nach dem Zurückholen eines Stands)
    floor: usize,
    /// Zwischenstände früherer Anfragen, der zuletzt benutzte hinten
    parked: Vec<(Vec<LlamaToken>, SeqState)>,
}

/// So viele Tokens muss es sparen, damit sich ein Zwischenstand lohnt
const WORTH: usize = 128;
/// Höchstens so viele Stände und so viel Arbeitsspeicher dafür
const PARKED: usize = 12;
const PARKED_BYTES: usize = 640 << 20;

fn common(a: &[LlamaToken], b: &[LlamaToken]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

impl<'a> Session<'a> {
    fn new(loaded: &'a Loaded, ctx: LlamaContext<'a>, full: bool) -> Self {
        let single = |text: &str| match loaded.model.vocab().tokenize(text.as_bytes(), false, true)[..] {
            [token] => Some(token),
            _ => None,
        };
        let thinking = single("<|channel>").zip(single("<channel|>"));
        Session { model: &loaded.model, format: loaded.format, ctx, cached: Vec::new(), thinking, full, floor: 0, parked: Vec::new() }
    }

    fn tokenize(&self, messages: &[Message]) -> Vec<LlamaToken> {
        let vocab = self.model.vocab();
        let mut tokens = Vec::new();
        if vocab.should_add_bos() {
            tokens.push(vocab.bos());
        }
        for piece in self.format.render(messages) {
            match piece {
                Piece::Control(text) => vocab.tokenize_into(text.as_bytes(), &mut tokens, false, true),
                Piece::Text(text) => vocab.tokenize_into(text.as_bytes(), &mut tokens, false, false),
            };
        }
        tokens
    }

    fn generate(&mut self, request: Request, cancel: &AtomicBool, on_text: &mut OnText) -> Result<String, String> {
        let messages = normalize(request.messages);
        if messages.is_empty() {
            return Err("Die Anfrage ist leer.".into());
        }
        let n_ctx = self.ctx.n_ctx() as usize;
        let max_tokens = (request.max_tokens as usize).clamp(1, n_ctx / 2);
        // Fester Anteil: Textanfang und Aufforderung zur Antwort
        let base = self.tokenize(&[]).len();
        let cost = |m: &Message| self.tokenize(std::slice::from_ref(m)).len() - base;
        let messages = fit_messages(messages, n_ctx - max_tokens - base - 8, cost)
            .ok_or("Die Anfrage ist zu lang für dieses Modell.")?;
        let prompt = self.tokenize(&messages);

        let mut batch = LlamaBatch::new(self.ctx.n_batch() as usize, 1);
        // Hier lohnt ein Zwischenstand: nach dem Blatt (System) und vor der neuesten Nachricht
        let last = if request.followup { 0 } else { messages.len() - 1 };
        let marks: Vec<usize> = [1, last]
            .into_iter()
            .filter(|&k| k > 0 && k < messages.len())
            .map(|k| common(&self.tokenize(&messages[..k]), &prompt))
            .collect();
        if !self.read_prompt(&prompt, &marks, &mut batch, cancel)? {
            return Ok(String::new());
        }

        let mut sampler = sampler(request.temperature);
        let vocab = self.model.vocab();
        let mut utf8 = Utf8Stream::default();
        let mut text = String::new();
        let mut in_thought = false;
        for _ in 0..max_tokens {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let token = sampler.sample(&self.ctx, batch.n_tokens() - 1);
            if vocab.is_eog(token) {
                break;
            }
            match self.thinking {
                Some((start, _)) if token == start => in_thought = true,
                Some((_, end)) if token == end => in_thought = false,
                _ if in_thought => {}
                _ => {
                    let piece = utf8.push(&vocab.token_to_piece(token, false, None));
                    // Manche Modelle beginnen mit einem Zeilenumbruch
                    let piece = if text.is_empty() { piece.trim_start() } else { &piece };
                    if !piece.is_empty() {
                        text.push_str(piece);
                        on_text(piece);
                    }
                }
            }
            batch.clear();
            self.decode(&[token], &mut batch)?;
        }
        text.truncate(text.trim_end().len());
        Ok(text)
    }

    /// Lädt den Prompt in den Kontext und spart sich den Teil, der noch von der letzten Anfrage da ist.
    /// `false`, wenn abgebrochen wurde.
    fn read_prompt(
        &mut self,
        prompt: &[LlamaToken],
        marks: &[usize],
        batch: &mut LlamaBatch,
        cancel: &AtomicBool,
    ) -> Result<bool, String> {
        self.restore(prompt);
        // Mindestens ein Token muss neu gerechnet werden, sonst gäbe es keine Vorhersage
        let mut keep = common(&self.cached, prompt).min(prompt.len() - 1);
        let trimmed = keep > 0
            && self.can_keep(keep)
            && self.ctx.clear_kv_cache_seq(Some(0), u32::try_from(keep).ok(), None).unwrap_or(false);
        if !trimmed {
            self.forget();
            keep = 0;
        }
        self.cached.truncate(keep);
        let mut at = keep;
        while at < prompt.len() {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            // nicht über eine Marke hinweg: dort wird gespeichert
            let next = marks.iter().copied().filter(|&m| m > at).min().unwrap_or(prompt.len());
            let next = next.min(at + self.ctx.n_batch() as usize).min(prompt.len());
            batch.clear();
            self.decode(&prompt[at..next], batch)?;
            at = next;
            if marks.contains(&at) && at < prompt.len() {
                self.park();
            }
        }
        Ok(true)
    }

    fn forget(&mut self) {
        self.ctx.clear_kv_cache();
        self.cached.clear();
        self.floor = 0;
    }

    /// Lassen sich die ersten `keep` Tokens des Caches weiterverwenden? Bei Sliding-Window-Modellen sind ältere
    /// Positionen evtl. schon vergessen: Dann nur anhängen oder von vorn.
    fn can_keep(&mut self, keep: usize) -> bool {
        keep == self.cached.len() || if self.full { keep >= self.floor } else { self.ctx.kv_cache_seq_pos_min(0) == 0 }
    }

    /// Es gibt nur einen Cache. Zwischenstände im Arbeitsspeicher sparen das Neulesen, wenn eine andere Anfrage
    /// ihn inzwischen gebraucht hat: Kopieren dauert Millisekunden, Neurechnen auf dem Prozessor viele Sekunden.
    fn restore(&mut self, prompt: &[LlamaToken]) {
        let same = common(&self.cached, prompt).min(prompt.len() - 1);
        let here = if same > 0 && self.can_keep(same) { same } else { 0 };
        // was gerade gebraucht wird, rückt nach hinten und wird zuletzt verdrängt
        self.parked.sort_by_key(|p| prompt.starts_with(&p.0));
        // bei einem Sliding Window trägt ein Stand nur das letzte Fenster: brauchbar ist er nur ganz
        let fits = |p: &(Vec<LlamaToken>, SeqState)| p.0.len() < prompt.len() && prompt.starts_with(&p.0);
        let best = self.parked.iter().enumerate().filter(|p| fits(p.1)).max_by_key(|p| p.1 .0.len());
        let Some(i) = best.filter(|b| b.1 .0.len() >= here + WORTH).map(|b| b.0) else { return };
        let entry = self.parked.remove(i);
        self.forget();
        if self.ctx.state_seq_set(&entry.1, 0).is_ok() {
            self.cached = entry.0.clone();
            self.floor = self.cached.len();
            self.parked.push(entry);
        } else {
            self.forget();
        }
    }

    fn park(&mut self) {
        let tokens = &self.cached;
        if tokens.len() < WORTH || self.parked.iter().any(|p| p.0 == *tokens) {
            return;
        }
        let Ok(state) = self.ctx.state_seq_get(0, LlamaStateSeqFlags::empty()) else { return };
        // fast gleich lange Vorgänger desselben Gesprächs braucht niemand mehr
        self.parked.retain(|p| !(tokens.starts_with(&p.0) && tokens.len() - p.0.len() < WORTH));
        self.parked.push((tokens.clone(), state));
        while self.parked.len() > PARKED || self.parked.iter().map(|p| p.1.byte_len()).sum::<usize>() > PARKED_BYTES {
            self.parked.remove(0);
        }
    }

    fn decode(&mut self, tokens: &[LlamaToken], batch: &mut LlamaBatch) -> Result<(), String> {
        for (i, token) in tokens.iter().enumerate() {
            let pos = i32::try_from(self.cached.len() + i).map_err(|e| e.to_string())?;
            batch.add(*token, pos, &[0], i + 1 == tokens.len()).map_err(|e| e.to_string())?;
        }
        if let Err(e) = self.ctx.decode(batch) {
            self.forget();
            return Err(format!("Die KI konnte nicht rechnen: {e}"));
        }
        self.cached.extend_from_slice(tokens);
        Ok(())
    }
}

/// Einstellungen wie von Google für Gemma empfohlen (top_k 64, top_p 0,95)
fn sampler(temperature: f32) -> LlamaSampler {
    if temperature.is_nan() || temperature <= 0.0 {
        return LlamaSampler::greedy();
    }
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() ^ d.as_secs() as u32);
    LlamaSampler::chain_simple([
        LlamaSampler::top_k(64),
        LlamaSampler::top_p(0.95, 1),
        LlamaSampler::temp(temperature.min(2.0)),
        LlamaSampler::dist(seed),
    ])
}

/// Nur für Tests und zum Ausprobieren: Modell direkt aus einer Datei
pub fn model_file(path: &Path, ctx: u32) -> ModelFile {
    ModelFile { id: "test".into(), path: path.into(), ctx, full_cache: false }
}
