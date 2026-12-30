//! Immer nur eine Figur redet: eine Warteschlange für NPC-Antworten, ohne Uhr und Threads.
//!
//! Ablauf: `push` → `start` liefert den nächsten Auftrag → Antwort erzeugen und vorlesen → `finish`.
//! Erst dann gibt `start` wieder etwas heraus.

use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Auch als id für `Ai::generate`/`Ai::stop` brauchbar: `job.id.to_string()`
    pub id: u64,
    pub npc: String,
    pub player: String,
    pub private: bool,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct ReplyQueue {
    last: u64,
    active: Option<Job>,
    waiting: VecDeque<Job>,
}

impl ReplyQueue {
    /// Stellt eine Ansprache an. Wartet von derselben Person an dieselbe Figur schon eine, wird sie ergänzt
    /// (gleiche id). Rückgabe: (id, Platz; 0 = als Nächstes).
    pub fn push(&mut self, npc: &str, player: &str, private: bool, text: &str) -> (u64, usize) {
        let same = |j: &Job| j.npc == npc && j.player == player && j.private == private;
        if let Some(at) = self.waiting.iter().position(same) {
            let job = &mut self.waiting[at];
            job.text.push('\n');
            job.text.push_str(text);
            return (job.id, at);
        }
        self.last += 1;
        let job = Job { id: self.last, npc: npc.into(), player: player.into(), private, text: text.into() };
        self.waiting.push_back(job);
        (self.last, self.waiting.len() - 1)
    }

    /// Der nächste Auftrag; `None`, solange noch einer läuft oder nichts wartet.
    pub fn start(&mut self) -> Option<Job> {
        if self.active.is_some() {
            return None;
        }
        self.active = self.waiting.pop_front();
        self.active.clone()
    }

    pub fn finish(&mut self, id: u64) {
        if self.active.as_ref().is_some_and(|j| j.id == id) {
            self.active = None;
        }
    }

    /// Streicht einen Auftrag. `true`: Er lief gerade – dann auch `Ai::stop` und die Wiedergabe anhalten.
    pub fn cancel(&mut self, id: u64) -> bool {
        self.waiting.retain(|j| j.id != id);
        let running = self.active.as_ref().is_some_and(|j| j.id == id);
        self.finish(id);
        running
    }

    pub fn active(&self) -> Option<&Job> {
        self.active.as_ref()
    }

    pub fn waiting(&self) -> impl Iterator<Item = &Job> {
        self.waiting.iter()
    }

    /// Anzeige für eine Person: „Wirtin antwortet …“ bzw. „Du bist als Nächstes dran“.
    pub fn status_for(&self, player: &str, npc_name: impl Fn(&str) -> String) -> Option<String> {
        if let Some(j) = self.active.as_ref().filter(|j| j.player == player) {
            return Some(format!("{} antwortet dir …", npc_name(&j.npc)));
        }
        let at = self.waiting.iter().position(|j| j.player == player)?;
        let ahead = at + usize::from(self.active.is_some());
        Some(match ahead {
            0 => "Du bist als Nächstes dran.".into(),
            1 => "Noch eine Antwort vor dir.".into(),
            n => format!("Noch {n} Antworten vor dir."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_reply_at_a_time() {
        let mut q = ReplyQueue::default();
        let (a, _) = q.push("wirtin", "ada", false, "Hallo");
        let first = q.start().unwrap();
        assert_eq!((first.id, q.start()), (a, None));
        let (b, at) = q.push("wache", "ben", false, "Halt");
        assert_eq!((at, q.push("wache", "ben", false, "Wer da?")), (0, (b, 0)));
        assert_eq!(q.status_for("ben", str::to_string).unwrap(), "Noch eine Antwort vor dir.");
        assert_eq!(q.status_for("ada", str::to_string).unwrap(), "wirtin antwortet dir …");
        q.finish(a);
        assert_eq!(q.start().unwrap().text, "Halt\nWer da?");
        assert!(q.cancel(b) && q.active().is_none() && q.waiting().count() == 0);
        assert!(!q.cancel(99));
    }
}
