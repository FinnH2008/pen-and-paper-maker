//! Lautsprecher und Mikrofon über cpal. Ein eigener Thread besitzt die Streams (sie sind nicht überall `Send`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::dsp::Resampler;
use crate::{lock, Shared};

enum Command {
    Mic(bool),
    /// gewählte Geräte (leer = Standardgerät)
    Choose { output: String, input: String },
    Quit,
}

/// Namen der vorhandenen Ein- oder Ausgabegeräte. Kann kurz dauern: nicht je Bild aufrufen.
pub fn device_names(input: bool) -> Vec<String> {
    let host = cpal::default_host();
    let list = if input { host.input_devices() } else { host.output_devices() };
    let mut names: Vec<String> = list.into_iter().flatten().filter_map(|d| d.description().ok().map(|i| i.name().to_string())).collect();
    names.dedup();
    names
}

/// Das gewünschte Gerät; fehlt es (abgezogen), das Standardgerät.
fn pick(name: &str, input: bool) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if !name.is_empty() {
        let list = if input { host.input_devices() } else { host.output_devices() };
        if let Some(d) = list.into_iter().flatten().find(|d| d.description().is_ok_and(|i| i.name() == name)) {
            return Some(d);
        }
    }
    if input {
        host.default_input_device()
    } else {
        host.default_output_device()
    }
}

pub(crate) struct Devices {
    commands: Mutex<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Devices {
    pub fn start(shared: Arc<Shared>) -> Devices {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("pnp-audio".into()).spawn(move || {
            let lost_out = Arc::new(AtomicBool::new(false));
            let lost_in = Arc::new(AtomicBool::new(false));
            let (mut out, mut input, mut want_mic): (Option<Stream>, Option<Stream>, bool) = (None, None, false);
            let (mut told_out, mut told_in) = (false, false);
            let (mut out_name, mut in_name) = (String::new(), String::new());
            loop {
                if lost_out.swap(false, Ordering::SeqCst) {
                    out = None;
                }
                if lost_in.swap(false, Ordering::SeqCst) {
                    input = None;
                    shared.report("Das Mikrofon wurde getrennt.");
                }
                if out.is_none() {
                    out = open_output(&shared, &lost_out, &out_name);
                    if out.is_none() && !told_out {
                        shared.report("Keine Tonausgabe gefunden.");
                    }
                    told_out = out.is_none();
                }
                if !want_mic {
                    input = None;
                    told_in = false;
                } else if input.is_none() {
                    match open_input(&shared, &lost_in, &in_name) {
                        Ok(s) => (input, told_in) = (Some(s), false),
                        Err(e) if !told_in => {
                            shared.report(e);
                            told_in = true;
                        }
                        Err(_) => {}
                    }
                }
                match rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(Command::Mic(on)) => want_mic = on,
                    Ok(Command::Choose { output, input: wanted }) => {
                        if output != out_name {
                            (out_name, out, told_out) = (output, None, false);
                        }
                        if wanted != in_name {
                            (in_name, input, told_in) = (wanted, None, false);
                        }
                    }
                    Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        });
        Devices { commands: Mutex::new(tx), thread: thread.ok() }
    }

    pub fn set_mic(&self, on: bool) {
        let _ = lock(&self.commands).send(Command::Mic(on));
    }

    pub fn choose(&self, output: &str, input: &str) {
        let _ = lock(&self.commands).send(Command::Choose { output: output.into(), input: input.into() });
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        let _ = lock(&self.commands).send(Command::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// Meldet nur Fehler, nach denen der Stream neu geöffnet werden muss.
fn on_error(lost: &Arc<AtomicBool>) -> impl FnMut(cpal::Error) + Send + 'static {
    let lost = lost.clone();
    move |e: cpal::Error| {
        if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) {
            lost.store(true, Ordering::SeqCst);
        }
    }
}

fn mic_error(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::PermissionDenied => {
            "Mikrofon-Zugriff verweigert. Erlaube das Mikrofon in den Windows-Datenschutzeinstellungen."
        }
        ErrorKind::DeviceNotAvailable => "Kein Mikrofon gefunden. Schließe eines an und versuche es erneut.",
        ErrorKind::DeviceBusy => {
            "Das Mikrofon lässt sich nicht öffnen. Vielleicht benutzt es gerade ein anderes Programm."
        }
        _ => "Das Mikrofon konnte nicht gestartet werden.",
    }
}

fn open_output(shared: &Arc<Shared>, lost: &Arc<AtomicBool>, name: &str) -> Option<Stream> {
    let device = pick(name, false)?;
    let supported = device.default_output_config().ok()?;
    let config: StreamConfig = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => output::<f32>(&device, config, shared, lost),
        SampleFormat::I16 => output::<i16>(&device, config, shared, lost),
        SampleFormat::I32 => output::<i32>(&device, config, shared, lost),
        SampleFormat::U16 => output::<u16>(&device, config, shared, lost),
        _ => return None,
    }
    .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn output<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
    lost: &Arc<AtomicBool>,
) -> Result<Stream, cpal::Error> {
    let channels = config.channels.max(1) as usize;
    let mut source = OutputSource::new(config.sample_rate);
    let shared = shared.clone();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            let frames = data.len() / channels;
            let ready = source.pull(frames, |block| lock(&shared.mixer).render(block));
            for (out, f) in data.chunks_mut(channels).zip(ready) {
                for (c, o) in out.iter_mut().enumerate() {
                    let v = match (channels, c) {
                        (1, _) => (f[0] + f[1]) * 0.5,
                        (_, 0 | 1) => f[c],
                        _ => 0.0,
                    };
                    *o = T::from_sample(v);
                }
            }
            source.consume(frames);
        },
        on_error(lost),
        None,
    )
}

