//! The palette: what each instrument a generated part can play is made of.
//!
//! This module is a table. It makes no sound: `voice` does, and reads an
//! instrument's [`Voicing`] to know what to make. To change how an
//! instrument sounds, or to add one, this is the file to edit.
//!
//! Every instrument is the same machine set differently: a sum of six
//! harmonics that waver and open with the note, a breath of noise, a pitch
//! that floats, and for the struck ones a few partials that are not
//! harmonics at all, which is what makes metal and glass sound like metal
//! and glass.

use crate::modal::Struck;
use crate::piece::Layer;
use crate::voice::PARTIALS;

/// A partial that is not a harmonic: its frequency as a multiple of the
/// note's, and its level against the fundamental. A level of `0` is no
/// partial.
pub(crate) type Overtone = (f32, f32);

/// How an instrument is made.
#[derive(Debug, PartialEq)]
pub(crate) struct Voicing {
    /// How strong each harmonic is at full brightness, before it moves.
    pub harmonics: [f32; PARTIALS],
    /// How far each harmonic wavers around its level. The fundamental
    /// barely moves: it is the note. The others are the colour.
    pub waver: [f32; PARTIALS],
    /// The breath's level against the tone's: air across a pipe, rosin on
    /// a string, the mallet on a bar.
    pub breath: f32,
    /// Where the breath sits, as a multiple of the note's frequency.
    pub breath_pitch: f32,
    /// How far the pitch floats, as a ratio; `0.0015` is two and a half
    /// cents.
    pub float: f64,
    /// A vibrato that comes in once the note is held: its rate in hertz
    /// and its depth as a ratio. A depth of `0` is none.
    pub vibrato: (f32, f64),
    /// Whether the note is struck or plucked rather than held: it then
    /// starts at once, dies away on its own over the part's `hold`, and
    /// its upper harmonics go first.
    pub struck: bool,
    /// Partials that are not harmonics, for struck metal and glass. Each
    /// dies away faster than the one before.
    pub overtones: [Overtone; 3],
    /// How loud the instrument is against the pad, so that a part keeps
    /// its place in the mix when its instrument changes. Set by measuring
    /// the same part on each instrument; the struck ones are given more,
    /// since most of a struck note is its dying away.
    pub level: f32,
}

/// The name a piece gives a recording: a short word, kept in place so
/// that an instrument stays a value that is copied.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label {
    letters: [u8; Label::MOST],
    count: u8,
}

impl Label {
    /// The most letters a name may have.
    pub(crate) const MOST: usize = 24;

    /// The name, if it is one a piece can write: letters without accents,
    /// digits, dashes and underscores, and no more than [`Label::MOST`].
    pub(crate) fn new(name: &str) -> Option<Self> {
        let plain = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        if name.is_empty() || name.len() > Self::MOST || !name.bytes().all(|byte| plain(&byte)) {
            return None;
        }
        let mut letters = [0; Self::MOST];
        letters[..name.len()].copy_from_slice(name.as_bytes());
        Some(Self {
            letters,
            count: name.len() as u8,
        })
    }

    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.letters[..usize::from(self.count)]).unwrap_or("")
    }
}

impl std::fmt::Debug for Label {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}", self.as_str())
    }
}

/// The instruments a part can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Instrument {
    /// A soft, slowly opening tone: the ambient style's own.
    #[default]
    Pad,
    /// Nearly a pure tone, with air in it and a slow vibrato.
    Flute,
    /// Bowed strings: every harmonic present and restless.
    Strings,
    /// A hollow tone, the odd harmonics only, like a clarinet or a held
    /// organ stop.
    Reed,
    /// A struck glass or a small bell: a pure tone under bright partials
    /// that are not in tune with it.
    Glass,
    /// A plucked string, a harp or a kalimba: bright at once, then dark.
    Pluck,
    /// The electric piano of the lofi style, a recording.
    Keys,
    /// A grand piano, played from the table of its partials the engine
    /// ships: see the `piano` module.
    Piano,
    /// The string machine of the written pieces: sawtooths through an
    /// ensemble effect, wide and a little grainy.
    Ensemble,
    /// The three synthesisers of the written pieces, each with the patch
    /// the piece gives it in its `[sound]` block.
    Sequence,
    Bass,
    Lead,
    /// The pad of the written pieces, the synthesiser that plays chords,
    /// as the piece sets it in `[sound pad]`.
    Polysynth,
    /// A struck bar, tine or bowl, made from its modes: see the `modal`
    /// module.
    Struck(Struck),
    /// A sampled instrument, read from a SoundFont: its number, which is
    /// its General MIDI program and its bank. See the `soundfont` module.
    Sampled(u16),
    /// A recording from outside, a beat, a word, a noise, by the name the
    /// piece gives it: its file is handed to the engine with the bank. A
    /// written line is given one; a generated part is not.
    Recording(Label),
}

