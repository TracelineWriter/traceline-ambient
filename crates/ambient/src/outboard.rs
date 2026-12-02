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
use crate::piece::{Patch, Sounds, Vowel};
use crate::score::LoopVoiceSpec;
use crate::soundfont::SoundBank;
use crate::spatial::Orbit;
use crate::tuning::Tuning;
use std::f32::consts::TAU;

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

/// How much of a part goes to the listener's two ears when it is placed
/// around the head, against its level when it is not.
const PLACED_LEVEL: f32 = 0.7;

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
