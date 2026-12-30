//! Modelle herunterladen: fortsetzbar, abbrechbar, mit Prüfung von Größe und SHA-256.

use crate::catalog::{Entry, Source};
use crate::hardware;
use reqwest::{header, Client, StatusCode};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::watch;

const STALL: Duration = Duration::from_secs(30);
const MAX_FAILURES: u32 = 8;

pub struct Job {
    pub sources: Vec<Source>,
    pub size: u64,
    pub sha256: String,
    pub target: PathBuf,
    /// Archiv nach dem Herunterladen in diesen Ordner entpacken und löschen
    pub unpack: Option<PathBuf>,
    /// Wartezeit nach dem ersten Fehler; verdoppelt sich
    pub backoff: Duration,
}

impl Job {
    pub fn new(entry: Entry, dir: &Path) -> Self {
        let (target, installed) = (entry.download_path(dir), entry.installed_path(dir));
        Job {
            sources: entry.sources(),
            size: entry.size(),
            sha256: entry.sha256().into(),
            unpack: (target != installed).then_some(installed),
            target,
            backoff: Duration::from_secs(1),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    Failed(String),
}

fn failed(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Failed(format!("{what}: {e}"))
}

pub fn part_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

pub fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Zuletzt gemessenes Tempo, geglättet
struct Speed {
    since: Instant,
    bytes: u64,
    value: f64,
}

impl Speed {
    fn add(&mut self, n: u64) -> bool {
        self.bytes += n;
        let dt = self.since.elapsed().as_secs_f64();
        if dt < 0.5 {
            return false;
        }
        let now = self.bytes as f64 / dt;
        self.value = if self.value == 0.0 { now } else { self.value * 0.7 + now * 0.3 };
        self.bytes = 0;
        self.since = Instant::now();
        true
    }
}

struct Transfer<'a> {
    job: &'a Job,
    file: File,
    hash: Sha256,
    done: u64,
    speed: Speed,
}

/// Wartet auf den Abbruch. Ist der Sender weg, gilt das ebenfalls als Abbruch.
async fn cancelled(cancel: &mut watch::Receiver<bool>) {
    let _ = cancel.wait_for(|c| *c).await;
}

/// Lädt die Datei; `progress(done, speed)` wird etwa zweimal pro Sekunde aufgerufen.
pub async fn run(
    job: Job,
    mut cancel: watch::Receiver<bool>,
    progress: impl Fn(u64, f64) + Send + Sync,
) -> Result<(), Error> {
    let part = part_path(&job.target);
    if let Some(dir) = job.target.parent() {
        fs::create_dir_all(dir).map_err(|e| failed("Modellordner lässt sich nicht anlegen", e))?;
        let missing = job.size.saturating_sub(file_size(&part));
        if hardware::disk_free(dir).is_some_and(|free| free < missing + (1 << 29)) {
            return Err(Error::Failed("Auf dem Laufwerk ist nicht genug Platz für dieses Modell.".into()));
        }
    }
    if file_size(&part) > job.size {
        fs::remove_file(&part).map_err(|e| failed("Alte Teildatei lässt sich nicht löschen", e))?;
    }

    // Was schon da ist, fließt zuerst in die Prüfsumme ein
    let (path, stop) = (part.clone(), cancel.clone());
    let (file, hash, done) = tokio::task::spawn_blocking(move || open_part(&path, &stop))
        .await
        .map_err(|e| failed("Interner Fehler", e))?
        .map_err(|e| failed("Teildatei lässt sich nicht öffnen", e))?;
    if *cancel.borrow() {
        return Err(Error::Cancelled);
    }
    let speed = Speed { since: Instant::now(), bytes: 0, value: 0.0 };
    let mut t = Transfer { job: &job, file, hash, done, speed };
    progress(t.done, 0.0);

    let client = Client::builder()
        .user_agent("pen-and-paper-maker")
        .connect_timeout(STALL)
        .build()
        .map_err(|e| failed("Netzwerk nicht verfügbar", e))?;

    let mut failures = 0;
    while t.done < job.size {
        let before = t.done;
        let source = &job.sources[failures as usize % job.sources.len()];
        let result = tokio::select! {
            biased;
            () = cancelled(&mut cancel) => return Err(Error::Cancelled),
            r = t.fetch(&client, source, &progress) => r,
        };
        if let Err(e) = result {
            if matches!(e, Attempt::Disk(_)) {
                return Err(Error::Failed(e.to_string()));
            }
            // Ging es voran, war es nur ein Aussetzer – dann zählt neu.
            failures = if t.done > before + (1 << 20) { 1 } else { failures + 1 };
            if failures >= MAX_FAILURES {
                return Err(Error::Failed(e.to_string()));
            }
            tokio::select! {
                () = cancelled(&mut cancel) => return Err(Error::Cancelled),
                () = tokio::time::sleep(job.backoff * (1 << (failures - 1).min(4))) => {}
            }
        }
    }

    let Transfer { file, hash, .. } = t;
    file.sync_all().map_err(|e| failed("Schreiben fehlgeschlagen", e))?;
    drop(file);
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != job.sha256 {
        let _ = fs::remove_file(&part);
        return Err(Error::Failed(
            "Die Datei ist beschädigt angekommen (Prüfsumme falsch). Bitte noch einmal laden.".into(),
        ));
    }
    let Some(folder) = job.unpack else {
        return fs::rename(&part, &job.target).map_err(|e| failed("Datei lässt sich nicht umbenennen", e));
    };
    tokio::task::spawn_blocking(move || unpack(&part, &folder))
        .await
        .map_err(|e| failed("Interner Fehler", e))?
        .map_err(|e| failed("Entpacken fehlgeschlagen", e))
}

/// Entpackt die Modelldateien flach nach `folder` und löscht das Archiv. Unterordner (Beispielaufnahmen) bleiben weg;
/// da nur der reine Dateiname zählt, kann kein Archiv aus dem Ordner ausbrechen.
fn unpack(archive: &Path, folder: &Path) -> io::Result<()> {
    let mut temp = folder.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    if temp.exists() {
        fs::remove_dir_all(&temp)?;
    }
    fs::create_dir_all(&temp)?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(io::BufReader::new(File::open(archive)?)));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let depth = path.components().filter(|c| matches!(c, Component::Normal(_))).count();
        if let (true, 2, Some(name)) = (entry.header().entry_type().is_file(), depth, path.file_name()) {
            io::copy(&mut entry, &mut File::create(temp.join(name))?)?;
        }
    }
    fs::rename(&temp, folder)?;
    fs::remove_file(archive)
}

