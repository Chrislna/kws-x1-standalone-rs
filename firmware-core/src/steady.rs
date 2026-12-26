//! The numbers' share of a faster sensor: its readings averaged back to the pace
//! and smoothness that digits, calibration and the end-of-charge notice rely on.

/// Fast readings in a steady one: 4 of 16 chip averages each (`ina226::AVERAGED`),
/// the 64 that the chip averages by itself in the other builds.
const READINGS: usize = 4;
/// At most one steady reading in this time, the other builds' read pace.
const PACE_MS: u64 = 100;

/// Raw INA226 bus voltage and current registers, `None` after a failed read.
pub type Raw = (Option<u16>, Option<u16>);

/// Running mean of the latest raw readings.
#[derive(Clone, Copy, Debug, Default)]
pub struct Steady {
    readings: [(u16, i16); READINGS],
    next: usize,
    filled: usize,
    due_ms: u64,
}

impl Steady {
    /// Add the reading taken at `ms`; returns the steady one when it is due. The
    /// first reading and a lost one are due at once, and a loss empties the mean.
    pub fn add(&mut self, ms: u64, raw: Raw) -> Option<Raw> {
        let (Some(volts), Some(amps)) = raw else {
            *self = Self::default();
            return Some(raw);
        };
        self.readings[self.next] = (volts, amps as i16);
        self.next = (self.next + 1) % READINGS;
        self.filled = (self.filled + 1).min(READINGS);
        if ms < self.due_ms {
            return None;
        }
        self.due_ms = ms + PACE_MS;
        let count = self.filled as i32;
        let (volts, amps) = self.readings[..self.filled]
            .iter()
            .fold((0, 0), |(v, a), &(volts, amps)| {
                (v + i32::from(volts), a + i32::from(amps))
            });
        // To the nearest step, also for a negative current.
        let mean = |sum: i32| (sum + count / 2).div_euclid(count);
        Some((Some(mean(volts) as u16), Some(mean(amps) as i16 as u16)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(volts: u16, amps: i16) -> Raw {
        (Some(volts), Some(amps as u16))
    }

    #[test]
    fn keeps_the_old_pace_and_averages_four_readings() {
        let mut steady = Steady::default();
        assert_eq!(steady.add(100, raw(4000, 100)), Some(raw(4000, 100)));
        assert_eq!(steady.add(135, raw(4004, 104)), None);
        assert_eq!(steady.add(170, raw(4008, 108)), None);
        assert_eq!(steady.add(205, raw(4012, 112)), Some(raw(4006, 106)));
        // One short pulse moves the number by a quarter, as in one long average.
        assert_eq!(steady.add(240, raw(4008, 508)), None);
        assert_eq!(steady.add(275, raw(4008, 108)), None);
        assert_eq!(steady.add(310, raw(4008, 108)), Some(raw(4009, 209)));
    }

    #[test]
    fn rounds_both_current_directions_and_holds_full_scale() {
        for (a, b, mean) in [
            (-3, -4, -3),
            (3, 4, 4),
            (-1, 1, 0),
            (-32768, -32768, -32768),
        ] {
            let mut steady = Steady::default();
            steady.add(0, raw(u16::MAX, a));
            assert_eq!(steady.add(100, raw(u16::MAX, b)), Some(raw(u16::MAX, mean)));
        }
    }

    #[test]
    fn a_lost_reading_shows_at_once_and_is_not_bridged() {
        let mut steady = Steady::default();
        steady.add(100, raw(4000, 100));
        assert_eq!(steady.add(135, (None, None)), Some((None, None)));
        assert_eq!(steady.add(170, (Some(1), None)), Some((Some(1), None)));
        // Nothing from before the loss is left in the next one.
        assert_eq!(steady.add(205, raw(8000, 900)), Some(raw(8000, 900)));
    }
}
