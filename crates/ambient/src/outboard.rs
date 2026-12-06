//! The players a generated part, or a written line, can hand its notes to.
//!
//! Most parts are played by loop voices, which make their own sound. A
//! part may instead name an instrument that already exists elsewhere in
//! the engine: the recorded electric piano of the lofi style, the piano
//! played from the table of its partials, the string machine of the
//! written pieces, or one of their three synthesisers. The part still
//! decides when a note starts and which one; a [`PartPlayer`] is what
//! sounds it.
//!
//! Each such part has a player of its own, so that its brightness, its
//! vibrato and its place around the listener are its own too.
//!
//! A written line is played by its synthesiser unless its sound block
//! names an instrument: it then has a player of this kind too, and the
//! notes the piece writes for the line go to it.

use crate::band::Keys;
use crate::dsp::Filter;
use crate::instrument::Outboard;
use crate::machines::{PartSynth, StringMachine};
use crate::modal::Modal;
use crate::piano::Piano;
use crate::piece::{Like, Patch, Sounds, Vowel};
use crate::sample::{Hit, Sample, Sampler};
use crate::score::LoopVoiceSpec;
use crate::soundfont::SoundBank;
use crate::spatial::Orbit;
use crate::tuning::Tuning;
use std::f32::consts::TAU;
use std::sync::Arc;

/// Where the brightness of a part pivots: what lies above this frequency
/// is turned up or down, what lies below is left alone.
const TILT_HERTZ: f32 = 800.0;

/// How hard the recorded piano is struck for a part's level: a part at
/// the usual `0.1` lands on the soft recording, a loud one on the firm.
const KEYS_STRIKE: f32 = 2.4;

/// How loud the recorded piano is for a part, against the pad at the same
/// level. Set by measurement, like the instruments' own levels.
const KEYS_LEVEL: f32 = 0.85;

/// How hard a synthesiser is played for a part's level.
const SYNTH_STRIKE: f32 = 6.0;

/// The note that reads a recording as it was made: middle C. A note
/// above it reads faster, an octave up twice as fast and for half as
/// long, and one below it slower.
const RECORDED_AT: i32 = 60;

/// How loud a recording is played for a line's level: a note of usual
/// strength, on a line at its usual level, plays it as loud as it was
/// made, on each side. The engine strikes such a note at 0.15, and what
/// is put in the middle is turned down on each side by the square root
/// of two.
const RECORDED_LEVEL: f32 = std::f32::consts::SQRT_2 / 0.15;

/// How much of a part goes to the listener's two ears when it is placed
/// around the head, against its level when it is not.
const PLACED_LEVEL: f32 = 0.7;

/// How a recording is read by the notes of its line: how long it is,
/// the seconds into it that a note starts from, how many slices it is
/// cut into, `0` for none, and whether the next note reads backwards.
#[derive(Clone, Copy, Default)]
struct Reading {
    seconds: f64,
    from: f64,
    slices: i32,
    backwards: bool,
}

enum Sound {
    // Boxed: each is large, and a part has only one of them.
    Keys(Box<Keys>),
    Strings(Box<StringMachine>),
    Synth(Box<PartSynth>),
    Struck(Box<Modal>),
    /// The measured piano: the engine's own, or one handed over in a
    /// bank and played in place of a sampled one.
    Piano(Box<Piano>),
    /// A sampled instrument, and the sample rate its holds are counted at.
    #[cfg(feature = "soundfont")]
    Sampled(Box<crate::soundfont::Sampled>, f64),
    /// A recording from outside, and the seconds into it that a note
    /// starts from. With no recording to read, it is silent.
    Recorded(Box<Sampler>, Reading),
}

pub(crate) struct PartPlayer {
    sound: Sound,
    /// One filter a side, to split the sound where the brightness pivots.
    tilt: [Filter; 2],
    /// How bright the part asks to be, `1` as the instrument is.
    brightness: f32,
    /// The vibrato the part asks for: its rate in hertz, its depth as a
    /// ratio, and where it is in its cycle.
    vibrato: Option<(f32, f64)>,
    phase: f32,
    /// By how much the pitch is bent right now.
    bend: f64,
    /// How open the synthesiser's filter is, from the piece's brightness.
    tone: f32,
    /// Where the part is around the listener, for headphones.
    orbit: Option<Orbit>,
}

