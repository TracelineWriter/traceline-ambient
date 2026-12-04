//! Which of a piece's sounds are heard: what a listener asks for with
//! « solo » and « mute ». The names are decided here; the engine and the
//! machines only ask whether a sound is in or out.

use crate::groove::Player;
use crate::piece::Piece;
use crate::score::Score;

/// The machines of a written piece, in the order of their place in a
/// [`Heard`].
const MACHINES: [&str; 9] = [
    "strings",
    "pad",
    "sequence",
    "sequence2",
    "bass",
    "lead",
    "lead2",
    "drums",
    "wind",
];

pub(crate) const STRINGS: u32 = 0;
pub(crate) const PAD: u32 = 1;
pub(crate) const SEQUENCE: u32 = 2;
pub(crate) const SEQUENCE2: u32 = 3;
pub(crate) const BASS: u32 = 4;
pub(crate) const LEAD: u32 = 5;
pub(crate) const LEAD2: u32 = 6;
pub(crate) const DRUMS: u32 = 7;
pub(crate) const WIND: u32 = 8;
/// The drone of a generated piece.
pub(crate) const DRONE: u32 = 9;
/// The players of a groove's band: its piano, which plays the chords
/// and the melody, its bass, and its drums with their hats.
pub(crate) const KEYS: u32 = 10;
pub(crate) const BAND_BASS: u32 = 12;
pub(crate) const BAND_DRUMS: u32 = 13;
/// The place the atmosphere sets: rain, fire, birdsong, and the air.
pub(crate) const PLACE: u32 = 11;
/// Where the generated parts start, in the order the piece writes them.
const PARTS_FROM: u32 = 16;
/// Where the lines a piece declares for itself start, in the order it
/// declares them: the last places there are, after the parts.
pub(crate) const LINES_FROM: u32 = u64::BITS - crate::piece::Layer::NAMED as u32;

/// Other words for a sound: what a track is called where its machine has
/// another name.
const ALSO: [(&str, &str); 7] = [
    ("kick", "drums"),
    ("snare", "drums"),
    ("hat", "drums"),
    ("clap", "drums"),
    ("open", "drums"),
    ("crash", "drums"),
    ("arp", "sequence"),
];

/// The name a sound is known by, where it was asked for by another.
fn known(name: &str) -> &str {
    ALSO.iter()
        .find(|(other, _)| *other == name)
        .map_or(name, |(_, known)| known)
}

/// The whole band, by one name.
const BAND: &str = "band";

/// The sounds that are not machines, with their names. A player of the
/// band named like a machine is asked for with it, and `band` is the
/// three players at once.
const OTHERS: [(&str, u64); 6] = [
    ("drone", 1 << DRONE),
    ("keys", 1 << KEYS),
    ("bass", 1 << BAND_BASS),
    ("drums", 1 << BAND_DRUMS),
    (BAND, 1 << KEYS | 1 << BAND_BASS | 1 << BAND_DRUMS),
    ("place", 1 << PLACE),
];

/// Which of a piece's sounds are heard.
///
/// A piece is worked on one sound at a time: the lead alone to hear what
/// a slide does, everything but the drums to hear whether the bass holds
/// the bar without them. This is that choice. It silences what is left
/// out and changes nothing else: the piece goes on as it would, every
/// machine plays its notes, and a sound let back in is where it would
/// have been.
///
/// What is left out is turned down before its echo and its share of the
/// reverberation, so that a sound heard alone is heard with its own echo
/// and its own room, and not through those of the others.
///
/// Build one from names with [`Heard::only`], and combine them with
/// [`Heard::with`] and [`Heard::without`]. [`Heard::ALL`] is the piece as
/// it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard(u64);

impl Default for Heard {
    fn default() -> Self {
        Self::ALL
    }
}

impl Heard {
    /// Everything: the piece as it is.
    pub const ALL: Self = Self(u64::MAX);

    /// Nothing at all.
    pub const NONE: Self = Self(0);

    /// Whether nothing is left out.
    pub fn is_all(self) -> bool {
        self == Self::ALL
    }

    /// As a number, for whoever has to carry it between threads.
    pub fn bits(self) -> u64 {
        self.0
    }

    /// From the number [`Heard::bits`] gave.
    pub fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// These sounds and those of `other`.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// These sounds, less those of `other`.
    #[must_use]
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Whether the sound at this place is heard.
    pub(crate) fn has(self, place: u32) -> bool {
        self.0 & (1 << place) != 0
    }

