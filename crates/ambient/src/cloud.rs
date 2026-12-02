//! A cloud of grains: a sound's last few seconds, played back as many
//! short pieces of it at once.
//!
//! The cloud keeps what a sound has just played in a memory that goes
//! round. A grain is a short stretch of that memory, a quarter of a
//! second or so, faded in and out so that it has no edge; several of
//! them sound at any moment, each taken from a little further back or a
//! little nearer, each leaning a little to one side. Together they are
//! the sound with its time taken out: its colour held, its notes blurred
//! into one another.
//!
//! Grains of one held tone are that tone many times over, each at its
//! own point in its cycle, and what they add up to rises and falls as
//! one grain gives way to the next. With few grains, each on a side of
//! its own, that was heard as a flutter going from one ear to the other
//! several times a second. So there are eight at once, none far from the
//! middle, and a grain is long: what is left moves slowly, as two
//! oscillators a little apart do.
//!
//! Two things make it more than a blur. A grain may be played twice as
//! fast, an octave up, which is what glitters above a chord. And the
//! memory may be held: it then stops taking in what is played and keeps
//! what it has, so that a chord goes on as a cloud after its notes have
//! ended, for as long as it is held.
//!
//! What comes out is the grains alone, as a chorus gives its copies
//! alone: the sound itself stays where it is. The memory is made once,
//! where the machines are built, and which grain starts where is drawn
//! from a seeded chance of the cloud's own, so the same piece is the same
//! cloud every time.

use crate::piece::Patch;
use crate::rng::Rng;
use std::f32::consts::FRAC_PI_2;

/// Seconds of a sound the cloud remembers.
const MEMORY_SECONDS: f32 = 4.0;
/// How many grains may sound at once, and how many do on average: each
/// starts an eighth of a grain after the last, give or take.
const GRAINS: usize = 32;
const OVERLAP: f32 = 8.0;
/// How far from the middle a grain may lean, as a share of the way to
/// one side alone: enough for the cloud to be wide, too little for a
/// grain to be heard in one ear.
const LEAN: f32 = 0.2;
/// The shortest a grain is, in frames, whatever is asked.
const SHORTEST: f32 = 64.0;
/// Frames a grain keeps clear of where the memory is being written.
const CLEAR: f32 = 4.0;
/// What the grains are scaled by for each side of a full cloud to be
/// about as loud as each side of a full chorus, seven tenths of the
/// sound: eight grains at once, each about half on either side.
const CLOUD_LEVEL: f32 = 0.55;

/// How a cloud is set at this moment: its sound's `grain`, `scatter`,
/// `glitter` and `freeze`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shape {
    /// Seconds a grain lasts.
    pub size: f32,
    /// Seconds back in the memory, at the most, a grain is taken from.
    pub scatter: f32,
    /// The share of grains played an octave up.
    pub glitter: f32,
    /// How much of what it holds the memory keeps as it goes round: `0`
    /// takes in what is played, `1` holds what is there.
    pub freeze: f32,
}

impl Shape {
    /// How the cloud of a sound set so is set.
    pub(crate) fn of(patch: &Patch) -> Self {
        Self {
            size: patch.grain,
            scatter: patch.scatter,
            glitter: patch.glitter,
            freeze: patch.freeze,
        }
    }
}

/// One grain: where it reads in the memory, how fast, how far through
/// its length it is, and how much of it each side hears.
#[derive(Clone, Copy, Default)]
struct Grain {
    at: f64,
    step: f32,
    age: u32,
    length: u32,
    sides: (f32, f32),
}

pub(crate) struct Cloud {
    memory: Box<[f32]>,
    write: usize,
    grains: [Grain; GRAINS],
    chance: Rng,
    /// Frames until the next grain starts.
    wait: f32,
    sample_rate: f32,
}

impl Cloud {
    /// `which` tells the clouds of a piece apart, so that no two start
    /// their grains at the same moments.
    pub(crate) fn new(sample_rate: f32, which: u64) -> Self {
        Self {
            memory: vec![0.0; (MEMORY_SECONDS * sample_rate) as usize + 8].into_boxed_slice(),
            write: 0,
            grains: [Grain::default(); GRAINS],
            chance: Rng::new(0xC10D_0000_0000_0000 ^ which),
            wait: 0.0,
            sample_rate,
        }
    }

