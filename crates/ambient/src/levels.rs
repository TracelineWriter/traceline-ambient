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

/// How far under what a render is as a whole its sound is taken to have
/// died away, in decibels, unless whoever asks says otherwise.
pub const RUNG_OUT: f64 = 40.0;

/// How long a render rings after its last note: the seconds between
/// `from`, when that note starts, and the moment the sound has fallen
/// `under` decibels below the loudness of the whole, for good. It is
/// followed in tenths of a second, on the blocks of four tenths the
/// loudness is made of.
///
/// `None` when there was nothing to hear, and when the sound is still
/// above that as the render stops: it has not been heard to die. A piece
/// with a wind or a bed of air under it may never be, by itself; a
/// playlist that ends takes its last piece down to silence.
///
/// It is a number and nothing more: how long an ending should ring is
/// for an ear to say, of one piece at a time.
pub fn rings(meter: &Meter, from: f64, under: f64) -> Option<f64> {
    let whole = meter.loudness();
    if !whole.is_finite() {
        return None;
    }
    let moments = meter.moments();
    let last = moments.iter().rposition(|level| *level > whole - under)?;
    if last + 1 == moments.len() {
        return None;
    }
    // The first block that is under it, with every block after: it
    // starts a tenth of a second after the last one that is not.
    Some(((last + 1) as f64 / 10.0 - from).max(0.0))
}

/// The length of the stretches a held note is followed by, and how far
/// one starts after the last, in seconds: long enough to hold many
/// cycles of a low note, short enough that a note beating once a second
/// is seen to.
const HELD_STRETCH: f64 = 0.2;
const HELD_STEP: f64 = 0.1;

/// How far under its loudest a held note is taken to have died, in
/// decibels: what it does below that is not what a listener follows.
const HELD_FLOOR: f64 = 40.0;

/// How far a held note comes back, in decibels: the most it falls and
/// then rises again, on either side, between `from` and `to` seconds of
/// `sound`, which is interleaved in stereo.
///
/// A note that only dies away comes back by nothing, and neither does
/// one that swells and falls, as a bow leans into it: what is measured
/// is a fall followed by a rise, the smaller of the two. That is what two
/// tones nearly alike do when they are heard together, the oscillators
/// of a detune or a note and its copy from a chorus, an echo or a room
/// whose lengths move: they cancel and return, and the note is heard to
/// be played again while it is held. The beating that gives a bright
/// sound its body does not show here, each of its harmonics returning
/// at its own moment.
pub fn comes_back(sound: &[f32], sample_rate: u32, from: f64, to: f64) -> f64 {
    let rate = f64::from(sample_rate);
    let frames = sound.len() / 2;
    let mut most = 0.0f64;
    for side in 0..2 {
        // The level of each stretch, in decibels.
        let mut levels = Vec::new();
        let mut at = from;
        while at + HELD_STRETCH <= to {
            let (start, end) = ((at * rate) as usize, ((at + HELD_STRETCH) * rate) as usize);
            if end > frames {
                break;
            }
            let power: f64 = sound[2 * start..2 * end]
                .iter()
                .skip(side)
                .step_by(2)
                .map(|sample| f64::from(*sample).powi(2))
                .sum::<f64>()
                / (end - start) as f64;
            levels.push(10.0 * power.max(1e-12).log10());
            at += HELD_STEP;
        }
        // What is left once the note has died is not followed.
        let loudest = levels.iter().copied().fold(f64::MIN, f64::max);
        if let Some(died) = levels
            .iter()
            .position(|level| *level < loudest - HELD_FLOOR)
        {
            levels.truncate(died);
        }
        // At each stretch, how far the note had fallen to get there and
        // how far it rises after: the smaller is how far it came back.
        let mut before = f64::MIN;
        for (index, level) in levels.iter().enumerate() {
            before = before.max(*level);
            let after = levels[index..].iter().copied().fold(f64::MIN, f64::max);
            most = most.max((before - level).min(after - level));
        }
    }
    most
}

