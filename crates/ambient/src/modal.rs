//! Struck things: bars, tines, bowls and skins, made as they sound.
//!
//! A struck object rings at a few frequencies of its own, its *modes*,
//! each dying away at its own pace. What strikes it is a short push: the
//! softer the mallet, the longer the push, and the fewer of the high modes
//! it wakes. That is the whole of this module: a [`Body`] is a table of
//! modes and a mallet, and a [`Struck`] note is one push sent through one
//! resonator a mode.
//!
//! Nothing here is drawn by chance from the engine's own stream: the
//! little noise a blow carries comes from a stream of its own, so that an
//! instrument added to a piece never shifts what the others play.

use crate::dsp::Noise;
use crate::groove::Drum;
use crate::rng::Rng;
use crate::tuning::Tuning;
use std::f32::consts::{PI, TAU};

/// How many modes a body may have.
const MODES: usize = 6;

/// A mode: its frequency as a multiple of the note's, how strongly a blow
/// wakes it, and how long it rings against the lowest one.
type Mode = (f32, f32, f32);

const NO_MODE: Mode = (0.0, 0.0, 0.0);

/// What a struck instrument is made of.
#[derive(Debug, PartialEq)]
pub(crate) struct Body {
    modes: [Mode; MODES],
    /// How long the blow lasts at a middling strength, in cycles of the
    /// note: the hardness of the mallet. A long push leaves the high
    /// modes asleep; a push of one cycle wakes nothing above the note.
    blow: f32,
    /// How much of the blow is noise rather than a clean push: skin under
    /// a hand, against a mallet on a bar.
    rough: f32,
    /// How much of the blow is heard as it is, beside what it wakes: the
    /// slap of a hand on a skin. A mallet on a bar has none.
    slap: f32,
    /// How long the lowest mode rings, as a share of the time the part
    /// gives a note: wood is short, metal long. At `1` the note has all
    /// but died when that time is up.
    ring: f32,
    /// How loud it is against the engine's other instruments at the same
    /// level, set by measuring the same part on each.
    level: f32,
}

/// The struck instruments a part can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Struck {
    /// Wooden bars under a soft mallet: a round note that is soon gone.
    Marimba,
    /// Metal bars: the same tuning as the marimba, ringing on.
    Vibes,
    /// A thumbed tine over a small box: a clear note under a high chirp.
    Kalimba,
    /// A singing bowl: partials out of tune with one another, each a pair
    /// that beats slowly.
    Bowl,
}

// A bar is tuned by its maker so that its second mode is two octaves up
// and its third a little over three: the note is clear, unlike a bell's.
const MARIMBA: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (4.0, 0.3, 0.3),
        (9.9, 0.1, 0.12),
        NO_MODE,
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.35,
    rough: 0.05,
    slap: 0.0,
    ring: 0.2,
    level: 1.05,
};

const VIBES: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (4.0, 0.28, 0.55),
        (10.0, 0.1, 0.25),
        NO_MODE,
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.25,
    rough: 0.02,
    slap: 0.0,
    ring: 0.6,
    level: 0.65,
};

// A tine held at one end rings far above its note, at ratios nothing
// tuned would choose; the box under it adds an octave.
const KALIMBA: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (2.0, 0.1, 0.5),
        (6.27, 0.22, 0.2),
        (17.55, 0.06, 0.08),
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.12,
    rough: 0.08,
    slap: 0.0,
    ring: 0.3,
    level: 0.85,
};

// Each partial of a bowl is two, a hair apart, since no bowl is perfectly
// round: they beat against each other, which is the slow wobble of it.
const BOWL: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (1.0035, 0.7, 1.0),
        (2.71, 0.55, 0.7),
        (2.722, 0.4, 0.7),
        (5.15, 0.25, 0.4),
        (8.25, 0.1, 0.22),
    ],
    blow: 0.3,
    rough: 0.04,
    slap: 0.0,
    ring: 1.6,
    level: 0.36,
};

impl Struck {
    /// All of them, in the order a piece's reference lists them. Their
    /// names are with the other instruments', in `instrument`.
    pub(crate) const ALL: [Self; 4] = [Self::Marimba, Self::Vibes, Self::Kalimba, Self::Bowl];

