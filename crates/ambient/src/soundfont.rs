//! Sampled instruments: real ones, recorded, read from a SoundFont.
//!
//! A SoundFont is a bank of recordings of instruments, note by note, in a
//! file of its own. With the `soundfont` feature the engine can play a
//! generated part on any instrument of such a bank; the playing is done by
//! the `rustysynth` crate, and everything after it, the reverberation, the
//! placing around the listener, the mix, stays the engine's own.
//!
//! The engine ships no bank: one is handed to it when it is built. A piece
//! that names a sampled instrument still plays without one, or without
//! the feature: each instrument then falls back on the nearest of the
//! engine's own, so that a piece file never depends on a bank to be read.
//!
//! Instruments are named as General MIDI numbers them, which is how every
//! general bank is laid out: a number from 0 to 127, and for the common
//! ones a name.

use crate::instrument::Instrument;
use crate::piano::Table;
use crate::piece::Played;
use std::sync::Arc;

/// The program of the piano, which a measured one is played in place of.
const PIANO: u8 = 0;

/// How hard an instrument is played for a part's level, as a MIDI
/// velocity: a part at the usual `0.1` is played mezzo-piano.
const STRIKE: f32 = 640.0;

/// The velocity a part's level strikes a sampled instrument at.
pub(crate) fn velocity(level: f32) -> i32 {
    (STRIKE * level).clamp(16.0, 120.0) as i32
}

/// The instruments a piece can ask for by name, with their General MIDI
/// program, counted from 0. Any other program can be asked for by number.
pub(crate) const PROGRAMS: [(&str, u8); 34] = [
    ("piano", 0),
    ("electric-piano", 4),
    ("harpsichord", 6),
    ("celesta", 8),
    ("glockenspiel", 9),
    ("music-box", 10),
    ("vibraphone", 11),
    ("marimba", 12),
    ("tubular-bells", 14),
    ("organ", 19),
    ("accordion", 21),
    ("guitar", 24),
    ("steel-guitar", 25),
    ("double-bass", 32),
    ("violin", 40),
    ("viola", 41),
    ("cello", 42),
    ("contrabass", 43),
    ("pizzicato", 45),
    ("harp", 46),
    ("string-section", 48),
    ("choir", 52),
    ("trumpet", 56),
    ("muted-trumpet", 59),
    ("horn", 60),
    ("oboe", 68),
    ("english-horn", 69),
    ("bassoon", 70),
    ("clarinet", 71),
    ("flute", 73),
    ("pan-flute", 75),
    ("warm-pad", 89),
    ("halo-pad", 94),
    ("crystal", 98),
];

/// The program a piece names, by its name or by its number.
pub(crate) fn program(name: &str) -> Option<u8> {
    PROGRAMS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, program)| *program)
        .or_else(|| name.parse().ok().filter(|program| *program < 128))
}

/// The name of a program, as a piece would write it: its name if it has
/// one, its number otherwise.
pub(crate) fn program_name(program: u8) -> String {
    PROGRAMS
        .iter()
        .find(|(_, known)| *known == program)
        .map_or_else(|| program.to_string(), |(name, _)| (*name).to_string())
}

/// What plays a part, once it is known whether there is a bank: the
/// instrument the part names, unless it is a sampled one that cannot be
/// played here. It then gives way to the stand-in the part chose, or to
/// the nearest of the engine's own. This is the one place that decides
/// it: the engine plays by it, and a piece reports by it.
pub(crate) fn played_by(
    instrument: Instrument,
    stand_in: Option<Instrument>,
    bank: Option<&SoundBank>,
    sample_rate: f64,
) -> Instrument {
    let Instrument::Sampled(program) = instrument else {
        return instrument;
    };
    let playable = bank.is_some_and(|bank| bank.plays(program, sample_rate));
    if playable {
        instrument
    } else {
        stand_in.unwrap_or_else(|| fallback(program))
    }
}

