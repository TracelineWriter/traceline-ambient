//! The finishing of a render: what is done to a piece once it is mixed, so
//! that it leaves at the loudness records are heard at and never past the
//! level a player can reproduce.
//!
//! Three stages, in the order a mastering desk has them:
//!
//! 1. a *glue* compressor, slow and gentle, that leans on the loudest
//!    passages and leaves the rest alone;
//! 2. a gain, the same from the first second to the last, that brings the
//!    whole to a target loudness;
//! 3. a limiter that sees a peak coming and turns it down before it
//!    arrives, rather than flattening it.
//!
//! Music with drums asks for a fourth, between the last two: a drum's
//! peak turned down takes the whole mix with it, and with a drum on every
//! beat a loud master is heard to dip on every beat. With `clip`, so many
//! decibels of a peak are flattened instead, for the few milliseconds it
//! lasts, and the limiter answers only what passes that.
//!
//! Loudness is measured the way broadcasters and streaming services do
//! (ITU-R BS.1770: the ear's weighting, and a gate that leaves silences
//! out), in LUFS. Peaks are measured between the samples as well as on
//! them, since that is where a converter overloads: decibels "true peak".
//!
//! None of this is in the engine: a piece played live sounds as it always
//! did. Finishing needs to know how loud the whole piece is before it
//! plays the first note, so it works on a render, which it hears more
//! than once; see [`finish`]. One gain for a whole render is also what
//! keeps an album's quiet parts quieter than its loud ones.

use crate::dsp::flatten;
use std::collections::VecDeque;
use std::f64::consts::PI;

/// How a render is finished.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finish {
    /// The loudness aimed for, in LUFS. Streaming services play
    /// everything near `-14`; a quieter master (`-16`, `-18`) keeps more
    /// of its peaks.
    pub loudness: f64,
    /// The level no peak may pass, in decibels true peak. `-1` leaves
    /// room for what a lossy encoding adds.
    pub ceiling: f64,
    /// How much the compressor leans on loud passages, from `0`, not at
    /// all, to `1`: what passes its threshold comes out half as far
    /// above it.
    pub glue: f64,
    /// How many decibels of a peak are flattened rather than turned
    /// down. `0`, none, is the limiter alone; three or four keep a loud
    /// master with drums from dipping on each of them.
    pub clip: f64,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            loudness: -14.0,
            ceiling: -1.0,
            glue: 0.5,
            clip: 0.0,
        }
    }
}

/// What finishing did, for whoever asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finished {
    /// The loudness of the render as the engine gave it, in LUFS.
    pub before: f64,
    /// Its loudness once finished.
    pub after: f64,
    /// The gain applied to the whole, in decibels.
    pub gain: f64,
    /// The highest peak of the result, in decibels true peak.
    pub peak: f64,
    /// The most the limiter turned a peak down, in decibels. A few are
    /// not heard; past six or so the target loudness is more than the
    /// piece can give without being squeezed.
    pub limited: f64,
}

/// The compressor leans on what is louder than the piece as a whole. It
/// starts to over a stretch this wide, in decibels, around that loudness.
const GLUE_KNEE: f64 = 6.0;

/// Seconds for the compressor to answer a passage that gets louder, and
/// to let go of one that has passed. Slow on purpose: it follows phrases,
/// not notes.
const GLUE_ATTACK: f64 = 0.08;
const GLUE_RELEASE: f64 = 0.6;

/// Seconds over which the energy is averaged before the compressor
/// follows it. Without this it would follow each swing of a low note, and
/// a gain that moves a hundred times a second is distortion.
const GLUE_MEAN: f64 = 0.025;

/// Seconds the limiter sees ahead, and seconds it takes to let go.
const LIMIT_AHEAD: f64 = 0.005;
const LIMIT_RELEASE: f64 = 0.25;

/// Where a flattened peak starts to bend, as a share of the level it is
/// flattened to, and how far under the ceiling that level is, as a ratio:
/// a flattened peak rises again a little between its samples, and this
/// is the room left for it.
const FLATTEN_KNEE: f32 = 0.75;
const FLATTEN_ROOM: f32 = 0.944;

/// How many times finer than the samples a peak is flattened, and how
/// many frames each side the curve between them is rebuilt from.
///
/// Flattened sample by sample, a peak rises again between its samples,
/// by decibels when something bright rides on it, and what the flattening
/// adds above half the sample rate folds back under it as tones that
/// belong to no note. So the curve is rebuilt four times finer, flattened
/// there, and only what the flattening took is brought back down, through
/// a filter that keeps what the samples can hold.
const FLATTEN_OVER: usize = 4;
const FLATTEN_SIDE: usize = 6;
const FLATTEN_TAPS: usize = 2 * FLATTEN_SIDE;
const FLATTEN_DOWN: usize = FLATTEN_TAPS * FLATTEN_OVER + 1;

/// How many times over a peak is flattened. The filter that brings back
/// what was taken rounds its corners, so a little of the peak is left
/// standing after one pass; each further pass takes most of what the last
/// one left.
const FLATTEN_PASSES: usize = 4;