    fn body(self) -> &'static Body {
        match self {
            Self::Marimba => &MARIMBA,
            Self::Vibes => &VIBES,
            Self::Kalimba => &KALIMBA,
            Self::Bowl => &BOWL,
        }
    }
}

// The modes of a round skin, which are not harmonics: a drum has a pitch
// one can hum and no note one can name.
//
// The low stroke of a hand drum: the palm on the middle of the skin.
const DOUM: (f32, Body) = (
    82.0,
    Body {
        modes: [
            (1.0, 1.0, 1.0),
            (1.59, 0.45, 0.55),
            (2.14, 0.25, 0.4),
            (2.3, 0.2, 0.4),
            (2.65, 0.12, 0.3),
            (2.92, 0.08, 0.3),
        ],
        blow: 0.33,
        rough: 0.15,
        slap: 0.04,
        ring: 0.16,
        level: 1.1,
    },
);

// The high stroke: a finger on the rim, which wakes the upper modes and
// leaves the lowest nearly still.
const TEK: (f32, Body) = (
    520.0,
    Body {
        modes: [
            (1.0, 0.25, 1.0),
            (1.59, 0.6, 0.9),
            (2.14, 1.0, 0.8),
            (2.65, 0.7, 0.6),
            (3.16, 0.5, 0.5),
            (3.6, 0.35, 0.4),
        ],
        blow: 0.12,
        rough: 0.5,
        slap: 0.3,
        ring: 0.07,
        level: 0.9,
    },
);

// The same stroke with the other hand, lighter and stopped short.
const KA: (f32, Body) = (
    610.0,
    Body {
        modes: [
            (1.0, 0.3, 1.0),
            (1.59, 0.7, 0.9),
            (2.14, 0.9, 0.7),
            (2.65, 0.6, 0.5),
            (3.16, 0.35, 0.4),
            NO_MODE,
        ],
        blow: 0.2,
        rough: 0.6,
        slap: 0.4,
        ring: 0.03,
        level: 0.8,
    },
);

/// How long the slap of a hand lasts, in seconds.
const SLAP_SECONDS: f32 = 0.006;

/// One resonator: a mode ringing.
#[derive(Clone, Copy, Default)]
struct Ringing {
    /// The two numbers that make it ring at its frequency and die away
    /// at its pace.
    turn: f32,
    fade: f32,
    /// How much of the blow reaches it.
    gain: f32,
    /// Its last two values.
    past: [f32; 2],
}

/// One note: a blow, and the modes it woke.
#[derive(Clone, Copy, Default)]
struct Note {
    modes: [Ringing; MODES],
    /// The blow still to come: its frames left, its length, its strength,
    /// and how much of it is noise.
    left: u32,
    length: u32,
    strength: f32,
    rough: f32,
    /// The slap still heard, and what is left of it a frame later.
    slap: f32,
    slap_fade: f32,
    /// Frames to wait before the blow lands.
    wait: u32,
    /// Frames until the note is taken for silent, and how loud it is
    /// reckoned to be meanwhile, to choose which note to give up.
    life: u32,
    span: u32,
    /// Where it is heard, left and right.
    side: [f32; 2],
}

impl Note {
    /// Sets the note ringing at `hertz`. `ring` is how long its lowest
    /// mode takes to fall to a third of itself, in seconds.
    fn strike(
        &mut self,
        body: &Body,
        hertz: f32,
        strength: f32,
        ring: f32,
        wait: u32,
        sample_rate: f32,
    ) {
        let strength = strength.clamp(0.0, 1.5);
        for (mode, (ratio, gain, share)) in self.modes.iter_mut().zip(body.modes) {
            let pitch = ratio * hertz;
            // A mode too high to be made is left out, not folded back.
            if gain <= 0.0 || pitch >= 0.45 * sample_rate {
                *mode = Ringing::default();
                continue;
            }
            let angle = TAU * pitch / sample_rate;
            let keep = (-1.0 / (ring * share * sample_rate).max(1.0)).exp();
            *mode = Ringing {
                turn: 2.0 * keep * angle.cos(),
                fade: -keep * keep,
                // So that a clean blow gives the mode its own gain,
                // whatever its pitch.
                gain: gain * angle.sin(),
                past: [0.0; 2],
            };
        }
        // A harder blow is a shorter one: it is brighter, not only louder.
        let seconds = body.blow / hertz * (1.5 - 0.8 * strength.min(1.0));
        self.length = ((seconds * sample_rate) as u32).max(2);
        self.left = self.length;
        self.strength = strength * body.level;
        self.rough = body.rough;
        self.slap = self.strength * body.slap;
        self.slap_fade = (-1.0 / (SLAP_SECONDS * sample_rate)).exp();
        self.wait = wait;
        // Seven times that fall is below anything heard.
        self.span = wait + self.length + (7.0 * ring * sample_rate) as u32;
        self.life = self.span;
    }

