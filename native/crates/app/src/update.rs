//! Automatisches Update aus den GitHub-Releases des Projekts, ohne Anmeldung.
//! Der Bau-Lauf bettet die Build-Nummer ein (`PNP_BUILD`) und veröffentlicht `build-<n>` mit exe und Prüfsumme.
//! Ohne Build-Nummer (Entwicklerbuild) wird nie aktualisiert; bei jedem Fehler bleibt die alte exe stehen.
use pnp_net::Wake;
use reqwest::{redirect, Client, Response, StatusCode, Url};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

const LATEST: &str = "https://api.github.com/repos/FinnH2008/pen-and-paper-maker/releases/latest";
const DOWNLOADS: &str = "https://github.com/FinnH2008/pen-and-paper-maker/releases/download/";
const EXE: &str = "PenAndPaper.exe";
const MAX_EXE: u64 = 600 * 1024 * 1024;
const MAX_INFO: u64 = 1024 * 1024;
const OFFLINE: &str = "Keine Verbindung zu GitHub. Bitte prüfe das Internet.";

/// Build-Nummer dieses Programms; 0 = Entwicklerbuild.
pub fn build() -> u64 {
    option_env!("PNP_BUILD").and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

pub fn name(build: u64) -> String {
    if build == 0 {
        "Entwicklerbuild".into()
    } else {
        format!("Build {build}")
    }
}

pub fn version() -> String {
    format!("Version {} · {}", env!("CARGO_PKG_VERSION"), name(build()))
}

/// Nur die veröffentlichte Windows-exe ersetzt sich selbst.
pub fn possible() -> bool {
    cfg!(windows) && build() > 0 && !cfg!(test)
}

/// Build-Nummer aus dem Release-Namen, falls sie neuer ist.
fn newer(tag: &str, current: u64) -> Option<u64> {
    let n: u64 = tag.strip_prefix("build-")?.parse().ok()?;
    (current > 0 && n > current).then_some(n)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub build: u64,
    exe: String,
    sum: String,
    size: u64,
}

/// Antwort von `releases/latest` prüfen; `Ok(None)` = nichts Neueres.
fn release(json: &Value, current: u64) -> Result<Option<Release>, String> {
    if json["draft"] == true || json["prerelease"] == true {
        return Ok(None);
    }
    let Some(build) = json["tag_name"].as_str().and_then(|t| newer(t, current)) else { return Ok(None) };
    let asset = |name: &str| {
        let a = json["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
        let url = a["browser_download_url"].as_str().filter(|u| from_project(u))?;
        Some((url.to_string(), a["size"].as_u64().unwrap_or(0)))
    };
    match (asset(EXE), asset(&format!("{EXE}.sha256"))) {
        (Some((exe, size)), Some((sum, _))) if size > 0 && size <= MAX_EXE => Ok(Some(Release { build, exe, sum, size })),
        _ => Err("Die neue Version ist unvollständig veröffentlicht. Versuch es später noch einmal.".into()),
    }
}

fn from_project(url: &str) -> bool {
    url.get(..DOWNLOADS.len()).is_some_and(|p| p.eq_ignore_ascii_case(DOWNLOADS))
}

/// Nur https und nur GitHub, auch nach Weiterleitungen.
fn allowed(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && (host == "github.com" || host == "api.github.com" || host.ends_with(".githubusercontent.com"))
}

fn parse_sum(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?;
    (first.len() == 64 && first.bytes().all(|b| b.is_ascii_hexdigit())).then(|| first.to_ascii_lowercase())
}

fn write_error(path: &Path, e: &std::io::Error) -> String {
    let dir = path.parent().unwrap_or(path).display();
    format!("Im Ordner der App ({dir}) kann nicht geschrieben werden: {e}. Verschiebe PenAndPaper.exe z. B. nach „Dokumente“ oder lade die neue Version von Hand.")
}

/// Die neue exe, während sie ankommt.
struct Download {
    path: PathBuf,
    file: fs::File,
    hash: Sha256,
    done: u64,
    size: u64,
}

impl Download {
    fn create(path: PathBuf, size: u64) -> Result<Download, String> {
        let file = fs::File::create(&path).map_err(|e| write_error(&path, &e))?;
        Ok(Download { path, file, hash: Sha256::new(), done: 0, size })
    }

    fn push(&mut self, chunk: &[u8]) -> Result<u64, String> {
        self.done += chunk.len() as u64;
        if self.done > self.size {
            return Err("Die geladene Datei ist größer als angekündigt.".into());
        }
        self.file.write_all(chunk).map_err(|e| write_error(&self.path, &e))?;
        self.hash.update(chunk);
        Ok(self.done)
    }

    fn finish(self, sum: &str) -> Result<(), String> {
        if self.done != self.size {
            return Err("Der Download wurde abgebrochen.".into());
        }
        let got: String = self.hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != sum {
            return Err("Die Prüfsumme stimmt nicht; die geladene Datei wurde verworfen.".into());
        }
        self.file.sync_all().map_err(|e| write_error(&self.path, &e))
    }
}

fn client() -> Result<Client, String> {
    let policy = redirect::Policy::custom(|a| if a.previous().len() < 6 && allowed(a.url()) { a.follow() } else { a.error("unerlaubte Weiterleitung") });
    Client::builder()
        .https_only(true)
        .user_agent("PenAndPaper")
        .redirect(policy)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Die sichere Verbindung lässt sich nicht aufbauen: {e}"))
}

async fn get(client: &Client, url: &str) -> Result<Response, String> {
    let url = Url::parse(url).ok().filter(allowed).ok_or("Unerlaubte Adresse.")?;
    client.get(url).send().await.map_err(|_| OFFLINE.to_string())
}

fn status_ok(r: Response) -> Result<Response, String> {
    match r.status() {
        s if s.is_success() => Ok(r),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => Err("GitHub bremst gerade (zu viele Anfragen). Versuch es später noch einmal.".into()),
        s => Err(format!("GitHub antwortet mit Fehler {}.", s.as_u16())),
    }
}

/// Kleine Antwort vollständig lesen, mit Obergrenze.
async fn small(mut r: Response, limit: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| OFFLINE.to_string())? {
        if (out.len() + chunk.len()) as u64 > limit {
            return Err("Die Antwort von GitHub ist unerwartet groß.".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

async fn latest(current: u64) -> Result<State, String> {
    let r = get(&client()?, LATEST).await?;
    // noch kein Release oder Projekt privat: kein Fehler
    if r.status() == StatusCode::NOT_FOUND {
        return Ok(State::Nothing);
    }
    let text = small(status_ok(r)?, MAX_INFO).await?;
    let json: Value = serde_json::from_slice(&text).map_err(|_| "GitHub hat unlesbar geantwortet.".to_string())?;
    Ok(release(&json, current)?.map_or(State::Current, State::Available))
}

async fn load(release: &Release, path: &Path, mut progress: impl FnMut(u64) -> bool) -> Result<(), String> {
    let client = client()?;
    let text = small(status_ok(get(&client, &release.sum).await?)?, 1024).await?;
    let sum = parse_sum(&String::from_utf8_lossy(&text)).ok_or("Die Prüfsumme der neuen Version ist unlesbar.")?;
    let mut r = status_ok(get(&client, &release.exe).await?)?;
    let mut file = Download::create(path.to_path_buf(), release.size)?;
    while let Some(chunk) = r.chunk().await.map_err(|_| "Der Download wurde unterbrochen.".to_string())? {
        if !progress(file.push(&chunk)?) {
            return Err("Abgebrochen.".into());
        }
    }
    file.finish(&sum)
}

/// `PenAndPaper.exe` → `PenAndPaper.exe.<suffix>`
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    exe.with_file_name(name)
}

/// Neue exe an die Stelle der alten setzen. Eine laufende exe darf man umbenennen, aber nicht überschreiben.
fn swap(exe: &Path, new: &Path) -> Result<PathBuf, String> {
    let old = sibling(exe, &format!("alt-{}", std::process::id()));
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(|e| write_error(exe, &e))?;
    if let Err(e) = fs::rename(new, exe) {
        let _ = fs::rename(&old, exe);
        return Err(write_error(exe, &e));
    }
    Ok(old)
}

fn undo(exe: &Path, old: &Path) {
    let broken = sibling(exe, &format!("neu-{}-kaputt", std::process::id()));
    if fs::rename(exe, &broken).is_ok() {
        let _ = fs::rename(old, exe);
        let _ = fs::remove_file(broken);
    }
}

/// Austauschen und neu starten. Bei `Ok` muss sich dieses Programm sofort beenden.
pub fn install(new: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Die App findet ihre eigene Datei nicht: {e}"))?;
    let old = swap(&exe, new)?;
    let failed = |why: String| {
        undo(&exe, &old);
        Err(format!("Die neue Version startet nicht ({why}); die bisherige bleibt."))
    };
    let mut child = match std::process::Command::new(&exe).args(std::env::args_os().skip(1)).spawn() {
        Ok(c) => c,
        Err(e) => return failed(e.to_string()),
    };
    // stürzt sie sofort ab (z. B. blockiert vom Virenschutz), kommt die alte zurück
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(Some(status)) = child.try_wait() {
            if !status.success() {
                return failed(status.to_string());
            }
            break;
        }
    }
    Ok(())
}

/// Reste früherer Updates neben der exe löschen.
fn clean_up(exe: &Path) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name().and_then(|n| n.to_str())) else { return };
    let (old, new) = (format!("{name}.alt-"), format!("{name}.neu-"));
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = e.file_name();
        let Some(file) = file.to_str() else { continue };
        // eine frische neue Datei kann einer zweiten, gerade ladenden App gehören
        let stale = || e.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > Duration::from_secs(3600)));
        if file.starts_with(&old) || (file.starts_with(&new) && stale()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Beim Start im Hintergrund aufräumen; die Vorgängerin beendet sich erst noch.
pub fn clean_up_later() {
    let Some(exe) = possible().then(|| std::env::current_exe().ok()).flatten() else { return };
    std::thread::spawn(move || {
        for wait in [5, 30] {
            std::thread::sleep(Duration::from_secs(wait));
            clean_up(&exe);
        }
    });
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    /// nichts veröffentlicht (oder nicht öffentlich)
    Nothing,
    Current,
    Available(Release),
    Loading { release: Release, done: u64 },
    Ready { build: u64, file: PathBuf },
    Failed(String),
}

#[derive(Default)]
struct Shared {
    /// Nummer des laufenden Auftrags (ältere dürfen nichts mehr melden) und Stand
    now: Mutex<(u64, State)>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, (u64, State)> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, run: u64, state: State) -> bool {
        let mut now = self.lock();
        let current = now.0 == run;
        if current {
            now.1 = state;
        }
        current
    }
}

