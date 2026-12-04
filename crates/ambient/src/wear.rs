//! The wear of a recording: the tape it was made on and the record it was
//! pressed on.
//!
//! What is played passes through a worn tape: its top end is rolled off,
//! its loud passages are squeezed, and it hisses. A record crackles beside
//! it. The tape wobbles too: its speed drifts a little, which bends the
//! pitch of whatever is read from it.
//!
//! This module makes that sound and decides nothing about who is heard
//! through it. Whoever owns a [`Wear`] says what goes on the tape, by
//! handing it over, and where the surface is heard from: what was played
//! comes back apart from the hiss and the crackle. The lofi band keeps its
//! bass off the tape and, on headphones, puts the record beside the ears.
//!
//! The wobble is not made here either. It is a speed, given by
//! [`Wear::drift`], and whoever reads a recording reads it that much
//! faster or slower.
//!
//! How worn it all is are the settings of a [`Tape`].

use crate::dsp::{Filter, Noise, Pink};
use crate::groove::Tape;
use crate::rng::Rng;
use std::f32::consts::TAU;

/// How loud the record's crackle is, set by measurement with the levels of
/// the band it was first heard under.
const CRACKLE_LEVEL: f32 = 0.16;

/// How loud the hiss of a tape at its worst is: some fifty decibels under
/// the band, heard in the silences and not over the music.
const HISS_LEVEL: f32 = 0.006;

/// How much harder than clean a tape at its worst is driven.
const DRIVE: f32 = 5.0;

/// What a driven tape does to the sound: loud passages are squeezed, which
/// thickens them, and not quite evenly either side of silence, which is
/// the warmth of it. A quiet sound comes through as it went in.
fn saturated(input: f32, saturation: f32) -> f32 {
    let drive = 1.0 + DRIVE * saturation;
    let lean = 0.15 * saturation;
    let rest = lean.tanh();
    // What is squeezed is given back in level, as the engineer would
    // turn the tape's output up: a driven tape is thicker, not quieter.
    let makeup = 1.0 + 0.3 * saturation;
    makeup * ((drive * input + lean).tanh() - rest) / (drive * (1.0 - rest * rest))
}

/// The two wobbles of a tape, slow and slower: rate in hertz, and depth
/// as a ratio of pitch (about one cent each). More than that and a held
/// note is heard to waver, which is unsettling rather than warm.
const WOW: [(f32, f64); 2] = [(0.4, 0.0006), (0.09, 0.0008)];

/// One frame of a recording, worn.
pub(crate) struct Worn {
    /// What was played, as the tape gives it back, for each side.
    pub music: [f32; 2],
    /// What the tape and the record add of their own, for each side: the
    /// hiss and the crackle.
    pub surface: [f32; 2],
}

pub(crate) struct Wear {
    rng: Rng,
    sample_rate: f32,
    /// How worn the tape and the record are.
    tape: Tape,
    tone: [Filter; 2],
    wow: [f32; 2],
    drift: f64,
    crackle: Noise,
    crackle_band: [Filter; 2],
    crackle_level: [f32; 2],
    crackle_fade: f32,
    hiss: [Pink; 2],
    /// What the driven tape made of each side at the last frame, over
    /// what went on it.
    shape: [f32; 2],
    /// For a tape that holds one player of a band rendered in tracks:
    /// the shape of the tape that holds them all, taken in place of its
    /// own, so that the players add up to the band.
    pub(crate) led: Option<[f32; 2]>,
}

impl Wear {
    /// `rng` is the chance the wobble starts from and the crackles fall
    /// by.
    pub(crate) fn new(mut rng: Rng, sample_rate: f32, tape: Tape) -> Self {
        // The hiss has a stream of chance of its own, so that a tape made
        // to hiss does not move the wobble or the crackles.
        let mut grain = Rng::new(0x7A9E_0F15);
        Self {
            tape,
            shape: [1.0; 2],
            led: None,
            hiss: [Pink::new(&mut grain), Pink::new(&mut grain)],
            sample_rate,
            tone: [0, 1].map(|_| Filter::new(tape.tone, 0.6, sample_rate)),
            wow: [rng.unit() as f32, rng.unit() as f32],
            drift: 1.0,
            crackle: Noise::new(&mut rng),
            crackle_band: [0, 1].map(|_| Filter::new(3_200.0, 0.9, sample_rate)),
            crackle_level: [0.0; 2],
            crackle_fade: 0.9,
            rng,
        }
    }

    /// Moves the tape and the record forward by `dt` seconds.
    pub(crate) fn control(&mut self, dt: f64) {
        let dt = dt as f32;
        let mut drift = 1.0;
        for (phase, (hertz, depth)) in self.wow.iter_mut().zip(WOW) {
            *phase = (*phase + hertz * dt).fract();
            drift += f64::from(self.tape.wow) * depth * f64::from((*phase * TAU).sin());
        }
        self.drift = drift;
        // A few crackles a second, most of them faint.
        if self.rng.unit() < f64::from(7.0 * dt) {
            let strength = self.rng.unit().powi(3) as f32;
            let side = self.rng.below(2);
            self.crackle_level[side] += strength;
            let milliseconds = self.rng.range(0.6, 2.5) as f32;
            self.crackle_fade = (-1.0 / (milliseconds * 0.001 * self.sample_rate)).exp();
        }
    }

