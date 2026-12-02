//! A vocoder: a recorded voice that shapes the sound of a line.
//!
//! The line gives the pitch and the voice the articulation. Both are cut
//! into the same bands, from the bottom of a voice to where its
//! consonants end. How loud the voice is in each band is followed, and
//! the line is let through each band as loud as the voice is there: the
//! line's own notes are then heard to say what the voice said. It is the
//! channel vocoder of the 1970s, and nothing finer.
//!
//! The recording is read and measured when the vocoder is built. A frame
//! of it is then a few numbers moved in arrays that were already there.

use crate::dsp::Filter;
use crate::piece::{Patch, Setting};
use crate::sample::Sample;
use std::sync::Arc;

/// The most bands a vocoder has: what a piece may ask for at the most.
const MOST: usize = 32;

/// Where the lowest band and the highest are centred, in hertz: under
/// the first a voice has nothing a line could use, and above the second
/// only its hiss, which [`Patch::consonants`] lets through as it is.
const SPAN_HERTZ: (f32, f32) = (110.0, 7_600.0);

/// Above this, in hertz, a voice is the noise of its consonants.
const CONSONANTS_HERTZ: f32 = 4_200.0;

/// Seconds of a recording measured at a time to find how loud it is.
const WINDOW_SECONDS: f64 = 0.05;

/// How loud the voice is brought to before it is followed, as the mean
/// level of the stretches where it speaks. A take recorded quietly then
/// shapes the line as one recorded loud does.
const VOICE_LEVEL: f32 = 0.1;

/// How much what comes out of sixteen bands is turned up. Set by
/// measurement: a line of sawtooths through an open vowel is about as
/// loud as the line was. Narrower bands each keep less of the voice and
/// less of the line, so more of them are turned up further, by the
/// square root of how many more: measured as well, from six to
/// thirty-two.
const MAKE_UP: f32 = 56.0;
const MAKE_UP_BANDS: f32 = 16.0;

/// One recording shaping one line.
pub(crate) struct Vocoder {
    /// The recording, shared with the bank that holds it, and how much
    /// it is turned up to bring its voice to [`VOICE_LEVEL`].
    take: Arc<Vec<Sample>>,
    gain: f32,
    sample_rate: f64,
    /// The frames gone by since the section started, and the seconds
    /// into the recording that the section starts at.
    elapsed: u64,
    from: f64,
    /// How many bands there are; for each, two filters one after the
    /// other on the voice and two on the line, the level of the voice
    /// in it, and what brings a filter's ring back to one at its
    /// centre.
    bands: usize,
    voice: [[Filter; 2]; MOST],
    line: [[Filter; 2]; MOST],
    level: [f32; MOST],
    even: f32,
    /// How much what comes out of the bands is turned up.
    make_up: f32,
    /// How fast a level follows the voice, as a share of the way a
    /// frame.
    follow: f32,
    /// The top of the voice, and how much of it is let through.
    top: Filter,
    consonants: f32,
    /// Whether it was run a frame ago: one that starts again starts
    /// from rest.
    awake: bool,
}

impl Vocoder {
    /// A vocoder for a line whose sound is `patch`, shaped by `take`.
    pub(crate) fn new(take: Arc<Vec<Sample>>, patch: &Patch, sample_rate: f64) -> Self {
        let gain = take.first().map_or(1.0, spoken_gain);
        let mut vocoder = Self {
            take,
            gain,
            sample_rate,
            elapsed: 0,
            from: 0.0,
            bands: 0,
            voice: std::array::from_fn(|_| std::array::from_fn(|_| Filter::default())),
            line: std::array::from_fn(|_| std::array::from_fn(|_| Filter::default())),
            level: [0.0; MOST],
            even: 1.0,
            make_up: MAKE_UP,
            follow: 1.0,
            top: Filter::new(CONSONANTS_HERTZ, 0.7, sample_rate as f32),
            consonants: 0.0,
            awake: false,
        };
        vocoder.set(patch);
        vocoder
    }

    /// Takes what the line's sound says of it. A number of bands that
    /// changes starts every band from rest.
    pub(crate) fn set(&mut self, patch: &Patch) {
        self.from = f64::from(patch.from);
        self.consonants = patch.consonants;
        self.follow = 1.0 - (-1.0 / (patch.follow.max(1e-4) * self.sample_rate as f32)).exp();
        let (fewest, most) = Setting::Bands.range();
        let bands = (patch.bands.round().clamp(fewest, most) as usize).min(MOST);
        if bands != self.bands {
            self.bands = bands;
            self.rest();
        }
    }