/// By how much a line falls from each section of a piece to the next,
/// in decibels: one number for each section after the first, positive
/// where the line is quieter there than in the section before. `levels`
/// is how loud the line is in each section, in the order they are
/// played, and `None` where it plays nothing: a line that rests in
/// either of two sections does not fall between them.
///
/// A piece may be quieter in its verse than in its refrain, and is
/// written to be. The line that carries its melody is another matter:
/// when it falls with the rest, or further, the verse is heard to fall
/// away, and what was under the melody is heard over it.
pub fn falls(levels: &[Option<f64>]) -> Vec<Option<f64>> {
    levels
        .windows(2)
        .map(|pair| Some(pair[0]? - pair[1]?))
        .collect()
}

/// How far each line of a section stands under the loudest line there,
/// in decibels, with which line that is: `levels` is how loud each line
/// is in the section, and `None` for a line that plays nothing there,
/// which is `None` here too. A line that plays and gives no sound is
/// under by all there is, [`f64::INFINITY`]. Empty of anything to say
/// when no line sounds.
///
/// A line a long way under the loudest is written and not heard: the
/// ear follows what is in front, and a line twenty decibels behind it
/// is a colour at most.
pub fn under(levels: &[Option<f64>]) -> Vec<Option<(f64, usize)>> {
    let loudest = levels
        .iter()
        .enumerate()
        .filter_map(|(line, level)| Some((line, (*level)?)))
        .filter(|(_, level)| level.is_finite())
        .max_by(|a, b| a.1.total_cmp(&b.1));
    levels
        .iter()
        .map(|level| {
            let (line, loudest) = loudest?;
            Some((loudest - (*level)?, line))
        })
        .collect()
}

/// How far each side of a jump the sound is looked at, in frames: more
/// than a cycle of the lowest note a bass plays, so that a wave made of
/// jumps, a square or a sawtooth, always has its own jumps beside it.
const CLICK_REACH: usize = 2048;

/// The frames each side of a jump that are the jump itself: a spike is
/// a step up and a step down, and a step through a filter takes a
/// sample or two.
const CLICK_ITSELF: usize = 3;

/// How many times the largest step beside it a step must be to be a
/// click. The clicks of a sung line, heard as cracks, stood between
/// two and a half and seven times above theirs; the same line without
/// them has no step above its neighbours at all.
const CLICK_STANDS: f32 = 2.5;

/// The smallest step that is a click, as a share of full scale: forty
/// decibels under it. Under that, a jump is not heard as one.
const CLICK_LEAST: f32 = 0.01;

/// Clicks closer than this, in seconds, are one click.
const CLICK_APART: f64 = 0.005;

/// Finds the clicks of a render: the places where the sound jumps from
/// one sample to the next by far more than it moves anywhere near.
///
/// A sound moves from sample to sample by steps of much the same size:
/// small ones for a low or a dark sound, large ones for a bright one,
/// and a wave made of jumps makes the same jump every cycle. A click is
/// a step that stands alone: at least a hundredth of full scale, and
/// two and a half times the largest step within four hundredths of a
/// second either side. That is what a level moved at once does to a
/// note still ringing, or a note cut where it stands.
///
/// A drum's stroke is such a jump, and is meant: this is for a line
/// that is not a drum, heard alone. It keeps a few hundredths of a
/// second of the sound and no more, so it follows a render of any
/// length; what jumps in the last of those, as the render stops, is
/// not seen.
#[derive(Debug, Clone)]
pub struct Clicks {
    rate: f64,
    /// The last sample of each side, and the steps that led to it and
    /// to those before, oldest first.
    last: [f32; 2],
    steps: [std::collections::VecDeque<f32>; 2],
    /// How many frames have been heard.
    heard: u64,
    /// When each click is, in seconds.
    found: Vec<f64>,
}

