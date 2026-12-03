//! The score: who plays, in which register, and for how long.
//!
//! This module is a generated piece's instrumentation. It knows nothing
//! about sound: a [`Score`] names the parts, and [`cast`] draws from the
//! seed the loops each voice will repeat.
//!
//! The score itself is not written here. It is read from a text file,
//! `styles/ambient.txt` for the style the engine plays by default: to
//! change what the music is *made of* — more voices, another register,
//! longer notes, a different drone — that file is the one to edit, or
//! another like it to write.
//!
//! The two other composing modules answer different questions:
//!
//! - `conductor` — *which notes are allowed now*, and which loops are in
//!   or out: the harmony and the form, over time.
//! - `atmosphere` — *what mood* the conductor leans towards, as presets.
//!
//! The method is Brian Eno's on *Music for Airports*. Each loop is a
//! length of tape holding a little music and a long silence, and no two
//! loops have the same length. On the track *2/1* every loop holds one
//! sung note; on *1/2* some hold a snippet of three or four piano notes
//! and one holds an arpeggio, and melodies nobody wrote appear where the
//! snippets happen to meet. A [`Part`] is a family of such loops, and its
//! [`Figure`] says which of the two a loop holds.

use crate::conductor::{Conductor, Notes};
use crate::instrument::Instrument;
use crate::rng::Rng;

/// A range to draw from, in seconds.
type Seconds = (f64, f64);

/// What one loop of a part holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Figure {
    /// One note.
    Note,
    /// A short phrase: a few notes one after another, the same each time
    /// the loop comes round.
    Phrase {
        /// The fewest and the most notes a phrase has.
        notes: (usize, usize),
        /// The time from one note to the next.
        spacing_seconds: Seconds,
        contour: Contour,
    },
}

/// How a phrase moves from note to note, counted in steps along the notes
/// the harmony allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Contour {
    /// One or two steps up or down, never the same note twice running.
    Wander,
    /// One or two steps, always the same way: a broken chord.
    Arpeggio,
}

/// A family of loops that share a role in the piece.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    /// For the reader and for messages; the engine never looks at it.
    pub name: String,
    /// How many loops play this part.
    pub loops: usize,
    pub figure: Figure,
    /// The lowest and highest MIDI notes its loops are cast on.
    pub register: (i32, i32),
    /// Which of the harmony's notes it plays.
    pub notes: Notes,
    /// How loud one note is at 220 Hz, before the mix.
    pub level: f64,
    /// How reluctant the part is to play: `0` for a part that is nearly
    /// always there, higher for one that waits for the density to rise.
    /// This is what orders the parts along the density dial.
    pub shyness: f64,
    /// How long a loop lasts. Drawn as a real number, so no two loops
    /// share a common measure and their overlaps never line up the same
    /// way twice.
    pub loop_seconds: Seconds,
    /// How long each note is held.
    pub hold_seconds: Seconds,
    /// How fast each note rises and falls, as time constants.
    pub attack_seconds: Seconds,
    pub release_seconds: Seconds,
    /// What its loops are played on.
    pub instrument: Instrument,
    /// For a sampled instrument: the engine's own that plays the part
    /// when there is no bank, if the part chose one.
    pub stand_in: Option<Instrument>,
    /// How bright the instrument is here, `1` as it is made.
    pub brightness: f32,
    /// How much breath it has, `1` as it is made.
    pub breath: f32,
    /// A vibrato of the part's own: its depth in cents, and its rate in
    /// hertz if the part gives one. `None` leaves the instrument's.
    pub vibrato: Option<(f32, Option<f32>)>,
    /// A compressor on the part as a whole: the level its notes are
    /// evened above, in decibels, how many times less they pass it, and
    /// the decibels the part is given back after. `None` leaves the part
    /// as it is played.
    pub squeeze: Option<(f32, f32, f32)>,
    /// How unevenly its notes are struck: each is softer or firmer than
    /// the part's level by up to this share of it, by chance. `0` strikes
    /// them all alike.
    pub touch: f32,
    /// In a piece with a tempo, the steps a note waits for before it
    /// starts: `4` puts every note on a beat. `0` leaves the loop free.
    pub grid: usize,
}

impl Part {
    /// The longest one loop's music can last, in seconds: its last note's
    /// start, its hold, and six time constants of release, which bring a
    /// note 52 dB down — gone, to the ear. A loop shorter than this would
    /// start again on top of itself.
    pub(crate) fn longest_music(&self) -> f64 {
        let phrase = match &self.figure {
            Figure::Note => 0.0,
            Figure::Phrase {
                notes,
                spacing_seconds,
                ..
            } => (notes.1 - 1) as f64 * spacing_seconds.1,
        };
        phrase + self.hold_seconds.1 + 6.0 * self.release_seconds.1
    }
}