fn open_part(path: &Path, cancel: &watch::Receiver<bool>) -> io::Result<(File, Sha256, u64)> {
    let mut hash = Sha256::new();
    let mut done = 0;
    if let Ok(mut f) = File::open(path) {
        let mut buf = vec![0; 1 << 20];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 || *cancel.borrow() {
                break;
            }
            hash.update(&buf[..n]);
            done += n as u64;
        }
    }
    // Nicht im Anhänge-Modus: Windows verweigert dort sync_all und set_len mit „Zugriff verweigert“ (Fehler 5).
    let mut file = OpenOptions::new().create(true).write(true).truncate(false).open(path)?;
    file.seek(SeekFrom::Start(done))?;
    Ok((file, hash, done))
}

enum Attempt {
    Net(String),
    Disk(io::Error),
}

impl std::fmt::Display for Attempt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Attempt::Net(e) => write!(f, "Download fehlgeschlagen: {e}"),
            Attempt::Disk(e) => write!(f, "Schreiben fehlgeschlagen: {e}"),
        }
    }
}

impl From<reqwest::Error> for Attempt {
    fn from(e: reqwest::Error) -> Self {
        // Ohne URL: Die weitergeleiteten Adressen enthalten Signaturen
        let e = e.without_url();
        let mut text = e.to_string();
        let mut source = std::error::Error::source(&e);
        while let Some(s) = source {
            text = format!("{text}: {s}");
            source = s.source();
        }
        Attempt::Net(text)
    }
}

