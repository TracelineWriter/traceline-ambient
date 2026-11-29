//! How even a render is: whether some stretch of it stands far above the
//! rest.
//!
//! A piece that has loops is cast again for every seed, with lengths that
//! share no measure, so now and then several of them sound together and
//! one stretch swells well above what the piece usually is. Nothing
//! clips, and a single listening may never meet it; it is found by
//! measuring several seeds, which is what the `check` example does with
//! this.
//!
//! Everything here is in the units of [`crate::finish::Meter`]: loudness
//! as broadcasters measure it, in LUFS, and differences in LU, which are
//! decibels.

use crate::finish::Meter;

/// Seconds in the stretches a render is cut into to be compared with
/// itself: long enough to be a moment of music and not a note.
pub const STRETCH: f64 = 5.0;

/// A stretch quieter than this, in LUFS, is a silence, and is left out of
/// what a render usually is.
const SILENCE: f64 = -60.0;

/// What a render measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// How loud it is as a whole, silences left out.
    pub loudness: f64,
    /// How loud it usually is: the middle one of its stretches.
    pub usual: f64,
    /// Its loudest stretch, and the second at which that stretch starts.
    pub loudest: f64,
    pub at: f64,
    /// Its highest sample, in decibels under full scale.
    pub peak: f64,
}

impl Levels {
    /// Measures what `meter` has heard; `peak` is the highest sample of
    /// it, as a ratio of full scale. `None` when there was nothing to
    /// hear.
    pub fn of(meter: &Meter, peak: f32) -> Option<Self> {
        let stretches = meter.stretches(STRETCH);
        let (at, loudest) = stretches
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let mut heard: Vec<f64> = stretches.iter().copied().filter(|l| *l > SILENCE).collect();
        if heard.is_empty() {
            return None;
        }
        heard.sort_by(f64::total_cmp);
        Some(Self {
            loudness: meter.loudness(),
            usual: heard[heard.len() / 2],
            loudest,
            at: at as f64,
            peak: 20.0 * f64::from(peak.max(1e-9)).log10(),
        })
    }

    /// How far its loudest stretch stands above what it usually is.
    pub fn surge(&self) -> f64 {
        self.loudest - self.usual
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone at `level` for `seconds`, heard by `meter`.
    fn tone(meter: &mut Meter, level: f32, seconds: usize) {
        let mut sound = Vec::with_capacity(seconds * 48_000 * 2);
        for frame in 0..seconds * 48_000 {
            let sample = level * (frame as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin();
            sound.extend([sample, sample]);
        }
        meter.hear(&sound);
    }

    #[test]
    fn a_stretch_that_stands_above_the_rest_is_found_where_it_is() {
        // Forty seconds at one level, ten of them in the middle at twice
        // that: six decibels above.
        let mut meter = Meter::new(48_000.0);
        tone(&mut meter, 0.1, 20);
        tone(&mut meter, 0.2, 10);
        tone(&mut meter, 0.1, 10);
        let levels = Levels::of(&meter, 0.2).expect("something to hear");
        assert!((levels.surge() - 6.02).abs() < 0.1, "{levels:?}");
        assert!((20.0..=25.0).contains(&levels.at), "{levels:?}");
        assert!((levels.peak + 13.98).abs() < 0.01, "{levels:?}");
        // What it usually is is the level it holds most of the time, and
        // as a whole it is a little above that.
        assert!(levels.loudness > levels.usual && levels.loudness < levels.loudest);
        // An even render has no surge to speak of.
        let mut even = Meter::new(48_000.0);
        tone(&mut even, 0.1, 30);
        assert!(Levels::of(&even, 0.1).unwrap().surge().abs() < 0.05);
        // A silence before the music is not what the music usually is.
        let mut late = Meter::new(48_000.0);
        tone(&mut late, 0.0, 40);
        tone(&mut late, 0.1, 20);
        assert!(Levels::of(&late, 0.1).unwrap().surge().abs() < 0.5);
        // And nothing at all measures nothing.
        let mut silent = Meter::new(48_000.0);
        tone(&mut silent, 0.0, 10);
        assert_eq!(Levels::of(&silent, 0.0), None);
    }
}