/// A generated piece's instrumentation: its parts, in the order their
/// loops are numbered, and the layers of its drone.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub(crate) parts: Vec<Part>,
    pub(crate) drone: Vec<DroneLayer>,
    /// What the drone is played on.
    pub(crate) drone_instrument: Instrument,
}

impl Score {
    /// The ambient style the engine plays when it is given no piece, read
    /// from the file shipped with the crate.
    pub(crate) fn ambient() -> Self {
        crate::Piece::parse(include_str!("../styles/ambient.txt"))
            .ok()
            .and_then(|piece| piece.score)
            .expect("the shipped ambient style is a valid generated piece")
    }

    /// How many loops the score calls for. The conductor brings loops in
    /// and out whole, so this is also how many decisions it has to keep.
    pub(crate) fn loop_count(&self) -> usize {
        self.parts.iter().map(|part| part.loops).sum()
    }
}

/// One sustained layer of the drone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DroneLayer {
    /// Semitones above the root.
    pub interval: i32,
    pub detune_cents: f64,
    pub level: f32,
}

/// The MIDI note the drone holds for a root pitch class (`0` for C):
/// between F2 and E3, low enough to be a floor, high enough for small
/// speakers.
pub(crate) fn drone_root(root: i32) -> i32 {
    41 + (root - 5).rem_euclid(12)
}

/// One note of one loop as the score writes it: what the instrument is
/// handed. A loop holding a phrase is written as several of these that
/// share a loop length, which is all it takes to keep them together for
/// ever.
pub(crate) struct LoopVoiceSpec {
    /// The loop this note belongs to, counted across the whole score. The
    /// conductor brings a loop in or out as one.
    pub loop_index: usize,
    /// Which part of the score it belongs to.
    pub part: usize,
    /// Its part's grid; see [`Part::grid`].
    pub grid: usize,
    /// Its part's instrument, and how the part sets it.
    pub instrument: Instrument,
    pub stand_in: Option<Instrument>,
    pub brightness: f32,
    pub breath: f32,
    /// A vibrato of the part's own: its rate in hertz and its depth as a
    /// ratio.
    pub vibrato: Option<(f32, f64)>,
    /// The pitch the voice stays as close to as the harmony allows, as a
    /// MIDI note number.
    pub target: f32,
    /// Which of the harmony's notes it plays.
    pub notes: Notes,
    /// How loud the voice is at 220 Hz, before the mix.
    pub level: f64,
    /// Its part's reluctance to play; see [`Part::shyness`].
    pub shyness: f64,
    pub period_seconds: f64,
    /// Where in its loop the note falls, in `[0, 1)`.
    pub offset: f64,
    pub hold_seconds: f64,
    pub attack_seconds: f64,
    pub release_seconds: f64,
    pub detune_cents: f64,
    /// `-1` hard left, `1` hard right.
    pub pan: f64,
    /// For headphones: circle the listener instead of holding `pan`. The
    /// starting bearing in turns, and the speed in turns per second, whose
    /// sign is the direction.
    pub orbit: Option<(f64, f64)>,
    /// The voice's own source of chance, for what makes its sound alive:
    /// the waver of its harmonics, the float of its pitch, its breath.
    pub seed: u64,
}

/// How long one turn around the listener takes, for headphones.
const ORBIT_SECONDS: Seconds = (35.0, 110.0);

/// How far apart a voice's two copies are tuned, in cents: the slow beat
/// inside each note.
const DETUNE_CENTS: (f64, f64) = (2.0, 5.0);

/// Where a loop sits between hard left (`-1`) and hard right (`1`).
const PAN: (f64, f64) = (-0.75, 0.75);

fn draw(rng: &mut Rng, range: (f64, f64)) -> f64 {
    rng.range(range.0, range.1)
}

/// Every note of a register the harmony currently allows, lowest first.
fn allowed_notes(allowed: &[i32], register: (i32, i32)) -> Vec<i32> {
    (register.0..=register.1)
        .filter(|note| allowed.contains(&note.rem_euclid(12)))
        .collect()
}