fn stalled<E>(_: E) -> Attempt {
    Attempt::Net("Der Server antwortet nicht.".into())
}

impl Transfer<'_> {
    async fn fetch(
        &mut self,
        client: &Client,
        source: &Source,
        progress: &(impl Fn(u64, f64) + Send + Sync),
    ) -> Result<(), Attempt> {
        let mut request = match source {
            Source::Plain { url } => client.get(url),
            Source::Docker { repo, url } => {
                let token = tokio::time::timeout(STALL, docker_token(client, repo)).await.map_err(stalled)??;
                client.get(url).bearer_auth(token)
            }
        };
        if self.done > 0 {
            request = request.header(header::RANGE, format!("bytes={}-", self.done));
        }
        let mut response = tokio::time::timeout(STALL, request.send()).await.map_err(stalled)??;
        match response.status() {
            StatusCode::PARTIAL_CONTENT if starts_at(&response, self.done) => {}
            // Der Server kann nicht fortsetzen: von vorn
            StatusCode::OK => {
                self.file.set_len(0).map_err(Attempt::Disk)?;
                self.file.rewind().map_err(Attempt::Disk)?;
                self.hash = Sha256::new();
                self.done = 0;
            }
            s => return Err(Attempt::Net(format!("Server meldet {s}"))),
        }
        while let Some(chunk) = tokio::time::timeout(STALL, response.chunk()).await.map_err(stalled)?? {
            if self.done + chunk.len() as u64 > self.job.size {
                return Err(Attempt::Net("Die Datei ist größer als erwartet.".into()));
            }
            self.file.write_all(&chunk).map_err(Attempt::Disk)?;
            self.hash.update(&chunk);
            self.done += chunk.len() as u64;
            if self.speed.add(chunk.len() as u64) {
                progress(self.done, self.speed.value);
            }
        }
        if self.done < self.job.size {
            return Err(Attempt::Net("Verbindung abgebrochen.".into()));
        }
        Ok(())
    }
}

fn starts_at(response: &reqwest::Response, offset: u64) -> bool {
    response
        .headers()
        .get(header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with(&format!("bytes {offset}-")))
}

