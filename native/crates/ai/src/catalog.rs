//! Der feste Modellkatalog. Nur was hier steht, kann heruntergeladen und geladen werden.
//!
//! Sprachmodelle: Alle Stufen sind Gemma 4 (Google, Apache 2.0) in der QAT-Fassung: mit Blick auf 4 Bit trainiert,
//! dadurch klein bei kaum schlechterer Qualität. Hauptquelle ist Docker Hub (`ai/gemma4`), weil Dateien dort
//! über ihre SHA-256 adressiert werden. Zweite Quelle ist das Original bei Hugging Face mit fester Revision.

use std::path::{Path, PathBuf};

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub tier: u8,
    pub desc: &'static str,
    /// Dateigröße in Bytes
    pub size: u64,
    pub sha256: &'static str,
    pub hf_repo: &'static str,
    pub hf_revision: &'static str,
    pub hf_file: &'static str,
    /// Mindest-Arbeitsspeicher, um ganz ohne GPU zu laufen
    pub min_ram_gb: f64,
    /// Grafikspeicher, ab dem das Modell komplett auf die GPU passt
    pub min_vram_gb: f64,
    /// Ohne passende GPU noch angenehm schnell ab (RAM in GB, CPU-Kerne)
    pub cpu_comfort: Option<(f64, usize)>,
    /// Mixture of Experts: rechnet pro Wort nur mit einem Bruchteil der Gewichte
    pub moe: bool,
    /// Kontext, für den das Modell gebaut ist (laut Modellkarte); die Vorgabe hängt vom Rechner ab
    pub max_ctx: u32,
    /// Geschätzter Cache-Speicher je Token in KiB: (mit Sliding Window, voller Cache)
    pub kv_kib: (u64, u64),
}

pub const LICENSE: &str = "Apache-2.0";
pub const DOCKER_REPO: &str = "ai/gemma4";