/// Samples on each side of the point a peak is looked for between.
const PEAK_SIDE: usize = 6;
const PEAK_TAPS: usize = 2 * PEAK_SIDE;

/// How many times a render is heard through the chain before it is
/// written, at most, and what ends the tries sooner: a try that fell this
/// near the loudness asked, in decibels, with no peak this far over the
/// ceiling. One try is enough for a master that asks little of the
/// limiter. A loud one loses more to it with each decibel of gain, so the
/// gain that makes up for what one try lost falls short in its turn, and
/// its flattened peaks stand up again a little past the room left them.
const TRIES: usize = 4;
const TRY_NEAR: f64 = 0.25;
const TRY_OVER: f64 = 0.05;

fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-12).log10()
}

fn ratio(decibels: f64) -> f64 {
    10f64.powf(decibels / 20.0)
}

/// One second-order filter, in double precision: the weighting filters
/// sit so low that single precision loses them.
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    /// The shelf that stands for the head: four decibels more above
    /// 1.7 kHz.
    fn shelf(rate: f64) -> Self {
        let k = (PI * 1_681.974_450_955_533 / rate).tan();
        let q = 0.707_175_236_955_419_6;
        let high = 10f64.powf(3.999_843_853_973_347 / 20.0);
        let band = high.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Self {
            b: [
                (high + band * k / q + k * k) / a0,
                2.0 * (k * k - high) / a0,
                (high - band * k / q + k * k) / a0,
            ],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            ..Self::default()
        }
    }

    /// The cut below 38 Hz, where the ear hears little.
    fn low_cut(rate: f64) -> Self {
        let k = (PI * 38.135_470_876_024_44 / rate).tan();
        let q = 0.500_327_037_323_877_3;
        let a0 = 1.0 + k / q + k * k;
        Self {
            b: [1.0, -2.0, 1.0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            ..Self::default()
        }
    }

    fn tick(&mut self, input: f64) -> f64 {
        let output = self.b[0] * input + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [input, self.x[0]];
        self.y = [output, self.y[0]];
        output
    }
}

/// Measures how loud a stretch of stereo sound is, in LUFS.
///
/// It keeps one number for every tenth of a second it hears, so it is for
/// a render and not for a real-time callback.
#[derive(Debug, Clone)]
pub struct Meter {
    weigh: [[Biquad; 2]; 2],
    hop: usize,
    filled: usize,
    sum: f64,
    /// The weighted energy of each tenth of a second, both sides added.
    hops: Vec<f64>,
}

impl Meter {
    pub fn new(sample_rate: f64) -> Self {
        let stages = [Biquad::shelf(sample_rate), Biquad::low_cut(sample_rate)];
        Self {
            weigh: [stages, stages],
            hop: (sample_rate / 10.0).round().max(1.0) as usize,
            filled: 0,
            sum: 0.0,
            hops: Vec::new(),
        }
    }

    /// Hears interleaved stereo samples.
    pub fn hear(&mut self, sound: &[f32]) {
        for frame in sound.chunks_exact(2) {
            for (side, sample) in frame.iter().enumerate() {
                let [shelf, cut] = &mut self.weigh[side];
                let weighed = cut.tick(shelf.tick(f64::from(*sample)));
                self.sum += weighed * weighed;
            }
            self.filled += 1;
            if self.filled == self.hop {
                self.hops.push(self.sum / self.hop as f64);
                self.filled = 0;
                self.sum = 0.0;
            }
        }
    }

    /// The loudness of everything heard so far, silences left out. Less
    /// than `-70` when there was nothing to hear.
    pub fn loudness(&self) -> f64 {
        Self::gated(&self.hops)
    }

    /// The loudness of what was heard between two moments, in seconds
    /// from the first sample, silences left out as [`Meter::loudness`]
    /// leaves them: how loud one section of a piece is, in a render of
    /// the whole. Less than `-70` when there was nothing to hear there,
    /// or less than four tenths of a second.
    pub fn between(&self, from: f64, to: f64) -> f64 {
        let hop = |seconds: f64| ((seconds * 10.0).round().max(0.0) as usize).min(self.hops.len());
        let (from, to) = (hop(from), hop(to));
        Self::gated(&self.hops[from.min(to)..to])
    }

    /// The loudness of a run of tenths of a second, silences left out.
    fn gated(hops: &[f64]) -> f64 {
        let lufs = |energy: f64| -0.691 + 10.0 * energy.max(1e-30).log10();
        // Blocks of four tenths of a second, a tenth apart.
        let blocks: Vec<f64> = hops
            .windows(4)
            .map(|four| four.iter().sum::<f64>() / 4.0)
            .filter(|energy| lufs(*energy) > -70.0)
            .collect();
        if blocks.is_empty() {
            return f64::NEG_INFINITY;
        }
        let mean = |blocks: &[f64]| blocks.iter().sum::<f64>() / blocks.len() as f64;
        // What is more than ten units under the rest is a pause, and a
        // pause does not make music quieter.
        let gate = lufs(mean(&blocks)) - 10.0;
        let kept: Vec<f64> = blocks
            .into_iter()
            .filter(|energy| lufs(*energy) > gate)
            .collect();
        lufs(mean(&kept))
    }

