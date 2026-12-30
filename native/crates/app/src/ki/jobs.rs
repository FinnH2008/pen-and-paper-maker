//! Aufträge nach Dringlichkeit. Kommt etwas Dringenderes, wird der laufende Auftrag unterbrochen, das Dringende
//! erledigt und danach weitergemacht: Wer mit einer Figur redet, wartet nicht auf Vorschläge oder Zurufe.
//! Ohne Modell und ohne Threads prüfbar.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Kleiner ist dringender. Modell laden und Ähnliches: unterbricht nichts, kommt aber als Nächstes.
pub const CONTROL: u8 = 0;
/// Jemand am Tisch wartet: Antwort einer Figur, Vorschlag zu einem Vorhaben, Spracherkennung
pub const PLAYER: u8 = 1;
/// Was die Figur nach ihrer Antwort tut (Karte für die Spielleitung)
pub const DEEDS: u8 = 2;
/// Die Spielleitung wartet auf einen Vorschlag oder eine Stimme
pub const GM: u8 = 3;
/// Gedächtnis verdichten
pub const MEMORY: u8 = 4;
/// Abenteuer, Szene, Figur, Rückblick
pub const WORK: u8 = 5;
/// Zurufe auf Vorrat
pub const SPARE: u8 = 6;

/// Schalter eines laufenden Auftrags
#[derive(Default)]
pub struct Ticket {
    pub rank: u8,
    /// Art und Kennung, etwa zum Abbrechen
    pub tag: String,
    /// beendet die laufende Rechnung
    pub halt: Arc<AtomicBool>,
    /// endgültig verworfen; sonst wird später neu gerechnet
    dropped: AtomicBool,
    preempted: AtomicBool,
}

impl Ticket {
    pub fn dropped(&self) -> bool {
        self.dropped.load(Ordering::SeqCst)
    }

    /// Unterbrochen, weil Dringenderes kam
    pub fn preempted(&self) -> bool {
        self.preempted.load(Ordering::SeqCst)
    }

    fn drop_now(&self) {
        self.dropped.store(true, Ordering::SeqCst);
        self.halt.store(true, Ordering::SeqCst);
    }
}

struct Entry<T> {
    rank: u8,
    seq: u64,
    tag: String,
    item: T,
}

struct State<T> {
    waiting: Vec<Entry<T>>,
    /// eingeschobene Aufträge liegen oben
    running: Vec<Arc<Ticket>>,
    seq: u64,
    closed: bool,
}

pub struct Jobs<T> {
    state: Mutex<State<T>>,
    bell: Condvar,
}

impl<T> Default for Jobs<T> {
    fn default() -> Self {
        Jobs { state: Mutex::new(State { waiting: Vec::new(), running: Vec::new(), seq: 0, closed: false }), bell: Condvar::new() }
    }
}

fn start<T>(state: &mut State<T>, best: usize) -> (T, Arc<Ticket>) {
    let e = state.waiting.remove(best);
    let ticket = Arc::new(Ticket { rank: e.rank, tag: e.tag, ..Ticket::default() });
    state.running.push(ticket.clone());
    (e.item, ticket)
}

fn first<T>(state: &State<T>) -> Option<usize> {
    state.waiting.iter().enumerate().min_by_key(|(_, e)| (e.rank, e.seq)).map(|(i, _)| i)
}

