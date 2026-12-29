//! Jitter-Puffer: sortiert Pakete, gleicht Schwankungen aus und überbrückt Verluste.

use std::collections::BTreeMap;

use crate::codec::{parse, Decoder, FRAME};

const MIN_TARGET: u32 = 3; // 60 ms
const MAX_TARGET: u32 = 10;
/// So viele Rahmen ohne Paket, dann ist die Sprechpause erreicht.
const GIVE_UP: u32 = 5;

pub(crate) struct Jitter {
    packets: BTreeMap<i64, Vec<u8>>,
    /// zuletzt gesehene Folgenummer, fortlaufend erweitert
    last: Option<(u16, i64)>,
    next: Option<i64>,
    target: u32,
    waited: u32,
    missed: u32,
    smooth: u32,
    decoder: Decoder,
}

impl Jitter {
    pub fn new() -> Self {
        Jitter {
            packets: BTreeMap::new(),
            last: None,
            next: None,
            target: MIN_TARGET,
            waited: 0,
            missed: 0,
            smooth: 0,
            decoder: Decoder::new(),
        }
    }

    pub fn push(&mut self, packet: &[u8]) {
        let Some((seq, data)) = parse(packet) else { return };
        let ext = match self.last {
            Some((s, e)) => e + seq.wrapping_sub(s) as i16 as i64,
            None => seq as i64,
        };
        if self.last.is_none_or(|(_, e)| ext > e) {
            self.last = Some((seq, ext));
        }
        if self.next.is_some_and(|n| ext < n) {
            return; // zu spät
        }
        self.packets.insert(ext, data.to_vec());
        while self.packets.len() > 50 {
            self.packets.pop_first();
        }
    }

    /// Die nächsten 20 ms. `false`, wenn gerade nichts zu hören ist.
    pub fn pull(&mut self, out: &mut [f32; FRAME]) -> bool {
        let next = match self.next {
            Some(n) => n,
            None => {
                let Some(&first) = self.packets.keys().next() else { return false };
                // Erst etwas sammeln; ganz kurze Äußerungen starten nach derselben Wartezeit.
                self.waited += 1;
                if (self.packets.len() as u32) < self.target && self.waited <= self.target {
                    return false;
                }
                self.waited = 0;
                self.missed = 0;
                first
            }
        };
        // Zu viel Rückstand (Uhren laufen auseinander oder ein Schwall kam an): aufholen.
        let mut next = next;
        while self.packets.len() as u32 > self.target + 6 {
            self.packets.pop_first();
            next = self.packets.keys().next().copied().unwrap_or(next);
        }
        if let Some(data) = self.packets.remove(&next) {
            self.decoder.decode(&data, out);
            self.missed = 0;
            self.smooth += 1;
            if self.smooth >= 500 {
                self.target = (self.target - 1).max(MIN_TARGET);
                self.smooth = 0;
            }
            self.next = Some(next + 1);
        } else if let Some((&ahead, data)) = self.packets.iter().next() {
            // Lücke: verloren, denn Späteres ist schon da.
            if ahead == next + 1 {
                self.decoder.recover(data, out);
                self.next = Some(next + 1);
            } else {
                self.decoder.conceal(out);
                self.next = Some(if ahead - next > 10 { ahead } else { next + 1 });
            }
        } else {
            // Leerlauf: kurz überbrücken (next bleibt, damit ein verspätetes Paket noch zählt).
            self.missed += 1;
            if self.missed >= GIVE_UP {
                self.next = None;
                return false;
            }
            if self.missed == 1 {
                self.target = (self.target + 1).min(MAX_TARGET);
                self.smooth = 0;
            }
            self.decoder.conceal(out);
            self.next = Some(next);
        }
        true
    }
}