    /// The loudness of each four tenths of a second heard so far, a tenth
    /// apart and nothing left out: the blocks [`Meter::loudness`] is made
    /// of, each said on its own. It is how a sound is followed as it dies.
    pub fn moments(&self) -> Vec<f64> {
        self.hops
            .windows(4)
            .map(|four| -0.691 + 10.0 * (four.iter().sum::<f64>() / 4.0).max(1e-30).log10())
            .collect()
    }

    /// The loudness of each stretch of `seconds` heard so far, a second
    /// apart and nothing left out: how loud the music is from moment to
    /// moment, where [`Meter::loudness`] says how loud it is as a whole.
    pub fn stretches(&self, seconds: f64) -> Vec<f64> {
        let hops = ((seconds * 10.0).round() as usize).max(1);
        self.hops
            .windows(hops)
            .step_by(10)
            .map(|stretch| {
                let energy = stretch.iter().sum::<f64>() / hops as f64;
                -0.691 + 10.0 * energy.max(1e-30).log10()
            })
            .collect()
    }
}

/// Finds how high the sound goes between its samples, where a converter
/// rebuilds a curve that may pass above both neighbours.
#[derive(Debug, Clone)]
struct Peaks {
    /// The weights that rebuild the curve a quarter, a half and three
    /// quarters of the way to the next sample.
    taps: [[f32; PEAK_TAPS]; 3],
    past: [[f32; PEAK_TAPS]; 2],
    at: usize,
}

impl Peaks {
    fn new() -> Self {
        let mut taps = [[0.0f32; PEAK_TAPS]; 3];
        for (phase, row) in taps.iter_mut().enumerate() {
            let mut weights = [0.0f64; PEAK_TAPS];
            for (tap, weight) in weights.iter_mut().enumerate() {
                let from = (PEAK_SIDE - 1) as f64 + (phase + 1) as f64 / 4.0 - tap as f64;
                let sinc = if from.abs() < 1e-9 {
                    1.0
                } else {
                    (PI * from).sin() / (PI * from)
                };
                let window = (PI * from / (2.0 * PEAK_SIDE as f64 + 1.0)).cos().powi(2);
                *weight = sinc * window;
            }
            let whole: f64 = weights.iter().sum();
            for (tap, weight) in row.iter_mut().zip(weights) {
                *tap = (weight / whole) as f32;
            }
        }
        Self {
            taps,
            past: [[0.0; PEAK_TAPS]; 2],
            at: 0,
        }
    }

    /// Takes a frame, and gives the highest point of the sound around the
    /// frame taken [`PEAK_SIDE`] frames before it.
    fn tick(&mut self, left: f32, right: f32) -> f32 {
        self.past[0][self.at] = left;
        self.past[1][self.at] = right;
        self.at = (self.at + 1) % PEAK_TAPS;
        let mut peak = 0.0f32;
        for past in &self.past {
            peak = peak.max(past[(self.at + PEAK_SIDE - 1) % PEAK_TAPS].abs());
            for row in &self.taps {
                let mut between = 0.0f32;
                for (tap, weight) in row.iter().enumerate() {
                    between += weight * past[(self.at + tap) % PEAK_TAPS];
                }
                peak = peak.max(between.abs());
            }
        }
        peak
    }
}

/// The highest point of interleaved stereo sound, between its samples as
/// well as on them, in decibels true peak.
pub fn true_peak(sound: &[f32]) -> f64 {
    let mut peaks = Peaks::new();
    let mut peak = 0.0f32;
    // A little silence after it, for the last frames to be looked at.
    let after = std::iter::repeat_n([0.0f32; 2], PEAK_SIDE);
    for frame in sound.chunks_exact(2).map(|f| [f[0], f[1]]).chain(after) {
        peak = peak.max(peaks.tick(frame[0], frame[1]));
    }
    decibels(f64::from(peak))
}

/// The three stages, one frame at a time. Everything it will ever
/// allocate is allocated when it is made.
#[derive(Debug, Clone)]
pub struct Finisher {
    /// The compressor: where it starts, how hard it leans, how fast it
    /// follows, and the energy it has followed so far.
    threshold: f64,
    slope: f64,
    attack: f64,
    release: f64,
    mean_speed: f64,
    mean: f64,
    followed: f64,
    gain: f32,
    /// The limiter: the level it lets a peak reach, which is the ceiling
    /// unless some of the peak is to be flattened, and the level a peak
    /// is then flattened to.
    ceiling: f32,
    flat: Option<[Flattener; FLATTEN_PASSES]>,
    recover: f32,
    held: f32,
    peaks: Peaks,
    /// The sound on its way out, late by as much as the limiter sees
    /// ahead.
    late: Vec<[f32; 2]>,
    at: usize,
    /// The lowest gain asked for within the stretch seen ahead, and the
    /// average that turns its steps into slopes.
    lowest: VecDeque<(u64, f32)>,
    slope_past: Vec<f32>,
    slope_at: usize,
    slope_sum: f64,
    ahead: usize,
    frame: u64,
    deepest: f32,
}