    /// Puts the recording where a pass of a section that started
    /// `seconds` ago has it.
    pub(crate) fn start(&mut self, seconds: f64) {
        self.elapsed = (seconds.max(0.0) * self.sample_rate).round() as u64;
    }

    /// Every band tuned and at rest. The bands are spread evenly by
    /// ratio, and each is as wide as it is far from the next.
    fn rest(&mut self) {
        let rate = self.sample_rate as f32;
        let (lowest, highest) = (SPAN_HERTZ.0, SPAN_HERTZ.1.min(0.4 * rate));
        let ratio = (highest / lowest).powf(1.0 / (self.bands - 1) as f32);
        // Two filters in a row are narrower than one: each is made wider
        // by as much, so that neighbours meet half way down.
        let q = 0.644 / (ratio.sqrt() - 1.0 / ratio.sqrt());
        self.even = 1.0 / (q * q);
        self.make_up = MAKE_UP * (self.bands as f32 / MAKE_UP_BANDS).sqrt();
        for band in 0..self.bands {
            let hertz = lowest * ratio.powi(band as i32);
            self.voice[band] = std::array::from_fn(|_| Filter::new(hertz, q, rate));
            self.line[band] = std::array::from_fn(|_| Filter::new(hertz, q, rate));
        }
        self.level = [0.0; MOST];
        self.top = Filter::new(CONSONANTS_HERTZ, 0.7, rate);
    }

    /// One frame of the line, `amount` of it heard through the voice:
    /// `0` is the line as it came, untouched, and `1` only what the
    /// voice lets through. The recording moves on either way.
    pub(crate) fn tick(&mut self, line: f32, amount: f32) -> f32 {
        let frame = self.elapsed;
        self.elapsed += 1;
        if amount <= 1e-4 {
            self.awake = false;
            return line;
        }
        if !self.awake {
            self.awake = true;
            self.rest();
        }
        let voice = match self.take.first() {
            Some(take) => {
                let seconds = self.from + frame as f64 / self.sample_rate;
                self.gain * take.at(seconds * take.rate())
            }
            None => 0.0,
        };
        let mut shaped = 0.0f32;
        for band in 0..self.bands {
            let [first, second] = &mut self.voice[band];
            let heard = second.tick(first.tick(voice).band).band * self.even;
            self.level[band] += self.follow * (heard.abs() - self.level[band]);
            let [first, second] = &mut self.line[band];
            let carried = second.tick(first.tick(line).band).band * self.even;
            shaped += self.level[band] * carried;
        }
        let mut shaped = self.make_up * shaped;
        if self.consonants > 1e-4 {
            shaped += self.consonants * self.top.tick(voice).high;
        }
        line + amount * (shaped - line)
    }
}

/// How much a recording is turned up to bring its voice to
/// [`VOICE_LEVEL`]: the level is taken over the stretches where it
/// speaks, those within twenty decibels of its loudest, so that the
/// silences between its words do not count. A silent recording is left
/// as it is.
fn spoken_gain(take: &Sample) -> f32 {
    let window = ((WINDOW_SECONDS * take.rate()) as usize).max(1);
    let powers = || {
        take.frames().chunks(window).map(|chunk| {
            chunk
                .iter()
                .map(|frame| f64::from(*frame) * f64::from(*frame))
                .sum::<f64>()
                / chunk.len() as f64
        })
    };
    let loudest = powers().fold(0.0f64, f64::max);
    if loudest < 1e-10 {
        return 1.0;
    }
    let (sum, count) = powers()
        .filter(|power| *power >= 0.01 * loudest)
        .fold((0.0f64, 0usize), |(sum, count), power| {
            (sum + power, count + 1)
        });
    VOICE_LEVEL / (sum / count as f64).sqrt() as f32
}