/// Rechnet den 48-kHz-Mix auf die Rate des Geräts um.
struct OutputSource {
    left: Resampler,
    right: Resampler,
    buf: [Vec<f32>; 2],
    ready: Vec<[f32; 2]>,
}

impl OutputSource {
    fn new(rate: u32) -> Self {
        OutputSource {
            left: Resampler::new(crate::RATE, rate),
            right: Resampler::new(crate::RATE, rate),
            buf: [Vec::new(), Vec::new()],
            ready: Vec::new(),
        }
    }

    fn pull(&mut self, frames: usize, mut render: impl FnMut(&mut [[f32; 2]])) -> &[[f32; 2]] {
        while self.ready.len() < frames {
            let mut block = [[0.0f32; 2]; 128];
            render(&mut block);
            let l: [f32; 128] = std::array::from_fn(|i| block[i][0]);
            let r: [f32; 128] = std::array::from_fn(|i| block[i][1]);
            self.left.process(&l, &mut self.buf[0]);
            self.right.process(&r, &mut self.buf[1]);
            let [a, b] = &mut self.buf;
            self.ready.extend(a.drain(..).zip(b.drain(..)).map(|(l, r)| [l, r]));
        }
        &self.ready[..frames]
    }

    fn consume(&mut self, frames: usize) {
        self.ready.drain(..frames.min(self.ready.len()));
    }
}

fn open_input(shared: &Arc<Shared>, lost: &Arc<AtomicBool>, name: &str) -> Result<Stream, &'static str> {
    let device = pick(name, true).ok_or(mic_error(ErrorKind::DeviceNotAvailable))?;
    let supported = device.default_input_config().map_err(|e| mic_error(e.kind()))?;
    let config: StreamConfig = supported.config();
    lock(&shared.mic).reset();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => input::<f32>(&device, config, shared, lost),
        SampleFormat::I16 => input::<i16>(&device, config, shared, lost),
        SampleFormat::I32 => input::<i32>(&device, config, shared, lost),
        SampleFormat::U16 => input::<u16>(&device, config, shared, lost),
        _ => return Err(mic_error(ErrorKind::UnsupportedConfig)),
    }
    .map_err(|e| mic_error(e.kind()))?;
    stream.play().map_err(|e| mic_error(e.kind()))?;
    Ok(stream)
}

fn input<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
    lost: &Arc<AtomicBool>,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let mut resampler = Resampler::new(config.sample_rate, crate::RATE);
    let shared = shared.clone();
    let (mut mono, mut out) = (Vec::new(), Vec::new());
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            mono.clear();
            out.clear();
            mono.extend(
                data.chunks(channels)
                    .map(|c| c.iter().map(|&s| <f32 as FromSample<T>>::from_sample_(s)).sum::<f32>() / c.len() as f32),
            );
            resampler.process(&mono, &mut out);
            lock(&shared.mic).feed(&out);
        },
        on_error(lost),
        None,
    )
}