pub const MODELS: [Model; 5] = [
    Model {
        id: "gemma4-e2b",
        name: "Gemma 4 E2B",
        tier: 1,
        desc: "Klein und flink. Läuft auf Laptops mit 8 GB Arbeitsspeicher ohne Grafikkarte. Gut für kurze Beschreibungen und NPC-Antworten.",
        size: 2_620_370_976,
        sha256: "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889",
        hf_repo: "unsloth/gemma-4-E2B-it-qat-GGUF",
        hf_revision: "66a399f68ddd113b06dff02fca9523e55465d11d",
        hf_file: "gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf",
        min_ram_gb: 8.0,
        min_vram_gb: 4.0,
        cpu_comfort: Some((8.0, 0)),
        moe: false,
        max_ctx: 131072,
        kv_kib: (8, 36),
    },
    Model {
        id: "gemma4-e4b",
        name: "Gemma 4 E4B",
        tier: 2,
        desc: "Spürbar besseres Deutsch und mehr Einfälle. Für Rechner mit 16 GB Arbeitsspeicher oder Grafikkarten ab 6 GB.",
        size: 4_215_695_776,
        sha256: "df0fd4ee07072c607c29a0a1cb4f98918426cca12f45a2776bdd6ee6d09a4de3",
        hf_repo: "unsloth/gemma-4-E4B-it-qat-GGUF",
        hf_revision: "8c5a9e4fd5482e2be20fe0bf013b4c262a8f4265",
        hf_file: "gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf",
        min_ram_gb: 12.0,
        min_vram_gb: 6.0,
        cpu_comfort: Some((16.0, 6)),
        moe: false,
        max_ctx: 131072,
        kv_kib: (22, 86),
    },
    Model {
        id: "gemma4-12b",
        name: "Gemma 4 12B",
        tier: 3,
        desc: "Erzählt stimmig über längere Szenen. Für Grafikkarten ab 10 GB; ohne Grafikkarte langsam.",
        size: 6_716_356_800,
        sha256: "90fd44e29e0d7cffeb0fd00dc73cfdab9ed0b0e95306ecf7821ea634c940c370",
        hf_repo: "unsloth/gemma-4-12B-it-qat-GGUF",
        hf_revision: "980b060c40a8539ac159e0501a3e0f66a6365af3",
        hf_file: "gemma-4-12B-it-qat-UD-Q4_K_XL.gguf",
        min_ram_gb: 16.0,
        min_vram_gb: 10.0,
        cpu_comfort: None,
        moe: false,
        max_ctx: 262144,
        kv_kib: (48, 190),
    },
    Model {
        id: "gemma4-26b",
        name: "Gemma 4 26B A4B",
        tier: 4,
        desc: "Großes Modell, das pro Wort nur einen Teil seiner Gewichte braucht. Läuft mit 32 GB Arbeitsspeicher auch ohne große Grafikkarte flott.",
        size: 14_249_047_104,
        sha256: "a7c5bc715f5ff8e99a3e8901ce7d2b42b402c669bf24f7c5250747633d0f5891",
        hf_repo: "unsloth/gemma-4-26B-A4B-it-qat-GGUF",
        hf_revision: "7b92b5b28818151e8669af2e45e88d6086f490dd",
        hf_file: "gemma-4-26B-A4B-it-qat-UD-Q4_K_XL.gguf",
        min_ram_gb: 24.0,
        min_vram_gb: 18.0,
        cpu_comfort: Some((32.0, 8)),
        moe: true,
        max_ctx: 262144,
        kv_kib: (40, 140),
    },
    Model {
        id: "gemma4-31b",
        name: "Gemma 4 31B",
        tier: 5,
        desc: "Die beste Stufe für Geschichten, Figuren und lange Zusammenfassungen. Für Grafikkarten mit 24 GB.",
        size: 17_287_670_048,
        sha256: "00b5a7c497f0c8934033088c10a7fa9a4c015e46ee6d89e9c6890650ba5d0e71",
        hf_repo: "unsloth/gemma-4-31B-it-qat-GGUF",
        hf_revision: "43cc1aeb31adf47ec06a854507ce552cd9862e6f",
        hf_file: "gemma-4-31B-it-qat-UD-Q4_K_XL.gguf",
        min_ram_gb: 32.0,
        min_vram_gb: 22.0,
        cpu_comfort: None,
        moe: false,
        max_ctx: 262144,
        kv_kib: (80, 300),
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeechKind {
    Stt,
    Tts,
}

/// Spracherkennung oder Sprachausgabe. Archive aus den Veröffentlichungen von sherpa-onnx;
/// sie werden nach der Prüfung in einen Ordner mit dem Namen der id entpackt.
pub struct SpeechModel {
    pub id: &'static str,
    pub kind: SpeechKind,
    pub name: &'static str,
    pub desc: &'static str,
    pub license: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// Pfad unter `releases/download/`
    pub archive: &'static str,
    /// Ab so viel Arbeitsspeicher empfohlen
    pub good_ram_gb: f64,
}

pub const PARAKEET: &str = "stt-parakeet";
pub const CANARY: &str = "stt-canary";
pub const SUPERTONIC: &str = "tts-supertonic";

/// Bessere Modelle stehen vor schwächeren der gleichen Art.
pub const SPEECH: [SpeechModel; 3] = [
    SpeechModel {
        id: PARAKEET,
        kind: SpeechKind::Stt,
        name: "Parakeet v3",
        desc: "Versteht Deutsch und 24 weitere Sprachen, auch auf normalen Prozessoren schneller als Echtzeit. Braucht etwa 1 GB Arbeitsspeicher.",
        license: "CC-BY-4.0 (NVIDIA)",
        size: 488_140_948,
        sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
        archive: "asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        good_ram_gb: 16.0,
    },
    SpeechModel {
        id: CANARY,
        kind: SpeechKind::Stt,
        name: "Canary Flash",
        desc: "Kleine Spracherkennung für Deutsch, Englisch, Französisch und Spanisch. Für Rechner mit 8 GB Arbeitsspeicher.",
        license: "CC-BY-4.0 (NVIDIA)",
        size: 153_692_328,
        sha256: "7a38ed8b13f014ad632b09ff8d22e0c6f1359dd046af9235d281dfae841b9ab9",
        archive: "asr-models/sherpa-onnx-nemo-canary-180m-flash-en-es-de-fr-int8.tar.bz2",
        good_ram_gb: 0.0,
    },
    SpeechModel {
        id: SUPERTONIC,
        kind: SpeechKind::Tts,
        name: "Supertonic 3",
        desc: "Zehn Stimmen in 31 Sprachen, dazu tiefe und hohe Abwandlungen. So bekommt jede Figur ihre eigene Stimme.",
        license: "OpenRAIL-M (Supertone)",
        size: 128_774_318,
        sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
        archive: "tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
        good_ram_gb: 0.0,
    },
];

/// Woher eine Datei kommt
pub enum Source {
    /// Docker Hub gibt auch ohne Konto nur mit einem kurzlebigen Token etwas heraus
    Docker {
        repo: String,
        url: String,
    },
    Plain {
        url: String,
    },
}

/// Ein Eintrag des Katalogs, egal welcher Art – für alles, was mit Dateien zu tun hat.
#[derive(Clone, Copy)]
pub enum Entry {
    Llm(&'static Model),
    Speech(&'static SpeechModel),
}

impl Entry {
    pub fn find(id: &str) -> Result<Self, String> {
        let llm = MODELS.iter().find(|m| m.id == id).map(Entry::Llm);
        llm.or_else(|| SPEECH.iter().find(|m| m.id == id).map(Entry::Speech)).ok_or_else(|| UNKNOWN.into())
    }

    pub fn id(self) -> &'static str {
        match self {
            Entry::Llm(m) => m.id,
            Entry::Speech(m) => m.id,
        }
    }

    pub fn size(self) -> u64 {
        match self {
            Entry::Llm(m) => m.size,
            Entry::Speech(m) => m.size,
        }
    }

    pub fn sha256(self) -> &'static str {
        match self {
            Entry::Llm(m) => m.sha256,
            Entry::Speech(m) => m.sha256,
        }
    }

    /// Name der heruntergeladenen Datei
    fn file_name(self) -> String {
        match self {
            Entry::Llm(m) => format!("{}.gguf", m.id),
            Entry::Speech(m) => format!("{}.tar.bz2", m.id),
        }
    }

    pub fn download_path(self, dir: &Path) -> PathBuf {
        dir.join(self.file_name())
    }

    /// Wo das fertige Modell liegt: eine Datei oder ein Ordner
    pub fn installed_path(self, dir: &Path) -> PathBuf {
        match self {
            Entry::Llm(_) => self.download_path(dir),
            Entry::Speech(m) => dir.join(m.id),
        }
    }

    /// Dateien und Ordner bekommen ihren endgültigen Namen erst nach bestandener Prüfung.
    pub fn is_installed(self, dir: &Path) -> bool {
        let path = self.installed_path(dir);
        match self {
            Entry::Llm(m) => std::fs::metadata(path).is_ok_and(|f| f.len() == m.size),
            Entry::Speech(_) => path.is_dir(),
        }
    }

    pub fn sources(self) -> Vec<Source> {
        match self {
            Entry::Llm(m) => vec![
                Source::Docker {
                    repo: DOCKER_REPO.into(),
                    url: format!("https://registry-1.docker.io/v2/{DOCKER_REPO}/blobs/sha256:{}", m.sha256),
                },
                Source::Plain {
                    url: format!("https://huggingface.co/{}/resolve/{}/{}", m.hf_repo, m.hf_revision, m.hf_file),
                },
            ],
            Entry::Speech(m) => vec![Source::Plain {
                url: format!("https://github.com/k2-fsa/sherpa-onnx/releases/download/{}", m.archive),
            }],
        }
    }
}

const UNKNOWN: &str = "Dieses Modell gibt es nicht.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        for (i, m) in MODELS.iter().enumerate() {
            assert_eq!(m.tier as usize, i + 1);
            assert_eq!(m.sha256.len(), 64);
            assert!(m.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(m.hf_revision.len(), 40);
            assert!(m.max_ctx >= 131_072 && m.kv_kib.0 < m.kv_kib.1);
            // Die id wird zum Dateinamen
            assert!(m.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
            assert!(MODELS[..i].iter().all(|o| o.size < m.size && o.id != m.id && o.sha256 != m.sha256));
        }
        let ids: Vec<_> = MODELS.iter().map(|m| m.id).chain(SPEECH.iter().map(|m| m.id)).collect();
        for id in &ids {
            let entry = Entry::find(id).unwrap();
            assert_eq!(entry.id(), *id);
            assert_eq!(entry.sha256().len(), 64);
            assert!(!entry.is_installed(Path::new("/gibt/es/nicht")));
        }
        assert!(Entry::find("../../etc/passwd").is_err());
    }
}