async fn docker_token(client: &Client, repo: &str) -> Result<String, Attempt> {
    #[derive(serde::Deserialize)]
    struct Token {
        token: String,
    }
    let url = format!("https://auth.docker.io/token?service=registry.docker.io&scope=repository:{repo}:pull");
    let token: Token = client.get(url).send().await?.error_for_status()?.json().await?;
    Ok(token.token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Winziger HTTP-Server. Die erste Antwort bricht nach `cut` Bytes ab. Gibt die Range-Kopfzeilen zurück.
    fn serve(data: Vec<u8>, cut: usize, ranges: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.gguf", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (i, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                let mut range = String::new();
                for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                    let line = line.unwrap().to_lowercase();
                    if let Some(r) = line.strip_prefix("range: bytes=") {
                        range = r.to_string();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let from: usize = if ranges { range.trim_end_matches('-').parse().unwrap_or(0) } else { 0 };
                log.lock().unwrap().push(range);
                let status = if from > 0 {
                    format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", data.len() - 1, data.len())
                } else {
                    "200 OK".into()
                };
                let body = &data[from..];
                let n = if i == 0 { cut.min(body.len()) } else { body.len() };
                let _ =
                    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body[..n]);
            }
        });
        (url, seen)
    }

    fn sha(data: &[u8]) -> String {
        Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }
    fn job(name: &str, url: String, data: &[u8]) -> Job {
        let dir = std::env::temp_dir().join(format!("pnpm-dl-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Job {
            sources: vec![Source::Plain { url }],
            size: data.len() as u64,
            sha256: sha(data),
            target: dir.join("m.gguf"),
            unpack: None,
            backoff: Duration::from_millis(5),
        }
    }
    fn data() -> Vec<u8> {
        (0..300_000u32).flat_map(|i| i.to_le_bytes()).collect()
    }

    #[tokio::test]
    async fn resumes_after_a_broken_connection() {
        for ranges in [true, false] {
            let data = data();
            let (url, seen) = serve(data.clone(), 400_000, ranges);
            let job = job(&format!("resume-{ranges}"), url, &data);
            let target = job.target.clone();
            let (_tx, rx) = watch::channel(false);
            assert_eq!(run(job, rx, |_, _| {}).await, Ok(()));
            assert_eq!(fs::read(&target).unwrap(), data);
            assert!(!part_path(&target).exists());
            let seen = seen.lock().unwrap();
            assert_eq!(seen[0], "");
            assert!(seen[1].ends_with('-') && seen[1] != "0-", "{seen:?}");
        }
    }

    #[tokio::test]
    async fn continues_an_existing_part_file() {
        let data = data();
        let (url, seen) = serve(data.clone(), usize::MAX, true);
        let job = job("part", url, &data);
        let target = job.target.clone();
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(part_path(&target), &data[..1000]).unwrap();
        let (_tx, rx) = watch::channel(false);
        assert_eq!(run(job, rx, |_, _| {}).await, Ok(()));
        assert_eq!(fs::read(&target).unwrap(), data);
        assert_eq!(*seen.lock().unwrap(), ["1000-"]);
    }

    #[tokio::test]
    async fn rejects_wrong_content() {
        let mut bad = data();
        let (url, _) = serve(bad.clone(), usize::MAX, true);
        bad[5] ^= 1;
        let job = job("hash", url, &bad);
        let target = job.target.clone();
        let (_tx, rx) = watch::channel(false);
        assert!(matches!(run(job, rx, |_, _| {}).await, Err(Error::Failed(_))));
        assert!(!target.exists() && !part_path(&target).exists());
    }

    #[tokio::test]
    async fn can_be_cancelled() {
        let data = data();
        // Server nimmt an, antwortet aber nie
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let job = job("cancel", format!("http://{}/", listener.local_addr().unwrap()), &data);
        let (tx, rx) = watch::channel(false);
        let task = tokio::spawn(run(job, rx, |_, _| {}));
        tokio::time::sleep(Duration::from_millis(100)).await;
        tx.send(true).unwrap();
        assert_eq!(task.await.unwrap(), Err(Error::Cancelled));
    }

    #[tokio::test]
    async fn unpacks_archives() {
        let mut tar = tar::Builder::new(bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast()));
        for (name, text) in [("m/a.onnx", "modell"), ("m/test_wavs/de.wav", "ton"), ("LICENSE", "x")] {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o600);
            tar.append_data(&mut header, name, text.as_bytes()).unwrap();
        }
        let data = tar.into_inner().unwrap().finish().unwrap();
        let (url, _) = serve(data.clone(), usize::MAX, true);
        let mut job = job("unpack", url, &data);
        let folder = job.target.with_file_name("stt");
        job.unpack = Some(folder.clone());
        let part = part_path(&job.target);
        let (_tx, rx) = watch::channel(false);
        assert_eq!(run(job, rx, |_, _| {}).await, Ok(()));
        let names: Vec<_> = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["a.onnx"]);
        assert!(!part.exists());
    }

    /// Fragt von jedem Eintrag die letzten Bytes ab: `cargo test real_sources -- --ignored`
    #[tokio::test]
    #[ignore = "braucht Internet"]
    async fn real_sources_serve_ranges() {
        use crate::catalog::{MODELS, SPEECH};
        let client = Client::new();
        for entry in MODELS.iter().map(Entry::Llm).chain(SPEECH.iter().map(Entry::Speech)) {
            let request = match &entry.sources()[0] {
                Source::Docker { repo, url } => {
                    client.get(url).bearer_auth(docker_token(&client, repo).await.unwrap_or_else(|e| panic!("{e}")))
                }
                Source::Plain { url } => client.get(url),
            };
            let from = entry.size() - 1000;
            let r = request.header(header::RANGE, format!("bytes={from}-")).send().await.unwrap();
            assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT, "{}", entry.id());
            assert!(starts_at(&r, from));
            assert_eq!(r.bytes().await.unwrap().len(), 1000);
        }
    }
}
