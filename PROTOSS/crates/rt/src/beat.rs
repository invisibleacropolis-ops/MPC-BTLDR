//! Musical time in a period: the same whole-number arithmetic as HARM's `music::Grid` and MPC-SEQ's `clock-time`. An event
//! sounds on the first whole sample at or after its exact place.

/// Ticks in a quarter note, everywhere.
pub const PPQ: i64 = 960;

/// A tempo from a point on: tick `tick` is at sample `sample`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beat {
    /// Device sample of the point.
    pub sample: i64,
    /// Its tick.
    pub tick: i64,
    /// Beats a minute, as a fraction.
    pub bpm: (u32, u32),
    /// The song is running.
    pub playing: bool,
}

impl Default for Beat {
    fn default() -> Self {
        Beat { sample: 0, tick: 0, bpm: (120, 1), playing: false }
    }
}

impl Beat {
    /// Samples in a tick, as a fraction.
    fn ratio(&self, rate: u32) -> (i128, i128) {
        (rate as i128 * 60 * self.bpm.1.max(1) as i128, self.bpm.0.max(1) as i128 * PPQ as i128)
    }
    /// The sample a tick sounds on.
    pub fn sample_of(&self, tick: i64, rate: u32) -> i64 {
        let (n, d) = self.ratio(rate);
        self.sample + -((-(tick - self.tick) as i128 * n).div_euclid(d)) as i64
    }
    /// The first tick that sounds on `sample` or later.
    pub fn tick_from(&self, sample: i64, rate: u32) -> i64 {
        let (n, d) = self.ratio(rate);
        self.tick + (((sample - self.sample - 1) as i128 * d).div_euclid(n) + 1) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_tick_once_whatever_the_period() {
        for bpm in [(120, 1), (1337, 10), (300, 1), (40, 3)] {
            let b = Beat { sample: 1234, tick: -77, bpm, playing: true };
            for frames in [1, 64, 128, 333] {
                let (mut s, mut next) = (-5000, b.tick_from(-5000, 44_100));
                while s < 90_000 {
                    let (from, to) = (b.tick_from(s, 44_100), b.tick_from(s + frames, 44_100));
                    assert_eq!(from, next);
                    (from..to).for_each(|t| assert!((s..s + frames).contains(&b.sample_of(t, 44_100))));
                    (s, next) = (s + frames, to);
                }
            }
        }
        assert_eq!(Beat::default().sample_of(960, 44_100), 22_050);
        assert_eq!(Beat::default().sample_of(1, 44_100), 23); // 22.97
    }
}