/// An instrument a loop voice does not make itself: the engine hands its
/// notes to another player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outboard {
    Keys,
    /// The engine's own piano.
    Piano,
    Ensemble,
    Synth(Layer),
    /// The pad synthesiser.
    Polysynth,
    Struck(Struck),
    /// A sampled instrument, by its number.
    Sampled(u16),
    /// A recording from outside, by its name.
    Recording(Label),
}

const NO_OVERTONES: [Overtone; 3] = [(0.0, 0.0); 3];

const PAD: Voicing = Voicing {
    harmonics: [1.0, 0.5, 0.3, 0.2, 0.13, 0.09],
    waver: [0.08, 0.35, 0.45, 0.5, 0.55, 0.6],
    breath: 0.1,
    breath_pitch: 2.0,
    float: 0.0015,
    vibrato: (0.0, 0.0),
    struck: false,
    overtones: NO_OVERTONES,
    level: 1.0,
};

const FLUTE: Voicing = Voicing {
    harmonics: [1.0, 0.16, 0.22, 0.04, 0.05, 0.01],
    waver: [0.05, 0.3, 0.3, 0.4, 0.4, 0.4],
    breath: 0.32,
    breath_pitch: 3.0,
    float: 0.001,
    vibrato: (4.8, 0.0035),
    struck: false,
    overtones: NO_OVERTONES,
    level: 1.0,
};

const STRINGS: Voicing = Voicing {
    harmonics: [1.0, 0.85, 0.7, 0.55, 0.45, 0.35],
    waver: [0.1, 0.4, 0.5, 0.55, 0.6, 0.65],
    breath: 0.06,
    breath_pitch: 5.0,
    float: 0.002,
    vibrato: (5.6, 0.003),
    struck: false,
    overtones: NO_OVERTONES,
    level: 0.95,
};

const REED: Voicing = Voicing {
    harmonics: [1.0, 0.05, 0.5, 0.04, 0.28, 0.03],
    waver: [0.05, 0.3, 0.25, 0.3, 0.3, 0.3],
    breath: 0.05,
    breath_pitch: 2.0,
    float: 0.0008,
    vibrato: (0.0, 0.0),
    struck: false,
    overtones: NO_OVERTONES,
    level: 0.95,
};

const GLASS: Voicing = Voicing {
    harmonics: [1.0, 0.04, 0.0, 0.0, 0.0, 0.0],
    waver: [0.03, 0.2, 0.0, 0.0, 0.0, 0.0],
    breath: 0.12,
    breath_pitch: 6.0,
    float: 0.0004,
    vibrato: (0.0, 0.0),
    struck: true,
    // The partials of a struck bar: nothing a string or a pipe would give.
    overtones: [(2.76, 0.45), (5.4, 0.25), (8.93, 0.12)],
    level: 1.8,
};

const PLUCK: Voicing = Voicing {
    harmonics: [1.0, 0.7, 0.5, 0.38, 0.28, 0.2],
    waver: [0.03, 0.1, 0.1, 0.15, 0.15, 0.15],
    breath: 0.18,
    breath_pitch: 4.0,
    float: 0.0005,
    vibrato: (0.0, 0.0),
    struck: true,
    overtones: NO_OVERTONES,
    level: 2.0,
};