/// Flattens what passes a knee so that it stays under a level, between
/// the samples as on them. What goes in comes out [`FLATTEN_TAPS`] frames
/// later, and to the bit when nothing in it passes the knee.
#[derive(Debug, Clone)]
struct Flattener {
    knee: f32,
    level: f32,
    /// The weights that rebuild the curve at each quarter of the way from
    /// one sample to the next, and those that bring what was taken back
    /// down to one value a sample.
    up: [[f32; FLATTEN_TAPS]; FLATTEN_OVER],
    down: [f32; FLATTEN_DOWN],
    past: [[f32; FLATTEN_TAPS]; 2],
    at: usize,
    /// What the flattening took from the curve, four values a frame.
    took: [[f32; FLATTEN_DOWN]; 2],
    took_at: usize,
    /// The sound as it came, kept until what was taken from it is known.
    late: [[f32; 2]; FLATTEN_TAPS],
    late_at: usize,
}

impl Flattener {
    fn new(level: f32) -> Self {
        // A windowed sinc, `from` frames away from the point wanted.
        let weight = |from: f64| {
            let sinc = if from.abs() < 1e-9 {
                1.0
            } else {
                (PI * from).sin() / (PI * from)
            };
            sinc * (PI * from / (2.0 * FLATTEN_SIDE as f64 + 1.0))
                .cos()
                .powi(2)
        };
        let mut up = [[0.0f32; FLATTEN_TAPS]; FLATTEN_OVER];
        for (phase, row) in up.iter_mut().enumerate() {
            let weights: Vec<f64> = (0..FLATTEN_TAPS)
                .map(|tap| {
                    weight(
                        tap as f64 - (FLATTEN_SIDE - 1) as f64 - phase as f64 / FLATTEN_OVER as f64,
                    )
                })
                .collect();
            let whole: f64 = weights.iter().sum();
            for (tap, weight) in row.iter_mut().zip(weights) {
                *tap = (weight / whole) as f32;
            }
        }
        let weights: Vec<f64> = (0..FLATTEN_DOWN)
            .map(|tap| weight((tap as f64 - (FLATTEN_DOWN / 2) as f64) / FLATTEN_OVER as f64))
            .collect();
        let whole: f64 = weights.iter().sum();
        let mut down = [0.0f32; FLATTEN_DOWN];
        for (tap, weight) in down.iter_mut().zip(weights) {
            *tap = (weight / whole) as f32;
        }
        Self {
            knee: FLATTEN_KNEE * level,
            level,
            up,
            down,
            past: [[0.0; FLATTEN_TAPS]; 2],
            at: 0,
            took: [[0.0; FLATTEN_DOWN]; 2],
            took_at: 0,
            late: [[0.0; 2]; FLATTEN_TAPS],
            late_at: 0,
        }
    }

    fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.past[0][self.at] = left;
        self.past[1][self.at] = right;
        self.at = (self.at + 1) % FLATTEN_TAPS;
        let mut back = [0.0f32; 2];
        for phase in 0..FLATTEN_OVER {
            for side in 0..2 {
                let mut point = 0.0f32;
                for (tap, weight) in self.up[phase].iter().enumerate() {
                    point += weight * self.past[side][(self.at + tap) % FLATTEN_TAPS];
                }
                self.took[side][self.took_at] = flatten(point, self.knee, self.level) - point;
            }
            self.took_at = (self.took_at + 1) % FLATTEN_DOWN;
            // The point on a sample is the first of the four: what was
            // taken is brought down as it goes in, which lands the result
            // a whole number of frames late.
            if phase == 0 {
                for (side, back) in back.iter_mut().enumerate() {
                    for (tap, weight) in self.down.iter().enumerate() {
                        *back += weight * self.took[side][(self.took_at + tap) % FLATTEN_DOWN];
                    }
                }
            }
        }
        let was = self.late[self.late_at];
        self.late[self.late_at] = [left, right];
        self.late_at = (self.late_at + 1) % FLATTEN_TAPS;
        (was[0] + back[0], was[1] + back[1])
    }
}

impl Finisher {
    /// `measured` is the loudness of the render as it is, in LUFS: the
    /// compressor places itself from it. `gain` is in decibels.
    pub fn new(sample_rate: f64, finish: &Finish, measured: f64, gain: f64) -> Self {
        Self::under(sample_rate, finish, measured, gain, 0.0)
    }