#[derive(Default)]
pub struct Updater {
    shared: Arc<Shared>,
    /// einspielen, sobald keine Runde läuft
    pub go: bool,
    reported: bool,
}

impl Updater {
    pub fn state(&self) -> State {
        self.shared.lock().1.clone()
    }

    /// Lädt gerade oder ist gleich dran; dann wartet alles andere.
    pub fn active(&self) -> bool {
        self.go && matches!(self.shared.lock().1, State::Loading { .. } | State::Ready { .. })
    }

    /// Jeden Fehler nur einmal melden.
    pub fn take_error(&mut self) -> Option<String> {
        match &self.shared.lock().1 {
            State::Failed(text) if !self.reported => {
                self.reported = true;
                Some(text.clone())
            }
            _ => None,
        }
    }

    fn start(&mut self, state: State, wake: Wake, work: impl FnOnce(&Shared, u64, &tokio::runtime::Runtime, &Wake) -> Result<State, String> + Send + 'static) {
        self.reported = false;
        let run = {
            let mut now = self.shared.lock();
            now.0 += 1;
            now.1 = state;
            now.0
        };
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
                .and_then(|rt| work(&shared, run, &rt, &wake));
            shared.set(run, result.unwrap_or_else(State::Failed));
            wake();
        });
    }

    pub fn check(&mut self, wake: Wake) {
        if !matches!(self.state(), State::Checking | State::Loading { .. }) {
            self.start(State::Checking, wake, |_, _, rt, _| rt.block_on(latest(build())));
        }
    }

    /// Die gefundene Version laden.
    pub fn download(&mut self, wake: Wake) {
        let State::Available(release) = self.state() else { return };
        self.start(State::Loading { release: release.clone(), done: 0 }, wake, move |shared, run, rt, wake| {
            let exe = std::env::current_exe().map_err(|e| format!("Die App findet ihre eigene Datei nicht: {e}"))?;
            let file = sibling(&exe, &format!("neu-{}-{run}", std::process::id()));
            let mut shown = 0;
            let result = rt.block_on(load(&release, &file, |done| {
                // nicht für jedes Paket neu zeichnen
                if done - shown >= 256 * 1024 {
                    shown = done;
                    let wanted = shared.set(run, State::Loading { release: release.clone(), done });
                    wake();
                    return wanted;
                }
                true
            }));
            if let Err(e) = result {
                let _ = fs::remove_file(&file);
                return Err(e);
            }
            Ok(State::Ready { build: release.build, file })
        });
    }

    /// Nicht jetzt: ein laufender Download wird verworfen.
    pub fn stop(&mut self) {
        self.go = false;
        let mut now = self.shared.lock();
        match &now.1 {
            State::Loading { release, .. } => {
                now.1 = State::Available(release.clone());
                now.0 += 1;
            }
            State::Ready { file, .. } => {
                let _ = fs::remove_file(file);
                now.1 = State::Idle;
            }
            _ => {}
        }
    }
}