    fn tick(&mut self, noise: &mut Noise) -> f32 {
        if self.life == 0 {
            return 0.0;
        }
        self.life -= 1;
        if self.wait > 0 {
            self.wait -= 1;
            return 0.0;
        }
        let push = if self.left > 0 {
            // A rounded push whose whole comes to one, so that a long
            // blow is a duller one and not a louder one.
            let at = (self.length - self.left) as f32 / self.length as f32;
            self.left -= 1;
            let shape = (1.0 - (TAU * at).cos()) / self.length as f32;
            let grain = 1.0 - self.rough + self.rough * 1.7 * noise.white();
            self.strength * shape * grain
        } else {
            0.0
        };
        let mut sum = 0.0;
        if self.slap > 1e-5 {
            sum += self.slap * noise.white();
            self.slap *= self.slap_fade;
        }
        for mode in &mut self.modes {
            if mode.gain == 0.0 {
                continue;
            }
            let value = mode.gain * push + mode.turn * mode.past[0] + mode.fade * mode.past[1];
            mode.past = [value, mode.past[0]];
            sum += value;
        }
        sum
    }

    /// How much of the note is left, from `1` just struck to `0` gone.
    fn left(&self) -> f32 {
        if self.span == 0 {
            0.0
        } else {
            self.life as f32 / self.span as f32
        }
    }
}

/// How many notes of a struck instrument may ring at once.
const NOTES: usize = 10;

/// How far a part's level is from the strength of a blow: a part at the
/// usual `0.1` is struck at a middling strength.
const STRIKE: f32 = 5.0;

/// The seed of the stream a blow's noise is drawn from.
const GRAIN: u64 = 0x5EED_0FAB_1055;

/// A struck instrument, played by a part.
pub(crate) struct Modal {
    tuning: Tuning,
    body: &'static Body,
    notes: [Note; NOTES],
    noise: Noise,
    sample_rate: f32,
}

impl Modal {
    pub(crate) fn new(struck: Struck, sample_rate: f64) -> Self {
        Self {
            tuning: Tuning::EQUAL,
            body: struck.body(),
            notes: [Note::default(); NOTES],
            noise: Noise::new(&mut Rng::new(GRAIN)),
            sample_rate: sample_rate as f32,
        }
    }

    /// Puts the instrument in the piece's tuning.
    pub(crate) fn set_tuning(&mut self, tuning: Tuning) {
        self.tuning = tuning;
    }

    /// Strikes a note. `level` is the part's; `hold`, in seconds, is how
    /// long the part lets a note ring, of which each body takes its share.
    pub(crate) fn play(&mut self, note: i32, level: f32, hold: f64) {
        // The note nearest to gone gives way.
        let Some(free) = self
            .notes
            .iter_mut()
            .min_by(|a, b| a.left().total_cmp(&b.left()))
        else {
            return;
        };
        let hertz = 440.0 * 2f32.powf((note - 69) as f32 / 12.0) * self.tuning.bend(note);
        // Low bars ring longer than high ones, on any such instrument.
        let pitch = (261.6 / hertz).powf(0.35).clamp(0.5, 2.0);
        // A third of the time given is the time to fall to a third: at
        // the end of it the note is some thirty decibels down.
        let ring = self.body.ring * hold.max(0.2) as f32 * pitch / 3.0;
        free.strike(self.body, hertz, STRIKE * level, ring, 0, self.sample_rate);
        // Low notes to the left and high ones to the right, a little, as
        // the player sees the bars.
        let place = (0.5 + (note - 66) as f32 / 96.0).clamp(0.25, 0.75);
        free.side = [(place * PI / 2.0).cos(), (place * PI / 2.0).sin()];
    }