    /// The speed of the tape against its own: what is read from it is
    /// read that much faster or slower, and its pitch bends with it.
    pub(crate) fn drift(&self) -> f64 {
        self.drift
    }

    /// What the tape made of each side at the last frame, as a ratio.
    pub(crate) fn shape(&self) -> [f32; 2] {
        self.shape
    }

    /// One frame. `played` is what goes on the tape, for each side.
    pub(crate) fn tick(&mut self, played: [f32; 2]) -> Worn {
        let spark = self.crackle.white();
        let mut music = [0.0f32; 2];
        let mut surface = [0.0f32; 2];
        for side in 0..2 {
            let taped = self.tone[side].tick(played[side]).low;
            let crackle = self.crackle_band[side]
                .tick(spark * self.crackle_level[side])
                .band;
            self.crackle_level[side] *= self.crackle_fade;
            music[side] = match self.led {
                Some(shape) => shape[side] * taped,
                None if self.tape.saturation > 0.0 => {
                    let driven = saturated(taped, self.tape.saturation);
                    // Too near silence to divide by, the tape gives back
                    // what it is turned up by.
                    self.shape[side] = if taped.abs() > 1e-9 {
                        driven / taped
                    } else {
                        1.0 + 0.3 * self.tape.saturation
                    };
                    driven
                }
                None => taped,
            };
            let mut wear = self.tape.crackle * CRACKLE_LEVEL * crackle;
            if self.tape.hiss > 0.0 {
                wear += self.tape.hiss * HISS_LEVEL * self.hiss[side].tick();
            }
            surface[side] = wear;
        }
        Worn { music, surface }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// A tape with a slight wobble, a dull top, a crackle, and nothing
    /// else.
    const PLAIN: Tape = Tape {
        wow: 1.0,
        saturation: 0.0,
        hiss: 0.0,
        crackle: 1.0,
        tone: 7_000.0,
        chorus: 0.0,
    };

    #[test]
    fn a_driven_tape_squeezes_what_is_loud_and_leaves_silence_alone() {
        assert_eq!(saturated(0.0, 0.8), 0.0);
        // A loud sound is held back against a quiet one, more so on a
        // tape driven harder, and never beyond the tape's own ceiling.
        let squeeze = |saturation: f32| saturated(0.6, saturation) / saturated(0.06, saturation);
        assert!(
            squeeze(0.3) < 9.0 && squeeze(0.8) < squeeze(0.3),
            "{}",
            squeeze(0.3)
        );
        for input in [-2.0, -0.5, 0.5, 2.0] {
            assert!(saturated(input, 1.0).abs() < 0.4, "{input}");
        }
        // Not quite the same either side of silence: that is its warmth.
        assert!(saturated(0.5, 0.8) != -saturated(-0.5, 0.8));
    }

    #[test]
    fn the_surface_comes_back_apart_from_what_was_played() {
        // Nothing is played: the tape hisses and the record crackles, and
        // none of it is in what the tape gives back of the music.
        let mut wear = Wear::new(
            Rng::new(3),
            RATE,
            Tape {
                saturation: 0.5,
                hiss: 0.5,
                ..PLAIN
            },
        );
        let (mut music, mut surface) = (0.0f32, 0.0f32);
        for frame in 0..96_000 {
            if frame % 32 == 0 {
                wear.control(32.0 / f64::from(RATE));
            }
            let worn = wear.tick([0.0; 2]);
            music += worn.music[0].abs() + worn.music[1].abs();
            surface += worn.surface[0].abs() + worn.surface[1].abs();
        }
        assert_eq!(music, 0.0);
        assert!(surface > 0.0, "{surface}");
        // And a clean pressing of a clean tape adds nothing at all.
        let mut clean = Wear::new(
            Rng::new(3),
            RATE,
            Tape {
                crackle: 0.0,
                ..PLAIN
            },
        );
        for frame in 0..96_000 {
            if frame % 32 == 0 {
                clean.control(32.0 / f64::from(RATE));
            }
            assert_eq!(clean.tick([0.0; 2]).surface, [0.0; 2]);
        }
    }

    #[test]
    fn a_tape_wobbles_by_a_cent_or_two_and_a_perfect_machine_not_at_all() {
        let furthest = |wow: f32| {
            let mut wear = Wear::new(Rng::new(5), RATE, Tape { wow, ..PLAIN });
            let mut furthest = 0.0f64;
            // Twenty seconds: the slower wobble goes round nearly twice.
            for _ in 0..30_000 {
                wear.control(32.0 / f64::from(RATE));
                furthest = furthest.max((wear.drift() - 1.0).abs());
            }
            furthest
        };
        assert_eq!(furthest(0.0), 0.0);
        // A cent is a ratio of 0.00058.
        let usual = furthest(1.0);
        assert!(usual > 0.0005 && usual < 0.0015, "{usual}");
    }
}