/// The notes of one phrase, as steps along `ladder`, the notes its part
/// may play, lowest first.
fn phrase_notes(rng: &mut Rng, ladder: &[i32], length: usize, contour: &Contour) -> Vec<i32> {
    let top = ladder.len() as i64 - 1;
    let rungs: Vec<i64> = match contour {
        Contour::Arpeggio => {
            // Draw the strides first, so the run can be placed where it
            // fits: an arpeggio that met the end of the ladder would have
            // to turn back.
            let mut strides: Vec<i64> = (1..length).map(|_| 1 + rng.below(2) as i64).collect();
            if strides.iter().sum::<i64>() > top {
                strides.fill(1);
            }
            let span = strides.iter().sum::<i64>().min(top);
            let lowest = rng.below((top - span + 1) as usize) as i64;
            let rising = rng.unit() < 0.5;
            let mut rung = if rising { lowest } else { lowest + span };
            let mut rungs = vec![rung];
            for stride in strides {
                rung = (rung + if rising { stride } else { -stride }).clamp(0, top);
                rungs.push(rung);
            }
            rungs
        }
        Contour::Wander => {
            let mut rung = rng.below(ladder.len()) as i64;
            let mut rungs = vec![rung];
            while rungs.len() < length {
                let stride = 1 + rng.below(2) as i64;
                let step = if rng.unit() < 0.5 { stride } else { -stride };
                // Bounce off the ends of the ladder rather than repeat.
                let next = rung + step;
                rung = if (0..=top).contains(&next) {
                    next
                } else {
                    (rung - step).clamp(0, top)
                };
                rungs.push(rung);
            }
            rungs
        }
    };
    rungs
        .into_iter()
        .map(|rung| ladder[rung as usize])
        .collect()
}

/// The notes each loop of each part is cast on: one list per loop, in the
/// order of the score's parts.
fn cast_notes(rng: &mut Rng, conductor: &Conductor, score: &Score) -> Vec<Vec<Vec<i32>>> {
    score
        .parts
        .iter()
        .map(|part| {
            let mut ladder = allowed_notes(&conductor.allowed(part.notes), part.register);
            match &part.figure {
                Figure::Note => {
                    // Distinct notes for a part's loops, while there are
                    // enough to go round.
                    rng.shuffle(&mut ladder);
                    (0..part.loops)
                        .map(|index| vec![ladder[index % ladder.len()]])
                        .collect()
                }
                Figure::Phrase { notes, contour, .. } => (0..part.loops)
                    .map(|_| {
                        let length = notes.0 + rng.below(notes.1 - notes.0 + 1);
                        phrase_notes(rng, &ladder, length, contour)
                    })
                    .collect(),
            }
        })
        .collect()
}

