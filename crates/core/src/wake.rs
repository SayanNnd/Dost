//! Hears on the device itself if somebody begins to speak. While it is quiet, no sound goes to Sarvam and nothing costs credits.
use std::collections::VecDeque;

/// Blocks of 100 ms from before the first loud one. The first word begins softly, and it must not get lost.
const KEPT: usize = 12;
/// Loud blocks in a row. One alone is a knock on the table.
const LOUD: usize = 2;
/// Speech is at least this loud, as a part of the loudest possible sound, and three times as loud as the room.
const LEAST: f32 = 0.008;
const OVER_ROOM: f32 = 3.0;
/// The loudest room. In a louder one, normal speech still counts.
const LOUDEST_ROOM: f32 = 0.03;

pub struct Wake {
    kept: VecDeque<Vec<u8>>,
    room: f32,
    loud: usize,
}

impl Default for Wake {
    fn default() -> Self {
        Self { kept: VecDeque::new(), room: LEAST / OVER_ROOM, loud: 0 }
    }
}

/// The loudness of 16-bit samples, 0 to 1.
fn loudness(pcm: &[u8]) -> f32 {
    let samples = pcm.as_chunks::<2>().0;
    let sum: f32 = samples.iter().map(|b| (f32::from(i16::from_le_bytes(*b)) / 32768.0).powi(2)).sum();
    (sum / samples.len().max(1) as f32).sqrt()
}

impl Wake {
    /// Takes the next block. When somebody speaks, it returns the last second of sound.
    pub fn hear(&mut self, pcm: Vec<u8>) -> Option<Vec<Vec<u8>>> {
        let now = loudness(&pcm);
        self.kept.push_back(pcm);
        if self.kept.len() > KEPT {
            self.kept.pop_front();
        }
        let speaks = now > LEAST.max(self.room * OVER_ROOM);
        self.loud = if speaks { self.loud + 1 } else { 0 };
        // A fan that starts becomes a part of the room in some seconds. A quiet room counts at once.
        self.room = if now < self.room { self.room * 0.7 + now * 0.3 } else { (self.room * 1.02).clamp(0.0005, LOUDEST_ROOM).min(now.max(0.0005)) };
        (self.loud >= LOUD).then(|| self.kept.drain(..).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(level: f32) -> Vec<u8> {
        (0..1600).flat_map(|i| (((i as f32 * 0.3).sin() * level * 2_f32.sqrt() * 32767.0) as i16).to_le_bytes()).collect()
    }

    #[test]
    fn wakes_for_speech_with_the_sound_before_it_and_not_for_a_knock() {
        let mut wake = Wake::default();
        assert!((0..50).all(|_| wake.hear(block(0.001)).is_none()));
        assert!(wake.hear(block(0.2)).is_none() && wake.hear(block(0.001)).is_none(), "a knock");
        assert!(wake.hear(block(0.05)).is_none());
        let sound = wake.hear(block(0.05)).expect("speech");
        assert_eq!(sound.len(), KEPT);
    }

    #[test]
    fn a_noisy_room_becomes_normal_and_speech_over_it_still_wakes() {
        let mut wake = Wake::default();
        let woke = (0..300).filter(|_| wake.hear(block(0.015)).is_some()).count();
        assert!(woke < 60, "{woke}");
        assert!((0..100).all(|_| wake.hear(block(0.015)).is_none()));
        wake.hear(block(0.12));
        assert!(wake.hear(block(0.12)).is_some());
        assert!((0..100).all(|_| Wake::default().hear(vec![0; 3200]).is_none()));
    }
}