/// A voice-like sound for the tests and the sketches that need one, as
/// frames at `rate`: a buzz at `hertz` through the three bands of an
/// open vowel, said as `syllables` to the second, each one a rise, a
/// hold and a fall with a silence after it.
#[cfg(test)]
pub(crate) fn said(rate: u32, seconds: f64, hertz: f32, syllables: f64) -> Vec<f32> {
    let rate_f = rate as f32;
    let mut mouth = [(700.0, 8.0), (1_100.0, 9.0), (2_500.0, 10.0)]
        .map(|(formant, q)| Filter::new(formant, q, rate_f));
    let mut phase = 0.0f32;
    (0..(seconds * f64::from(rate)) as usize)
        .map(|frame| {
            phase = (phase + hertz / rate_f).fract();
            // A narrow pulse each cycle: every harmonic, as a throat.
            let buzz = if phase < 0.1 { 1.0 } else { -0.111 };
            let at = (frame as f64 / f64::from(rate) * syllables).fract() as f32;
            let said = if at < 0.1 {
                at / 0.1
            } else if at < 0.6 {
                1.0
            } else if at < 0.7 {
                (0.7 - at) / 0.1
            } else {
                0.0
            };
            let vowel: f32 = mouth
                .iter_mut()
                .map(|band| band.tick(buzz).band / 9.0)
                .sum();
            0.3 * said * vowel
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piece::Sounds;

    const RATE: u32 = 48_000;

    fn take(frames: Vec<f32>) -> Arc<Vec<Sample>> {
        Arc::new(vec![Sample::from_frames(frames, f64::from(RATE))])
    }

    fn saw(hertz: f32, frame: usize) -> f32 {
        0.3 * (2.0 * (frame as f32 * hertz / RATE as f32).fract() - 1.0)
    }

    fn rms(sound: &[f32]) -> f32 {
        (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt()
    }

    /// A line of sawtooth at 220 Hz through a vocoder, frame by frame.
    fn through(vocoder: &mut Vocoder, frames: std::ops::Range<usize>, amount: f32) -> Vec<f32> {
        frames
            .map(|frame| vocoder.tick(saw(220.0, frame), amount))
            .collect()
    }

    #[test]
    fn the_line_is_heard_where_the_voice_speaks_and_not_between_its_words() {
        // Two syllables a second: the voice speaks for the first six
        // tenths of each half second, and is silent for the last three.
        let voice = take(said(RATE, 4.0, 130.0, 2.0));
        let mut vocoder = Vocoder::new(voice, &Sounds::default().lead, f64::from(RATE));
        let heard = through(&mut vocoder, 0..4 * RATE as usize, 1.0);
        let frames =
            |from: f64, to: f64| (from * f64::from(RATE)) as usize..(to * f64::from(RATE)) as usize;
        let dry: Vec<f32> = frames(1.1, 1.3).map(|frame| saw(220.0, frame)).collect();
        let speaking = rms(&heard[frames(1.1, 1.3)]);
        let between = rms(&heard[frames(1.42, 1.5)]);
        // About as loud as the line was, which is what the make-up is
        // set for, and all but gone in the silence.
        assert!(
            (0.5..2.0).contains(&(speaking / rms(&dry))),
            "{speaking} against {}",
            rms(&dry)
        );
        assert!(between < 0.05 * speaking, "{between} against {speaking}");
        assert!(heard.iter().all(|s| s.is_finite() && s.abs() < 2.0));
    }

    #[test]
    fn the_line_is_about_as_loud_whatever_the_number_of_bands() {
        let voice = take(said(RATE, 2.0, 130.0, 0.4));
        let loud = |bands: f32| {
            let patch = Patch {
                bands,
                ..Sounds::default().lead
            };
            let mut vocoder = Vocoder::new(voice.clone(), &patch, f64::from(RATE));
            rms(&through(&mut vocoder, 0..RATE as usize, 1.0)[RATE as usize / 2..])
        };
        let usual = loud(16.0);
        for bands in [4.0, 6.0, 10.0, 24.0, 32.0] {
            let ratio = loud(bands) / usual;
            assert!((0.6..1.6).contains(&ratio), "{bands} bands: {ratio}");
        }
    }

    #[test]
    fn the_voice_gives_the_line_its_bands_and_the_line_keeps_its_pitch() {
        // How much of a sound is at one frequency.
        let at = |sound: &[f32], hertz: f32| {
            let (mut sin, mut cos) = (0.0f32, 0.0f32);
            for (frame, s) in sound.iter().enumerate() {
                let turn = std::f32::consts::TAU * hertz * frame as f32 / RATE as f32;
                sin += s * turn.sin();
                cos += s * turn.cos();
            }
            (sin * sin + cos * cos).sqrt() / sound.len() as f32
        };
        let voice = take(said(RATE, 2.0, 130.0, 0.4));
        let mut vocoder = Vocoder::new(voice, &Sounds::default().lead, f64::from(RATE));
        let heard = through(&mut vocoder, 0..RATE as usize, 1.0);
        let heard = &heard[RATE as usize / 2..];
        // The vowel has a band at 700 Hz and none at 4400: of the
        // line's harmonics, the third stands and the twentieth is gone,
        // where the line itself has them in the ratio of their ranks.
        let (third, twentieth) = (at(heard, 660.0), at(heard, 4_400.0));
        assert!(third > 40.0 * twentieth, "{third} against {twentieth}");
        // And nothing of the voice's own pitch comes through.
        assert!(at(heard, 130.0) < 0.05 * third);
    }

    #[test]
    fn at_nothing_the_line_is_untouched_and_the_recording_moves_on() {
        let voice = take(said(RATE, 2.0, 130.0, 2.0));
        let patch = Sounds::default().lead;
        let mut vocoder = Vocoder::new(voice.clone(), &patch, f64::from(RATE));
        for frame in 0..RATE as usize {
            let line = saw(220.0, frame);
            assert_eq!(vocoder.tick(line, 0.0).to_bits(), line.to_bits());
        }
        // Woken a second in, it is where one that ran all along is,
        // once the bands of both have followed the voice.
        let woken = through(&mut vocoder, RATE as usize..2 * RATE as usize, 1.0);
        let mut along = Vocoder::new(voice, &patch, f64::from(RATE));
        let all = through(&mut along, 0..2 * RATE as usize, 1.0);
        let last = RATE as usize / 2..RATE as usize;
        let apart: Vec<f32> = woken[last.clone()]
            .iter()
            .zip(&all[RATE as usize..][last.clone()])
            .map(|(a, b)| a - b)
            .collect();
        assert!(rms(&apart) < 0.02 * rms(&woken[last]));
    }

    #[test]
    fn a_take_recorded_quietly_shapes_the_line_as_a_loud_one_does() {
        let loud = said(RATE, 2.0, 130.0, 2.0);
        let quiet: Vec<f32> = loud.iter().map(|s| 0.05 * s).collect();
        let patch = Sounds::default().lead;
        let mut one = Vocoder::new(take(loud), &patch, f64::from(RATE));
        let mut other = Vocoder::new(take(quiet), &patch, f64::from(RATE));
        let one = through(&mut one, 0..RATE as usize, 1.0);
        let other = through(&mut other, 0..RATE as usize, 1.0);
        assert!((rms(&one) / rms(&other) - 1.0).abs() < 0.01);
        // A silent one is not turned up into noise, nor refused.
        let mut silent = Vocoder::new(take(vec![0.0; 4_800]), &patch, f64::from(RATE));
        assert!(through(&mut silent, 0..4_800, 1.0)
            .iter()
            .all(|s| s.abs() < 1e-6));
    }

    #[test]
    fn the_consonants_let_through_the_top_of_the_voice_itself() {
        // A hiss: nothing a band keeps for long, all of it at the top.
        let mut noise = 0x2545_f491u32;
        let hiss: Vec<f32> = (0..RATE as usize)
            .map(|_| {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                0.2 * (noise as i32 as f32 / 2_147_483_648.0)
            })
            .collect();
        let run = |consonants: f32| {
            let patch = Patch {
                consonants,
                ..Sounds::default().lead
            };
            let mut vocoder = Vocoder::new(take(hiss.clone()), &patch, f64::from(RATE));
            // With no line under it, only the voice's own top is left.
            (0..RATE as usize)
                .map(|_| vocoder.tick(0.0, 1.0))
                .collect::<Vec<f32>>()
        };
        assert!(run(0.0).iter().all(|s| *s == 0.0));
        let some = rms(&run(1.0));
        assert!(some > 0.02, "{some}");
        assert!((rms(&run(0.5)) / some - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_section_starts_the_recording_where_from_says() {
        // A voice that only speaks in its second second.
        let mut frames = vec![0.0; RATE as usize];
        frames.extend(said(RATE, 1.0, 130.0, 0.5));
        let voice = take(frames);
        let run = |from: f32| {
            let patch = Patch {
                from,
                ..Sounds::default().lead
            };
            let mut vocoder = Vocoder::new(voice.clone(), &patch, f64::from(RATE));
            rms(&through(&mut vocoder, 0..RATE as usize / 2, 1.0))
        };
        assert!(run(0.0) < 1e-4);
        assert!(run(1.0) > 0.02);
        // And a pass that starts again starts it again.
        let patch = Sounds::default().lead;
        let mut vocoder = Vocoder::new(voice.clone(), &patch, f64::from(RATE));
        let first = through(&mut vocoder, 0..2 * RATE as usize, 1.0);
        vocoder.start(0.0);
        let again = through(&mut vocoder, 0..RATE as usize, 1.0);
        assert!(rms(&first[RATE as usize..]) > 0.02);
        // Once the levels it had have fallen, it is in its silence again.
        assert!(rms(&again[RATE as usize / 2..]) < 0.01 * rms(&first[RATE as usize..]));
        // Past its end a recording is silence, and so is the line.
        let late = through(&mut vocoder, 0..RATE as usize, 1.0);
        vocoder.start(3.0);
        let past = through(&mut vocoder, 0..RATE as usize, 1.0);
        assert!(rms(&late) > 0.02 && rms(&past[RATE as usize / 2..]) < 1e-4);
    }
}
