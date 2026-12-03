//! Placement for headphones: a voice that circles the listener's head.
//!
//! What sells as « 8D audio » is three cues the ears use to place a source,
//! applied to a source that moves. A sound on the right reaches the right
//! ear first (up to 0.66 ms earlier), louder, and brighter, because the
//! head shadows the far ear and shadows high frequencies most. A sound
//! behind is duller in both ears. This module models the head as a sphere
//! and derives the three cues from the source's bearing.
//!
//! What is already mixed in stereo, the machines of a written piece or a
//! band, is not taken apart to be placed voice by voice: it is heard as a
//! whole from two places that do not move; see [`Pair`].
//!
//! It is a model, not a measured head: left and right are convincing, front
//! against back is only a hint. And it is for headphones only — over
//! loudspeakers each ear hears both channels and the time difference turns
//! into a colouration, which is why the engine keeps plain stereo as its
//! default.

use std::f64::consts::TAU;

/// The longest lead one ear has over the other, in seconds.
const EAR_LEAD_SECONDS: f64 = 0.00066;

/// How fast the cues follow the bearing, per frame. Slow enough that the
/// delay glides rather than steps.
const GLIDE: f32 = 0.002;

#[derive(Clone, Copy, Default)]
struct Ear {
    /// In frames, fractional.
    delay: f32,
    gain: f32,
    /// One-pole low-pass coefficient: `1` lets everything through.
    openness: f32,
}

pub(crate) struct Orbit {
    /// The bearing in turns: `0` straight ahead, `0.25` hard right.
    turn: f64,
    turns_per_second: f64,
    sample_rate: f64,
    line: Box<[f32]>,
    mask: usize,
    write: usize,
    /// Left, then right.
    now: [Ear; 2],
    aim: [Ear; 2],
    low: [f32; 2],
}

impl Orbit {
    pub(crate) fn new(turn: f64, turns_per_second: f64, sample_rate: f64) -> Self {
        let longest = (EAR_LEAD_SECONDS * sample_rate) as usize + 4;
        let size = longest.next_power_of_two();
        let mut orbit = Self {
            turn,
            turns_per_second,
            sample_rate,
            line: vec![0.0; size].into_boxed_slice(),
            mask: size - 1,
            write: 0,
            now: [Ear::default(); 2],
            aim: [Ear::default(); 2],
            low: [0.0; 2],
        };
        orbit.advance(0.0);
        orbit.now = orbit.aim;
        orbit
    }

    /// Puts the source at `turn` of its orbit. A source already there is
    /// left as it is; one that is moved is heard to go there, not to
    /// jump.
    pub(crate) fn face(&mut self, turn: f64) {
        if turn != self.turn {
            self.turn = turn;
            self.advance(0.0);
        }
    }

    /// Moves the source along its orbit by `dt` seconds and works out what
    /// each ear should now hear. Called at control rate, not per frame.
    pub(crate) fn advance(&mut self, dt: f64) {
        self.turn = (self.turn + self.turns_per_second * dt).rem_euclid(1.0);
        let bearing = self.turn * TAU;
        let frontness = 0.5 * (1.0 + bearing.cos());
        for (index, ear) in self.aim.iter_mut().enumerate() {
            let side = if index == 0 { -1.0 } else { 1.0 };
            // 1 when the source faces this ear, 0 when the head hides it.
            let exposure = 0.5 * (1.0 + side * bearing.sin());
            // The head only hides a sound from the ear on the far side:
            // an ear the source faces, or one it is level with, hears
            // all of it. The first model dulled both ears of a source
            // straight ahead and took 6 dB off the top of everything
            // placed, measured at 8 kHz.
            let open = (2.0 * exposure).min(1.0).powf(1.5);
            let cutoff = (2_000.0 + 16_000.0 * open) * (0.75 + 0.25 * frontness);
            *ear = Ear {
                delay: (EAR_LEAD_SECONDS * self.sample_rate * (1.0 - exposure)) as f32,
                gain: ((0.5 + 0.5 * exposure) * (0.85 + 0.15 * frontness)) as f32,
                openness: (1.0 - (-TAU * cutoff / self.sample_rate).exp()).min(1.0) as f32,
            };
        }
    }

