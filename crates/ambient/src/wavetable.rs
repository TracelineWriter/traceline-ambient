//! The `table` wave: one cycle read from a row of shapes, anywhere
//! between two of them.
//!
//! The other waves are one shape each, and what moves in them is a
//! filter. A table is a row of shapes that are kin, a few harmonics more
//! or a peak a little higher from one to the next, and a sound may be
//! read anywhere along it: a place between two shapes is the two mixed.
//! Moving that place moves the harmonics themselves, each its own way,
//! which no filter does.
//!
//! Every shape is set down as the strength of its harmonics, and kept
//! several times over, each time with half as many: a high note is read
//! from a copy that has none above what the sample rate can carry, so
//! nothing of it folds back. Between two copies the richer one is faded
//! out as its highest harmonic nears the top, so that a note that slides
//! or wavers across the line does not have harmonics switched on and
//! off under it.
//!
//! The shapes are made once, the first time a synthesiser is built, and
//! only read after that: playing a note makes nothing.

use crate::piece::Table;
use std::sync::OnceLock;

/// Frames in one cycle of a shape, a power of two.
const SIZE: usize = 2048;
/// Shapes in a table, from one end of it to the other.
const SHAPES: usize = 8;
/// Harmonics in the richest copy of a shape, a power of two, and how
/// many copies there are: this many, then half, down to the note alone.
const HARMONICS: usize = 64;
const COPIES: usize = 7;
/// How loud a shape is, as the root of its mean square: what a sawtooth
/// is, so that a sound keeps its place in the mix whatever its wave.
const LEVEL: f32 = 0.58;
/// The richer of two copies is all there while its highest harmonic is
/// under four tenths of the sample rate, and gone when it reaches half.
const TOP: f32 = 0.5;
const FADE: f32 = 0.1;

/// Every table, shape by shape and copy by copy.
pub(crate) struct Waves(Box<[f32]>);

/// The tables, made the first time they are asked for. It is asked for
/// where a synthesiser is built, never where it plays.
pub(crate) fn waves() -> &'static Waves {
    static WAVES: OnceLock<Waves> = OnceLock::new();
    WAVES.get_or_init(|| Waves(build()))
}

/// How strong each harmonic of a table's shape is, `along` being where
/// the shape is in its table, from `0` to `1`. Not yet to any level.
fn harmonics(table: Table, along: f32, sine: &[f32]) -> [f32; HARMONICS] {
    let mut strengths = [0.0f32; HARMONICS];
    match table {
        // A peak that climbs the harmonics, from the note itself to the
        // twelfth, over a little of all of them: what a mouth does as it
        // opens, but tied to the note and not to a place in hertz.
        Table::Formant => {
            let peak = 1.0 + 11.0 * along;
            let wide = 1.0 + 0.25 * peak;
            for (index, strength) in strengths.iter_mut().enumerate() {
                let harmonic = (index + 1) as f32;
                let near = (harmonic - peak) / wide;
                *strength = 0.3 / harmonic + (-near * near).exp() / harmonic.sqrt();
            }
            // The note itself stays under it, wherever the peak is.
            strengths[0] += 0.6;
        }
        // An organ whose stops are pulled out one after another: the
        // note alone, then its octave, the fifth above that, and on up.
        Table::Drawbars => {
            const STOPS: [(usize, f32); 10] = [
                (1, 1.0),
                (2, 0.8),
                (3, 0.7),
                (4, 0.6),
                (6, 0.5),
                (8, 0.45),
                (5, 0.35),
                (10, 0.35),
                (12, 0.3),
                (16, 0.3),
            ];
            // How many stops are out: one at the start, all at the end,
            // and the next one part of the way between.
            let out = 1.0 + along * (STOPS.len() - 1) as f32;
            for (place, (harmonic, strength)) in STOPS.into_iter().enumerate() {
                strengths[harmonic - 1] = strength * (out - place as f32).clamp(0.0, 1.0);
            }
        }
        // A pure tone folded over on itself, further and further: its
        // odd harmonics rise, fall and rise again, each at its own
        // moment, which is the glassy, metallic sweep of a folder. The
        // shape is drawn, then its harmonics are measured.
        Table::Fold => {
            let fold = 1.0 + 7.0 * along;
            let folded: Vec<f32> = sine.iter().map(|turn| (fold * turn).sin()).collect();
            for (index, strength) in strengths.iter_mut().enumerate() {
                let harmonic = index + 1;
                let mut sum = 0.0f32;
                for (frame, value) in folded.iter().enumerate() {
                    sum += value * sine[(harmonic * frame) % SIZE];
                }
                *strength = 2.0 * sum / SIZE as f32;
            }
        }
    }
    strengths
}

