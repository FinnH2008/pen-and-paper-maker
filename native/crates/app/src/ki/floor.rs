//! Rederecht: mit einer Figur spricht immer nur eine Person, die anderen stellen sich an. Ohne Uhr und Netz.
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

/// So lange bleibt das Rederecht ohne ein Wort bestehen.
pub const IDLE: Duration = Duration::from_secs(45);

#[derive(Debug, Clone)]
struct Seat {
    holder: String,
    touched: Instant,
    waiting: VecDeque<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Floor {
    seats: BTreeMap<String, Seat>,
}

impl Floor {
    /// `Err(wer)`: jemand anderes spricht gerade, man steht jetzt an.
    pub fn claim(&mut self, npc: &str, pid: &str, now: Instant) -> Result<(), String> {
        // nur mit einer Figur zur Zeit
        let elsewhere: Vec<String> = self.seats.keys().filter(|n| n.as_str() != npc).cloned().collect();
        for other in elsewhere {
            self.release(&other, pid, now);
        }
        match self.seats.get_mut(npc) {
            None => {
                self.seats.insert(npc.into(), Seat { holder: pid.into(), touched: now, waiting: VecDeque::new() });
                Ok(())
            }
            Some(s) if s.holder == pid => {
                s.touched = now;
                Ok(())
            }
            Some(s) => {
                if !s.waiting.iter().any(|w| w == pid) {
                    s.waiting.push_back(pid.into());
                }
                Err(s.holder.clone())
            }
        }
    }

    /// Gibt das Wort ab oder verlässt die Schlange.
    pub fn release(&mut self, npc: &str, pid: &str, now: Instant) {
        let Some(s) = self.seats.get_mut(npc) else { return };
        s.waiting.retain(|w| w != pid);
        if s.holder == pid {
            self.pass(npc, now);
        }
    }

    /// Die Spielleitung nimmt das Wort: die nächste Person ist dran.
    pub fn pass(&mut self, npc: &str, now: Instant) {
        let Some(s) = self.seats.get_mut(npc) else { return };
        match s.waiting.pop_front() {
            Some(next) => (s.holder, s.touched) = (next, now),
            None => {
                self.seats.remove(npc);
            }
        }
    }

    pub fn touch(&mut self, npc: &str, now: Instant) {
        if let Some(s) = self.seats.get_mut(npc) {
            s.touched = now;
        }
    }

    pub fn drop_player(&mut self, pid: &str, now: Instant) {
        let all: Vec<String> = self.seats.keys().cloned().collect();
        for npc in all {
            self.release(&npc, pid, now);
        }
    }

    /// Wer schweigt, verliert das Wort – nicht, solange die Antwort noch aussteht.
    pub fn expire(&mut self, now: Instant, busy: impl Fn(&str, &str) -> bool) {
        let done: Vec<String> = self
            .seats
            .iter_mut()
            .filter_map(|(npc, s)| {
                if busy(npc, &s.holder) {
                    s.touched = now;
                }
                (now.saturating_duration_since(s.touched) >= IDLE).then(|| npc.clone())
            })
            .collect();
        for npc in done {
            self.pass(&npc, now);
        }
    }

    pub fn holder(&self, npc: &str) -> Option<&str> {
        self.seats.get(npc).map(|s| s.holder.as_str())
    }

    /// (Figur, wer spricht, wer wartet)
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str, impl Iterator<Item = &str>)> {
        self.seats.iter().map(|(n, s)| (n.as_str(), s.holder.as_str(), s.waiting.iter().map(String::as_str)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_eine_person_zur_zeit() {
        let mut f = Floor::default();
        let t = Instant::now();
        assert!(f.claim("wirt", "ada", t).is_ok());
        assert_eq!(f.claim("wirt", "ben", t), Err("ada".into()));
        assert_eq!(f.claim("wirt", "ben", t), Err("ada".into()));
        f.expire(t + IDLE, |_, _| true);
        assert_eq!(f.holder("wirt"), Some("ada"));
        f.release("wirt", "ben", t);
        assert_eq!(f.claim("wirt", "cy", t + IDLE), Err("ada".into()));
        f.expire(t + IDLE + IDLE, |_, _| false);
        assert_eq!(f.holder("wirt"), Some("cy"));
        // wer die Figur wechselt, gibt die alte frei
        assert!(f.claim("wache", "cy", t).is_ok());
        assert_eq!(f.holder("wirt"), None);
        f.drop_player("cy", t);
        assert_eq!(f.holder("wache"), None);
    }
}