    /// Whether a player of the band is heard.
    pub(crate) fn band(self) -> bool {
        self.0 & (1 << KEYS | 1 << BAND_BASS | 1 << BAND_DRUMS) != 0
    }

    /// Whether a generated part is heard, by its place in the score. A
    /// part past what a `Heard` can name is always heard.
    pub(crate) fn part(self, index: usize) -> bool {
        match u32::try_from(index) {
            Ok(index) if index < LINES_FROM - PARTS_FROM => self.has(PARTS_FROM + index),
            _ => true,
        }
    }

    /// The names of a piece's generated parts: its own, or those of the
    /// ambient style where there is no piece or it writes none.
    fn parts(piece: Option<&Piece>) -> Vec<String> {
        let named = |score: &Score| -> Vec<String> {
            score.parts.iter().map(|part| part.name.clone()).collect()
        };
        match piece.map(|piece| piece.score.as_ref()) {
            Some(Some(score)) => named(score),
            // All written: no part plays.
            Some(None) if piece.is_some_and(|piece| !piece.is_generated()) => Vec::new(),
            _ => named(&Score::ambient()),
        }
    }

    /// The lines a piece declares for itself, each with its place.
    fn lines(piece: Option<&Piece>) -> Vec<(u32, String)> {
        piece
            .into_iter()
            .flat_map(|piece| piece.sounds.own())
            .map(|(layer, line)| (Self::line(layer), line.name.as_str().to_string()))
            .collect()
    }

    /// Where a line of a piece's own stands among the sounds that can be
    /// left out. One of the five has a place of its own, by its name.
    pub(crate) fn line(layer: crate::piece::Layer) -> u32 {
        LINES_FROM + (layer.place() - crate::piece::Layer::ALL.len()) as u32
    }

