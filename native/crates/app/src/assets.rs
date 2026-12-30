//! Eigene Bilder (`up:<kennung>`): auf der Platte, im Speicher und unterwegs zwischen Tisch und Mitspielern.
//! Die Kennung ist der Prüfwert des Inhalts; fremde Bilder werden vor dem Speichern streng geprüft.
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Größte Kante eines übertragenen Bildes.
pub const MAX_EDGE: u32 = 768;
/// Größte Datei (passt durch den Upload der Mitspieler).
pub const MAX_BYTES: usize = 1400 * 1024;

pub fn id_of(data: &[u8]) -> String {
    Sha256::digest(data).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Ist das ein PNG in erlaubter Größe mit genau diesem Prüfwert?
pub fn acceptable(id: &str, data: &[u8]) -> bool {
    data.len() <= MAX_BYTES && valid_id(id) && data.starts_with(b"\x89PNG\r\n\x1a\n") && id_of(data) == id && crate::imaging::decode_small(data).is_some()
}

#[derive(Default)]
struct Inner {
    data: HashMap<String, Arc<Vec<u8>>>,
    /// gesucht, noch nicht beim Host erbeten
    wanted: Vec<String>,
    /// erbeten: nicht vor dieser Zeit noch einmal
    asked: HashMap<String, Instant>,
    /// gibt es auf der Platte nicht
    absent: HashSet<String>,
    /// hier neu entstanden und noch nicht beim Tisch
    fresh: HashSet<String>,
    dir: Option<PathBuf>,
}

/// Gemeinsamer Bildspeicher; Klone zeigen auf denselben.
#[derive(Clone, Default)]
pub struct Assets(Arc<Mutex<Inner>>);

impl Assets {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_dir(&self, dir: PathBuf) {
        let mut i = self.lock();
        i.dir = Some(dir);
        i.absent.clear();
    }

    /// Nimmt ein selbst erzeugtes PNG auf und gibt die `art`-Angabe zurück.
    pub fn add(&self, png: Vec<u8>) -> Result<String, String> {
        let id = id_of(&png);
        if !self.insert(&id, png) {
            return Err("Das Bild ist zu groß oder beschädigt.".into());
        }
        self.lock().fresh.insert(id.clone());
        Ok(format!("up:{id}"))
    }

    /// Inhalt eines Bildes, das der Tisch noch nicht kennt.
    pub fn fresh_data(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let i = self.lock();
        i.fresh.contains(id).then(|| i.data.get(id).cloned()).flatten()
    }

    /// Der Tisch hat das Bild.
    pub fn sent(&self, id: &str) {
        self.lock().fresh.remove(id);
    }

    /// Prüft und speichert; false = abgelehnt.
    pub fn insert(&self, id: &str, data: Vec<u8>) -> bool {
        if !acceptable(id, &data) {
            return false;
        }
        let dir = self.lock().dir.clone();
        if let Some(dir) = dir {
            let path = dir.join(format!("{id}.png"));
            if !path.exists() {
                // ohne Platte bleibt das Bild wenigstens im Speicher
                let tmp = dir.join(format!("{id}.tmp"));
                let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&tmp, &data)).and_then(|_| std::fs::rename(&tmp, &path));
            }
        }
        let mut i = self.lock();
        i.absent.remove(id);
        i.asked.remove(id);
        i.data.insert(id.to_string(), Arc::new(data));
        true
    }

    /// Bilddaten zu einer Kennung; unbekannte werden zum Nachfragen vorgemerkt.
    pub fn get(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let (dir, known_absent) = {
            let i = self.lock();
            if let Some(d) = i.data.get(id) {
                return Some(d.clone());
            }
            (i.dir.clone(), i.absent.contains(id))
        };
        if !valid_id(id) {
            return None;
        }
        if !known_absent {
            if let Some(data) = dir.and_then(|d| std::fs::read(d.join(format!("{id}.png"))).ok()).filter(|d| acceptable(id, d)) {
                let data = Arc::new(data);
                self.lock().data.insert(id.to_string(), data.clone());
                return Some(data);
            }
        }
        let mut i = self.lock();
        i.absent.insert(id.to_string());
        if i.wanted.len() < 200 && !i.wanted.iter().any(|w| w == id) && i.asked.get(id).is_none_or(|t| *t <= Instant::now()) {
            i.wanted.push(id.to_string());
        }
        None
    }

    /// Was beim Host erbeten werden soll; dieselbe Kennung frühestens nach 20 s wieder.
    pub fn take_wanted(&self) -> Vec<String> {
        let mut i = self.lock();
        let list = std::mem::take(&mut i.wanted);
        let later = Instant::now() + Duration::from_secs(20);
        for id in &list {
            i.asked.insert(id.clone(), later);
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speichern_pruefen_nachfragen() {
        let png = crate::imaging::png(&image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 30, 30, 255]))).unwrap();
        let id = id_of(&png);
        let dir = std::env::temp_dir().join(pnp_core::util::uid("pnp-bild-", 8));
        let a = Assets::default();
        a.set_dir(dir.clone());
        assert!(a.get(&id).is_none());
        assert_eq!(a.take_wanted(), std::slice::from_ref(&id));
        assert!(a.get(&id).is_none());
        assert!(a.take_wanted().is_empty(), "nicht sofort noch einmal fragen");
        assert!(!a.insert(&id, b"\x89PNG\r\n\x1a\nkaputt".to_vec()));
        assert!(!a.insert("../../etc/passwd", png.clone()));
        assert!(!a.insert(&"0".repeat(32), png.clone()));
        assert_eq!(a.add(png.clone()).unwrap(), format!("up:{id}"));
        assert!(pnp_core::util::is_art(&format!("up:{id}")));
        let b = Assets::default();
        b.set_dir(dir.clone());
        assert_eq!(b.get(&id).as_deref(), Some(&png));
        let _ = std::fs::remove_dir_all(dir);
    }
}