/// Where the cycle of one copy of one shape starts.
fn start(table: Table, shape: usize, copy: usize) -> usize {
    ((table as usize * SHAPES + shape) * COPIES + copy) * SIZE
}

fn build() -> Box<[f32]> {
    let sine: Vec<f32> = (0..SIZE)
        .map(|frame| (frame as f64 / SIZE as f64 * std::f64::consts::TAU).sin() as f32)
        .collect();
    let mut all = vec![0.0f32; Table::NAMED.len() * SHAPES * COPIES * SIZE];
    for (_, table) in Table::NAMED {
        for shape in 0..SHAPES {
            let mut strengths = harmonics(table, shape as f32 / (SHAPES - 1) as f32, &sine);
            // Every shape as loud as every other.
            let power: f32 = strengths
                .iter()
                .map(|strength| 0.5 * strength * strength)
                .sum();
            let gain = LEVEL / power.sqrt().max(1e-9);
            for strength in &mut strengths {
                *strength *= gain;
            }
            // The harmonics are added one at a time from the lowest, and
            // the cycle is kept each time their number is a power of two:
            // the copies, from the note alone to the richest.
            let mut cycle = vec![0.0f32; SIZE];
            for (index, strength) in strengths.into_iter().enumerate() {
                let harmonic = index + 1;
                if strength != 0.0 {
                    for (frame, value) in cycle.iter_mut().enumerate() {
                        *value += strength * sine[(harmonic * frame) % SIZE];
                    }
                }
                if harmonic.is_power_of_two() {
                    let copy = COPIES - 1 - harmonic.trailing_zeros() as usize;
                    let at = start(table, shape, copy);
                    all[at..at + SIZE].copy_from_slice(&cycle);
                }
            }
        }
    }
    all.into_boxed_slice()
}