/// Fortschritt in Prozent und als Text.
pub fn progress(release: &Release, done: u64) -> (f32, String) {
    let part = (done as f64 / release.size.max(1) as f64).min(1.0) as f32;
    (part, format!("{} von {} MB", done / 1_000_000, release.size / 1_000_000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(pnp_core::util::uid("pnp-update-", 8));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn versionsvergleich_und_release() {
        assert_eq!(newer("build-12", 11), Some(12));
        for (tag, current) in [("build-12", 12), ("build-9", 10), ("build-99", 0), ("v2", 1), ("build-x", 1)] {
            assert_eq!(newer(tag, current), None, "{tag}");
        }
        let asset = |name: &str| json!({ "name": name, "size": 5, "browser_download_url": format!("{DOWNLOADS}build-3/{name}") });
        let mut r = json!({ "tag_name": "build-3", "assets": [asset(EXE), asset("PenAndPaper.exe.sha256")] });
        assert_eq!(release(&r, 2).unwrap().unwrap().build, 3);
        assert_eq!(release(&r, 3).unwrap(), None);
        r["assets"][0]["browser_download_url"] = json!("https://example.org/PenAndPaper.exe");
        assert!(release(&r, 2).is_err());
    }

    #[test]
    fn nur_https_und_github() {
        let ok = |u: &str| allowed(&Url::parse(u).unwrap());
        assert!(ok(LATEST) && ok("https://release-assets.githubusercontent.com/x?sig=1"));
        for u in ["http://github.com/x", "https://github.com.evil.de/x", "https://evilgithubusercontent.com/x", "https://github.com:8443/x", "https://a@github.com/x"] {
            assert!(!ok(u), "{u}");
        }
    }

    #[test]
    fn pruefsumme() {
        // SHA-256 von "abc"
        let sum = parse_sum("BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  PenAndPaper.exe\n").unwrap();
        assert!(parse_sum("abc").is_none() && parse_sum("").is_none());
        let dir = temp();
        let try_with = |parts: &[&[u8]], sum: &str| {
            let mut d = Download::create(dir.join("x"), 3)?;
            for p in parts {
                d.push(p)?;
            }
            d.finish(sum)
        };
        assert_eq!(try_with(&[b"a", b"bc"], &sum), Ok(()));
        assert!(try_with(&[b"abd"], &sum).is_err(), "falscher Inhalt");
        assert!(try_with(&[b"ab"], &sum).is_err(), "zu kurz");
        assert!(try_with(&[b"abcd"], &sum).is_err(), "zu lang");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn austausch_und_aufraeumen() {
        let dir = temp();
        let exe = dir.join(EXE);
        fs::write(&exe, "alt").unwrap();
        // fehlt die neue Datei, bleibt die alte unversehrt
        assert!(swap(&exe, &dir.join("fehlt")).is_err());
        assert_eq!(fs::read_to_string(&exe).unwrap(), "alt");
        let new = sibling(&exe, "neu-1-1");
        fs::write(&new, "neu").unwrap();
        let old = swap(&exe, &new).unwrap();
        assert_eq!((fs::read_to_string(&exe).unwrap(), fs::read_to_string(&old).unwrap()), ("neu".into(), "alt".into()));
        undo(&exe, &old);
        assert_eq!(fs::read_to_string(&exe).unwrap(), "alt");
        fs::write(&old, "rest").unwrap();
        fs::write(&new, "lädt noch").unwrap();
        clean_up(&exe);
        assert!(exe.exists() && !old.exists() && new.exists());
        let _ = fs::remove_dir_all(dir);
    }
}