impl PartPlayer {
    /// The player of a part, from the first of its loops: the part's
    /// instrument and settings are the same for all of them. `keys` is a
    /// piano already made, whose recordings this one then shares.
    pub(crate) fn new(
        outboard: Outboard,
        spec: &LoopVoiceSpec,
        sounds: &Sounds,
        keys: Option<&Keys>,
        bank: Option<&SoundBank>,
        sample_rate: f64,
    ) -> Self {
        let orbit = spec
            .orbit
            .map(|(turn, speed)| Orbit::new(turn, speed, sample_rate));
        Self::with(
            outboard,
            spec.brightness,
            spec.vibrato,
            orbit,
            sounds,
            keys,
            bank,
            sample_rate,
        )
    }

    /// The player of the strings' chords, where a piece names an
    /// instrument for them: as bright as the instrument is, with no waver
    /// but its own.
    pub(crate) fn chords(
        outboard: Outboard,
        sounds: &Sounds,
        bank: Option<&SoundBank>,
        sample_rate: f64,
    ) -> Self {
        Self::with(outboard, 1.0, None, None, sounds, None, bank, sample_rate)
    }

    /// The player of a written line that names an instrument. It is as
    /// bright as the instrument is, wavers as the line's sound block
    /// says, and stays where the instrument puts it between the two
    /// sides.
    pub(crate) fn line(
        outboard: Outboard,
        patch: &Patch,
        sounds: &Sounds,
        bank: Option<&SoundBank>,
        sample_rate: f64,
    ) -> Self {
        let vibrato = (patch.vibrato > 0.0).then(|| (patch.vibrato_rate, f64::from(patch.vibrato)));
        Self::with(
            outboard,
            1.0,
            vibrato,
            None,
            sounds,
            None,
            bank,
            sample_rate,
        )
    }

    /// The player of a line a piece declares for itself and gives no
    /// instrument: a synthesiser of its own, the one it says it is like,
    /// set as its block sets it. Whoever plays the line gives it its
    /// level and its place between the two sides.
    pub(crate) fn own(patch: &Patch, like: Like, sample_rate: f64) -> Self {
        Self {
            sound: Sound::Synth(Box::new(PartSynth::line(*patch, like, sample_rate))),
            tilt: [0, 1].map(|_| Filter::new(TILT_HERTZ, 0.7, sample_rate as f32)),
            brightness: 1.0,
            vibrato: None,
            phase: 0.0,
            bend: 1.0,
            tone: 1.0,
            orbit: None,
        }
    }

    /// Sets a synthesiser again as its line's block, or a curve, now
    /// has it. It says nothing to a player of anything else.
    pub(crate) fn set_patch(&mut self, patch: &Patch) {
        if let Sound::Synth(synth) = &mut self.sound {
            synth.set_patch(*patch);
        }
    }

    /// Gives a line's own synthesiser the recorded voice it is heard
    /// through. It says nothing to a player of anything else.
    pub(crate) fn spoken_by(&mut self, take: Arc<Vec<Sample>>, patch: &Patch) {
        if let Sound::Synth(synth) = &mut self.sound {
            synth.spoken_by(take, patch);
        }
    }

    /// Starts that voice again, `seconds` into a pass of a section.
    pub(crate) fn start_voice(&mut self, seconds: f64) {
        if let Sound::Synth(synth) = &mut self.sound {
            synth.start_voice(seconds);
        }
    }

    /// Starts a note of a line on its own synthesiser, as strong as it
    /// is written: the line's level is not spent on how hard it is
    /// played, as an instrument's is.
    pub(crate) fn play_written(&mut self, note: i32, velocity: f32, hold: f64, slide: bool) {
        if let Sound::Synth(synth) = &mut self.sound {
            if slide {
                synth.slide(note, velocity, hold);
            } else {
                synth.play(note, velocity, hold);
            }
        }
    }