    /// The same, with its peaks kept `under` decibels below the ceiling:
    /// what a try found them to pass it by.
    fn under(sample_rate: f64, finish: &Finish, measured: f64, gain: f64, under: f64) -> Self {
        let top = ratio(finish.ceiling.min(0.0) - under.max(0.0));
        let ahead = ((LIMIT_AHEAD * sample_rate) as usize).max(1);
        let glue = finish.glue.clamp(0.0, 1.0);
        let speed = |seconds: f64| 1.0 - (-1.0 / (seconds * sample_rate)).exp();
        Self {
            threshold: measured,
            // A ratio of one, nothing, to two.
            slope: 1.0 / (1.0 + glue) - 1.0,
            attack: speed(GLUE_ATTACK),
            release: speed(GLUE_RELEASE),
            mean_speed: speed(GLUE_MEAN),
            mean: 0.0,
            followed: 0.0,
            gain: ratio(gain) as f32,
            ceiling: (top * ratio(finish.clip.max(0.0))) as f32,
            flat: (finish.clip > 0.0).then(|| {
                let level = FLATTEN_ROOM * top as f32;
                std::array::from_fn(|_| Flattener::new(level))
            }),
            recover: speed(LIMIT_RELEASE) as f32,
            held: 1.0,
            peaks: Peaks::new(),
            late: vec![[0.0; 2]; ahead + PEAK_SIDE],
            at: 0,
            lowest: VecDeque::with_capacity(ahead + 2),
            slope_past: vec![1.0; ahead],
            slope_at: 0,
            slope_sum: ahead as f64,
            ahead,
            frame: 0,
            deepest: 1.0,
        }
    }

    /// Frames between a sound going in and coming out.
    pub fn latency(&self) -> usize {
        self.late.len()
            + self
                .flat
                .as_ref()
                .map_or(0, |_| FLATTEN_PASSES * FLATTEN_TAPS)
    }

    /// The most the limiter has turned a peak down so far, in decibels.
    pub fn limited(&self) -> f64 {
        -decibels(f64::from(self.deepest))
    }

    pub fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        // The compressor follows the energy of the two sides together, so
        // that it never moves one against the other.
        let mut gain = self.gain;
        if self.slope < 0.0 {
            let energy = f64::from(left * left + right * right);
            self.mean += self.mean_speed * (energy - self.mean);
            let speed = if self.mean > self.followed {
                self.attack
            } else {
                self.release
            };
            self.followed += speed * (self.mean - self.followed);
            let over = 10.0 * self.followed.max(1e-12).log10() - self.threshold;
            let half = GLUE_KNEE / 2.0;
            let down = if over <= -half {
                0.0
            } else if over < half {
                self.slope * (over + half) * (over + half) / (2.0 * GLUE_KNEE)
            } else {
                self.slope * over
            };
            gain *= ratio(down) as f32;
        }
        let (left, right) = (gain * left, gain * right);

        // The limiter. What each frame would need to stay under the
        // ceiling, let go of slowly once a peak has passed…
        let peak = self.peaks.tick(left, right);
        let needed = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        self.held = needed.min(self.held + (1.0 - self.held) * self.recover);
        // …then the lowest of those over the stretch seen ahead, so the
        // gain is already down when the peak comes out…
        while self
            .lowest
            .back()
            .is_some_and(|(_, gain)| *gain >= self.held)
        {
            self.lowest.pop_back();
        }
        self.lowest.push_back((self.frame, self.held));
        while self
            .lowest
            .front()
            .is_some_and(|(frame, _)| frame + self.ahead as u64 <= self.frame.saturating_sub(1))
        {
            self.lowest.pop_front();
        }
        let lowest = self.lowest.front().map_or(1.0, |(_, gain)| *gain);
        // …and its average over the same stretch, which gets there by a
        // slope and not a step: a step is a click.
        self.slope_sum += f64::from(lowest) - f64::from(self.slope_past[self.slope_at]);
        self.slope_past[self.slope_at] = lowest;
        self.slope_at = (self.slope_at + 1) % self.ahead;
        let limit = (self.slope_sum / self.ahead as f64) as f32;
        self.deepest = self.deepest.min(limit);
        self.frame += 1;

        let out = self.late[self.at];
        self.late[self.at] = [left, right];
        self.at = (self.at + 1) % self.late.len();
        let (left, right) = (limit * out[0], limit * out[1]);
        match &mut self.flat {
            Some(passes) => passes
                .iter_mut()
                .fold((left, right), |(left, right), pass| pass.tick(left, right)),
            None => (left, right),
        }
    }
}

/// How loud the first `frames` of a render are, in LUFS. `render` fills a
/// buffer of interleaved stereo with the next stretch of it.
pub fn measure(sample_rate: f64, frames: u64, mut render: impl FnMut(&mut [f32])) -> f64 {
    let mut meter = Meter::new(sample_rate);
    let mut block = [0.0f32; 2048];
    let mut remaining = frames;
    while remaining > 0 {
        let count = remaining.min(block.len() as u64 / 2) as usize;
        render(&mut block[..count * 2]);
        meter.hear(&block[..count * 2]);
        remaining -= count as u64;
    }
    meter.loudness()
}

