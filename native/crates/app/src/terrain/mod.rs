//! Geländekacheln im Hintergrund malen.
mod canvas;
mod paint;
mod tiles;

use pnp_core::data::terrain;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

pub type Rows = Arc<Vec<Vec<char>>>;

pub fn rows_of(rows: &[String]) -> Rows {
    Arc::new(rows.iter().map(|r| r.chars().collect()).collect())
}

pub struct Job {
    pub key: u64,
    pub rows: Rows,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub res: u32,
}

/// Auftrag für eine kleine Vorschau eines Geländes (Malpalette).
pub fn swatch_job(key: u64, ch: char, res: u32) -> Job {
    let connects = matches!(ch, '#' | 'B' | 'T' | 'X' | 'F' | 'D' | 'O' | 'Q');
    let is_wall = matches!(ch, '#' | 'B' | 'T' | 'X' | 'F');
    let tex_wall = terrain().get(&ch).is_some_and(|t| t.tex == "wall");
    let floor = if tex_wall || connects { 'c' } else { ch };
    let mid = if connects && !is_wall { vec!['#', ch, '#'] } else { vec![ch; 3] };
    let rows = Arc::new(vec![vec![floor; 3], mid, vec![floor; 3]]);
    Job { key, rows, x: 1, y: 1, w: 1, h: 1, res }
}

pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<(u64, egui::ColorImage)>,
}

impl Worker {
    pub fn new(ctx: egui::Context) -> Worker {
        let (tx, jobs) = channel::<Job>();
        let (done, rx) = channel();
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 4));
        let jobs = Arc::new(std::sync::Mutex::new(jobs));
        for _ in 0..threads {
            let (jobs, done, ctx) = (jobs.clone(), done.clone(), ctx.clone());
            std::thread::spawn(move || {
                let mut painter = paint::Painter::default();
                loop {
                    let job = match jobs.lock() {
                        Ok(rx) => rx.recv(),
                        Err(_) => return,
                    };
                    let Ok(j) = job else { return };
                    let pm = painter.paint(&j.rows, j.x, j.y, j.w, j.h, j.res);
                    let img = egui::ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data());
                    if done.send((j.key, img)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Worker { tx, rx }
    }

    pub fn request(&self, job: Job) {
        let _ = self.tx.send(job);
    }

    pub fn poll(&self) -> impl Iterator<Item = (u64, egui::ColorImage)> + '_ {
        self.rx.try_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alle_gelaende_lassen_sich_malen() {
        let mut p = paint::Painter::default();
        for &ch in terrain().keys() {
            let j = swatch_job(0, ch, 24);
            let pm = p.paint(&j.rows, j.x, j.y, j.w, j.h, j.res);
            assert_eq!((pm.width(), pm.height()), (24, 24));
            assert_eq!(pm.data()[3] == 0, ch == '.', "{ch}");
        }
    }

    #[test]
    fn leere_zellen_bleiben_durchsichtig_und_kacheln_nahtlos() {
        let mut p = paint::Painter::default();
        let rows = rows_of(&["..gg".to_string(), "..g#".to_string(), "wwDg".to_string()]);
        let pm = p.paint(&rows, 0, 0, 4, 3, 32);
        assert_eq!(pm.pixel(5, 5).map(|c| c.alpha()), Some(0));
        assert_eq!(pm.pixel(80, 16).map(|c| c.alpha()), Some(255));
        // Ausschnitt stimmt mit dem Ganzen überein (keine sichtbaren Kachelnähte)
        let part = p.paint(&rows, 2, 0, 2, 3, 32);
        let (a, b) = (pm.pixel(70, 40).unwrap(), part.pixel(6, 40).unwrap());
        assert!(u8::abs_diff(a.red(), b.red()) <= 2 && u8::abs_diff(a.green(), b.green()) <= 2);
    }

    #[test]
    fn gleiche_kachel_bei_gleichem_gelaende() {
        assert_eq!(tiles::tile('g', 16).data(), tiles::tile('g', 16).data());
    }
}