    /// One frame: takes in `input`, unless the memory is held, and gives
    /// the grains sounding now, for the left side and the right.
    pub(crate) fn tick(&mut self, input: f32, shape: &Shape) -> (f32, f32) {
        let size = self.memory.len();
        // Between holding and taking in, the two are mixed so that the
        // memory is as loud as the sound whatever the share: what is
        // played is laid over what was, which fades a little each time
        // round. Shares that summed to one would leave it quieter while
        // the hold comes on, and it would be held that way.
        let kept = shape.freeze.clamp(0.0, 1.0);
        let taken = (1.0 - kept * kept).sqrt();
        self.memory[self.write] = self.memory[self.write] * kept + input * taken;
        self.write = (self.write + 1) % size;

        self.wait -= 1.0;
        if self.wait <= 0.0 {
            let length = (shape.size * self.sample_rate).max(SHORTEST);
            // The next one an eighth of a grain on, half as soon or half
            // as late again: evenly spaced, the grains would hum at the
            // pace they start.
            self.wait += length / OVERLAP * (0.5 + self.chance.unit() as f32);
            let step = if (self.chance.unit() as f32) < shape.glitter {
                2.0
            } else {
                1.0
            };
            // A grain played faster than the sound was catches up with
            // where the memory is written: it starts far enough back
            // never to reach it. And none starts so far back that the
            // writing comes round to it.
            let nearest = length * (step - 1.0) + CLEAR;
            let furthest = size as f32 - length - 2.0 * CLEAR;
            let back = self.chance.unit() as f32 * shape.scatter * self.sample_rate;
            let back = (nearest + back).min(furthest);
            let lean = 0.5 + LEAN * (2.0 * self.chance.unit() as f32 - 1.0);
            let turn = lean * FRAC_PI_2;
            if let Some(grain) = self
                .grains
                .iter_mut()
                .find(|grain| grain.age >= grain.length)
            {
                *grain = Grain {
                    at: (self.write as f64 - f64::from(back)).rem_euclid(size as f64),
                    step,
                    age: 0,
                    length: length as u32,
                    sides: (turn.cos(), turn.sin()),
                };
            }
        }

        let (mut left, mut right) = (0.0f32, 0.0f32);
        for grain in &mut self.grains {
            if grain.age >= grain.length {
                continue;
            }
            // Faded in and out over its whole length, on a curve that
            // starts and ends level: no edge to click.
            let through = grain.age as f32 / grain.length as f32;
            let rise = 4.0 * through * (1.0 - through);
            let fade = rise * rise;
            let whole = grain.at as usize;
            let part = (grain.at - whole as f64) as f32;
            let (here, next) = (self.memory[whole % size], self.memory[(whole + 1) % size]);
            let value = fade * (here + (next - here) * part);
            left += value * grain.sides.0;
            right += value * grain.sides.1;
            grain.at += f64::from(grain.step);
            if grain.at >= size as f64 {
                grain.at -= size as f64;
            }
            grain.age += 1;
        }
        (CLOUD_LEVEL * left, CLOUD_LEVEL * right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    fn shape() -> Shape {
        Shape {
            size: 0.25,
            scatter: 0.5,
            glitter: 0.0,
            freeze: 0.0,
        }
    }

    /// The cloud of a tone of `hertz` held for `fed` seconds and then
    /// stopped: what each side gives from `from` to `to` seconds.
    fn cloud_of(hertz: f32, fed: f32, shape: &Shape, from: f32, to: f32) -> Vec<(f32, f32)> {
        let mut cloud = Cloud::new(RATE, 1);
        let mut heard = Vec::new();
        for frame in 0..(to * RATE) as usize {
            let seconds = frame as f32 / RATE;
            let input = if seconds < fed {
                (TAU * hertz * seconds).sin()
            } else {
                0.0
            };
            let out = cloud.tick(input, shape);
            if seconds >= from {
                heard.push(out);
            }
        }
        heard
    }

    fn loudness(heard: &[(f32, f32)]) -> (f32, f32) {
        let sum = heard.iter().fold((0.0f32, 0.0f32), |sum, frame| {
            (sum.0 + frame.0 * frame.0, sum.1 + frame.1 * frame.1)
        });
        (
            (sum.0 / heard.len() as f32).sqrt(),
            (sum.1 / heard.len() as f32).sqrt(),
        )
    }

    /// How strong the tone at `hertz` is in the left side of `heard`.
    fn tone(heard: &[(f32, f32)], hertz: f32) -> f32 {
        let (mut real, mut imaginary) = (0.0f64, 0.0f64);
        for (frame, value) in heard.iter().enumerate() {
            let angle = std::f64::consts::TAU * f64::from(hertz) * frame as f64 / f64::from(RATE);
            real += f64::from(value.0) * angle.cos();
            imaginary += f64::from(value.0) * angle.sin();
        }
        (2.0 * (real * real + imaginary * imaginary).sqrt() / heard.len() as f64) as f32
    }

    #[test]
    fn a_cloud_is_about_as_loud_each_side_as_a_chorus() {
        // A tone of full size is 0.707 strong; seven tenths of it, 0.5.
        let (left, right) = loudness(&cloud_of(330.0, 8.0, &shape(), 2.0, 8.0));
        assert!((0.38..0.62).contains(&left), "{left}");
        assert!((0.38..0.62).contains(&right), "{right}");
    }

    #[test]
    fn a_cloud_dies_with_its_sound_unless_its_memory_is_held() {
        // Fed two seconds, then nothing: four seconds on, the memory has
        // gone round and holds silence.
        let gone = loudness(&cloud_of(330.0, 2.0, &shape(), 7.0, 9.0));
        assert!(gone.0 < 1e-4 && gone.1 < 1e-4, "{gone:?}");
        // Held from the start it takes nothing in at all.
        let held = Shape {
            freeze: 1.0,
            ..shape()
        };
        let deaf = loudness(&cloud_of(330.0, 2.0, &held, 0.0, 2.0));
        assert_eq!(deaf, (0.0, 0.0));
        // Held once it has heard the tone, it goes on with it.
        let mut cloud = Cloud::new(RATE, 1);
        let mut late = Vec::new();
        for frame in 0..(12.0 * RATE) as usize {
            let seconds = frame as f32 / RATE;
            let input = if seconds < 5.0 {
                (TAU * 330.0 * seconds).sin()
            } else {
                0.0
            };
            let now = if seconds < 4.5 { shape() } else { held };
            let out = cloud.tick(input, &now);
            if seconds >= 10.0 {
                late.push(out);
            }
        }
        let kept = loudness(&late);
        assert!(kept.0 > 0.3 && kept.1 > 0.3, "{kept:?}");
    }

    #[test]
    fn a_memory_held_little_by_little_is_as_loud_as_one_held_at_once() {
        // Noise, so that what is laid over what was is not the same
        // tone in or out of step with itself.
        let held = |seconds_to_hold: f32| -> f32 {
            let mut cloud = Cloud::new(RATE, 1);
            let mut noise = Rng::new(7);
            let mut power = 0.0f32;
            for frame in 0..(16.0 * RATE) as usize {
                let seconds = frame as f32 / RATE;
                let input = noise.unit() as f32 * 2.0 - 1.0;
                let freeze = ((seconds - 6.0) / seconds_to_hold).clamp(0.0, 1.0);
                let out = cloud.tick(input, &Shape { freeze, ..shape() });
                if seconds >= 12.0 {
                    power += out.0 * out.0 + out.1 * out.1;
                }
            }
            power.sqrt()
        };
        let ratio = held(4.0) / held(0.001);
        assert!((0.85..1.18).contains(&ratio), "{ratio}");
    }

    #[test]
    fn grains_that_glitter_are_an_octave_up() {
        let plain = cloud_of(330.0, 8.0, &shape(), 2.0, 8.0);
        let bright = Shape {
            glitter: 0.5,
            ..shape()
        };
        let glittering = cloud_of(330.0, 8.0, &bright, 2.0, 8.0);
        assert!(tone(&plain, 660.0) < 0.01, "{}", tone(&plain, 660.0));
        // Grains start anywhere in the tone, so they do not add up to a
        // steady one: it is their strength over time that says they are
        // there, and at which pitch.
        let around = |heard: &[(f32, f32)], hertz: f32| -> f32 {
            heard
                .chunks(2_400)
                .map(|chunk| tone(chunk, hertz))
                .sum::<f32>()
                / (heard.len() / 2_400) as f32
        };
        assert!(around(&glittering, 660.0) > 0.08);
        assert!(around(&plain, 660.0) < 0.02);
        assert!(around(&plain, 330.0) > 0.15);
    }

    #[test]
    fn a_cloud_does_not_flutter_from_one_ear_to_the_other() {
        // A pure tone held, as grains, which is the worst there is: how
        // far the balance of the two sides wanders, in decibels, from
        // one fiftieth of a second to the next. Four short grains each
        // on a side of its own wandered by four decibels at each step.
        let heard = cloud_of(330.0, 12.0, &shape(), 2.0, 12.0);
        let balance: Vec<f32> = heard
            .chunks(960)
            .map(|chunk| {
                let (left, right) = loudness(chunk);
                20.0 * (left.max(1e-6) / right.max(1e-6)).log10()
            })
            .collect();
        let steps: f32 = balance
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .sum::<f32>()
            / (balance.len() - 1) as f32;
        assert!(steps < 1.5, "{steps}");
        // And it is still a wide sound: the sides are not one.
        let apart = heard
            .iter()
            .map(|frame| (frame.0 - frame.1).powi(2))
            .sum::<f32>()
            .sqrt();
        assert!(apart > 1.0, "{apart}");
    }

    #[test]
    fn the_same_cloud_twice_is_the_same_to_the_bit() {
        let once = cloud_of(220.0, 3.0, &shape(), 0.0, 3.0);
        let again = cloud_of(220.0, 3.0, &shape(), 0.0, 3.0);
        assert!(once == again);
    }
}