/// Finishes a render, and hands the result to `write` block by block.
///
/// `open` starts the render again from its first frame each time it is
/// called, and gives what fills a buffer of interleaved stereo with the
/// next stretch of it. It is called three times at least: to hear how
/// loud the piece is, to hear what the limiter takes from it at the gain
/// that suggests, and to write; a loud master is heard up to [`TRIES`]
/// times in the middle. The render must therefore be the same each time,
/// which a seeded engine is.
///
/// A render with nothing in it is written as it is.
pub fn finish<R, W, E>(
    settings: &Finish,
    sample_rate: f64,
    frames: u64,
    mut open: impl FnMut() -> R,
    mut write: W,
) -> Result<Finished, E>
where
    R: FnMut(&mut [f32]),
    W: FnMut(&[f32]) -> Result<(), E>,
{
    let mut block = [0.0f32; 2048];
    let mut passed = |finisher: Option<&mut Finisher>,
                      write: &mut dyn FnMut(&[f32]) -> Result<(), E>|
     -> Result<(), E> {
        let mut render = open();
        let mut finisher = finisher;
        let latency = finisher.as_ref().map_or(0, |finisher| finisher.latency()) as u64;
        // The sound comes out late: the render is followed by as much
        // silence, and as much is dropped from the start.
        let (mut fed, mut drop) = (0u64, latency);
        while fed < frames + latency {
            let count = (frames + latency - fed).min(block.len() as u64 / 2) as usize;
            let samples = &mut block[..count * 2];
            let real = frames.saturating_sub(fed).min(count as u64) as usize;
            if real > 0 {
                render(&mut samples[..real * 2]);
            }
            samples[real * 2..].fill(0.0);
            fed += count as u64;
            let mut from = 0;
            if let Some(finisher) = finisher.as_deref_mut() {
                for frame in samples.chunks_exact_mut(2) {
                    let (left, right) = finisher.tick(frame[0], frame[1]);
                    frame[0] = left;
                    frame[1] = right;
                }
                from = drop.min(count as u64) as usize;
                drop -= from as u64;
            }
            write(&samples[from * 2..])?;
        }
        Ok(())
    };

    let mut meter = Meter::new(sample_rate);
    passed(None, &mut |sound| {
        meter.hear(sound);
        Ok(())
    })?;
    let before = meter.loudness();
    if before < -70.0 {
        passed(None, &mut write)?;
        return Ok(Finished {
            before,
            after: before,
            gain: 0.0,
            peak: f64::NEG_INFINITY,
            limited: 0.0,
        });
    }

    // What the compressor and the limiter take from the loudness is not
    // known until they have run: a first gain, then the one that makes up
    // for what they took, and again while a try falls far from what was
    // asked. A peak found over the ceiling lowers what the next try lets
    // them reach by as much.
    let mut gain = settings.loudness - before;
    let mut under = 0.0;
    for _ in 0..TRIES {
        let mut meter = Meter::new(sample_rate);
        let mut peaks = Peaks::new();
        let mut peak = 0.0f32;
        let mut trial = Finisher::under(sample_rate, settings, before, gain, under);
        passed(Some(&mut trial), &mut |sound| {
            meter.hear(sound);
            for frame in sound.chunks_exact(2) {
                peak = peak.max(peaks.tick(frame[0], frame[1]));
            }
            Ok(())
        })?;
        let short = settings.loudness - meter.loudness();
        let over = decibels(f64::from(peak)) - settings.ceiling.min(0.0);
        gain += short;
        if over > TRY_OVER {
            under += over;
        } else if short.abs() < TRY_NEAR {
            break;
        }
    }

    let mut meter = Meter::new(sample_rate);
    let mut peaks = Peaks::new();
    let mut peak = 0.0f32;
    let mut finisher = Finisher::under(sample_rate, settings, before, gain, under);
    passed(Some(&mut finisher), &mut |sound| {
        meter.hear(sound);
        for frame in sound.chunks_exact(2) {
            peak = peak.max(peaks.tick(frame[0], frame[1]));
        }
        write(sound)
    })?;
    Ok(Finished {
        before,
        after: meter.loudness(),
        gain,
        peak: decibels(f64::from(peak)),
        limited: finisher.limited(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// A tone on both sides, `seconds` long, peaking at `level`.
    fn tone(hertz: f64, level: f64, seconds: f64) -> Vec<f32> {
        (0..(seconds * RATE) as usize)
            .flat_map(|frame| {
                let sample = (level * (2.0 * PI * hertz * frame as f64 / RATE).sin()) as f32;
                [sample, sample]
            })
            .collect()
    }

    fn loudness(sound: &[f32]) -> f64 {
        let mut meter = Meter::new(RATE);
        meter.hear(sound);
        meter.loudness()
    }

    fn finished(settings: &Finish, sound: &[f32]) -> (Vec<f32>, Finished) {
        let mut out = Vec::new();
        let report = finish(
            settings,
            RATE,
            sound.len() as u64 / 2,
            || {
                let mut at = 0;
                move |block: &mut [f32]| {
                    block.copy_from_slice(&sound[at..at + block.len()]);
                    at += block.len();
                }
            },
            |block: &[f32]| -> Result<(), ()> {
                out.extend_from_slice(block);
                Ok(())
            },
        )
        .unwrap();
        (out, report)
    }

    #[test]
    fn what_passes_under_the_knee_comes_out_as_it_went_in() {
        let mut flattener = Flattener::new(0.8);
        let sound = tone(997.0, 0.5, 0.05);
        let out: Vec<f32> = sound
            .chunks_exact(2)
            .flat_map(|frame| {
                let (left, right) = flattener.tick(frame[0], frame[1]);
                [left, right]
            })
            .collect();
        // The same samples, to the bit, a fixed number of frames late.
        assert_eq!(
            out[2 * FLATTEN_TAPS..],
            sound[..sound.len() - 2 * FLATTEN_TAPS]
        );
    }

    /// A held tone with a drum on it twice a second: a low thump four
    /// times as large as the tone, gone in a tenth of a second.
    fn tone_with_drums(seconds: f64) -> Vec<f32> {
        (0..(seconds * RATE) as usize)
            .flat_map(|frame| {
                let time = frame as f64 / RATE;
                let since = time % 0.5;
                let drum = 0.8 * (-since / 0.03).exp() * (2.0 * PI * 60.0 * since).sin();
                let sample = (0.2 * (2.0 * PI * 440.0 * time).sin() + drum) as f32;
                [sample, sample]
            })
            .collect()
    }

    #[test]
    fn flattened_peaks_spare_the_limiter_and_stay_under_the_ceiling() {
        let sound = tone_with_drums(8.0);
        let loud = Finish {
            loudness: -9.0,
            glue: 0.0,
            ..Finish::default()
        };
        let (_, turned) = finished(&loud, &sound);
        let (out, flattened) = finished(&Finish { clip: 6.0, ..loud }, &sound);
        // Without it the limiter takes decibels on every drum, and the
        // tone between two drums goes down with them.
        assert!(turned.limited > 3.0, "{turned:?}");
        assert!(flattened.limited < 0.5, "{flattened:?}");
        // The ceiling holds between the samples as on them.
        assert!(flattened.peak <= loud.ceiling + 0.1, "{flattened:?}");
        assert_eq!(out.len(), sound.len());
        // And the master is as loud as was asked, or nearer to it.
        assert!(
            (flattened.after - loud.loudness).abs() <= (turned.after - loud.loudness).abs() + 0.1,
            "{flattened:?} {turned:?}"
        );
    }

    #[test]
    fn a_loud_master_is_tried_again_until_it_is_as_loud_as_asked() {
        // Asked for more than its drums leave room for, the first gain
        // falls far short and the second still does.
        let sound = tone_with_drums(8.0);
        let loud = Finish {
            loudness: -6.0,
            glue: 0.0,
            clip: 6.0,
            ..Finish::default()
        };
        let (out, report) = finished(&loud, &sound);
        assert!((report.after - loud.loudness).abs() < 0.15, "{report:?}");
        assert!(report.peak <= loud.ceiling + TRY_OVER, "{report:?}");
        assert!(true_peak(&out) <= loud.ceiling + TRY_OVER);
    }

    #[test]
    fn the_weighting_is_the_standard_one() {
        // The coefficients the standard prints for 48 kHz.
        let shelf = Biquad::shelf(48_000.0);
        assert!((shelf.b[0] - 1.535_124_859_586_97).abs() < 1e-9);
        assert!((shelf.a[0] + 1.690_659_293_182_41).abs() < 1e-9);
        let cut = Biquad::low_cut(48_000.0);
        assert!((cut.a[0] + 1.990_047_454_833_98).abs() < 1e-9);
        assert!((cut.a[1] - 0.990_072_250_366_21).abs() < 1e-9);
    }

    #[test]
    fn a_tone_reads_what_the_standard_says_at_any_rate() {
        // A 997 Hz tone on both sides peaking 23 dB under full scale reads
        // -23 LUFS; one twice as high reads six more.
        let quiet = loudness(&tone(997.0, ratio(-23.0), 5.0));
        assert!((quiet + 23.0).abs() < 0.1, "{quiet}");
        let loud = loudness(&tone(997.0, ratio(-17.0), 5.0));
        assert!((loud + 17.0).abs() < 0.1, "{loud}");
        let mut meter = Meter::new(44_100.0);
        let other: Vec<f32> = (0..220_500)
            .flat_map(|frame| {
                let sample =
                    (ratio(-23.0) * (2.0 * PI * 997.0 * f64::from(frame) / 44_100.0).sin()) as f32;
                [sample, sample]
            })
            .collect();
        meter.hear(&other);
        assert!((meter.loudness() + 23.0).abs() < 0.1);
    }

    #[test]
    fn the_ear_is_weighted_and_a_pause_is_left_out() {
        // The same level far lower in pitch is heard as quieter.
        let middle = loudness(&tone(997.0, 0.1, 5.0));
        let low = loudness(&tone(40.0, 0.1, 5.0));
        assert!(low < middle - 6.0, "{low} against {middle}");
        // A long silence after the music does not make it quieter.
        let mut paused = tone(997.0, 0.1, 5.0);
        paused.extend(vec![0.0; 2 * 10 * RATE as usize]);
        // But for the blocks the music stops in.
        assert!((loudness(&paused) - middle).abs() < 0.3);
        assert!(loudness(&vec![0.0; 96_000]) < -70.0);
    }

    #[test]
    fn a_peak_between_two_samples_is_found() {
        // A tone at a quarter of the rate, sampled on either side of each
        // crest: no sample is above 0.71, the curve reaches 1.
        let sound: Vec<f32> = (0..2_000)
            .map(|frame| (PI * (f64::from(frame) / 2.0 + 0.25)).sin() as f32)
            .collect();
        let sampled = sound.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        assert!(sampled < 0.71);
        let mut peaks = Peaks::new();
        let mut found = 0.0f32;
        for sample in sound {
            found = found.max(peaks.tick(sample, 0.0));
        }
        assert!((found - 1.0).abs() < 0.03, "{found}");
        let pairs: Vec<f32> = (0..2_000)
            .map(|frame| (PI * (f64::from(frame) / 2.0 + 0.25)).sin() as f32)
            .flat_map(|sample| [sample, 0.0])
            .collect();
        assert!(true_peak(&pairs).abs() < 0.3);
    }

    #[test]
    fn a_render_comes_out_at_the_loudness_asked_and_under_the_ceiling() {
        // A quiet chord with a bass under it, and a burst that would pass
        // the ceiling many times over at the gain the rest needs.
        let mut sound = tone(220.0, 0.05, 12.0);
        for (sample, other) in sound.iter_mut().zip(tone(55.0, 0.04, 12.0)) {
            *sample += other;
        }
        for (frame, pair) in sound.chunks_exact_mut(2).enumerate() {
            if (240_000..240_480).contains(&frame) {
                pair[0] += 0.5;
                pair[1] -= 0.5;
            }
        }
        let settings = Finish::default();
        let (out, report) = finished(&settings, &sound);
        assert_eq!(out.len(), sound.len());
        assert!((report.after - settings.loudness).abs() < 0.3, "{report:?}");
        assert!((loudness(&out) - report.after).abs() < 1e-9);
        assert!(report.peak <= settings.ceiling + 0.05, "{report:?}");
        assert!(report.limited > 6.0, "{report:?}");
        let ceiling = ratio(settings.ceiling) as f32;
        assert!(out.iter().all(|sample| sample.abs() <= ceiling * 1.001));
        // The limiter turns down and does not flatten: no run of samples
        // sits on the ceiling.
        let flat = out
            .windows(2)
            .filter(|pair| pair[0].abs() > 0.99 * ceiling && pair[0] == pair[1])
            .count();
        assert_eq!(flat, 0);
    }

    #[test]
    fn what_needs_no_limiting_is_only_turned_up() {
        // A steady tone, no glue: the result is the tone, later by
        // nothing, at another level.
        let sound = tone(440.0, 0.05, 6.0);
        let settings = Finish {
            loudness: -20.0,
            glue: 0.0,
            ..Finish::default()
        };
        let (out, report) = finished(&settings, &sound);
        assert_eq!(report.limited, 0.0);
        let gain = ratio(report.gain) as f32;
        for (after, before) in out.iter().zip(&sound) {
            assert!((after - gain * before).abs() < 1e-6);
        }
        assert!((report.after + 20.0).abs() < 0.05, "{report:?}");
    }

    #[test]
    fn the_glue_leans_on_the_loud_passage_and_leaves_the_quiet_one() {
        // Ten seconds, then three seconds 8 dB louder.
        let mut sound = tone(330.0, 0.05, 10.0);
        sound.extend(tone(330.0, 0.05 * ratio(8.0), 3.0));
        let apart = |glue: f64| {
            let settings = Finish {
                loudness: -24.0,
                glue,
                ..Finish::default()
            };
            let (out, _) = finished(&settings, &sound);
            let turn = 2 * 10 * RATE as usize;
            loudness(&out[turn + 96_000..]) - loudness(&out[..turn - 96_000])
        };
        let plain = apart(0.0);
        let glued = apart(1.0);
        assert!((plain - 8.0).abs() < 0.2, "{plain}");
        assert!((5.0..7.0).contains(&glued), "{glued}");
    }

    #[test]
    fn silence_is_left_as_it_is() {
        let (out, report) = finished(&Finish::default(), &vec![0.0; 96_000]);
        assert!(out.iter().all(|sample| *sample == 0.0));
        assert_eq!(report.gain, 0.0);
    }
}