/// What plays a written line that names an instrument, once it is known
/// whether there is a bank; `None` is the line's own synthesiser. An
/// instrument of the engine's plays as asked. A sampled one plays if the
/// bank has it and can be played here; otherwise the line falls on the
/// stand-in the piece chose, or on its synthesiser, set as the piece sets
/// it: a line was written for that machine before it was given another.
pub(crate) fn line_played_by(
    played: Played,
    bank: Option<&SoundBank>,
    sample_rate: f64,
) -> Option<Instrument> {
    let Instrument::Sampled(program) = played.instrument else {
        return Some(played.instrument);
    };
    let playable = bank.is_some_and(|bank| bank.plays(program, sample_rate));
    if playable {
        Some(played.instrument)
    } else {
        played.stand_in
    }
}

/// The engine's own instrument nearest to a sampled one, for when there
/// is no bank to play it from. General MIDI groups its programs in
/// families of eight, which is most of what this needs to know.
pub(crate) fn fallback(program: u8) -> Instrument {
    match program {
        // Pianos and electric pianos.
        0..=7 => Instrument::Keys,
        // Struck metal, wood and glass.
        8..=15 => Instrument::Glass,
        // Organs and accordions.
        16..=23 => Instrument::Reed,
        // Guitars and basses.
        24..=39 => Instrument::Pluck,
        // Pizzicato, harp and timpani among the strings.
        45..=47 => Instrument::Pluck,
        // Solo strings and string sections.
        40..=51 => Instrument::Strings,
        // Voices.
        52..=54 => Instrument::Pad,
        55 => Instrument::Strings,
        // Brass and reeds.
        56..=71 => Instrument::Reed,
        // Flutes and pipes.
        72..=79 => Instrument::Flute,
        // Synthesiser leads.
        80..=87 => Instrument::Reed,
        // Synthesiser pads and effects.
        88..=103 => Instrument::Pad,
        // Plucked instruments of the world, bells, and the rest.
        _ => Instrument::Pluck,
    }
}

/// How loud a sampled instrument is against the others, by its family: a
/// struck or plucked note is mostly its dying away, and is given more so
/// that its part keeps its place. Measured on a general bank.
#[cfg(feature = "soundfont")]
pub(crate) fn family_level(program: u8) -> f32 {
    match program {
        // Pianos.
        0..=7 => 2.0,
        // Struck metal and wood, guitars, basses, pizzicato and harp.
        8..=15 | 24..=39 | 45..=47 | 104..=127 => 3.0,
        // Synthesiser pads sit far back in most banks.
        88..=95 => 1.7,
        _ => 1.0,
    }
}

/// A bank of sampled instruments, read from a SoundFont file (`.sf2`),
/// with any number of others laid over it: see [`SoundBank::improved_by`].
/// It may also hold a piano that was measured and written down as a
/// table: see [`SoundBank::measured_piano`]. Cheap to clone: the
/// recordings and the table are shared.
#[derive(Clone)]
pub struct SoundBank {
    /// The files this bank is made of, the first read at the bottom. An
    /// instrument is played from the last that holds it.
    #[cfg(feature = "soundfont")]
    fonts: Vec<std::sync::Arc<rustysynth::SoundFont>>,
    /// A measured piano, played in place of any piano of the files.
    piano: Option<Arc<Table>>,
}