impl Instrument {
    pub(crate) const NAMED: [(&'static str, Self); 25] = [
        ("pad", Self::Pad),
        ("flute", Self::Flute),
        ("strings", Self::Strings),
        ("reed", Self::Reed),
        ("glass", Self::Glass),
        ("pluck", Self::Pluck),
        ("keys", Self::Keys),
        ("piano", Self::Piano),
        ("ensemble", Self::Ensemble),
        ("sequence", Self::Sequence),
        ("bass", Self::Bass),
        ("lead", Self::Lead),
        ("polysynth", Self::Polysynth),
        ("marimba", Self::Struck(Struck::ALL[0])),
        ("vibes", Self::Struck(Struck::ALL[1])),
        ("kalimba", Self::Struck(Struck::ALL[2])),
        ("bowl", Self::Struck(Struck::ALL[3])),
        ("tom", Self::Struck(Struck::ALL[4])),
        ("tom-taut", Self::Struck(Struck::ALL[5])),
        ("tom-deep", Self::Struck(Struck::ALL[6])),
        ("snare", Self::Struck(Struck::ALL[7])),
        ("snare-deep", Self::Struck(Struck::ALL[8])),
        ("cymbal", Self::Struck(Struck::ALL[9])),
        ("cymbal-wash", Self::Struck(Struck::ALL[10])),
        ("hat", Self::Struck(Struck::ALL[11])),
    ];

    /// The instrument a part names: one of the engine's own by its name,
    /// or « sampled » and the name or the number of a sampled one.
    pub(crate) fn named(name: &str) -> Option<Self> {
        if let Some(sampled) = name.strip_prefix("sampled ") {
            return crate::soundfont::program(sampled.trim()).map(Self::Sampled);
        }
        Self::NAMED
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, instrument)| *instrument)
    }

    /// The instrument as a piece writes it.
    pub(crate) fn name(self) -> String {
        if let Self::Sampled(program) = self {
            return format!("sampled {}", crate::soundfont::program_name(program));
        }
        if let Self::Recording(label) = self {
            return format!("recording {}", label.as_str());
        }
        Self::NAMED
            .iter()
            .find(|(_, known)| *known == self)
            .map_or_else(String::new, |(name, _)| (*name).to_string())
    }

    /// What the instrument is made of.
    pub(crate) fn voicing(self) -> &'static Voicing {
        match self {
            Self::Pad => &PAD,
            Self::Flute => &FLUTE,
            Self::Strings => &STRINGS,
            Self::Reed => &REED,
            Self::Glass => &GLASS,
            Self::Pluck => &PLUCK,
            // Not made by a voice: the pad's stands in, and is not heard.
            Self::Keys
            | Self::Piano
            | Self::Ensemble
            | Self::Sequence
            | Self::Bass
            | Self::Lead
            | Self::Polysynth
            | Self::Struck(_)
            | Self::Sampled(_)
            | Self::Recording(_) => &PAD,
        }
    }

    /// Who plays the instrument, if a loop voice does not.
    pub(crate) fn outboard(self) -> Option<Outboard> {
        match self {
            Self::Keys => Some(Outboard::Keys),
            Self::Piano => Some(Outboard::Piano),
            Self::Ensemble => Some(Outboard::Ensemble),
            Self::Sequence => Some(Outboard::Synth(Layer::Sequence)),
            Self::Bass => Some(Outboard::Synth(Layer::Bass)),
            Self::Lead => Some(Outboard::Synth(Layer::Lead)),
            Self::Polysynth => Some(Outboard::Polysynth),
            Self::Struck(struck) => Some(Outboard::Struck(struck)),
            Self::Sampled(program) => Some(Outboard::Sampled(program)),
            Self::Recording(label) => Some(Outboard::Recording(label)),
            _ => None,
        }
    }

    /// Whether a note of it can be held for ever, as a drone asks: a
    /// struck note dies away, and the others are played note by note.
    pub(crate) fn sustains(self) -> bool {
        self.outboard().is_none() && !self.voicing().struck
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instrument_has_a_name_and_a_sound_of_its_own() {
        for (index, (name, instrument)) in Instrument::NAMED.into_iter().enumerate() {
            assert_eq!(Instrument::named(name), Some(instrument));
            let voicing = instrument.voicing();
            // The fundamental is the note: it is always the reference.
            assert_eq!(voicing.harmonics[0], 1.0, "{name}");
            assert!(voicing.level > 0.3 && voicing.level <= 2.5, "{name}");
            assert!(voicing.float < 0.005 && voicing.vibrato.1 < 0.01, "{name}");
            for (_, other) in &Instrument::NAMED[index + 1..] {
                if instrument.outboard().is_none() && other.outboard().is_none() {
                    assert_ne!(voicing, other.voicing(), "{name} is another's double");
                }
            }
            // A drone holds its note: only what can be held will do.
            assert_eq!(
                instrument.sustains(),
                matches!(name, "pad" | "flute" | "strings" | "reed"),
                "{name}"
            );
        }
        assert_eq!(Instrument::named("kazoo"), None);
        assert_eq!(Instrument::default(), Instrument::Pad);
    }

    #[test]
    fn only_struck_instruments_carry_partials_out_of_tune() {
        for (name, instrument) in Instrument::NAMED {
            let voicing = instrument.voicing();
            let overtones = voicing.overtones.iter().any(|(_, level)| *level > 0.0);
            assert!(voicing.struck || !overtones, "{name}");
            // None of them is a harmonic in disguise.
            for (ratio, level) in voicing.overtones {
                if level > 0.0 {
                    assert!((ratio - ratio.round()).abs() > 0.05, "{name}: {ratio}");
                }
            }
        }
    }
}