impl Waves {
    /// The table's wave at `phase` of its cycle, from `0` to `1`, read
    /// at `place` along the table, from `0` to `1`, for a note that
    /// moves `step` cycles a frame.
    pub(crate) fn read(&self, table: Table, place: f32, step: f32, phase: f32) -> f32 {
        let along = place.clamp(0.0, 1.0) * (SHAPES - 1) as f32;
        let shape = (along as usize).min(SHAPES - 2);
        let between = along - shape as f32;
        // The richest copy whose highest harmonic the sample rate can
        // carry, and how much of it is left as that harmonic nears the
        // top: the rest is the copy with half as many.
        let reach = step * (HARMONICS as f32 / TOP);
        let copy = if reach > 1.0 {
            (reach.log2().ceil() as usize).min(COPIES - 1)
        } else {
            0
        };
        let rich = if copy + 1 == COPIES {
            1.0
        } else {
            ((TOP - step * (HARMONICS >> copy) as f32) / FADE).clamp(0.0, 1.0)
        };
        let at = phase * SIZE as f32;
        let frame = at as usize;
        let part = at - frame as f32;
        let (frame, next) = (frame & (SIZE - 1), (frame + 1) & (SIZE - 1));
        let one = |shape: usize, copy: usize| {
            let from = start(table, shape, copy);
            let cycle = &self.0[from..from + SIZE];
            cycle[frame] + (cycle[next] - cycle[frame]) * part
        };
        let shaped = |copy: usize| {
            let here = one(shape, copy);
            if between > 0.0 {
                here + (one(shape + 1, copy) - here) * between
            } else {
                here
            }
        };
        let value = shaped(copy);
        if rich < 1.0 {
            let poor = shaped(copy + 1);
            poor + (value - poor) * rich
        } else {
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// How strong harmonic `n` is in what the table gives for a note of
    /// `step` cycles a frame, read at `place`.
    fn harmonic(table: Table, place: f32, step: f32, n: usize) -> f32 {
        let frames = (1.0 / step).round() as usize * 1024;
        let (mut sine, mut cosine) = (0.0f32, 0.0f32);
        let mut phase = 0.0f32;
        for _ in 0..frames {
            let value = waves().read(table, place, step, phase);
            sine += value * (TAU * n as f32 * phase).sin();
            cosine += value * (TAU * n as f32 * phase).cos();
            phase = (phase + step).fract();
        }
        2.0 * (sine * sine + cosine * cosine).sqrt() / frames as f32
    }

    fn loudness(table: Table, place: f32) -> f32 {
        let step = 1.0 / 512.0;
        let mut phase = 0.0f32;
        let mut power = 0.0f32;
        for _ in 0..512 * 8 {
            power += waves().read(table, place, step, phase).powi(2);
            phase = (phase + step).fract();
        }
        (power / (512.0 * 8.0)).sqrt()
    }

    #[test]
    fn every_shape_of_every_table_is_as_loud_as_a_sawtooth() {
        for (name, table) in Table::NAMED {
            for tenth in 0..=10 {
                let place = tenth as f32 / 10.0;
                let loud = loudness(table, place);
                // Between two shapes the mix is a little under, by less
                // than a decibel.
                assert!((0.52..0.59).contains(&loud), "{name} at {place}: {loud}");
            }
        }
    }

    #[test]
    fn the_place_in_a_table_moves_its_harmonics() {
        let step = 1.0 / 512.0;
        // The organ: the note alone, then its stops.
        assert!(harmonic(Table::Drawbars, 0.0, step, 2) < 0.001);
        assert!(harmonic(Table::Drawbars, 1.0, step, 2) > 0.2);
        assert!(harmonic(Table::Drawbars, 1.0, step, 16) > 0.05);
        assert!(harmonic(Table::Drawbars, 1.0, step, 7) < 0.001);
        // The peak climbs: the eighth harmonic is weak under it and
        // strong when it gets there.
        let low = harmonic(Table::Formant, 0.0, step, 8);
        let high = harmonic(Table::Formant, 0.65, step, 8);
        assert!(high > 3.0 * low, "{low} then {high}");
        // A folded tone has odd harmonics only, and not in order: the
        // third is not always above the fifth.
        assert!(harmonic(Table::Fold, 0.6, step, 2) < 0.001);
        let third = |place| harmonic(Table::Fold, place, step, 3);
        let fifth = |place| harmonic(Table::Fold, place, step, 5);
        assert!(third(0.15) > fifth(0.15));
        assert!((0..=10).any(|tenth| fifth(tenth as f32 / 10.0) > third(tenth as f32 / 10.0)));
        // Half way between two shapes is the two, mixed.
        let between = harmonic(Table::Drawbars, 0.5 / 7.0, step, 2);
        let after = harmonic(Table::Drawbars, 1.0 / 7.0, step, 2);
        assert!(
            (between - 0.5 * after).abs() < 0.01,
            "{between} and {after}"
        );
    }

    #[test]
    fn a_high_note_has_no_harmonic_the_sample_rate_cannot_carry() {
        // A note near a twelfth of the sample rate: its sixth harmonic
        // is at the top, and no copy read for it may hold one above. Not
        // a twelfth exactly, where what folds back would land on the
        // harmonics below and be taken for them.
        let step = 1.0 / 12.3;
        for (name, table) in Table::NAMED {
            for n in 7..=11 {
                let strength = harmonic(table, 1.0, step, n);
                assert!(strength < 0.002, "{name}, harmonic {n}: {strength}");
            }
        }
        // And a low one keeps them.
        assert!(harmonic(Table::Formant, 1.0, 1.0 / 512.0, 12) > 0.05);
    }

    #[test]
    fn a_note_that_slides_past_a_copy_does_not_jump() {
        // Either side of each line between two copies, what is read is
        // the same to within what one step of the slide changes.
        for copy in 1..COPIES {
            let line = TOP / (HARMONICS >> (copy - 1)) as f32;
            for phase in [0.07f32, 0.31, 0.52, 0.93] {
                let under = waves().read(Table::Formant, 1.0, line * 0.9999, phase);
                let over = waves().read(Table::Formant, 1.0, line * 1.0001, phase);
                assert!((under - over).abs() < 0.002, "copy {copy}: {under}, {over}");
            }
        }
    }
}