impl SoundBank {
    /// Reads a bank from the bytes of a SoundFont file. The whole bank is
    /// kept in memory. Fails with a reason if the bytes are not a
    /// SoundFont this engine reads (SF2; the compressed SF3 is not), or if
    /// the engine was built without the `soundfont` feature.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        #[cfg(feature = "soundfont")]
        {
            // A damaged file must be refused, not bring the caller down.
            let read = std::panic::catch_unwind(|| {
                let mut bytes = bytes;
                rustysynth::SoundFont::new(&mut bytes)
            });
            match read {
                Ok(Ok(font)) => Ok(Self {
                    fonts: vec![std::sync::Arc::new(font)],
                    piano: None,
                }),
                Ok(Err(error)) => Err(format!("not a SoundFont this engine reads: {error}")),
                Err(_) => Err("not a SoundFont this engine reads: the file is damaged".into()),
            }
        }
        #[cfg(not(feature = "soundfont"))]
        {
            let _ = bytes;
            Err("this engine was built without sampled instruments: build it with the « soundfont » feature".into())
        }
    }

    /// Reads a bank from a file.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        Self::read(&bytes).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// A bank of one instrument: a piano that was measured and written
    /// down as a table of its partials, which `tools/piano-model` makes
    /// from a recorded one. A part that asks for a sampled piano is then
    /// played from the table, by the engine itself: this needs no
    /// feature, and plays at any sample rate. Laid over another bank
    /// with [`SoundBank::improved_by`], it takes the place of that
    /// bank's piano and leaves it every other instrument. Fails with the
    /// line that is wrong if the text is not such a table.
    pub fn measured_piano(table: &str) -> Result<Self, String> {
        Ok(Self {
            #[cfg(feature = "soundfont")]
            fonts: Vec::new(),
            piano: Some(Arc::new(Table::read(table)?)),
        })
    }

    /// Reads the table of a measured piano from a file.
    pub fn open_measured_piano(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::measured_piano(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// This bank with another laid over it: an instrument the other holds
    /// is played from the other, and every instrument it lacks is still
    /// played from this one. This is how a few instruments recorded in
    /// more detail, a piano above all, are added to a general bank without
    /// making one heavy file of the two. It can be done again: the last
    /// bank laid over is the first asked.
    #[must_use]
    pub fn improved_by(self, better: SoundBank) -> Self {
        #[cfg(feature = "soundfont")]
        {
            let mut fonts = self.fonts;
            fonts.extend(better.fonts);
            Self {
                fonts,
                piano: better.piano.or(self.piano),
            }
        }
        #[cfg(not(feature = "soundfont"))]
        {
            Self {
                piano: better.piano.or(self.piano),
            }
        }
    }

    /// The file an instrument is played from: the last laid over that
    /// holds it. A file asked for an instrument it lacks would play its
    /// first instead, usually a piano, without a word: better the
    /// stand-in. This is the one place that decides it.
    #[cfg(feature = "soundfont")]
    fn font(&self, program: u8) -> Option<&std::sync::Arc<rustysynth::SoundFont>> {
        self.fonts.iter().rev().find(|font| {
            font.get_presets().iter().any(|preset| {
                preset.get_bank_number() == 0 && preset.get_patch_number() == i32::from(program)
            })
        })
    }

    /// Whether a part can be played from this bank's files at that
    /// sample rate.
    fn plays_at(&self, sample_rate: f64) -> bool {
        cfg!(feature = "soundfont") && (16_000.0..=192_000.0).contains(&sample_rate)
    }

    /// The measured piano, if the bank holds one and that instrument is
    /// the piano. It is played before any piano of the files: it was
    /// handed over to be heard.
    pub(crate) fn measured(&self, program: u8) -> Option<&Arc<Table>> {
        self.piano.as_ref().filter(|_| program == PIANO)
    }

    /// Whether the bank plays that instrument at that sample rate, from
    /// its measured piano or from its files. This is the one place that
    /// decides it.
    pub(crate) fn plays(&self, program: u8, sample_rate: f64) -> bool {
        self.measured(program).is_some() || (self.plays_at(sample_rate) && self.has(program))
    }

    /// Whether the bank holds that instrument, in any of its files.
    pub(crate) fn has(&self, program: u8) -> bool {
        #[cfg(feature = "soundfont")]
        {
            self.font(program).is_some()
        }
        #[cfg(not(feature = "soundfont"))]
        {
            let _ = program;
            false
        }
    }
}

impl std::fmt::Debug for SoundBank {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SoundBank")
    }
}

