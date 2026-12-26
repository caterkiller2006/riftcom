//! Décide quoi faire d'un paquet vocal selon son numéro de séquence :
//! ignorer (en retard / doublon), décoder, ou décoder en compensant des pertes.

use std::time::{Duration, Instant};

/// Au-delà de ce silence, on considère qu'une nouvelle prise de parole commence.
pub const NEW_SPURT_GAP: Duration = Duration::from_millis(250);
/// Nombre maximal de trames perdues que l'on essaie de masquer.
pub const MAX_CONCEAL: u32 = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Paquet en retard ou dupliqué.
    Drop,
    /// À décoder ; `lost` trames manquaient juste avant.
    Play { lost: u32 },
}

#[derive(Default)]
pub struct Reorder {
    expected: Option<u32>,
    last_rx: Option<Instant>,
}

impl Reorder {
    pub fn on_packet(&mut self, seq: u32, now: Instant) -> Action {
        let new_spurt = match self.last_rx {
            None => true,
            Some(t) => now.saturating_duration_since(t) > NEW_SPURT_GAP,
        };
        let action = match self.expected {
            _ if new_spurt => Action::Play { lost: 0 },
            None => Action::Play { lost: 0 },
            Some(exp) => {
                let diff = seq.wrapping_sub(exp) as i32;
                if diff < 0 {
                    Action::Drop
                } else if diff == 0 {
                    Action::Play { lost: 0 }
                } else if diff as u32 <= MAX_CONCEAL {
                    Action::Play { lost: diff as u32 }
                } else {
                    // Grand saut : on se resynchronise sans masquer.
                    Action::Play { lost: 0 }
                }
            }
        };
        if action != Action::Drop {
            self.expected = Some(seq.wrapping_add(1));
            self.last_rx = Some(now);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_order_late_duplicate_and_loss() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut r = Reorder::default();
        assert_eq!(r.on_packet(10, ms(0)), Action::Play { lost: 0 });
        assert_eq!(r.on_packet(11, ms(20)), Action::Play { lost: 0 });
        assert_eq!(r.on_packet(11, ms(21)), Action::Drop); // doublon
        assert_eq!(r.on_packet(9, ms(22)), Action::Drop); // en retard
        assert_eq!(r.on_packet(14, ms(40)), Action::Play { lost: 2 }); // 12 et 13 perdus
        assert_eq!(r.on_packet(15, ms(60)), Action::Play { lost: 0 });
    }

    #[test]
    fn big_jump_and_new_spurt_resync() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut r = Reorder::default();
        r.on_packet(1, ms(0));
        assert_eq!(r.on_packet(500, ms(20)), Action::Play { lost: 0 });
        // Après un silence, un numéro « ancien » n'est pas rejeté.
        assert_eq!(r.on_packet(3, ms(2000)), Action::Play { lost: 0 });
        assert_eq!(r.on_packet(4, ms(2020)), Action::Play { lost: 0 });
    }

    #[test]
    fn sequence_wraps_around() {
        let t0 = Instant::now();
        let mut r = Reorder::default();
        r.on_packet(u32::MAX, t0);
        assert_eq!(r.on_packet(0, t0 + Duration::from_millis(20)), Action::Play { lost: 0 });
    }
}