    pub(crate) fn tick(&mut self) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        for note in &mut self.notes {
            let value = note.tick(&mut self.noise);
            out.0 += note.side[0] * value;
            out.1 += note.side[1] * value;
        }
        out
    }
}

/// A hand drum, for the grids of a written piece: the low stroke where a
/// kit has its kick, the high one where it has its snare, and the light
/// one where it has its hat.
pub(crate) struct HandDrum {
    strokes: [Note; 3],
    noise: Noise,
    sample_rate: f32,
}

impl HandDrum {
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            strokes: [Note::default(); 3],
            noise: Noise::new(&mut Rng::new(GRAIN ^ 1)),
            sample_rate,
        }
    }

    /// A stroke, `late` seconds from now.
    pub(crate) fn play(&mut self, drum: Drum, velocity: f32, late: f64) {
        let (index, (hertz, body)) = match drum {
            Drum::Kick => (0, &DOUM),
            Drum::Snare => (1, &TEK),
            Drum::Hat | Drum::HatPedal => (2, &KA),
            // A hand drum has three strokes, and none of these.
            Drum::Clap | Drum::Open | Drum::Crash => return,
        };
        let wait = (late.max(0.0) * f64::from(self.sample_rate)) as u32;
        // A harder stroke tightens the skin under the hand: it rings a
        // little higher.
        let hertz = hertz * (1.0 + 0.04 * (velocity - 0.6));
        self.strokes[index].strike(body, hertz, velocity, body.ring, wait, self.sample_rate);
    }

    /// One frame of each stroke: low, high, light.
    pub(crate) fn tick(&mut self) -> [f32; 3] {
        let mut out = [0.0; 3];
        for (value, stroke) in out.iter_mut().zip(&mut self.strokes) {
            *value = stroke.tick(&mut self.noise);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// How strongly `sound` holds the frequency `hertz`.
    fn held(sound: &[f32], hertz: f32) -> f32 {
        let (mut real, mut imaginary) = (0.0f64, 0.0f64);
        for (index, value) in sound.iter().enumerate() {
            let angle = f64::from(TAU * hertz) * index as f64 / RATE;
            real += f64::from(*value) * angle.cos();
            imaginary += f64::from(*value) * angle.sin();
        }
        (real.hypot(imaginary) / sound.len() as f64) as f32
    }

    fn played(struck: Struck, note: i32, level: f32, hold: f64, seconds: f64) -> Vec<f32> {
        let mut modal = Modal::new(struck, RATE);
        modal.play(note, level, hold);
        (0..(seconds * RATE) as usize)
            .map(|_| {
                let (left, right) = modal.tick();
                left + right
            })
            .collect()
    }

    fn loudness(sound: &[f32]) -> f32 {
        (sound.iter().map(|value| value * value).sum::<f32>() / sound.len() as f32).sqrt()
    }

    #[test]
    fn a_struck_note_rings_at_its_modes_and_at_nothing_between() {
        // A4 on the vibraphone: the note, two octaves above it, and
        // nothing at the octave, which a string would have.
        let sound = played(Struck::Vibes, 69, 0.1, 4.0, 0.5);
        let (note, octave, second) = (
            held(&sound, 440.0),
            held(&sound, 880.0),
            held(&sound, 1760.0),
        );
        assert!(note > 20.0 * octave, "{note} {octave}");
        assert!(second > 5.0 * octave, "{second} {octave}");
        assert!(note > second);
        // Every body gives the note asked for before anything else.
        for struck in Struck::ALL {
            let sound = played(struck, 60, 0.1, 3.0, 0.4);
            let note = held(&sound, 261.63);
            for other in [200.0, 300.0, 392.0] {
                assert!(note > 8.0 * held(&sound, other), "{struck:?} at {other}");
            }
        }
    }

    #[test]
    fn wood_is_gone_while_metal_still_rings() {
        let tail = |struck: Struck| {
            let sound = played(struck, 60, 0.1, 3.0, 2.0);
            let half = sound.len() / 2;
            loudness(&sound[half..]) / loudness(&sound[..half / 8])
        };
        let (wood, metal, bowl) = (
            tail(Struck::Marimba),
            tail(Struck::Vibes),
            tail(Struck::Bowl),
        );
        assert!(wood < 0.02, "{wood}");
        assert!(metal > 4.0 * wood, "{metal} {wood}");
        assert!(bowl > metal, "{bowl} {metal}");
        // The part's hold is how long a note rings: a longer one lasts.
        let short = played(Struck::Vibes, 60, 0.1, 1.0, 2.0);
        let long = played(Struck::Vibes, 60, 0.1, 6.0, 2.0);
        let end = |sound: &[f32]| loudness(&sound[sound.len() * 3 / 4..]);
        assert!(end(&long) > 5.0 * end(&short));
    }

    #[test]
    fn a_harder_blow_is_brighter_and_not_only_louder() {
        let share = |level: f32| {
            let sound = played(Struck::Marimba, 57, level, 3.0, 0.3);
            held(&sound, 4.0 * 220.0) / held(&sound, 220.0)
        };
        assert!(
            share(0.16) > 1.15 * share(0.04),
            "{} {}",
            share(0.16),
            share(0.04)
        );
        let soft = loudness(&played(Struck::Marimba, 57, 0.04, 3.0, 0.3));
        let hard = loudness(&played(Struck::Marimba, 57, 0.16, 3.0, 0.3));
        assert!(hard > 2.0 * soft);
    }

    #[test]
    fn a_struck_instrument_is_silent_until_played_and_falls_silent_again() {
        let mut modal = Modal::new(Struck::Kalimba, RATE);
        assert_eq!(modal.tick(), (0.0, 0.0));
        modal.play(72, 0.1, 1.0);
        let peak = (0..4_800).fold(0.0f32, |peak, _| peak.max(modal.tick().0.abs()));
        assert!(peak > 0.01 && peak < 1.0, "{peak}");
        for _ in 0..(8.0 * RATE) as usize {
            modal.tick();
        }
        assert_eq!(modal.tick(), (0.0, 0.0));
        // More notes than it can hold at once do no harm: the oldest go.
        for note in 48..72 {
            modal.play(note, 0.1, 2.0);
            modal.tick();
        }
        let peak = (0..4_800).fold(0.0f32, |peak, _| peak.max(modal.tick().0.abs()));
        assert!(peak.is_finite() && peak < 10.0, "{peak}");
    }

    #[test]
    fn the_three_strokes_of_a_hand_drum_are_low_high_and_short() {
        let stroke = |drum: Drum, velocity: f32| -> Vec<f32> {
            let mut hand = HandDrum::new(RATE as f32);
            hand.play(drum, velocity, 0.0);
            let index = match drum {
                Drum::Kick => 0,
                Drum::Snare => 1,
                _ => 2,
            };
            (0..(0.5 * RATE) as usize)
                .map(|_| hand.tick()[index])
                .collect()
        };
        let centre = |sound: &[f32]| {
            let bands = [60.0, 90.0, 150.0, 250.0, 400.0, 650.0, 1000.0, 1600.0];
            let weights: Vec<f32> = bands.iter().map(|hz| held(sound, *hz)).collect();
            let total: f32 = weights.iter().sum();
            bands
                .iter()
                .zip(&weights)
                .map(|(hz, weight)| hz * weight)
                .sum::<f32>()
                / total
        };
        let (doum, tek, ka) = (
            stroke(Drum::Kick, 0.6),
            stroke(Drum::Snare, 0.6),
            stroke(Drum::Hat, 0.6),
        );
        assert!(
            centre(&tek) > 3.0 * centre(&doum),
            "{} {}",
            centre(&tek),
            centre(&doum)
        );
        // The low stroke rings longest and the light one is stopped short.
        let late = |sound: &[f32]| loudness(&sound[4_800..9_600]) / loudness(&sound[..2_400]);
        assert!(late(&doum) > late(&tek) && late(&tek) > late(&ka));
        // A stroke asked late lands late, and the others stay silent.
        let mut hand = HandDrum::new(RATE as f32);
        hand.play(Drum::Kick, 0.6, 0.01);
        let early: f32 = (0..470).map(|_| hand.tick()[0].abs()).sum();
        assert_eq!(early, 0.0);
        let after = (0..2_400).fold([0.0f32; 3], |mut sum, _| {
            let frame = hand.tick();
            for (total, value) in sum.iter_mut().zip(frame) {
                *total += value.abs();
            }
            sum
        });
        assert!(after[0] > 0.0 && after[1] == 0.0 && after[2] == 0.0);
    }
}