    /// One mono frame in, one frame per ear out.
    // Three parallel pairs read at one index: clearer than a zip.
    #[allow(clippy::needless_range_loop)]
    pub(crate) fn tick(&mut self, input: f32) -> (f32, f32) {
        self.line[self.write] = input;
        let mut out = [0.0f32; 2];
        for index in 0..2 {
            let (now, aim) = (&mut self.now[index], self.aim[index]);
            now.delay += (aim.delay - now.delay) * GLIDE;
            now.gain += (aim.gain - now.gain) * GLIDE;
            now.openness += (aim.openness - now.openness) * GLIDE;

            let whole = now.delay as usize;
            let fraction = now.delay - whole as f32;
            let near = self.line[self.write.wrapping_sub(whole) & self.mask];
            let far = self.line[self.write.wrapping_sub(whole + 1) & self.mask];
            let delayed = near + (far - near) * fraction;

            self.low[index] += now.openness * (delayed - self.low[index]);
            out[index] = self.low[index] * now.gain;
        }
        self.write = (self.write + 1) & self.mask;
        (out[0], out[1])
    }
}

/// How much of one side reaches the far ear.
const ACROSS: f32 = 0.35;

/// Above this frequency the head hides a sound from the far ear.
const HIDDEN_ABOVE: f64 = 800.0;

/// Above this frequency a sound from behind is dulled, the ears facing
/// forwards.
const BEHIND_ABOVE: f64 = 5_500.0;

/// A stereo sound heard from two places that do not move, the same angle
/// either side of straight ahead: its left side from one, its right side
/// from the other.
///
/// This is how what is already mixed in stereo is placed for headphones.
/// Heard plain on headphones, each ear hears one side only, which no
/// sound in the world does, and the mix sits inside the head. Here each
/// side also reaches the far ear, as it would from a loudspeaker: later,
/// by the time sound takes to go round the head, and without its top,
/// which the head hides.
///
/// What crosses over to one ear is taken out of that ear's own side in
/// the same measure and at the same moment. A sound in the middle, the
/// same on both sides, is therefore left exactly as it was: what it gains
/// from across it loses from its own. Only what differs between the two
/// sides is moved. Done without that care, a sound in the middle arrives
/// twice a third of a millisecond apart and is hollowed out, by 4 dB
/// around 1 kHz when it was measured, which is too high a price for
/// breadth.
pub(crate) struct Pair {
    /// What each side has below [`HIDDEN_ABOVE`]: what crosses over.
    low: [f32; 2],
    split: f32,
    /// What crossed over, on its way round the head.
    line: Box<[[f32; 2]]>,
    write: usize,
    /// Frames it takes, whole and the rest.
    delay: (usize, f32),
    /// For a pair behind the listener: each ear's sound, dulled.
    dull: Option<([f32; 2], f32)>,
}

impl Pair {
    /// A pair `degrees` either side of straight ahead: 30 is where
    /// loudspeakers stand, 90 is beside the ears, beyond is behind.
    pub(crate) fn new(degrees: f64, sample_rate: f64) -> Self {
        // The further round, the longer the way to the far ear.
        let seconds = EAR_LEAD_SECONDS * degrees.to_radians().sin().abs();
        let frames = (seconds * sample_rate) as f32;
        let coefficient = |hertz: f64| (1.0 - (-TAU * hertz / sample_rate).exp()) as f32;
        Self {
            low: [0.0; 2],
            split: coefficient(HIDDEN_ABOVE),
            line: vec![[0.0; 2]; frames as usize + 3].into_boxed_slice(),
            write: 0,
            delay: (frames as usize, frames.fract()),
            dull: (degrees > 90.0).then(|| ([0.0; 2], coefficient(BEHIND_ABOVE))),
        }
    }

