//! Flux fiable et ordonné par-dessus UDP, pour le contrôle (salons, chat, états).
//! La voix, elle, reste hors de ce mécanisme : retransmettre de l'audio serait inutile.
//!
//! Principe : chaque message a un numéro de séquence ; le récepteur accuse réception de façon
//! cumulative (`Ack { next }` = « j'ai tout reçu avant `next` ») ; l'émetteur retransmet ce qui n'est
//! pas acquitté après un délai croissant. Pas de contrôle de congestion : le volume de contrôle est minime.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

/// Nombre de messages non acquittés autorisés « en vol ».
pub const WINDOW: usize = 32;
const BASE_RTO: Duration = Duration::from_millis(250);
const MAX_BACKOFF_SHIFT: u32 = 3; // jusqu'à 2 s
/// Un message hors séquence trop en avance est ignoré (protège la mémoire).
const MAX_AHEAD: u32 = 256;

struct Pending {
    seq: u32,
    body: Vec<u8>,
    last_sent: Option<Instant>,
    tries: u32,
}

#[derive(Default)]
pub struct ReliableTx {
    next_seq: u32,
    unacked: VecDeque<Pending>,
}

impl ReliableTx {
    pub fn new() -> Self {
        Self::default()
    }

    /// Met un message en file ; il part au prochain `due`.
    pub fn push(&mut self, body: Vec<u8>) {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        self.unacked.push_back(Pending { seq, body, last_sent: None, tries: 0 });
    }

    /// Accusé cumulatif : retire tout ce qui est antérieur à `next`.
    pub fn on_ack(&mut self, next: u32) {
        while let Some(p) = self.unacked.front() {
            if (p.seq.wrapping_sub(next) as i32) < 0 {
                self.unacked.pop_front();
            } else {
                break;
            }
        }
    }

    /// Messages à (re)transmettre maintenant.
    pub fn due(&mut self, now: Instant) -> Vec<(u32, Vec<u8>)> {
        let mut out = Vec::new();
        for p in self.unacked.iter_mut().take(WINDOW) {
            let rto = BASE_RTO * (1u32 << p.tries.saturating_sub(1).min(MAX_BACKOFF_SHIFT));
            let ready = match p.last_sent {
                None => true,
                Some(t) => now.saturating_duration_since(t) >= rto,
            };
            if ready {
                p.last_sent = Some(now);
                p.tries += 1;
                out.push((p.seq, p.body.clone()));
            }
        }
        out
    }

    pub fn in_flight(&self) -> usize {
        self.unacked.len()
    }
}

#[derive(Default)]
pub struct ReliableRx {
    expected: u32,
    buffer: BTreeMap<u32, Vec<u8>>,
}

impl ReliableRx {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reçoit un message ; renvoie ceux qui deviennent livrables, dans l'ordre.
    pub fn on_packet(&mut self, seq: u32, body: Vec<u8>) -> Vec<Vec<u8>> {
        let ahead = seq.wrapping_sub(self.expected);
        if (ahead as i32) < 0 || ahead > MAX_AHEAD {
            return Vec::new(); // doublon déjà livré, ou trop en avance
        }
        self.buffer.entry(seq).or_insert(body);
        let mut out = Vec::new();
        while let Some(b) = self.buffer.remove(&self.expected) {
            out.push(b);
            self.expected = self.expected.wrapping_add(1);
        }
        out
    }