    /// Every name a listener can ask for in this piece, or in the styles
    /// the engine ships when there is no piece: the machines, the
    /// generated parts by the names the piece gives them, then `drone`,
    /// the players of the band (`keys`, `bass`, `drums`), `band` for
    /// the three, and `place`.
    pub fn names(piece: Option<&Piece>) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        if piece.is_some_and(|piece| !piece.is_generated()) {
            names.extend(MACHINES.iter().map(|name| (*name).to_string()));
        }
        // The lines the piece declares for itself, after its machines.
        names.extend(Self::lines(piece).into_iter().map(|(_, name)| name));
        // A part named like a machine, or like another part whatever the
        // case, is asked for with it: one name is enough.
        for part in Self::parts(piece) {
            if !names.iter().any(|known| known.eq_ignore_ascii_case(&part)) {
                names.push(part);
            }
        }
        for (name, _) in OTHERS {
            if !names.iter().any(|known| known == name) {
                names.push(name.to_string());
            }
        }
        names
    }

    /// The names of [`Heard::names`] this piece gives something to play:
    /// the machines a section writes for, the parts and the drone where
    /// they sound, each player of the band a section asks for, and the
    /// place, which the atmosphere decides and not the piece. These are
    /// the sounds worth a switch; the others stay names [`Heard::only`]
    /// takes, and leaving one out changes nothing. `band` is one of
    /// those: its players have a switch each.
    pub fn used(piece: &Piece) -> Vec<String> {
        let written = !piece.is_generated();
        let mut playing = Self(1 << PLACE);
        for track in piece.written() {
            for (name, place) in MACHINES.iter().zip(0u32..) {
                if *name == known(track) {
                    playing = playing.with(Self(1 << place));
                }
            }
        }
        // A line the piece declares for itself is one it means to play.
        for (place, _) in Self::lines(Some(piece)) {
            playing = playing.with(Self(1 << place));
        }
        // A band plays alone, or where a section asks for a player. The
        // melody is the piano's and the hats are the kit's.
        let players = [
            (KEYS, &[Player::Keys, Player::Melody][..]),
            (BAND_BASS, &[Player::Bass][..]),
            (BAND_DRUMS, &[Player::Drums, Player::Hats][..]),
        ];
        for (place, asked) in players {
            let plays = |section: &crate::piece::Section| {
                asked
                    .iter()
                    .any(|player| section.band[*player as usize] > 0.0)
            };
            if piece.is_groove() && (!written || piece.sections.iter().any(plays)) {
                playing = playing.with(Self(1 << place));
            }
        }
        // The loops and the drone play in a generated piece that is not a
        // groove, and beside written sections that let them in.
        let score = piece.score.as_ref();
        let parts = Self::parts(Some(piece)).len();
        for (index, place) in (PARTS_FROM..LINES_FROM).enumerate().take(parts) {
            let let_in = |section: &crate::piece::Section| {
                section.parts.get(index).is_none_or(|level| *level > 0.0)
            };
            let sounds = if written {
                score.is_some() && piece.sections.iter().any(let_in)
            } else {
                !piece.is_groove()
            };
            if sounds {
                playing = playing.with(Self(1 << place));
            }
        }
        let drone = if written {
            score.is_some_and(|score| !score.drone.is_empty())
                && piece.sections.iter().any(|section| section.drone > 0.0)
        } else {
            !piece.is_groove()
        };
        if drone {
            playing = playing.with(Self(1 << DRONE));
        }
        Self::names(Some(piece))
            .into_iter()
            .filter(|name| {
                name != BAND
                    && Self::only(Some(piece), &[name.as_str()])
                        .is_ok_and(|sound| sound.0 & playing.0 != 0)
            })
            .collect()
    }

    /// The sounds named, and no other. A name is a machine (`strings`,
    /// `pad`, `sequence`, `sequence2`, `bass`, `lead`, `lead2`, `drums`,
    /// `wind`), a generated part by the name the piece gives it, `drone`,
    /// a player of the band (`keys`, `bass`, `drums`), `band` for the
    /// three, or `place`; `kick`, `snare` and `hat` are the drums, which
    /// share one level, and `arp` is the sequence, whose machine plays
    /// it. A part or a player of the band named like a machine is taken
    /// with it: `bass` is the bass, whoever plays it.
    ///
    /// # Errors
    ///
    /// A name the piece does not have is refused, with the names it has.
    pub fn only(piece: Option<&Piece>, names: &[&str]) -> Result<Self, String> {
        let parts = Self::parts(piece);
        let mut heard = Self::NONE;
        for name in names {
            let asked = name.trim().to_lowercase();
            let name = known(&asked);
            let mut found = Self::NONE;
            let fixed = MACHINES
                .iter()
                .zip(0u32..)
                .map(|(machine, place)| (*machine, 1 << place))
                .chain(OTHERS);
            for (known, sounds) in fixed {
                if known == name {
                    found = found.with(Self(sounds));
                }
            }
            for (place, part) in (PARTS_FROM..LINES_FROM).zip(&parts) {
                if part.to_lowercase() == name {
                    found = found.with(Self(1 << place));
                }
            }
            for (place, line) in Self::lines(piece) {
                if line.to_lowercase() == name {
                    found = found.with(Self(1 << place));
                }
            }
            if found == Self::NONE {
                let known = Self::names(piece);
                let (last, first) = known.split_last().map_or(("", &[][..]), |(l, f)| (l, f));
                return Err(format!(
                    "« {asked} » is not a sound of this piece: {} or {last}",
                    first.join(", ")
                ));
            }
            heard = heard.with(found);
        }
        Ok(heard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIXED: &str = "
        tempo 100
        key a minor

        [part glint]
        loops 2
        loop 22 41
        hold 2.5 6
        register a4 a5

        [part Pad]
        loops 1
        loop 30 50
        hold 4 8
        register a2 a3

        [a]
        bars 1
        lead: a4:16
        kick: x...x...x...x...
    ";

    #[test]
    fn a_sound_is_asked_for_by_the_name_the_piece_gives_it() {
        let piece = Piece::parse(MIXED).unwrap_or_else(|error| panic!("{error}"));
        let only = |names: &[&str]| Heard::only(Some(&piece), names);

        let lead = only(&["lead"]).unwrap();
        assert!(lead.has(LEAD) && !lead.has(BASS) && !lead.has(DRONE));
        assert!(!lead.part(0) && !lead.part(1));

        // A track's name where its machine has another one.
        assert_eq!(only(&["kick"]), only(&["drums"]));
        assert_eq!(only(&["hat", "snare"]), only(&["drums"]));
        assert_eq!(only(&["arp"]), only(&["sequence"]));

        // A generated part, by its name and whatever its case.
        let glint = only(&["Glint"]).unwrap();
        assert!(glint.part(0) && !glint.part(1) && !glint.has(LEAD));

        // A part named like a machine comes with it.
        let pad = only(&["pad"]).unwrap();
        assert!(pad.has(PAD) && pad.part(1) && !pad.part(0));

        // Several names are heard together.
        let both = only(&["lead", "drone"]).unwrap();
        assert!(both.has(LEAD) && both.has(DRONE) && !both.has(DRUMS));
    }

    #[test]
    fn a_name_the_piece_does_not_have_is_refused_with_those_it_has() {
        let piece = Piece::parse(MIXED).unwrap_or_else(|error| panic!("{error}"));
        let wrong = Heard::only(Some(&piece), &["lead", "guitar"]).unwrap_err();
        assert!(wrong.contains("« guitar »"), "{wrong}");
        for name in [
            "strings", "lead2", "glint", "drone", "keys", "band", "or place",
        ] {
            assert!(wrong.contains(name), "{name} is missing from: {wrong}");
        }
        assert_eq!(
            Heard::names(Some(&piece)),
            [
                "strings",
                "pad",
                "sequence",
                "sequence2",
                "bass",
                "lead",
                "lead2",
                "drums",
                "wind",
                "glint",
                "drone",
                "keys",
                "band",
                "place"
            ]
        );
    }

    #[test]
    fn only_the_sounds_a_piece_gives_something_to_play_are_used() {
        // A lead, a kick and two parts beside them: no drone is written.
        let piece = Piece::parse(MIXED).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            Heard::used(&piece),
            ["pad", "lead", "drums", "glint", "place"]
        );

        // An arpeggiator is the sequence, a wind that only moves blows,
        // and a part no section lets in is not heard.
        let text = MIXED.replace(
            "lead: a4:16",
            "strings: [a2 c3 e3]:16\n arp: 1 2 3 4\n wind: 0 > 0.4\n parts Pad",
        );
        let piece = Piece::parse(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            Heard::used(&piece),
            ["strings", "pad", "sequence", "drums", "wind", "place"]
        );

        // A generated piece: its parts and its drone, and no machine.
        let generated = MIXED.split("[a]").next().unwrap();
        let piece = Piece::parse(generated).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(Heard::used(&piece), ["glint", "Pad", "drone", "place"]);

        // Every name used is one the piece can be asked for.
        for name in Heard::used(&piece) {
            assert!(Heard::names(Some(&piece)).contains(&name), "{name}");
        }
    }

    #[test]
    fn each_player_of_the_band_has_a_name_and_band_is_the_three() {
        let only = |names: &[&str]| Heard::only(None, names).unwrap();
        let keys = only(&["keys"]);
        assert!(keys.has(KEYS) && !keys.has(BAND_BASS) && !keys.has(BAND_DRUMS));
        // The bass and the drums are those of the band and the machines'.
        let bass = only(&["bass"]);
        assert!(bass.has(BAND_BASS) && bass.has(BASS) && !bass.has(KEYS));
        let drums = only(&["drums"]);
        assert!(drums.has(BAND_DRUMS) && drums.has(DRUMS) && !drums.has(KEYS));
        // A track's own name is the drums too, whoever plays them.
        assert_eq!(only(&["kick"]), drums);
        let band = only(&["band"]);
        assert!(band.has(KEYS) && band.has(BAND_BASS) && band.has(BAND_DRUMS));
        assert!(!band.has(BASS) && !band.has(DRUMS) && !band.has(PLACE));

        // A groove left to itself makes the three play, and `band` is
        // not a switch beside them.
        let groove = Piece::parse("tempo 80\nkey a minor\n\n[lofi]\n")
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(Heard::used(&groove), ["keys", "bass", "drums", "place"]);
        // A section that asks for two players gives a switch to those.
        let asked =
            Piece::parse("tempo 80\nkey a minor\n\n[lofi]\n\n[a]\nbars 2\nband keys hats\n")
                .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(Heard::used(&asked), ["drums", "keys", "place"]);
    }

    #[test]
    fn with_no_piece_the_names_are_those_of_the_shipped_style() {
        let names = Heard::names(None);
        // No machine plays: the parts of the ambient style, by name.
        assert!(!names.iter().any(|name| name == "lead"));
        let parts = Score::ambient().parts;
        assert!(!parts.is_empty());
        for part in &parts {
            assert!(names.contains(&part.name), "{}", part.name);
            assert!(Heard::only(None, &[&part.name]).is_ok());
        }
        assert!(Heard::only(None, &["drone"]).unwrap().has(DRONE));
    }

    #[test]
    fn sounds_are_added_and_taken_away() {
        let piece = Piece::parse(MIXED).unwrap_or_else(|error| panic!("{error}"));
        let drums = Heard::only(Some(&piece), &["drums"]).unwrap();
        let rest = Heard::ALL.without(drums);
        assert!(!rest.has(DRUMS) && rest.has(LEAD) && rest.part(0));
        assert_eq!(rest.with(drums), Heard::ALL);
        assert!(Heard::ALL.is_all() && !rest.is_all());
        assert_eq!(Heard::from_bits(rest.bits()), rest);
        // A part past what can be named is never silenced.
        assert!(Heard::NONE.part(200));
    }
}