impl Clicks {
    pub fn new(sample_rate: f64) -> Self {
        // Silence before the first sample: a render that starts on a
        // jump clicks there.
        let silence = || std::iter::repeat_n(0.0, 2 * CLICK_REACH + 1).collect();
        Self {
            rate: sample_rate,
            last: [0.0; 2],
            steps: [silence(), silence()],
            heard: 0,
            found: Vec::new(),
        }
    }

    /// Hears interleaved stereo samples.
    pub fn hear(&mut self, sound: &[f32]) {
        for frame in sound.chunks_exact(2) {
            for (side, sample) in frame.iter().enumerate() {
                let steps = &mut self.steps[side];
                steps.pop_front();
                steps.push_back(sample - self.last[side]);
                self.last[side] = *sample;
                // The step in the middle is judged, now that what
                // follows it is known as well as what came before.
                let step = steps[CLICK_REACH].abs();
                if step < CLICK_LEAST || self.heard < CLICK_REACH as u64 {
                    continue;
                }
                // From the nearest outwards: in a sound made of large
                // steps the first one that matches it is close by.
                let matched = (CLICK_ITSELF + 1..=CLICK_REACH).any(|away| {
                    let beside = steps[CLICK_REACH - away]
                        .abs()
                        .max(steps[CLICK_REACH + away].abs());
                    step < CLICK_STANDS * beside
                });
                if matched {
                    continue;
                }
                let at = (self.heard - CLICK_REACH as u64) as f64 / self.rate;
                if self.found.last().is_none_or(|last| at - last > CLICK_APART) {
                    self.found.push(at);
                }
            }
            self.heard += 1;
        }
    }

