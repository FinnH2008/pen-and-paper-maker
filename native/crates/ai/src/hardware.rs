//! Was steckt im Rechner, und welche Modellstufe passt dazu?

use crate::catalog::{Model, MODELS};
use serde::Serialize;
use std::path::Path;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
    pub name: String,
    pub vram_gb: f64,
    /// "dedicated" oder "integrated"
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Specs {
    pub os: String,
    pub cpu: String,
    pub cores: usize,
    pub ram_gb: f64,
    pub gpus: Vec<Gpu>,
    pub disk_free_gb: f64,
    /// "vulkan" oder "cpu"
    pub backend: &'static str,
}

impl Specs {
    /// Grafikspeicher der besten GPU, die für die KI wirklich benutzt wird.
    fn usable_vram(&self) -> f64 {
        if self.backend == "cpu" {
            return 0.0;
        }
        self.gpus.iter().filter(|g| g.kind == "dedicated").map(|g| g.vram_gb).fold(0.0, f64::max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fits {
    Gpu,
    Cpu,
    No,
}

/// "8 GB" im Laden sind für das Betriebssystem oft nur 7,4 – darum etwas Spielraum.
pub fn enough(have: f64, want: f64) -> bool {
    have >= want * 0.9
}

pub fn fits(m: &Model, s: &Specs) -> Fits {
    if s.usable_vram() >= m.min_vram_gb * 0.97 {
        Fits::Gpu
    } else if enough(s.ram_gb, m.min_ram_gb) {
        Fits::Cpu
    } else {
        Fits::No
    }
}

fn comfortable(m: &Model, s: &Specs) -> bool {
    match (fits(m, s), m.cpu_comfort) {
        (Fits::Gpu, _) => true,
        // Bei MoE-Modellen hilft schon eine mittlere GPU viel: Die Experten bleiben im Arbeitsspeicher.
        (Fits::Cpu, Some((ram, cores))) => {
            enough(s.ram_gb, ram) && (s.cores >= cores || (m.moe && s.usable_vram() >= 7.5))
        }
        _ => false,
    }
}

/// Wählbare Kontextgrößen (Tokens)
pub const CTX_SIZES: [u32; 6] = [8192, 16_384, 32_768, 65_536, 131_072, 262_144];

/// Grafikspeicher für Windows, Oberfläche und Rechenpuffer
const VRAM_RESERVE: f64 = 1.5 * GIB;

/// Geschätzter Bedarf in Bytes: Gewichte plus Cache
fn need(m: &Model, ctx: u32, full_cache: bool) -> f64 {
    let kib = if full_cache { m.kv_kib.1 } else { m.kv_kib.0 };
    m.size as f64 + f64::from(ctx) * kib as f64 * 1024.0
}

fn on_gpu(m: &Model, s: &Specs, ctx: u32, full_cache: bool) -> bool {
    fits(m, s) == Fits::Gpu && need(m, ctx, full_cache) + VRAM_RESERVE <= s.usable_vram() * GIB
}

/// Voller Cache auf der GPU: Der gleiche Prompt-Anfang muss dann nicht neu gerechnet werden – bei großem
/// Kontext antworten Figuren dadurch viel schneller.
pub fn full_cache(m: &Model, s: &Specs, ctx: u32) -> bool {
    on_gpu(m, s, ctx, true)
}

/// Wo ein Modell mit dieser Kontextgröße läuft.
pub fn ctx_fits(m: &Model, s: &Specs, ctx: u32) -> Fits {
    if ctx > m.max_ctx || fits(m, s) == Fits::No {
        Fits::No
    } else if on_gpu(m, s, ctx, false) {
        Fits::Gpu
    } else if need(m, ctx, ctx <= 16_384) + 3.0 * GIB <= s.ram_gb * GIB / 0.9 {
        Fits::Cpu
    } else {
        Fits::No
    }
}

/// Vorgabe: auf der GPU 32k, wenn der volle Cache hineinpasst, sonst weniger. Ohne GPU klein, weil der Prozessor
/// lange an großen Prompts rechnet. Mehr ist wählbar ([`CTX_SIZES`]).
pub fn default_ctx(m: &Model, s: &Specs) -> u32 {
    if fits(m, s) == Fits::Gpu {
        [32_768, 16_384].into_iter().find(|&c| on_gpu(m, s, c, true)).unwrap_or(8192)
    } else if s.ram_gb >= 24.0 {
        16_384
    } else {
        8192
    }
}

/// Die empfohlene Stufe: höchstens E4B, denn für Figuren mit Gedächtnis ist ein großer Kontext wichtiger als
/// ein größeres Modell. `on_disk`: Bytes, die für ein Modell schon heruntergeladen sind.
pub fn recommend(s: &Specs, on_disk: impl Fn(&'static Model) -> u64) -> Option<&'static str> {
    let possible = || {
        MODELS.iter().filter(|m| {
            let missing = m.size.saturating_sub(on_disk(m));
            fits(m, s) != Fits::No && (missing == 0 || s.disk_free_gb >= missing as f64 / GIB + 2.0)
        })
    };
    possible().filter(|m| m.tier <= 2).rev().find(|m| comfortable(m, s)).or_else(|| possible().next()).map(|m| m.id)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Freier Platz auf dem Laufwerk, auf dem `dir` liegt (in Bytes).
pub fn disk_free(dir: &Path) -> Option<u64> {
    let dir = dir.canonicalize().ok()?;
    // canonicalize liefert unter Windows \\?\C:\…, die Laufwerke heißen aber C:\
    let text = dir.to_string_lossy();
    let dir = Path::new(text.strip_prefix(r"\\?\").unwrap_or(&text));
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|d| dir.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

pub fn physical_cores() -> usize {
    sysinfo::System::physical_core_count()
        .ok()
        .or_else(|| std::thread::available_parallelism().ok().map(|n| n.get()))
        .unwrap_or(1)
}

pub fn ram_gb() -> f64 {
    use sysinfo::{MemoryRefreshKind, RefreshKind, System};
    let kind = RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram());
    round1(System::new_with_specifics(kind).map_or(0, |s| s.total_memory()) as f64 / GIB)
}

fn cpu_name() -> Option<String> {
    use sysinfo::{CpuRefreshKind, RefreshKind, System};
    let kind = RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing());
    Some(System::new_with_specifics(kind).ok()?.cpus().first()?.brand().trim().to_string())
}

pub fn read_specs(model_dir: &Path) -> Specs {
    let inference = crate::engine::gpu_devices();
    Specs {
        os: sysinfo::System::long_os_version().unwrap_or_else(|_| std::env::consts::OS.into()),
        cpu: cpu_name().unwrap_or_default(),
        cores: physical_cores(),
        ram_gb: ram_gb(),
        gpus: list_gpus(&inference),
        disk_free_gb: round1(disk_free(model_dir).unwrap_or(0) as f64 / GIB),
        backend: if inference.iter().any(|g| g.dedicated) { "vulkan" } else { "cpu" },
    }
}

fn kind(dedicated: bool) -> &'static str {
    if dedicated {
        "dedicated"
    } else {
        "integrated"
    }
}

fn from_inference(devices: &[crate::engine::GpuDevice]) -> Vec<Gpu> {
    devices
        .iter()
        .map(|d| Gpu { name: d.name.clone(), vram_gb: round1(d.memory as f64 / GIB), kind: kind(d.dedicated) })
        .collect()
}

#[cfg(not(windows))]
fn list_gpus(devices: &[crate::engine::GpuDevice]) -> Vec<Gpu> {
    from_inference(devices)
}

/// DXGI kennt alle Grafikkarten samt echtem VRAM. Ob eine GPU eigenen Speicher hat, weiß Vulkan genauer;
/// ohne Vulkan entscheidet die Größe (Onboard-Grafik meldet meist nur ein paar hundert MB).
#[cfg(windows)]
fn list_gpus(devices: &[crate::engine::GpuDevice]) -> Vec<Gpu> {
    match dxgi_gpus() {
        Ok(list) if !list.is_empty() => list
            .into_iter()
            .map(|(name, vram)| {
                let dedicated =
                    devices.iter().find(|d| d.name == name).map_or(vram as f64 >= 1.9 * GIB, |d| d.dedicated);
                Gpu { name, vram_gb: round1(vram as f64 / GIB), kind: kind(dedicated) }
            })
            .collect(),
        _ => from_inference(devices),
    }
}

#[cfg(windows)]
fn dxgi_gpus() -> windows::core::Result<Vec<(String, u64)>> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let mut out = Vec::new();
    let mut seen = Vec::new();
    // SAFETY: gewöhnliche COM-Aufrufe; die Zeiger verwaltet die windows-Crate.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(d) = adapter.GetDesc1() else { continue };
            let luid = (d.AdapterLuid.HighPart, d.AdapterLuid.LowPart);
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || seen.contains(&luid) {
                continue;
            }
            seen.push(luid);
            let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
            let name = String::from_utf16_lossy(&d.Description[..len]).trim().to_string();
            out.push((name, d.DedicatedVideoMemory as u64));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(ram: f64, cores: usize, vram: f64) -> Specs {
        let gpus = if vram > 0.0 { vec![Gpu { name: "GPU".into(), vram_gb: vram, kind: "dedicated" }] } else { vec![] };
        Specs {
            os: String::new(),
            cpu: String::new(),
            cores,
            ram_gb: ram,
            backend: if gpus.is_empty() { "cpu" } else { "vulkan" },
            gpus,
            disk_free_gb: 500.0,
        }
    }
    fn rec(s: &Specs) -> &'static str {
        recommend(s, |_| 0).unwrap_or("-")
    }

    #[test]
    fn recommends_by_hardware() {
        assert_eq!(rec(&pc(7.4, 4, 0.0)), "gemma4-e2b"); // 8-GB-Laptop
        assert_eq!(rec(&pc(15.6, 4, 0.0)), "gemma4-e2b"); // wenig Kerne
        assert_eq!(rec(&pc(15.6, 8, 0.0)), "gemma4-e4b");
        assert_eq!(rec(&pc(15.8, 6, 6.0)), "gemma4-e4b");
        assert_eq!(rec(&pc(63.8, 8, 12.0)), "gemma4-e4b");
        assert_eq!(rec(&pc(63.8, 16, 24.0)), "gemma4-e4b"); // lieber großer Kontext als großes Modell
        assert_eq!(rec(&pc(4.0, 2, 0.0)), "-");
    }

    #[test]
    fn chooses_context_by_memory() {
        let (e2b, e4b) = (&MODELS[0], &MODELS[1]);
        let big = pc(63.8, 8, 12.0);
        assert_eq!((default_ctx(e4b, &big), full_cache(e4b, &big, 32_768)), (32_768, true));
        assert!(!full_cache(e4b, &big, 131_072));
        assert_eq!(ctx_fits(e4b, &big, 131_072), Fits::Gpu);
        assert_eq!(ctx_fits(e4b, &big, 262_144), Fits::No); // mehr kann das Modell nicht
        assert_eq!(default_ctx(e4b, &pc(15.8, 6, 8.0)), 16_384);
        assert_eq!(default_ctx(e2b, &pc(7.4, 4, 0.0)), 8192);
        assert_eq!(default_ctx(e4b, &pc(31.8, 8, 0.0)), 16_384);
        assert_eq!(ctx_fits(e4b, &pc(11.8, 8, 0.0), 131_072), Fits::Cpu);
    }

    #[test]
    fn respects_disk_space() {
        let mut s = pc(63.8, 16, 24.0);
        s.disk_free_gb = 5.0;
        assert_eq!(rec(&s), "gemma4-e2b");
        s.disk_free_gb = 1.0;
        assert_eq!(rec(&s), "-");
        // Schon geladen: braucht keinen Platz mehr
        assert_eq!(recommend(&s, |m| if m.tier == 2 { m.size } else { 0 }), Some("gemma4-e4b"));
    }

    #[test]
    fn integrated_or_unusable_gpus_do_not_count() {
        let mut s = pc(15.8, 8, 16.0);
        s.gpus[0].kind = "integrated";
        assert_eq!(fits(&MODELS[2], &s), Fits::Cpu);
        let mut s = pc(7.8, 8, 24.0);
        assert_eq!(fits(&MODELS[4], &s), Fits::Gpu);
        s.backend = "cpu"; // Karte da, aber kein Vulkan-Treiber
        assert_eq!(fits(&MODELS[4], &s), Fits::No);
    }

    #[test]
    fn reads_this_machine() {
        let s = read_specs(Path::new("."));
        println!("{s:?}");
        assert!(s.cores > 0 && s.ram_gb > 0.5 && s.disk_free_gb > 0.0);
    }
}
