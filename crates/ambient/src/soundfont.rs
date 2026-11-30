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
//!
//! A SoundFont can hold several instruments under one of those numbers,
//! each in a *bank* of its own, the first being General MIDI's. One in
//! another bank is written with the bank after a dot, `48.1`. That is
//! where an instrument of our own making lives, one that no general bank
//! has: in the bank [`OURS`], under the number of the General MIDI
//! instrument it is made from. A general bank is then never asked for it
//! under the number of another: it lacks it, and the stand-in plays.

use crate::instrument::Instrument;
use crate::piece::Played;

/// How many instruments one bank of a SoundFont numbers. An instrument is
/// known here by a single number: this many times its bank, plus its
/// General MIDI program, counted from 0.
const PER_BANK: u16 = 128;

/// The bank of a SoundFont that instruments of our own making are written
/// in. A general bank may have a variation of its own there: this is one
/// number, to be changed here and the bank built again.
const OURS: u16 = 1;

/// The bank and the program a SoundFont holds an instrument at.
pub(crate) fn place(number: u16) -> (u16, u16) {
    (number / PER_BANK, number % PER_BANK)
}

/// The number of the instrument a SoundFont holds at a bank and a program.
pub(crate) const fn number(bank: u16, program: u16) -> u16 {
    PER_BANK * bank + program
}

/// The instruments a piece can ask for by name, with their number. Any
/// other can be asked for by number.
pub(crate) const PROGRAMS: [(&str, u16); 39] = [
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
    ("tremolo-strings", 44),
    ("pizzicato", 45),
    ("harp", 46),
    ("timpani", 47),
    ("string-section", 48),
    // Ours: the string section, made to speak on a short note.
    ("short-strings", number(OURS, 48)),
    ("choir", 52),
    ("trumpet", 56),
    ("trombone", 57),
    ("tuba", 58),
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

/// The instrument a piece names, by its name or by its number: a General
/// MIDI program from 0 to 127 and, when it is not in the first bank of a
/// SoundFont, its bank after a dot, from 1 to 127.
pub(crate) fn program(name: &str) -> Option<u16> {
    let known = PROGRAMS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, number)| *number);
    known.or_else(|| {
        let (program, bank) = name.split_once('.').unwrap_or((name, "0"));
        let under = |text: &str| text.parse().ok().filter(|number| *number < PER_BANK);
        Some(number(under(bank)?, under(program)?))
    })
}

/// The name of an instrument, as a piece would write it: its name if it
/// has one, its number otherwise.
pub(crate) fn program_name(number: u16) -> String {
    let (bank, program) = place(number);
    PROGRAMS
        .iter()
        .find(|(_, known)| *known == number)
        .map_or_else(
            || match bank {
                0 => program.to_string(),
                _ => format!("{program}.{bank}"),
            },
            |(name, _)| (*name).to_string(),
        )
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
    let playable = bank.is_some_and(|bank| bank.plays_at(sample_rate) && bank.has(program));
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
    let playable = bank.is_some_and(|bank| bank.plays_at(sample_rate) && bank.has(program));
    if playable {
        Some(played.instrument)
    } else {
        played.stand_in
    }
}

/// The engine's own instrument nearest to a sampled one, for when there
/// is no bank to play it from. General MIDI groups its programs in
/// families of eight, which is most of what this needs to know; one in
/// another bank is of the family of its program.
pub(crate) fn fallback(number: u16) -> Instrument {
    match place(number).1 {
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
pub(crate) fn family_level(number: u16) -> f32 {
    match place(number).1 {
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
/// Cheap to clone: the recordings are shared.
#[derive(Clone)]
pub struct SoundBank {
    /// The files this bank is made of, the first read at the bottom. An
    /// instrument is played from the last that holds it.
    #[cfg(feature = "soundfont")]
    fonts: Vec<std::sync::Arc<rustysynth::SoundFont>>,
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
            Self { fonts }
        }
        #[cfg(not(feature = "soundfont"))]
        {
            let _ = better;
            self
        }
    }

    /// The file an instrument is played from: the last laid over that
    /// holds it. A file asked for an instrument it lacks would play its
    /// first instead, usually a piano, without a word: better the
    /// stand-in. This is the one place that decides it.
    #[cfg(feature = "soundfont")]
    fn font(&self, number: u16) -> Option<&std::sync::Arc<rustysynth::SoundFont>> {
        let (bank, program) = place(number);
        self.fonts.iter().rev().find(|font| {
            font.get_presets().iter().any(|preset| {
                preset.get_bank_number() == i32::from(bank)
                    && preset.get_patch_number() == i32::from(program)
            })
        })
    }

    /// Whether a part can be played from this bank at that sample rate.
    pub(crate) fn plays_at(&self, sample_rate: f64) -> bool {
        cfg!(feature = "soundfont") && (16_000.0..=192_000.0).contains(&sample_rate)
    }

    /// Whether the bank holds that instrument, in any of its files.
    pub(crate) fn has(&self, program: u16) -> bool {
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

    /// How hard an instrument is played for a part's level, as a MIDI
    /// velocity: a part at the usual `0.1` is played mezzo-piano.
    const STRIKE: f32 = 640.0;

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
            program: u16,
            vibrato_cents: f32,
            sample_rate: f64,
        ) -> Option<Self> {
            let mut settings = SynthesizerSettings::new(sample_rate as i32);
            // The engine has a reverberation of its own.
            settings.enable_reverb_and_chorus = false;
            let mut synth = Synthesizer::new(bank.font(program)?, &settings).ok()?;
            // A synthesiser starts in the first bank of its file: it is
            // told of another, and of nothing when there is none to tell.
            let (variation, patch) = super::place(program);
            if variation != 0 {
                synth.process_midi_message(0, 0xB0, 0, i32::from(variation));
            }
            synth.process_midi_message(0, 0xC0, i32::from(patch), 0);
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
            let velocity = (STRIKE * level).clamp(16.0, 120.0) as i32;
            self.synth.note_on(0, key, velocity);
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
            assert_eq!(program_name(number), name);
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
    fn an_instrument_in_another_bank_is_numbered_with_its_bank_after_a_dot() {
        assert_eq!(program("48.2"), Some(2 * 128 + 48));
        assert_eq!(place(2 * 128 + 48), (2, 48));
        assert_eq!(program_name(2 * 128 + 48), "48.2");
        // The first bank needs no saying, and is not said back.
        assert_eq!(program("48.0"), Some(48));
        assert_eq!((place(48), program_name(105)), ((0, 48), "105".to_string()));
        for wrong in ["48.", ".1", "48.128", "128.1", "48.1.1", "cello.1"] {
            assert_eq!(program(wrong), None, "{wrong}");
        }
        // One of our own making is in our bank, under the number of the
        // instrument it is made from, and of its family.
        let short = program("short-strings").expect("ours");
        assert_eq!(place(short), (OURS, 48));
        assert_eq!(fallback(short), fallback(48));
        assert_eq!(program(&format!("48.{OURS}")), Some(short));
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
    fn what_is_not_a_soundfont_is_refused_with_a_reason() {
        let error = SoundBank::read(b"not a bank at all").expect_err("refused");
        assert!(!error.is_empty());
        let missing = SoundBank::open("/nowhere/at/all.sf2").expect_err("refused");
        assert!(missing.contains("/nowhere/at/all.sf2"), "{missing}");
    }
}