#[cfg(feature = "soundfont")]
pub(crate) use sampled::Sampled;

#[cfg(feature = "soundfont")]
mod sampled {
    use super::SoundBank;
    use rustysynth::{Synthesizer, SynthesizerSettings};

    /// Frames rendered at a time: the engine's control block, so that the
    /// sound does not depend on how the engine's caller cuts its buffers.
    pub(crate) const BLOCK: usize = 32;

    /// How many notes of a part may be held at once.
    const NOTES: usize = 24;

    /// How loud a sampled instrument is for a part, against the pad at the
    /// same level. Set by measurement on a general bank; banks differ, and
    /// so do instruments within one.
    const LEVEL: f32 = 2.0;

    /// One part played on a sampled instrument.
    pub(crate) struct Sampled {
        synth: Synthesizer,
        left: [f32; BLOCK],
        right: [f32; BLOCK],
        at: usize,
        level: f32,
        /// The notes being held: the key, and the frames left before it
        /// is let go. A key of `-1` is a free place.
        held: [(i32, i64); NOTES],
    }

    impl Sampled {
        /// `None` if the bank lacks the instrument, or cannot be played
        /// at that sample rate.
        pub(crate) fn new(
            bank: &SoundBank,
            program: u8,
            vibrato_cents: f32,
            sample_rate: f64,
        ) -> Option<Self> {
            let mut settings = SynthesizerSettings::new(sample_rate as i32);
            // The engine has a reverberation of its own.
            settings.enable_reverb_and_chorus = false;
            let mut synth = Synthesizer::new(bank.font(program)?, &settings).ok()?;
            synth.process_midi_message(0, 0xC0, i32::from(program), 0);
            // The modulation wheel is the vibrato a bank gives its
            // instruments.
            let wheel = (4.0 * vibrato_cents).clamp(0.0, 127.0) as i32;
            synth.process_midi_message(0, 0xB0, 1, wheel);
            Some(Self {
                synth,
                left: [0.0; BLOCK],
                right: [0.0; BLOCK],
                at: BLOCK,
                level: LEVEL * super::family_level(program),
                held: [(-1, 0); NOTES],
            })
        }

        /// Starts a note, held for `hold` seconds.
        pub(crate) fn play(&mut self, note: i32, level: f32, hold: f64, sample_rate: f64) {
            let key = note.clamp(0, 127);
            // The place of the note that has the least left to live.
            let place = self
                .held
                .iter()
                .position(|(held, _)| *held < 0)
                .unwrap_or_else(|| {
                    (0..NOTES)
                        .min_by_key(|index| self.held[*index].1)
                        .unwrap_or(0)
                });
            if self.held[place].0 >= 0 {
                self.synth.note_off(0, self.held[place].0);
            }
            self.synth.note_on(0, key, super::velocity(level));
            self.held[place] = (key, (hold * sample_rate) as i64);
        }

        /// Renders the next block, and lets go the notes whose hold is
        /// over. To be called once every [`BLOCK`] frames.
        pub(crate) fn control(&mut self) {
            for (key, left) in &mut self.held {
                if *key < 0 {
                    continue;
                }
                *left -= BLOCK as i64;
                if *left <= 0 {
                    self.synth.note_off(0, *key);
                    *key = -1;
                }
            }
            self.synth.render(&mut self.left, &mut self.right);
            self.at = 0;
        }