    /// Has a line's own synthesiser draw a breath, `late` seconds from
    /// now and for `seconds`. An instrument draws none.
    pub(crate) fn inhale(&mut self, seconds: f64, late: f64) {
        if let Sound::Synth(synth) = &mut self.sound {
            synth.inhale(seconds, late);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn with(
        outboard: Outboard,
        brightness: f32,
        vibrato: Option<(f32, f64)>,
        orbit: Option<Orbit>,
        sounds: &Sounds,
        keys: Option<&Keys>,
        bank: Option<&SoundBank>,
        sample_rate: f64,
    ) -> Self {
        let recorded = || {
            Sound::Keys(Box::new(match keys {
                Some(keys) => keys.another(),
                None => Keys::new(sample_rate),
            }))
        };
        let sound = match outboard {
            Outboard::Sampled(program) => Self::sampled(program, vibrato, bank, sample_rate),
            Outboard::Keys => recorded(),
            // The engine's own piano. Its table is read, a test says so:
            // were it not, the recorded piano would play rather than
            // leave the part silent.
            Outboard::Piano => match crate::piano::shipped() {
                Some(table) => Sound::Piano(Box::new(Piano::new(table, sample_rate))),
                None => recorded(),
            },
            Outboard::Ensemble => Sound::Strings(Box::new(StringMachine::new(
                sample_rate,
                sounds.strings_vowel,
            ))),
            Outboard::Struck(struck) => Sound::Struck(Box::new(Modal::new(struck, sample_rate))),
            // A recording the bank was not given leaves its line silent:
            // nothing of the engine's can stand in for a sound from
            // outside, and the piece plays without it.
            Outboard::Recording(label) => {
                let sampler = match bank.and_then(|bank| bank.recorded(label)) {
                    Some(recorded) => Sampler::sharing(recorded.clone(), sample_rate),
                    None => Sampler::new(Vec::new(), sample_rate),
                };
                let seconds = bank
                    .and_then(|bank| bank.recorded(label))
                    .and_then(|recorded| recorded.first().map(crate::sample::Sample::seconds))
                    .unwrap_or(0.0);
                Sound::Recorded(
                    Box::new(sampler),
                    Reading {
                        seconds,
                        ..Reading::default()
                    },
                )
            }
            Outboard::Polysynth => {
                let mut synth = PartSynth::pad(sounds, sample_rate);
                if let Some((_, depth)) = vibrato {
                    synth.set_vibrato(depth as f32);
                }
                Sound::Synth(Box::new(synth))
            }
            Outboard::Synth(layer) => {
                let mut synth = PartSynth::new(sounds, layer, sample_rate);
                // The part's vibrato takes the place of the patch's.
                if let Some((_, depth)) = vibrato {
                    synth.set_vibrato(depth as f32);
                }
                Sound::Synth(Box::new(synth))
            }
        };
        Self {
            sound,
            tilt: [0, 1].map(|_| Filter::new(TILT_HERTZ, 0.7, sample_rate as f32)),
            brightness,
            vibrato,
            phase: 0.0,
            bend: 1.0,
            tone: 1.0,
            orbit,
        }
    }

    /// A sampled instrument from the bank, or the measured piano if the
    /// bank holds one and a piano is asked for. The engine only asks for
    /// one when it has a bank that plays it at this sample rate; should
    /// the bank refuse all the same, the string machine stands in rather
    /// than leave the part silent.
    fn sampled(
        program: u16,
        vibrato: Option<(f32, f64)>,
        bank: Option<&SoundBank>,
        sample_rate: f64,
    ) -> Sound {
        if let Some(table) = bank.and_then(|bank| bank.measured(program)) {
            return Sound::Piano(Box::new(Piano::new(table.clone(), sample_rate)));
        }
        #[cfg(feature = "soundfont")]
        {
            // The part's vibrato, back in cents for the bank's own.
            let cents = vibrato.map_or(0.0, |(_, depth)| 1200.0 * (1.0 + depth).log2() as f32);
            let sampled = bank
                .and_then(|bank| crate::soundfont::Sampled::new(bank, program, cents, sample_rate));
            if let Some(sampled) = sampled {
                return Sound::Sampled(Box::new(sampled), sample_rate);
            }
        }
        let _ = (program, vibrato, bank);
        Sound::Strings(Box::new(StringMachine::new(sample_rate, Vowel::Off)))
    }

    /// The piano of this player, if that is what it plays.
    pub(crate) fn keys(&self) -> Option<&Keys> {
        match &self.sound {
            Sound::Keys(keys) => Some(keys),
            _ => None,
        }
    }

    /// Puts the player in the piece's tuning. A sampled instrument stays
    /// on the keyboard's: the bank plays its notes where it recorded them,
    /// and the measured piano where its strings were found.
    pub(crate) fn set_tuning(&mut self, tuning: Tuning) {
        match &mut self.sound {
            Sound::Keys(keys) => keys.set_tuning(tuning),
            Sound::Strings(strings) => strings.set_tuning(tuning),
            Sound::Struck(modal) => modal.set_tuning(tuning),
            Sound::Synth(synth) => synth.set_tuning(tuning),
            Sound::Piano(_) => {}
            #[cfg(feature = "soundfont")]
            Sound::Sampled(..) => {}
            // A recording is where it was made, in no tuning.
            Sound::Recorded(..) => {}
        }
    }

    /// Where in its recording a note starts from now on, in seconds. It
    /// says nothing to a player of anything else.
    pub(crate) fn start_from(&mut self, seconds: f64) {
        if let Sound::Recorded(_, reading) = &mut self.sound {
            reading.from = seconds.max(0.0);
        }
    }

    /// Whether the next note of a recording is read backwards. It says
    /// nothing to a player of anything else.
    pub(crate) fn read_backwards(&mut self, backwards: bool) {
        if let Sound::Recorded(_, reading) = &mut self.sound {
            reading.backwards = backwards;
        }
    }

    /// How many slices a recording is cut into, `0` for none. It says
    /// nothing to a player of anything else.
    pub(crate) fn cut_into(&mut self, slices: f32) {
        if let Sound::Recorded(_, reading) = &mut self.sound {
            reading.slices = slices.round().max(0.0) as i32;
        }
    }

    /// The table of the measured piano, if that is what this plays: its
    /// free strings answer under the pedal, and are told from it. Nothing
    /// else has strings to answer: a bank's piano is the recording of its
    /// notes one by one.
    pub(crate) fn piano_table(&self) -> Option<&std::sync::Arc<crate::piano::Table>> {
        match &self.sound {
            Sound::Piano(piano) => Some(piano.table()),
            _ => None,
        }
    }

    /// Starts a note. `level` is the part's level as the section leaves
    /// it; the times are the loop's own, in seconds.
    pub(crate) fn play(&mut self, note: i32, level: f32, hold: f64, attack: f64, release: f64) {
        match &mut self.sound {
            Sound::Keys(keys) => {
                let velocity = (KEYS_STRIKE * level).clamp(0.05, 0.6);
                keys.play(note, velocity, hold, 0.0, release, KEYS_LEVEL);
            }
            Sound::Strings(strings) => strings.play(note, level, hold, attack, release),
            // A struck note has no attack to speak of, and its release
            // is its own dying away.
            Sound::Struck(modal) => modal.play(note, level, hold),
            Sound::Synth(synth) => {
                synth.play(note, (SYNTH_STRIKE * level).clamp(0.1, 1.0), hold);
            }
            // Struck as hard as the bank's piano would be.
            Sound::Piano(piano) => {
                piano.play(note, crate::soundfont::velocity(level) as f32, hold);
            }
            #[cfg(feature = "soundfont")]
            Sound::Sampled(sampled, sample_rate) => sampled.play(note, level, hold, *sample_rate),
            // The note is the pace the recording is read at, and its
            // length cuts it. It has died away by the time the note
            // ends, over its release: let go only then, it would say the
            // start of what follows in the recording under the next
            // note. Started inside the recording, it comes in over its
            // attack, where a cut at once would click; started where
            // the recording does, it is what was made.
            //
            // Cut into slices, the recording is what lies between where
            // its notes start and its end, in equal parts, and the note
            // is the slice: middle C the first, each semitone up the
            // next. Each is read at the pace it was made at, and a note
            // that names no slice is silent.
            Sound::Recorded(sampler, reading) => {
                let (from, speed) = if reading.slices > 0 {
                    let slice = note - RECORDED_AT;
                    if !(0..reading.slices).contains(&slice) {
                        return;
                    }
                    let each =
                        (reading.seconds - reading.from).max(0.0) / f64::from(reading.slices);
                    (reading.from + f64::from(slice) * each, 1.0)
                } else {
                    (
                        reading.from,
                        2f64.powf(f64::from(note - RECORDED_AT) / 12.0),
                    )
                };
                sampler.play(&Hit {
                    sample: 0,
                    speed,
                    gain: RECORDED_LEVEL * level,
                    pan: 0.0,
                    late: 0.0,
                    hold: (hold - release).max(0.0),
                    release,
                    from,
                    // Read backwards, a note starts inside whatever it
                    // names.
                    rise: if from > 0.0 || reading.backwards {
                        attack
                    } else {
                        0.0
                    },
                    backwards: reading.backwards,
                });
            }
        }
    }

    /// Moves the slow parts forward by `dt` seconds. `brightness`, from
    /// `0` to `1`, is the piece's own, as the voices hear it.
    pub(crate) fn control(&mut self, dt: f64, brightness: f32) {
        self.tone = (0.6 + 0.8 * brightness) * self.brightness;
        if let Some((rate, depth)) = self.vibrato {
            self.phase = (self.phase + rate * dt as f32).fract();
            self.bend = 1.0 + depth * f64::from((self.phase * TAU).sin());
        }
        if let Some(orbit) = &mut self.orbit {
            orbit.advance(dt);
        }
        // A sampled instrument is rendered a control block at a time, and
        // so is the measured piano.
        if let Sound::Piano(piano) = &mut self.sound {
            piano.control();
        }
        #[cfg(feature = "soundfont")]
        if let Sound::Sampled(sampled, _) = &mut self.sound {
            sampled.control();
        }
    }

    pub(crate) fn tick(&mut self) -> (f32, f32) {
        let (left, right) = match &mut self.sound {
            Sound::Keys(keys) => keys.tick(self.bend),
            Sound::Strings(strings) => strings.tick(self.bend as f32),
            Sound::Struck(modal) => modal.tick(),
            Sound::Piano(piano) => piano.tick(),
            #[cfg(feature = "soundfont")]
            Sound::Sampled(sampled, _) => sampled.tick(),
            // A vibrato bends the pace it is read at, as a tape wavers.
            Sound::Recorded(sampler, _) => sampler.tick(self.bend),
            // A synthesiser has a filter of its own to be bright with.
            Sound::Synth(synth) => {
                let (left, right) = synth.tick(self.tone);
                return self.placed(left, right);
            }
        };
        // Turn what lies above the pivot up or down.
        let low = [self.tilt[0].tick(left).low, self.tilt[1].tick(right).low];
        // A brighter part is not a louder one: what is added on top is
        // partly taken back from the whole.
        let even = 1.0 / (1.0 + 0.4 * (self.brightness - 1.0).max(0.0));
        let left = even * (low[0] + self.brightness * (left - low[0]));
        let right = even * (low[1] + self.brightness * (right - low[1]));
        self.placed(left, right)
    }

    /// Where the sound is heard from: as it is, or around the listener.
    fn placed(&mut self, left: f32, right: f32) -> (f32, f32) {
        match &mut self.orbit {
            Some(orbit) => orbit.tick(PLACED_LEVEL * (left + right)),
            None => (left, right),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::Label;

    #[test]
    fn a_recording_is_played_as_it_was_made_and_faster_by_a_higher_note() {
        const RATE: u32 = 48_000;
        // A tenth of a second that climbs, so that every frame is told
        // from its neighbours.
        let made: Vec<i16> = (0..4_800).map(|frame| 4 * frame).collect();
        let bank = SoundBank::recording("take", &crate::sample::wav_bytes(RATE, 1, &made))
            .expect("a recording");
        let sounds = Sounds::default();
        let heard = |bank: Option<&SoundBank>, note: i32, from: f64| -> Vec<(f32, f32)> {
            let label = Label::new("take").expect("a name");
            let mut player = PartPlayer::line(
                Outboard::Recording(label),
                &sounds.sequence2,
                &sounds,
                bank,
                f64::from(RATE),
            );
            player.start_from(from);
            // A note of usual strength on a line at its usual level, as
            // the engine strikes it.
            let (attack, release) = (
                f64::from(sounds.sequence2.attack),
                f64::from(sounds.sequence2.release),
            );
            player.play(note, 0.15, 1.0, attack, release);
            (0..4_000).map(|_| player.tick()).collect()
        };
        let frame = |at: usize| f32::from(made[at]) / 32_768.0;
        // At middle C it is what was recorded, as loud, on both sides.
        let plain = heard(Some(&bank), 60, 0.0);
        for (at, (left, right)) in plain.iter().enumerate().skip(1) {
            assert!((left - frame(at)).abs() < 2e-4, "{at}: {left}");
            assert_eq!(left, right);
        }
        // An octave up it is read twice as fast, and is over in half
        // the time.
        let above = heard(Some(&bank), 72, 0.0);
        for (at, (left, _)) in above.iter().enumerate().take(2_300).skip(1) {
            assert!((left - frame(2 * at)).abs() < 2e-4, "{at}: {left}");
        }
        assert!(above[2_500..].iter().all(|(left, _)| left.abs() < 1e-5));
        // Started inside, it is the recording from there on, once it
        // has come in over the line's attack, two thousandths of a
        // second on a sequence left as it is.
        let inside = heard(Some(&bank), 60, 0.05);
        assert!(inside[0].0 < 0.1 * frame(2_400));
        for (at, (left, _)) in inside.iter().enumerate().take(2_300).skip(100) {
            assert!((left - frame(2_400 + at)).abs() < 2e-4, "{at}: {left}");
        }
        // Cut into four, the note is the slice and no longer the pace:
        // middle C the first, each semitone up the next, each as it was
        // made. A note that names no slice is silent.
        let slice = |note: i32, backwards: bool| -> Vec<(f32, f32)> {
            let label = Label::new("take").expect("a name");
            let mut player = PartPlayer::line(
                Outboard::Recording(label),
                &sounds.sequence2,
                &sounds,
                Some(&bank),
                f64::from(RATE),
            );
            player.cut_into(4.0);
            player.read_backwards(backwards);
            // A note as long as a slice, a fortieth of a second.
            player.play(note, 0.15, 0.025, 0.001, 0.01);
            (0..1_200).map(|_| player.tick()).collect()
        };
        let first = slice(60, false);
        assert!((first[300].0 - frame(300)).abs() < 2e-4);
        let third = slice(62, false);
        assert!((third[300].0 - frame(2_400 + 300)).abs() < 2e-4);
        for outside in [59, 64] {
            assert!(slice(outside, false).iter().all(|both| *both == (0.0, 0.0)));
        }
        // Marked to be read backwards, it is that slice from its end.
        let back = slice(62, true);
        assert!(
            (back[300].0 - frame(2_400 + 1_200 - 300)).abs() < 2e-4,
            "{}",
            back[300].0
        );
        assert!(back[100].0 > back[600].0);
        // A recording the bank was not given, or no bank at all, leaves
        // the line silent.
        let other = SoundBank::measured_piano(&crate::piano::small_table()).expect("a piano");
        for bank in [None, Some(&other)] {
            assert!(heard(bank, 60, 0.0).iter().all(|both| *both == (0.0, 0.0)));
        }
    }
}