/// Draws the loops of a piece: one specification per note, in the order
/// of the score's parts.
///
/// A voice is cast on a note of its part's register that the harmony
/// allows at the start. That note is only its *target*: as the harmony
/// drifts, the conductor keeps the voice on the allowed note nearest to
/// it, so a phrase bends with the harmony instead of clashing with it.
pub(crate) fn cast(
    rng: &mut Rng,
    conductor: &Conductor,
    orbiting: bool,
    score: &Score,
) -> Vec<LoopVoiceSpec> {
    // Every part's notes are drawn before any timing is, so that changing
    // one part's timings does not recast the notes of the others.
    let notes = cast_notes(rng, conductor, score);

    let mut voices = Vec::new();
    let mut loop_index = 0;
    for (part_index, (part, loops)) in score.parts.iter().zip(notes).enumerate() {
        for notes in loops {
            // What the notes of one loop share: its length, where it
            // starts, and where it is heard from.
            let period_seconds = draw(rng, part.loop_seconds);
            let start = rng.unit() * period_seconds;
            let pan = draw(rng, PAN);
            // The orbit is drawn whether or not the piece is for
            // headphones, so a seed casts the same loops either way.
            let turn = rng.unit();
            let seconds_per_turn = draw(rng, ORBIT_SECONDS);
            let direction = if rng.unit() < 0.5 { -1.0 } else { 1.0 };

            let mut at = start;
            for note in notes {
                voices.push(LoopVoiceSpec {
                    loop_index,
                    part: part_index,
                    grid: part.grid,
                    instrument: part.instrument,
                    stand_in: part.stand_in,
                    brightness: part.brightness,
                    breath: part.breath,
                    vibrato: part.vibrato.map(|(cents, hertz)| {
                        // The instrument's own rate, or a singer's.
                        let own = part.instrument.voicing().vibrato.0;
                        let rate = hertz.unwrap_or(if own > 0.0 { own } else { 5.0 });
                        (rate, 2f64.powf(f64::from(cents) / 1200.0) - 1.0)
                    }),
                    target: note as f32,
                    notes: part.notes,
                    level: part.level,
                    shyness: part.shyness,
                    period_seconds,
                    offset: (at / period_seconds).fract(),
                    hold_seconds: draw(rng, part.hold_seconds),
                    attack_seconds: draw(rng, part.attack_seconds),
                    release_seconds: draw(rng, part.release_seconds),
                    detune_cents: draw(rng, DETUNE_CENTS),
                    pan,
                    orbit: orbiting.then_some((turn, direction / seconds_per_turn)),
                    seed: rng.next_u64(),
                });
                if let Figure::Phrase {
                    spacing_seconds, ..
                } = &part.figure
                {
                    at += draw(rng, *spacing_seconds);
                }
            }
            loop_index += 1;
        }
    }
    voices
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atmosphere::Atmosphere;

    #[test]
    fn the_shipped_style_is_the_score_the_engine_has_always_played() {
        let score = Score::ambient();
        let names: Vec<&str> = score.parts.iter().map(|part| part.name.as_str()).collect();
        assert_eq!(names, ["body", "colour", "shimmer", "phrase", "arpeggio"]);
        assert_eq!(score.loop_count(), 14);
        let body = &score.parts[0];
        assert_eq!(
            (
                body.loops,
                body.register,
                body.notes,
                body.level,
                body.shyness
            ),
            (6, (48, 84), Notes::Consonant, 0.14, 0.0)
        );
        assert_eq!(
            (
                body.loop_seconds,
                body.hold_seconds,
                body.attack_seconds,
                body.release_seconds
            ),
            ((22.0, 41.0), (2.5, 6.0), (0.6, 1.3), (1.5, 2.6))
        );
        assert_eq!(score.parts[1].notes, Notes::Colour);
        assert_eq!(
            score.parts[4].figure,
            Figure::Phrase {
                notes: (4, 5),
                spacing_seconds: (0.45, 0.8),
                contour: Contour::Arpeggio,
            }
        );
        let drone: Vec<(i32, f64, f32)> = score
            .drone
            .iter()
            .map(|layer| (layer.interval, layer.detune_cents, layer.level))
            .collect();
        assert_eq!(
            drone,
            [
                (-12, 2.0, 0.1),
                (0, 3.0, 0.12),
                (7, 4.0, 0.07),
                (12, 2.5, 0.055),
                (-24, 1.0, 0.085)
            ]
        );
    }

    #[test]
    fn every_part_lets_a_loop_fall_silent_before_it_comes_round() {
        for part in &Score::ambient().parts {
            assert!(
                part.longest_music() <= part.loop_seconds.0,
                "{}: {} s of music in a loop of {} s",
                part.name,
                part.longest_music(),
                part.loop_seconds.0
            );
        }
    }

    #[test]
    fn every_seed_and_mood_casts_every_loop_within_its_part() {
        let score = Score::ambient();
        for (name, atmosphere) in Atmosphere::NAMED {
            for seed in 0..40 {
                let conductor = Conductor::new(Rng::new(seed), score.loop_count(), atmosphere, 0.5);
                let voices = cast(&mut Rng::new(seed), &conductor, false, &score);
                let mut loop_index = 0;
                for part in &score.parts {
                    for _ in 0..part.loops {
                        let notes: Vec<&LoopVoiceSpec> = voices
                            .iter()
                            .filter(|spec| spec.loop_index == loop_index)
                            .collect();
                        let wanted = match &part.figure {
                            Figure::Note => 1..=1,
                            Figure::Phrase { notes, .. } => notes.0..=notes.1,
                        };
                        assert!(wanted.contains(&notes.len()), "{name}, seed {seed}");
                        for spec in &notes {
                            let note = spec.target as i32;
                            assert!((part.register.0..=part.register.1).contains(&note));
                            assert!(conductor.allowed(part.notes).contains(&note.rem_euclid(12)));
                            // One loop, one length, one place.
                            assert_eq!(spec.period_seconds, notes[0].period_seconds);
                            assert_eq!(spec.pan, notes[0].pan);
                        }
                        loop_index += 1;
                    }
                }
                assert_eq!(loop_index, score.loop_count());
                assert!(voices
                    .iter()
                    .all(|spec| spec.loop_index < score.loop_count()));
            }
        }
    }

    #[test]
    fn a_wandering_phrase_never_repeats_a_note_and_an_arpeggio_never_turns() {
        let ladder: Vec<i32> = (0..11).map(|rung| 60 + rung * 2).collect();
        for seed in 0..200 {
            let wander = phrase_notes(&mut Rng::new(seed), &ladder, 4, &Contour::Wander);
            assert!(
                wander.windows(2).all(|pair| pair[0] != pair[1]),
                "{wander:?}"
            );
            let arpeggio = phrase_notes(&mut Rng::new(seed), &ladder, 5, &Contour::Arpeggio);
            let rising = arpeggio.windows(2).all(|pair| pair[0] < pair[1]);
            let falling = arpeggio.windows(2).all(|pair| pair[0] > pair[1]);
            assert!(rising || falling, "{arpeggio:?}");
        }
    }

    #[test]
    fn the_drone_stays_between_f2_and_e3_whatever_the_root() {
        for root in 0..12 {
            let note = drone_root(root);
            assert!((41..=52).contains(&note));
            assert_eq!(note.rem_euclid(12), root);
        }
    }
}