    pub(crate) fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.low[0] += self.split * (left - self.low[0]);
        self.low[1] += self.split * (right - self.low[1]);
        let size = self.line.len();
        self.line[self.write] = self.low;
        let at = |frames: usize| self.line[(self.write + size - frames) % size];
        let (near, far) = (at(self.delay.0), at(self.delay.0 + 1));
        let crossed = [
            near[0] + (far[0] - near[0]) * self.delay.1,
            near[1] + (far[1] - near[1]) * self.delay.1,
        ];
        self.write = (self.write + 1) % size;
        let mut out = (
            left + ACROSS * (crossed[1] - crossed[0]),
            right + ACROSS * (crossed[0] - crossed[1]),
        );
        if let Some((state, coefficient)) = &mut self.dull {
            state[0] += *coefficient * (out.0 - state[0]);
            state[1] += *coefficient * (out.1 - state[1]);
            out = (state[0], state[1]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    #[test]
    fn a_pair_is_heard_by_both_ears_and_keeps_the_middle_as_it_was() {
        let rms = |samples: &[f32]| {
            (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
        };
        let tone = |hertz: f32| {
            move |frame: usize| (frame as f32 * hertz / RATE as f32 * std::f32::consts::TAU).sin()
        };
        let heard = |degrees: f64, hertz: f32, left: f32, right: f32| {
            let mut pair = Pair::new(degrees, RATE);
            let (mut l, mut r) = (Vec::new(), Vec::new());
            for frame in 0..9_600 {
                let x = tone(hertz)(frame);
                let (a, b) = pair.tick(left * x, right * x);
                l.push(a);
                r.push(b);
            }
            (rms(&l[4_800..]), rms(&r[4_800..]))
        };
        // A sound in the middle is left exactly as it was, from the bass
        // to the top: nothing of it is hollowed out or dulled.
        for hertz in [110.0, 440.0, 1_300.0, 2_600.0, 6_000.0] {
            let plain = rms(&(4_800..9_600).map(tone(hertz)).collect::<Vec<f32>>());
            let (left, right) = heard(35.0, hertz, 1.0, 1.0);
            assert!((left - right).abs() < 1e-5, "{hertz}");
            assert!(
                (left / plain - 1.0).abs() < 1e-3,
                "{hertz}: {}",
                left / plain
            );
        }
        // A low sound on one side is heard by both ears, the near one
        // more: that is what takes it out of the head.
        let (near, far) = heard(35.0, 220.0, 1.0, 0.0);
        assert!(near > far && far > 0.3 * near, "{near} {far}");
        let (far, near) = heard(35.0, 220.0, 0.0, 1.0);
        assert!(near > far);
        // A high one stays on its side: the head hides it.
        let (near, far) = heard(35.0, 6_000.0, 1.0, 0.0);
        assert!(far < 0.1 * near, "{near} {far}");
        // The far ear hears it later, and later still from further round.
        let arrives = |degrees: f64| {
            let mut pair = Pair::new(degrees, RATE);
            let mut far = vec![pair.tick(1.0, 0.0).1];
            far.extend((0..200).map(|_| pair.tick(0.0, 0.0).1));
            far.iter().position(|s| s.abs() > 1e-4).unwrap()
        };
        assert!(arrives(35.0) >= 17 && arrives(90.0) > arrives(35.0));
        // From behind, the top is dulled in both ears.
        let (front, _) = heard(35.0, 8_000.0, 1.0, 1.0);
        let (behind, _) = heard(125.0, 8_000.0, 1.0, 1.0);
        assert!(behind < 0.8 * front, "{behind} {front}");
    }

    fn first_arrival(samples: &[f32]) -> usize {
        samples.iter().position(|s| s.abs() > 1e-4).unwrap()
    }

    #[test]
    fn a_source_on_the_right_reaches_the_right_ear_first_and_louder() {
        let mut orbit = Orbit::new(0.25, 0.0, RATE);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for frame in 0..200 {
            let (l, r) = orbit.tick(if frame == 0 { 1.0 } else { 0.0 });
            left.push(l);
            right.push(r);
        }
        let lead = first_arrival(&left) - first_arrival(&right);
        // 0.66 ms at 48 kHz is 31.7 frames.
        assert!((30..=33).contains(&lead), "lead of {lead} frames");
        let energy = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
        assert!(energy(&right) > 4.0 * energy(&left));
    }

    #[test]
    fn a_source_straight_ahead_is_the_same_in_both_ears() {
        let mut orbit = Orbit::new(0.0, 0.0, RATE);
        for frame in 0..200 {
            let (l, r) = orbit.tick((frame as f32 * 0.1).sin());
            assert!((l - r).abs() < 1e-6);
        }
    }

    #[test]
    fn the_orbit_carries_the_source_from_one_ear_to_the_other() {
        // Starts hard right, half a turn in two seconds.
        let mut orbit = Orbit::new(0.25, 0.25, RATE);
        let mut louder_right_at_start = false;
        let mut louder_left_at_end = false;
        let frames = 2 * RATE as usize;
        for frame in 0..frames {
            if frame % 32 == 0 {
                orbit.advance(32.0 / RATE);
            }
            let (l, r) = orbit.tick((frame as f32 * 0.05).sin());
            if frame == 2_000 {
                louder_right_at_start = orbit.now[1].gain > orbit.now[0].gain;
            }
            if frame == frames - 1 {
                louder_left_at_end = orbit.now[0].gain > orbit.now[1].gain;
            }
            assert!(l.is_finite() && r.is_finite());
        }
        assert!(louder_right_at_start && louder_left_at_end);
    }
}
