//! Tuning: where each of the twelve notes sits, when not on the keyboard's
//! even steps.
//!
//! A keyboard divides the octave into twelve equal steps. No interval in
//! it but the octave is a simple ratio, so every chord beats a little: a
//! major third is fourteen cents wider than the 5 to 4 two voices settle
//! on by ear. A tuning built on ratios lets the chords near its tonic
//! stand still, and pays for it further away, where a fifth may be
//! narrow enough to be sour. Which is wanted is for an ear to say, piece
//! by piece: held, slow music gains the most, and has the least to lose.
//!
//! A [`Tuning`] is the whole of that decision: by how much each of the
//! twelve notes is moved from its equal step. Whatever turns a note into
//! a frequency multiplies it by [`Tuning::bend`], and nothing else knows
//! how the octave is cut. The equal tuning bends nothing, by exactly one,
//! so a piece that names no tuning sounds as it did to the bit.
//!
//! The tonic keeps its place on the keyboard: a piece in a tuning is at
//! the pitch of the same piece without one, and only the notes around
//! its tonic move.

/// The ways of cutting the octave a piece may name, each as the ratio of
/// its twelve notes to the tonic, the tonic first.
const NAMED: [(&str, [(u32, u32); 12]); 3] = [
    // Thirds of 5 to 4 and fifths of 3 to 2, the ratios a choir finds.
    // The chords on the first, fourth and fifth degrees are pure, in
    // major and in minor; the fifths above the second degree and the
    // minor seventh are narrow.
    (
        "just",
        [
            (1, 1),
            (16, 15),
            (9, 8),
            (6, 5),
            (5, 4),
            (4, 3),
            (45, 32),
            (3, 2),
            (8, 5),
            (5, 3),
            (9, 5),
            (15, 8),
        ],
    ),
    // Fifths of 3 to 2 only, stacked: open fifths and fourths at rest,
    // and thirds wider and brighter than the keyboard's.
    (
        "pythagorean",
        [
            (1, 1),
            (256, 243),
            (9, 8),
            (32, 27),
            (81, 64),
            (4, 3),
            (729, 512),
            (3, 2),
            (128, 81),
            (27, 16),
            (16, 9),
            (243, 128),
        ],
    ),
    // The just tuning with the seventh harmonic let in: a minor third of
    // 7 to 6 and a minor seventh of 7 to 4, each a third of a semitone
    // under the keyboard's. Low and strange, and still over a drone.
    (
        "septimal",
        [
            (1, 1),
            (16, 15),
            (9, 8),
            (7, 6),
            (5, 4),
            (4, 3),
            (7, 5),
            (3, 2),
            (8, 5),
            (5, 3),
            (7, 4),
            (15, 8),
        ],
    ),
];

/// By how much each of the twelve notes is moved from its equal step, as
/// a ratio: the note `n` semitones above any C at place `n`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tuning([f32; 12]);

impl Default for Tuning {
    fn default() -> Self {
        Self::EQUAL
    }
}

impl Tuning {
    /// The keyboard's own: twelve equal steps, and nothing moved.
    pub(crate) const EQUAL: Self = Self([1.0; 12]);

    /// The names a piece may write, `equal` among them.
    pub(crate) fn names() -> impl Iterator<Item = &'static str> {
        std::iter::once("equal").chain(NAMED.iter().map(|(name, _)| *name))
    }

    /// The tuning of that name built on `tonic`, a pitch class from 0, C,
    /// to 11. `None` if there is no tuning of that name.
    pub(crate) fn named(name: &str, tonic: i32) -> Option<Self> {
        if name == "equal" {
            return Some(Self::EQUAL);
        }
        let (_, ratios) = NAMED.iter().find(|(known, _)| *known == name)?;
        let mut bends = [1.0f32; 12];
        for (above, (over, under)) in ratios.iter().enumerate() {
            let pure = f64::from(*over) / f64::from(*under);
            let equal = 2f64.powf(above as f64 / 12.0);
            bends[(tonic.rem_euclid(12) as usize + above) % 12] = (pure / equal) as f32;
        }
        // The tonic is where it was, to the bit.
        bends[tonic.rem_euclid(12) as usize] = 1.0;
        Some(Self(bends))
    }

    /// What the frequency of `note` on the keyboard is multiplied by.
    pub(crate) fn bend(&self, note: i32) -> f32 {
        self.0[note.rem_euclid(12) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far `note` is from its place on the keyboard, in cents.
    fn cents(tuning: &Tuning, note: i32) -> f32 {
        1200.0 * tuning.bend(note).log2()
    }

    #[test]
    fn the_equal_tuning_moves_nothing() {
        for note in 0..128 {
            assert_eq!(Tuning::EQUAL.bend(note), 1.0);
        }
        assert_eq!(Tuning::named("equal", 7), Some(Tuning::EQUAL));
        assert_eq!(Tuning::default(), Tuning::EQUAL);
    }

    #[test]
    fn a_just_tuning_has_pure_thirds_and_fifths_above_its_tonic() {
        // On D: the tonic stays, F sharp comes down fourteen cents to a
        // third of 5 to 4, A goes up two to a fifth of 3 to 2.
        let just = Tuning::named("just", 2).unwrap();
        assert_eq!(just.bend(62), 1.0);
        assert!((cents(&just, 66) + 13.69).abs() < 0.01);
        assert!((cents(&just, 69) - 1.96).abs() < 0.01);
        // Whatever the octave, and below the first.
        assert_eq!(just.bend(66), just.bend(30));
        assert_eq!(just.bend(66), just.bend(-6));
    }

    #[test]
    fn the_septimal_seventh_is_a_third_of_a_semitone_low() {
        let septimal = Tuning::named("septimal", 9).unwrap();
        // G above A: 7 to 4, thirty-one cents under the keyboard's.
        assert!((cents(&septimal, 67) + 31.17).abs() < 0.01);
    }

    #[test]
    fn every_name_on_offer_is_a_tuning() {
        for name in Tuning::names() {
            assert!(Tuning::named(name, 0).is_some(), "{name}");
        }
        assert_eq!(Tuning::named("werckmeister", 0), None);
    }
}
