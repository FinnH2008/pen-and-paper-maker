//! Eigene Tondateien auf der Platte (`<daten>/klaenge/`), benannt nach dem Prüfwert ihres Inhalts.
//! Alles, was übers Netz kommt, wird vor dem Speichern geprüft.
use std::path::PathBuf;

/// Größte Tondatei (muss zu allen Mitspielern übertragen werden).
pub const MAX_FILE: usize = 12 * 1024 * 1024;

/// Kennung einer Tondatei: `snd-` und 32 Hex-Zeichen.
pub fn is_sound(id: &str) -> bool {
    id.strip_prefix("snd-").is_some_and(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

pub fn id_of(data: &[u8]) -> String {
    format!("snd-{}", crate::assets::id_of(data))
}

/// Sieht der Anfang nach WAV, MP3, OGG, FLAC, M4A oder AAC aus?
fn looks_like_audio(data: &[u8]) -> bool {
    let riff = data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WAVE");
    let mpeg = data.first() == Some(&0xff) && data.get(1).is_some_and(|b| b & 0xe0 == 0xe0);
    riff || mpeg || data.starts_with(b"ID3") || data.starts_with(b"OggS") || data.starts_with(b"fLaC") || data.get(4..8) == Some(b"ftyp")
}

#[derive(Debug, Clone, Default)]
pub struct Files(Option<PathBuf>);

impl Files {
    pub fn new(dir: PathBuf) -> Files {
        Files(Some(dir))
    }

    pub fn is_unset(&self) -> bool {
        self.0.is_none()
    }

    fn path(&self, id: &str) -> Option<PathBuf> {
        self.0.as_ref().filter(|_| is_sound(id)).map(|d| d.join(id))
    }

    pub fn has(&self, id: &str) -> bool {
        self.path(id).is_some_and(|p| p.is_file())
    }

    pub fn read(&self, id: &str) -> Option<Vec<u8>> {
        let path = self.path(id)?;
        if std::fs::metadata(&path).ok()?.len() > MAX_FILE as u64 {
            return None;
        }
        std::fs::read(path).ok().filter(|d| id_of(d) == id)
    }

    /// Prüft und speichert; false = abgelehnt oder nicht zu schreiben.
    pub fn write(&self, id: &str, data: &[u8]) -> bool {
        let (Some(dir), Some(path)) = (self.0.as_ref(), self.path(id)) else { return false };
        if data.len() > MAX_FILE || !looks_like_audio(data) || id_of(data) != id {
            return false;
        }
        let tmp = dir.join(format!("{id}.tmp"));
        std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, data)).and_then(|_| std::fs::rename(&tmp, path)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_tondateien_mit_passendem_pruefwert() {
        let dir = std::env::temp_dir().join(pnp_core::util::uid("pnp-klang-", 8));
        let f = Files::new(dir.clone());
        let wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        let id = id_of(&wav);
        assert!(is_sound(&id) && !f.has(&id));
        assert!(!f.write("snd-../../x", &wav) && !f.write(&id_of(b"MZ"), b"MZ"));
        assert!(!f.write(&format!("snd-{}", "0".repeat(32)), &wav));
        assert!(f.write(&id, &wav));
        assert_eq!(f.read(&id), Some(wav));
        assert!(Files::default().read(&id).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