    /// Valeur à renvoyer dans `Ack { next }`.
    pub fn ack_next(&self) -> u32 {
        self.expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(i: u32) -> Vec<u8> {
        i.to_be_bytes().to_vec()
    }

    #[test]
    fn in_order_delivery_and_ack() {
        let (mut tx, mut rx) = (ReliableTx::new(), ReliableRx::new());
        for i in 0..3 {
            tx.push(msg(i));
        }
        let t0 = Instant::now();
        let mut got = Vec::new();
        for (seq, body) in tx.due(t0) {
            got.extend(rx.on_packet(seq, body));
        }
        assert_eq!(got, vec![msg(0), msg(1), msg(2)]);
        tx.on_ack(rx.ack_next());
        assert_eq!(tx.in_flight(), 0);
        assert!(tx.due(t0 + Duration::from_secs(5)).is_empty());
    }

    #[test]
    fn reordering_and_duplicates() {
        let mut rx = ReliableRx::new();
        assert!(rx.on_packet(1, msg(1)).is_empty()); // en avance : mis de côté
        assert_eq!(rx.ack_next(), 0);
        assert_eq!(rx.on_packet(0, msg(0)), vec![msg(0), msg(1)]);
        assert!(rx.on_packet(0, msg(0)).is_empty()); // doublon
        assert_eq!(rx.ack_next(), 2);
        assert!(rx.on_packet(5000, msg(9)).is_empty()); // beaucoup trop en avance
    }

    #[test]
    fn retransmits_with_backoff_until_acked() {
        let mut tx = ReliableTx::new();
        tx.push(msg(0));
        let t0 = Instant::now();
        assert_eq!(tx.due(t0).len(), 1);
        assert!(tx.due(t0 + Duration::from_millis(100)).is_empty());
        assert_eq!(tx.due(t0 + Duration::from_millis(260)).len(), 1); // 1re retransmission (250 ms)
        assert!(tx.due(t0 + Duration::from_millis(600)).is_empty()); // prochain délai : 500 ms
        assert_eq!(tx.due(t0 + Duration::from_millis(800)).len(), 1);
        tx.on_ack(1);
        assert!(tx.due(t0 + Duration::from_secs(60)).is_empty());
    }

    #[test]
    fn window_limits_what_is_in_flight() {
        let mut tx = ReliableTx::new();
        for i in 0..100 {
            tx.push(msg(i));
        }
        let t0 = Instant::now();
        assert_eq!(tx.due(t0).len(), WINDOW);
        tx.on_ack(10);
        assert_eq!(tx.due(t0).len(), 10); // la fenêtre avance : 10 nouveaux messages partent
    }

    #[test]
    fn survives_heavy_loss_in_both_directions() {
        // Générateur pseudo-aléatoire déterministe.
        let mut state = 0x2545F4914F6CDD1Du64;
        let mut lose = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % 100 < 40 // 40 % de pertes dans chaque sens
        };
        let (mut tx, mut rx) = (ReliableTx::new(), ReliableRx::new());
        let total = 300u32;
        for i in 0..total {
            tx.push(msg(i));
        }
        let mut delivered = Vec::new();
        let mut now = Instant::now();
        for _ in 0..5000 {
            now += Duration::from_millis(50);
            for (seq, body) in tx.due(now) {
                if !lose() {
                    delivered.extend(rx.on_packet(seq, body));
                    if !lose() {
                        tx.on_ack(rx.ack_next());
                    }
                }
            }
            if delivered.len() as u32 == total && tx.in_flight() == 0 {
                break;
            }
        }
        let expected: Vec<Vec<u8>> = (0..total).map(msg).collect();
        assert_eq!(delivered, expected, "tout doit arriver, dans l'ordre, une seule fois");
        assert_eq!(tx.in_flight(), 0);
    }

    #[test]
    fn sequence_numbers_wrap() {
        let mut tx = ReliableTx { next_seq: u32::MAX - 1, unacked: VecDeque::new() };
        let mut rx = ReliableRx { expected: u32::MAX - 1, buffer: BTreeMap::new() };
        for i in 0..4 {
            tx.push(msg(i));
        }
        let mut got = Vec::new();
        for (s, b) in tx.due(Instant::now()) {
            got.extend(rx.on_packet(s, b));
        }
        assert_eq!(got.len(), 4);
        tx.on_ack(rx.ack_next());
        assert_eq!(tx.in_flight(), 0);
    }
}