    /// When each click heard so far is, in seconds from the first
    /// sample.
    pub fn found(&self) -> &[f64] {
        &self.found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_that_beats_comes_back_and_one_that_dies_or_swells_does_not() {
        // Eight seconds of a tone shaped by `level`, the same both sides.
        let held = |level: &dyn Fn(f64) -> f64| -> Vec<f32> {
            let mut sound = Vec::with_capacity(8 * 48_000 * 2);
            for frame in 0..8 * 48_000 {
                let seconds = frame as f64 / 48_000.0;
                let sample = level(seconds) * (seconds * 440.0 * std::f64::consts::TAU).sin();
                sound.extend([sample as f32, sample as f32]);
            }
            sound
        };
        let back = |level: &dyn Fn(f64) -> f64| comes_back(&held(level), 48_000, 0.5, 7.5);
        // Held level, or dying away: nothing comes back.
        assert!(back(&|_| 0.2) < 0.05);
        assert!(back(&|seconds| 0.3 * (-seconds).exp()) < 0.05);
        // Swelling to its middle and falling, as a bowed note: nothing.
        assert!(back(&|seconds| 0.1 + 0.1 * (seconds * std::f64::consts::PI / 8.0).sin()) < 0.05);
        // Two tones a hertz apart, one half as loud as the other: the
        // note goes from 1.5 to 0.5 of itself and back, nine and a half
        // decibels, once a second.
        let beating = back(&|seconds| 0.1 * (1.0 + 0.5 * (seconds * std::f64::consts::TAU).cos()));
        assert!((8.0..10.0).contains(&beating), "{beating}");
        // And the same while it dies away is still seen.
        let dying = back(&|seconds| {
            0.3 * (-0.5 * seconds).exp() * (1.0 + 0.5 * (seconds * std::f64::consts::TAU).cos())
        });
        assert!(dying > 5.0, "{dying}");
    }

    #[test]
    fn a_render_rings_until_it_is_far_under_itself_for_good() {
        // Ten seconds of a tone, which then dies at `fall` decibels a
        // second down to `floor` under itself, for ten seconds more.
        let heard = |fall: f64, floor: f64| -> Meter {
            let mut meter = Meter::new(48_000.0);
            let mut sound = Vec::with_capacity(20 * 48_000 * 2);
            for frame in 0..20 * 48_000 {
                let seconds = frame as f64 / 48_000.0;
                let under = (fall * (seconds - 10.0)).clamp(0.0, floor);
                let sample = 0.2
                    * 10f64.powf(-under / 20.0)
                    * (seconds * 440.0 * std::f64::consts::TAU).sin();
                sound.extend([sample as f32, sample as f32]);
            }
            meter.hear(&sound);
            meter
        };
        // Ten decibels a second: forty under after four seconds, twenty
        // after two, counted from the note that starts at ten seconds.
        // The whole is a little under the tone, the fall being part of
        // it, and a block of four tenths is under a moment before its
        // middle is.
        let dies = heard(10.0, 120.0);
        let forty = rings(&dies, 10.0, RUNG_OUT).expect("it dies");
        assert!((3.5..4.3).contains(&forty), "{forty}");
        let twenty = rings(&dies, 10.0, 20.0).expect("it dies");
        assert!((1.5..2.3).contains(&twenty), "{twenty}");
        // Counted from a note that starts later, it is that much less,
        // and nothing from one that starts once the sound has died.
        assert!((rings(&dies, 12.0, RUNG_OUT).unwrap() - (forty - 2.0)).abs() < 1e-9);
        assert_eq!(rings(&dies, 19.0, RUNG_OUT), Some(0.0));
        // A sound that falls to a floor thirty under itself and stays
        // there, as a wind does, is never forty under: it is not heard
        // to die. It is twenty under, on the way.
        let stays = heard(10.0, 30.0);
        assert_eq!(rings(&stays, 10.0, RUNG_OUT), None);
        assert!(rings(&stays, 10.0, 20.0).is_some());
        // And a tone cut where it stands, or nothing at all, says
        // nothing.
        assert_eq!(rings(&heard(0.0, 0.0), 10.0, RUNG_OUT), None);
        assert_eq!(rings(&Meter::new(48_000.0), 0.0, RUNG_OUT), None);
    }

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

    #[test]
    fn a_line_that_falls_from_one_section_to_the_next_is_said_by_how_much() {
        // A refrain, a verse five and a half decibels under it, a bridge
        // where the line rests, and the refrain again.
        let lead = [Some(-18.0), Some(-23.5), None, Some(-18.0)];
        assert_eq!(falls(&lead), [Some(5.5), None, None]);
        // A line that rises falls by less than nothing.
        assert_eq!(falls(&[Some(-23.5), Some(-18.0)]), [Some(-5.5)]);
        // One section, or none: nothing to fall from.
        assert!(falls(&[Some(-18.0)]).is_empty());
        assert!(falls(&[]).is_empty());
    }

    #[test]
    fn a_line_far_under_the_loudest_of_its_section_is_said_with_that_line() {
        // A bass in front, a lead near it, a piano twenty-four under,
        // and a line that plays nothing in the section.
        let section = [Some(-18.0), Some(-20.0), Some(-42.0), None];
        assert_eq!(
            under(&section),
            [Some((0.0, 0)), Some((2.0, 0)), Some((24.0, 0)), None]
        );
        // A line that plays and gives no sound is under by all there is.
        let silent = under(&[Some(f64::NEG_INFINITY), Some(-20.0)]);
        assert_eq!(silent, [Some((f64::INFINITY, 1)), Some((0.0, 1))]);
        // Where nothing sounds there is no loudest to be under.
        assert_eq!(under(&[None, Some(f64::NEG_INFINITY)]), [None, None]);
    }

    /// Two seconds of sound, the same both sides, as `wave` gives each
    /// frame from its time in seconds, heard for its clicks.
    fn clicks_of(wave: impl Fn(f64) -> f64) -> Vec<f64> {
        let mut clicks = Clicks::new(48_000.0);
        let sound: Vec<f32> = (0..2 * 48_000)
            .flat_map(|frame| {
                let sample = wave(f64::from(frame) / 48_000.0) as f32;
                [sample, sample]
            })
            .collect();
        // In blocks of an odd size: what is found does not depend on
        // how the render is cut.
        for block in sound.chunks(2 * 1001) {
            clicks.hear(block);
        }
        clicks.found().to_vec()
    }

    #[test]
    fn a_jump_that_stands_alone_is_a_click_and_a_wave_made_of_jumps_is_not() {
        use std::f64::consts::TAU;
        let tone = |seconds: f64| 0.2 * (seconds * 220.0 * TAU).sin();
        // A tone that rises and falls slowly has none.
        let swell = |seconds: f64| (seconds * TAU / 4.0).sin();
        assert!(clicks_of(|seconds| swell(seconds) * tone(seconds)).is_empty());
        // Its level moved at once, at one second, where the tone is at
        // its fullest: one click, there.
        let moved = clicks_of(|seconds| {
            let level = if seconds < 1.0 + 0.25 / 220.0 {
                1.0
            } else {
                0.3
            };
            level * tone(seconds)
        });
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert!((moved[0] - 1.0).abs() < 0.002, "{moved:?}");
        // A single sample out of place is one click, not two.
        let spike = clicks_of(|seconds| {
            let out = if (seconds * 48_000.0).round() as u32 == 60_000 {
                0.3
            } else {
                0.0
            };
            tone(seconds) + out
        });
        assert_eq!(spike.len(), 1, "{spike:?}");
        assert!((spike[0] - 1.25).abs() < 0.001, "{spike:?}");
        // A square and a sawtooth jump every cycle, low or high, and
        // each jump has the others beside it: no click.
        for pitch in [41.0, 220.0, 1760.0] {
            let square = clicks_of(|seconds| {
                if (seconds * pitch).fract() < 0.5 {
                    0.2
                } else {
                    -0.2
                }
            });
            assert!(square.is_empty(), "{pitch}: {square:?}");
            let saw = clicks_of(|seconds| 0.4 * (seconds * pitch).fract() - 0.2);
            assert!(saw.is_empty(), "{pitch}: {saw:?}");
        }
        // A sound that starts at its full level out of silence clicks
        // where it starts, and one cut where it stands, where it ends.
        let cut = clicks_of(|seconds| {
            let sounds = (0.5..1.5).contains(&seconds);
            if sounds {
                0.2 * (seconds * 220.0 * TAU).cos()
            } else {
                0.0
            }
        });
        assert_eq!(cut.len(), 2, "{cut:?}");
        // A jump too small to be heard as one is left.
        let small = clicks_of(|seconds| if seconds < 1.0 { 0.0 } else { 0.005 });
        assert!(small.is_empty(), "{small:?}");
        // And noise, whose every step is as large as the next, has none.
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let noise: Vec<f64> = (0..2 * 48_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                0.4 * ((state >> 40) as f64 / (1u64 << 24) as f64) - 0.2
            })
            .collect();
        let hiss = clicks_of(|seconds| noise[((seconds * 48_000.0).round() as usize).min(95_999)]);
        assert!(hiss.is_empty(), "{hiss:?}");
    }

    #[test]
    fn a_stretch_of_a_render_is_measured_on_its_own() {
        // Ten seconds quiet, ten twice as loud, ten quiet again.
        let mut meter = Meter::new(48_000.0);
        tone(&mut meter, 0.1, 10);
        tone(&mut meter, 0.2, 10);
        tone(&mut meter, 0.1, 10);
        let (first, second) = (meter.between(0.0, 10.0), meter.between(10.0, 20.0));
        assert!((second - first - 6.02).abs() < 0.1, "{first} {second}");
        assert!((meter.between(20.0, 30.0) - first).abs() < 0.1);
        // The whole of it is the whole.
        assert_eq!(meter.between(0.0, 30.0), meter.loudness());
        // Nothing heard there, nothing measured: past the end, the
        // wrong way round, or too short to be a block.
        assert_eq!(meter.between(30.0, 40.0), f64::NEG_INFINITY);
        assert_eq!(meter.between(20.0, 10.0), f64::NEG_INFINITY);
        assert_eq!(meter.between(5.0, 5.2), f64::NEG_INFINITY);
    }
}