impl<T> Jobs<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, rank: u8, tag: impl Into<String>, item: T) {
        let mut s = self.lock();
        s.seq += 1;
        let seq = s.seq;
        s.waiting.push(Entry { rank, seq, tag: tag.into(), item });
        if let Some(top) = s.running.last().filter(|t| rank != CONTROL && rank < t.rank) {
            top.preempted.store(true, Ordering::SeqCst);
            top.halt.store(true, Ordering::SeqCst);
        }
        self.bell.notify_all();
    }

    /// Wartet auf den nächsten Auftrag; `None`, wenn die Schlange geschlossen ist.
    pub fn pop(&self) -> Option<(T, Arc<Ticket>)> {
        let mut s = self.lock();
        loop {
            if s.closed {
                return None;
            }
            if let Some(best) = first(&s) {
                return Some(start(&mut s, best));
            }
            s = self.bell.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Ein dringenderer Auftrag, der jetzt eingeschoben wird. Gibt es keinen, darf `ticket` weiterrechnen
    /// (in einem Zug geprüft, damit kein neuer Auftrag dazwischen verloren geht).
    pub fn above(&self, ticket: &Ticket) -> Option<(T, Arc<Ticket>)> {
        let mut s = self.lock();
        let urgent = s.waiting.iter().enumerate().filter(|(_, e)| e.rank != CONTROL && e.rank < ticket.rank);
        if let Some(best) = urgent.min_by_key(|(_, e)| (e.rank, e.seq)).map(|(i, _)| i) {
            return Some(start(&mut s, best));
        }
        if !ticket.dropped() {
            ticket.preempted.store(false, Ordering::SeqCst);
            ticket.halt.store(false, Ordering::SeqCst);
        }
        None
    }

    pub fn done(&self, ticket: &Arc<Ticket>) {
        self.lock().running.retain(|t| !Arc::ptr_eq(t, ticket));
        self.bell.notify_all();
    }

    /// Laufende beenden, deren Kennung passt. Wartende bleiben: Wer auf eine Antwort wartet, soll sie noch bekommen.
    pub fn stop(&self, which: impl Fn(&str) -> bool) {
        self.lock().running.iter().filter(|t| which(&t.tag)).for_each(|t| t.drop_now());
    }

    /// Wie [`Jobs::stop`], streicht auch Wartende.
    pub fn cancel(&self, which: impl Fn(&str) -> bool) {
        self.lock().waiting.retain(|e| !which(&e.tag));
        self.stop(which);
    }

    /// Nichts wartet und nichts läuft (für Tests).
    #[cfg(test)]
    pub fn quiet(&self) -> bool {
        let s = self.lock();
        s.waiting.is_empty() && s.running.is_empty()
    }

    pub fn close(&self) {
        let mut s = self.lock();
        s.closed = true;
        s.waiting.clear();
        s.running.iter().for_each(|t| t.drop_now());
        self.bell.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dringendes_zuerst_und_dazwischen() {
        let q: Jobs<&str> = Jobs::default();
        q.push(SPARE, "werk", "zurufe");
        let (item, low) = q.pop().unwrap();
        assert_eq!(item, "zurufe");
        q.push(GM, "regie", "vorschlag");
        assert!(low.preempted() && low.halt.load(Ordering::SeqCst) && !low.dropped());
        q.push(PLAYER, "antwort 1", "antwort");
        q.push(CONTROL, "", "laden");
        // eingeschoben wird nach Dringlichkeit, Steuerung nie mitten hinein
        let (item, top) = q.above(&low).unwrap();
        assert_eq!(item, "antwort");
        assert!(q.above(&top).is_none());
        q.done(&top);
        let (item, gm) = q.above(&low).unwrap();
        assert_eq!(item, "vorschlag");
        // gleich dringend unterbricht nicht, dringender schon
        q.push(GM, "regie", "noch einer");
        assert!(!gm.preempted());
        q.push(PLAYER, "vorhaben", "wunsch");
        assert!(gm.preempted());
        let (_, top) = q.above(&gm).unwrap();
        q.done(&top);
        assert!(q.above(&gm).is_none() && !gm.preempted() && !gm.halt.load(Ordering::SeqCst));
        q.done(&gm);
        // Abbrechen trifft Laufendes und Wartendes
        q.push(SPARE, "antwort 9", "weg");
        q.cancel(|t| t == "regie" || t == "antwort 9");
        q.stop(|t| t == "werk");
        assert!(low.dropped() && low.halt.load(Ordering::SeqCst));
        assert!(q.above(&low).is_none() && low.halt.load(Ordering::SeqCst));
        q.done(&low);
        assert_eq!(q.pop().unwrap().0, "laden");
        assert!(!q.quiet());
        q.close();
        assert!(q.pop().is_none());
    }
}