        pub(crate) fn tick(&mut self) -> (f32, f32) {
            if self.at >= BLOCK {
                return (0.0, 0.0);
            }
            let frame = (
                self.level * self.left[self.at],
                self.level * self.right[self.at],
            );
            self.at += 1;
            frame
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_instrument_has_a_program_and_a_stand_in() {
        for (index, (name, number)) in PROGRAMS.into_iter().enumerate() {
            assert_eq!(program(name), Some(number), "{name}");
            assert!(number < 128, "{name}");
            // Two names for one program would be one name too many.
            for (other, same) in &PROGRAMS[index + 1..] {
                assert_ne!(number, *same, "{name} and {other}");
            }
            // The stand-in is one of the engine's own.
            assert!(
                !matches!(fallback(number), Instrument::Sampled(_)),
                "{name}"
            );
        }
        // Any program can be asked for by its number, and nothing else.
        assert_eq!(program("101"), Some(101));
        assert_eq!(program("128"), None);
        assert_eq!(program("kazoo"), None);
    }

    #[test]
    fn a_stand_in_is_of_the_family_of_what_it_stands_in_for() {
        for (name, stand_in) in [
            ("cello", Instrument::Strings),
            ("string-section", Instrument::Strings),
            ("harp", Instrument::Pluck),
            ("guitar", Instrument::Pluck),
            ("flute", Instrument::Flute),
            ("clarinet", Instrument::Reed),
            ("vibraphone", Instrument::Glass),
            ("electric-piano", Instrument::Keys),
            ("warm-pad", Instrument::Pad),
            ("choir", Instrument::Pad),
        ] {
            assert_eq!(fallback(program(name).unwrap()), stand_in, "{name}");
        }
        for number in 0..128 {
            assert!(!matches!(fallback(number), Instrument::Sampled(_)));
        }
    }

    #[test]
    fn without_a_bank_a_part_is_played_by_the_stand_in_it_chose_or_the_nearest() {
        let cello = Instrument::Sampled(42);
        // No bank: the part's own choice first, the family's otherwise.
        assert_eq!(played_by(cello, None, None, 48_000.0), Instrument::Strings);
        assert_eq!(
            played_by(cello, Some(Instrument::Ensemble), None, 48_000.0),
            Instrument::Ensemble
        );
        // One of the engine's own is played as it is, whatever is said.
        assert_eq!(
            played_by(Instrument::Flute, Some(Instrument::Reed), None, 48_000.0),
            Instrument::Flute
        );
        assert_eq!(program_name(42), "cello");
        assert_eq!(program_name(105), "105");
    }

    #[test]
    fn a_measured_piano_plays_the_piano_at_any_rate_and_nothing_else() {
        let bank = SoundBank::measured_piano(&crate::piano::small_table()).expect("a table");
        let piano = Instrument::Sampled(PIANO);
        let cello = Instrument::Sampled(42);
        // It needs no feature and no sample rate of its own.
        for rate in [8_000.0, 48_000.0] {
            assert_eq!(played_by(piano, None, Some(&bank), rate), piano);
            assert_eq!(
                played_by(cello, None, Some(&bank), rate),
                Instrument::Strings
            );
        }
        // Without it a piano is the engine's keys, as before.
        assert_eq!(played_by(piano, None, None, 48_000.0), Instrument::Keys);
        // Laid under or over another bank, it is still there.
        let other = SoundBank::measured_piano(&crate::piano::small_table()).expect("a table");
        assert!(other.improved_by(bank.clone()).measured(PIANO).is_some());
        assert!(bank.measured(1).is_none());
        // What is not a table is refused, with the line that is wrong.
        let error = SoundBank::measured_piano("format 1\n").expect_err("refused");
        assert!(error.contains("line 1"), "{error}");
        let missing = SoundBank::open_measured_piano("/nowhere/at/all.txt").expect_err("refused");
        assert!(missing.contains("/nowhere/at/all.txt"), "{missing}");
    }

    #[test]
    fn what_is_not_a_soundfont_is_refused_with_a_reason() {
        let error = SoundBank::read(b"not a bank at all").expect_err("refused");
        assert!(!error.is_empty());
        let missing = SoundBank::open("/nowhere/at/all.sf2").expect_err("refused");
        assert!(missing.contains("/nowhere/at/all.sf2"), "{missing}");
    }
}
