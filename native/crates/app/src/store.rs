//! Speichern: Kampagnen als JSON und Einstellungen unter %APPDATA%\PenAndPaper.
use pnp_core::{migrate, Campaign};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HostPrefs {
    /// Netzschlüssel: gleiche Einladung nach Neustart
    pub key: String,
    pub password: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub name: String,
    pub color: String,
    /// daran erkennt die Spielleitung einen wieder
    pub secret: String,
    pub ticket: String,
    /// „Weniger Animationen“
    pub calm: bool,
    pub gfx: crate::settings::Gfx,
    pub sound: crate::settings::Sound,
    pub layout: crate::settings::Layout,
    pub guide: crate::settings::Guide,
    pub update: crate::settings::Update,
    /// Figuren: harmlose Vorschläge gleich ausführen
    pub npc_auto: bool,
    /// Figuren: vor der Antwort kurz nachdenken
    pub npc_think: bool,
    pub hosts: BTreeMap<String, HostPrefs>,
}

pub struct Summary {
    pub id: String,
    pub name: String,
    pub system: String,
    pub updated: i64,
}

pub struct Store {
    pub dir: PathBuf,
}

pub fn default_dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = var("APPDATA")
        .or_else(|| var("XDG_DATA_HOME"))
        .or_else(|| var("HOME").map(|h| h.join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("PenAndPaper")
}

pub fn key_hex(k: &[u8; 32]) -> String {
    k.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn key_bytes(s: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Erst daneben schreiben, dann umbenennen: nie eine halbe Datei.
fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Speichern fehlgeschlagen ({}): {e}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(err)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data).map_err(err)?;
    fs::rename(&tmp, path).map_err(err)
}

/// Kampagnendatei lesen: eigener Stand oder Export der Web-Version (`pnpm-campaign`).
pub fn read_campaign_file(path: &Path) -> Result<Campaign, String> {
    let meta = fs::metadata(path).map_err(|_| "Die Datei wurde nicht gefunden.".to_string())?;
    if meta.len() > MAX_FILE {
        return Err("Die Datei ist zu groß.".into());
    }
    let text = fs::read_to_string(path).map_err(|_| "Die Datei ist keine gültige Kampagnendatei.".to_string())?;
    let data: Value = serde_json::from_str(&text).map_err(|_| "Die Datei ist keine gültige Kampagnendatei.".to_string())?;
    if data["format"] == "pnpm-campaign" {
        let mut c = migrate(&data["campaign"])?;
        c.id = pnp_core::util::uid("k", 10);
        Ok(c)
    } else {
        migrate(&data)
    }
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        Store { dir }
    }

    fn campaigns(&self) -> PathBuf {
        self.dir.join("kampagnen")
    }

    fn file(&self, id: &str) -> Option<PathBuf> {
        pnp_core::util::valid_id(id).then(|| self.campaigns().join(format!("{id}.json")))
    }

    pub fn save(&self, c: &Campaign) -> Result<(), String> {
        let path = self.file(&c.id).ok_or("Ungültige Kennung der Kampagne.")?;
        let data = serde_json::to_vec(c).map_err(|e| e.to_string())?;
        write_atomic(&path, &data)
    }

    pub fn load(&self, id: &str) -> Result<Campaign, String> {
        let path = self.file(id).ok_or("Diese Kampagne wurde nicht gefunden.")?;
        let mut c = read_campaign_file(&path)?;
        c.id = id.to_string();
        Ok(c)
    }

    pub fn list(&self) -> Vec<Summary> {
        let mut out: Vec<Summary> = fs::read_dir(self.campaigns())
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let path = e.ok()?.path();
                if path.extension()? != "json" {
                    return None;
                }
                let id = path.file_stem()?.to_str()?.to_string();
                let v: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
                Some(Summary {
                    id,
                    name: v["name"].as_str().unwrap_or("Ohne Namen").to_string(),
                    system: v["system"]["name"].as_str().unwrap_or("Frei").to_string(),
                    updated: v["updated"].as_i64().unwrap_or(0),
                })
            })
            .collect();
        out.sort_by_key(|s| -s.updated);
        out
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let path = self.file(id).ok_or("Diese Kampagne wurde nicht gefunden.")?;
        fs::remove_file(path).map_err(|e| format!("Löschen fehlgeschlagen: {e}"))
    }

    /// Private Notizen: je Kampagne und Person eine Datei, nur auf diesem Rechner.
    fn notes_file(&self, campaign: &str, me: &str) -> Option<PathBuf> {
        (pnp_core::util::valid_id(campaign) && pnp_core::util::valid_id(me)).then(|| self.dir.join("notizen").join(format!("{campaign}-{me}.json")))
    }

    pub fn notes(&self, campaign: &str, me: &str) -> Vec<(String, String)> {
        self.notes_file(campaign, me).and_then(|p| fs::read(p).ok()).and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }

    pub fn save_notes(&self, campaign: &str, me: &str, pages: &[(String, String)]) -> Result<(), String> {
        let path = self.notes_file(campaign, me).ok_or("Notizen lassen sich noch nicht speichern.")?;
        write_atomic(&path, &serde_json::to_vec(pages).map_err(|e| e.to_string())?)
    }

    /// Kampagne im Format der Web-Version sichern (ohne Bilddateien).
    pub fn export(&self, c: &Campaign, path: &Path) -> Result<(), String> {
        let mut c = c.clone();
        c.vc.clear();
        for p in c.players.values_mut() {
            p.online = false;
        }
        let data = serde_json::to_vec(&json!({ "format": "pnpm-campaign", "version": 1, "campaign": c, "assets": [] })).map_err(|e| e.to_string())?;
        write_atomic(path, &data)
    }

    pub fn prefs(&self) -> Prefs {
        let mut p: Prefs = fs::read(self.dir.join("einstellungen.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        if p.secret.len() < 6 {
            p.secret = pnp_core::util::uid("g", 30);
        }
        if p.color.is_empty() {
            p.color = pnp_core::util::COLORS[(pnp_core::util::random() * 7.0) as usize].to_string();
        }
        p
    }

    pub fn save_prefs(&self, p: &Prefs) -> Result<(), String> {
        write_atomic(&self.dir.join("einstellungen.json"), &serde_json::to_vec_pretty(p).map_err(|e| e.to_string())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speichern_laden_export_loeschen() {
        let dir = std::env::temp_dir().join(pnp_core::util::uid("pnp-test-", 8));
        let s = Store::new(dir.clone());
        let c = pnp_core::data::demo_campaign();
        s.save(&c).unwrap();
        assert_eq!(s.list().len(), 1);
        assert_eq!(s.load(&c.id).unwrap().scenes.len(), c.scenes.len());
        let out = dir.join("x.pnpm.json");
        s.export(&c, &out).unwrap();
        assert_ne!(read_campaign_file(&out).unwrap().id, c.id);
        assert!(s.load("../../x").is_err());
        s.delete(&c.id).unwrap();
        assert!(s.list().is_empty());
        let mut p = s.prefs();
        p.gfx.fps = 60;
        p.layout.windows.insert("karte".into(), crate::settings::Win { open: true, geo: None });
        s.save_prefs(&p).unwrap();
        let back = s.prefs();
        assert_eq!((back.secret, back.gfx, back.layout), (p.secret, p.gfx, p.layout));
        let pages = vec![("Wirt".to_string(), "lügt".to_string())];
        s.save_notes("k1", "gm", &pages).unwrap();
        assert_eq!(s.notes("k1", "gm"), pages);
        assert!(s.notes("k1", "p2").is_empty() && s.save_notes("../x", "gm", &pages).is_err());
        let _ = fs::remove_dir_all(dir);
        assert_eq!(key_bytes(&key_hex(&[7; 32])), Some([7; 32]));
    }
}
