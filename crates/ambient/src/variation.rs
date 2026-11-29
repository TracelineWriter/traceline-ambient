//! Variation: a motif played not quite as it is written.
//!
//! A piece writes a motif once and asks for it `varied`. What comes back
//! here is a *take* of it: the same figure, the same length to the step,
//! with a few of the things a player does to a line known by heart.
//!
//! - **Ornaments**: a passing note between two notes that are apart, a
//!   grace note leaning on a note from the degree beside it, a note of a
//!   beat or more struck twice, a turn to the neighbour and back.
//! - **Rhythm**: a note between two beats moved by a step, two notes
//!   tied into one, a weak note left out.
//! - **The ending**: the last note moved to another note of the chord
//!   sounding there, and a short note before it brought beside it.
//! - **The octave**: now and then, when much is asked, the whole phrase
//!   an octave away. Never one note alone: a line that leaps an octave
//!   and back is heard as broken, not as varied.
//!
//! Five things are never touched. The first note, by which the motif is
//! known. The length, so that bars stay bars. The scale: every note made
//! here is a degree of it. The notes the piece wrote that are *not* in
//! the scale: an alteration is a choice, and is kept. And the moment a
//! note on the beat is struck: an ornament takes its time from the note
//! it follows, never from the one it leads to, and only a note between
//! two beats is played early or late. A phrase that reaches its last
//! long note a step off the beat is heard to stumble.
//!
//! A running figure, a pulse under a melody whose notes are all shorter
//! than a beat, is held closer still: none of its notes moves in time and
//! its ending is left as written.
//!
//! Being in the scale is not enough to sound right. A scale such as the
//! harmonic minor has a step of three semitones in it, and a line that
//! walks across it sounds out of tune. So a note is only added beside
//! another when the step between them is a tone at most.
//!
//! This module knows degrees and steps, not keys nor chords: whoever
//! calls it says what it stands on, in a [`Ground`].

use crate::rng::Rng;

/// How many takes of a varied line a piece carries, the one as written
/// included. One is picked each time the section comes round.
pub(crate) const TAKES: usize = 8;

/// How loud an added note is beside the note it ornaments.
const GRACE: f32 = 0.8;

/// How often, at the most, a whole phrase moves an octave, and from what
/// amount it may at all: a light variation stays where it is.
const WHOLE_OCTAVE: f64 = 0.15;
const BOLD: f64 = 0.5;

/// How far from its written place, in degrees, an ending may land.
const ENDING_REACH: i32 = 3;

/// The widest step, in semitones, between a note that is added and the
/// note beside it.
const WIDEST_STEP: i32 = 2;

/// The `busy` at which a take adds notes as readily as it takes them
/// away. It is what a line gets when it says nothing.
pub(crate) const EVEN_HANDED: f32 = 0.5;

/// How far from a note, in degrees, a note of the chord may be put after
/// it: a fifth, the reach of a chord played one note at a time.
const FILL_REACH: i32 = 4;

/// How many steps apart the beats are: a quarter note of sixteenths.
const BEAT: usize = 4;

/// One note of a motif, or a silence when it has no pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tone {
    /// The degree of the scale, counted from the tonic in the octave of
    /// middle C, and how many semitones it is raised by.
    pub pitch: Option<(i32, i32)>,
    pub steps: usize,
    pub velocity: f32,
    /// Whether it is slid into from the note before.
    pub slide: bool,
}

/// What a variation stands on: the scale and the chord of the moment.
pub(crate) struct Ground<'a> {
    /// The number of degrees in an octave of the scale.
    pub octave: i32,
    /// Whether a degree is a note of the chord the motif ends on.
    pub in_chord: &'a dyn Fn(i32) -> bool,
    /// How high a degree is, in semitones from anywhere fixed.
    pub semitones: &'a dyn Fn(i32) -> i32,
}

/// The degrees a motif plays altered, whatever the octave. The piece
/// chose another note there: the scale's own is not brought back beside
/// it, where the two would be heard against each other.
fn altered(written: &[Tone], octave: i32) -> Vec<i32> {
    written
        .iter()
        .filter_map(|note| note.pitch)
        .filter(|pitch| pitch.1 != 0)
        .map(|pitch| pitch.0.rem_euclid(octave))
        .collect()
}

impl Ground<'_> {
    fn height(&self, pitch: (i32, i32)) -> i32 {
        (self.semitones)(pitch.0) + pitch.1
    }

    /// Whether a degree may be put beside a note: a tone from it at
    /// most, and not one of the degrees to keep away from.
    fn beside(&self, degree: i32, pitch: (i32, i32), shunned: &[i32]) -> bool {
        (self.height((degree, 0)) - self.height(pitch)).abs() <= WIDEST_STEP
            && !shunned.contains(&degree.rem_euclid(self.octave))
    }
}

/// A take of `written`. `amount`, from `0` to `1`, is how far it strays:
/// about that share of its notes are changed. `busy`, from `0` to `1`, is
/// which way: toward `1` notes are added, toward `0` they are taken away,
/// and at [`EVEN_HANDED`] one is as likely as the other.
///
/// The take differs from what is written whenever anything in it can be
/// changed; at `0` it is what is written.
pub(crate) fn take(
    written: &[Tone],
    amount: f32,
    busy: f32,
    ground: &Ground,
    rng: &mut Rng,
) -> Vec<Tone> {
    let busy = f64::from(busy.clamp(0.0, 1.0));
    let amount = f64::from(amount.clamp(0.0, 1.0));
    let mut notes = written.to_vec();
    if amount == 0.0 {
        return notes;
    }
    // Chance may leave everything alone, and mostly does when little is
    // asked: ask again until something moves, so that a take is a variant
    // and not a copy.
    for _ in 0..64 {
        notes = once(written, amount, busy, ground, rng);
        if notes != written {
            break;
        }
    }
    notes
}

fn sounding(notes: &[Tone]) -> Vec<usize> {
    (0..notes.len())
        .filter(|index| notes[*index].pitch.is_some())
        .collect()
}

fn once(written: &[Tone], amount: f64, busy: f64, ground: &Ground, rng: &mut Rng) -> Vec<Tone> {
    let mut notes = written.to_vec();
    let heard = sounding(&notes);
    let (Some(&first), Some(&last)) = (heard.first(), heard.last()) else {
        return notes;
    };
    let shunned = altered(written, ground.octave);
    let manner = Manner {
        even: even(written),
        busy,
    };
    if !manner.even && rng.unit() < amount {
        end(&mut notes, &heard, ground, &shunned, rng);
    }
    if amount >= BOLD && rng.unit() < WHOLE_OCTAVE * amount {
        let by = if rng.unit() < 0.5 {
            ground.octave
        } else {
            -ground.octave
        };
        for note in &mut notes {
            if let Some((degree, _)) = &mut note.pitch {
                *degree += by;
            }
        }
    }
    // Note by note, from the end: what a change adds or takes away then
    // only moves notes already seen. The first note and the last are left
    // as they are: one says which motif this is, the other where it lands.
    for index in (first + 1..last).rev() {
        if notes[index].pitch.is_some() && rng.unit() < amount {
            change(&mut notes, index, ground, &shunned, manner, rng);
        }
    }
    if !repeats(written) {
        unsay(&mut notes);
    }
    notes
}

/// Whether the motif is a running figure: several notes, each shorter
/// than a beat, and no silence. That is a pulse, what a sequencer plays
/// under a melody, whether its notes are all of one length or fall in a
/// pattern such as three, three, two. It is heard as a rhythm before it is
/// heard as a line. So its notes stay where they are struck, none early
/// and none late, and it ends as it is written: a pulse that lands
/// elsewhere on its last beat puts a note that is not of the chord under
/// whatever the melody holds there. A passing note, a silence or a tie
/// still dress it; a tie only joins two notes left whole and of one
/// length, and no note is struck twice, which at that speed would be a
/// stutter.
fn even(notes: &[Tone]) -> bool {
    notes.len() >= 4
        && notes
            .iter()
            .all(|note| note.pitch.is_some() && note.steps < BEAT)
}

/// Whether a note shorter than half a beat follows one of its own pitch.
fn repeats(notes: &[Tone]) -> bool {
    notes.windows(2).any(|pair| {
        pair[0].pitch.is_some() && pair[0].pitch == pair[1].pitch && 2 * pair[1].steps < BEAT
    })
}

/// Takes back every note said again too fast to be an ornament: a note
/// shorter than half a beat on the pitch of the one before it goes back
/// into that one.
///
/// Several changes can end there: a short note struck twice, a grace note
/// that falls on the degree of the note before, a change made beside one
/// already made. Heard, they are all the same thing, a line that stutters,
/// and in a quick line it stops the flow it was meant to dress. A note of
/// a beat or more struck twice is two notes of half a beat, and stays.
///
/// It is done at the end and draws no chance, so every take keeps the
/// rest of what it had. A line written with such repeats is left alone:
/// there they are the line.
fn unsay(notes: &mut Vec<Tone>) {
    let mut index = 1;
    while index < notes.len() {
        let (before, note) = (notes[index - 1], notes[index]);
        let again = before.pitch.is_some() && before.pitch == note.pitch;
        if again && 2 * note.steps < BEAT && !note.slide {
            notes[index - 1].steps += note.steps;
            notes.remove(index);
        } else {
            index += 1;
        }
    }
}

/// Changes the ending: the last note goes to the nearest other note of
/// the chord. A short note right before it, if there is one, is brought
/// beside the new landing so that the line still leads into it; a long
/// one is a note of the melody and stays. A landing the line slides into
/// stays too: the slide is a gesture the piece wrote, between those two
/// notes.
fn end(notes: &mut [Tone], heard: &[usize], ground: &Ground, shunned: &[i32], rng: &mut Rng) {
    let last = heard[heard.len() - 1];
    let Some((written, _)) = notes[last].pitch else {
        return;
    };
    if notes[last].slide {
        return;
    }
    let mut landings: Vec<i32> = (1..=ENDING_REACH)
        .flat_map(|by| [written - by, written + by])
        .filter(|degree| (ground.in_chord)(*degree))
        .filter(|degree| !shunned.contains(&degree.rem_euclid(ground.octave)))
        .collect();
    // The nearest, either side when two are as near.
    let Some(nearest) = landings.iter().map(|d| (d - written).abs()).min() else {
        return;
    };
    landings.retain(|degree| (degree - written).abs() == nearest);
    let landing = landings[rng.below(landings.len())];
    notes[last].pitch = Some((landing, 0));
    if heard.len() < 3 {
        return;
    }
    let before = heard[heard.len() - 2];
    let Some((degree, alter)) = notes[before].pitch else {
        return;
    };
    // Only a short note the piece left unaltered, and not one a slide
    // holds on to.
    if notes[before].steps > 2 || alter != 0 || notes[before].slide {
        return;
    }
    // From the side the line was already on.
    let side = if degree < landing { -1 } else { 1 };
    if ground.beside(landing + side, (landing, 0), shunned) {
        notes[before].pitch = Some((landing + side, 0));
    }
}

/// How a motif is varied, beyond how much: whether it is a figure of even
/// notes, and how busy the take is asked to be.
#[derive(Clone, Copy)]
struct Manner {
    even: bool,
    busy: f64,
}

/// What can be done to one note.
#[derive(Clone, Copy, PartialEq)]
enum Move {
    Passing,
    Grace,
    Twice,
    Turn,
    /// A note of the chord put after it, in the second half of its time.
    Fill,
    Later,
    Sooner,
    Tie,
    Rest,
    /// Nothing: no change open to the note goes the way that was asked.
    Stay,
}

/// Changes the note at `index` in one of the ways open to it, if any.
fn change(
    notes: &mut Vec<Tone>,
    index: usize,
    ground: &Ground,
    shunned: &[i32],
    manner: Manner,
    rng: &mut Rng,
) {
    let Manner { even, busy } = manner;
    let note = notes[index];
    let Some(pitch) = note.pitch else {
        return;
    };
    let degree = pitch.0;
    let next = notes.get(index + 1).copied();
    let next_pitch = next.and_then(|next| next.pitch);
    // A slide joins two notes: nothing is put between them, and neither
    // is taken away.
    let joined = note.slide || next.is_some_and(|next| next.slide);
    let before = notes[..index]
        .iter()
        .rev()
        .find(|earlier| earlier.pitch.is_some());
    // The note that would pass between this one and the next: between
    // the two when they are a third apart, else the degree just before
    // the next, which it leads into. It must be a tone at most from the
    // notes it touches.
    let passing = next_pitch.and_then(|to| {
        let apart = to.0 - degree;
        let toward = apart.signum();
        match apart.abs() {
            0 | 1 => None,
            2 => Some(degree + toward).filter(|between| ground.beside(*between, pitch, shunned)),
            _ => Some(to.0 - toward),
        }
        .filter(|between| ground.beside(*between, to, shunned))
    });
    // The neighbours a grace note or a turn may use.
    let neighbours: Vec<i32> = [degree + 1, degree - 1]
        .into_iter()
        .filter(|neighbour| ground.beside(*neighbour, pitch, shunned))
        .collect();
    // The notes of the chord that could follow it in its own time: near
    // it, and neither itself nor the note that comes next, which would be
    // said twice.
    let fills: Vec<i32> = (degree - FILL_REACH..=degree + FILL_REACH)
        .filter(|near| {
            *near != degree
                && Some(*near) != next_pitch.map(|to| to.0)
                && (ground.in_chord)(*near)
                && !shunned.contains(&near.rem_euclid(ground.octave))
        })
        .collect();
    let mut open: Vec<Move> = Vec::new();
    if !joined {
        // Only a take asked to be busy fills in: the note is of the
        // chord, so it thickens the figure without leaning on anything.
        if busy > f64::from(EVEN_HANDED) && note.steps >= 2 && !fills.is_empty() {
            open.push(Move::Fill);
        }
        if note.steps >= 2 && passing.is_some() {
            open.push(Move::Passing);
        }
        // A grace note comes before the beat: its step is the last of
        // the note or the silence before.
        if notes[index - 1].steps >= 2 && !neighbours.is_empty() {
            open.push(Move::Grace);
        }
        if !even && note.steps >= 2 && note.steps.is_multiple_of(2) {
            open.push(Move::Twice);
        }
        if note.steps >= 4 && note.steps.is_multiple_of(4) && !neighbours.is_empty() {
            open.push(Move::Turn);
        }
        // Tied to the next when that one is no stronger than this, and is
        // neither the note the motif lands on nor the one a slide starts
        // from.
        let lands =
            !notes[index + 2..].iter().any(|later| later.pitch.is_some()) || notes[index + 2].slide;
        let weaker = next.is_some_and(|next| {
            next.pitch.is_some() && next.steps <= note.steps && next.velocity <= note.velocity
        });
        let whole = next.is_some_and(|next| next.steps == note.steps);
        if !lands && weaker && (!even || whole) {
            open.push(Move::Tie);
        }
        // Left out when it is short and no louder than the note before.
        if note.steps <= 2 && before.is_some_and(|before| note.velocity <= before.velocity) {
            open.push(Move::Rest);
        }
    }
    // Early or late by a step, when it is struck between two beats and
    // is not slid into: the step is given to what comes before it, or
    // taken from it.
    let struck: usize = notes[..index].iter().map(|earlier| earlier.steps).sum();
    if !even && !struck.is_multiple_of(BEAT) && !note.slide {
        if note.steps >= 2 {
            open.push(Move::Later);
        }
        if notes[index - 1].steps >= 2 {
            open.push(Move::Sooner);
        }
    }
    if open.is_empty() {
        return;
    }
    let added = |pitch: (i32, i32), steps: usize| Tone {
        pitch: Some(pitch),
        steps,
        velocity: note.velocity * GRACE,
        slide: false,
    };
    match chosen(&open, busy, rng) {
        Move::Fill => {
            let half = note.steps / 2;
            notes[index].steps -= half;
            notes.insert(index + 1, added((fills[rng.below(fills.len())], 0), half));
        }
        Move::Passing => {
            if let Some(between) = passing {
                let half = note.steps / 2;
                notes[index].steps -= half;
                notes.insert(index + 1, added((between, 0), half));
            }
        }
        Move::Grace => {
            let neighbour = neighbours[rng.below(neighbours.len())];
            notes[index - 1].steps -= 1;
            notes.insert(index, added((neighbour, 0), 1));
        }
        Move::Twice => {
            let half = note.steps / 2;
            notes[index].steps = half;
            notes.insert(index + 1, added(pitch, half));
        }
        Move::Turn => {
            let neighbour = neighbours[rng.below(neighbours.len())];
            let quarter = note.steps / 4;
            notes[index].steps = 2 * quarter;
            notes.insert(index + 1, added((neighbour, 0), quarter));
            notes.insert(index + 2, added(pitch, quarter));
        }
        Move::Later => {
            notes[index - 1].steps += 1;
            notes[index].steps -= 1;
        }
        Move::Sooner => {
            notes[index - 1].steps -= 1;
            notes[index].steps += 1;
        }
        Move::Tie => {
            notes[index].steps += notes[index + 1].steps;
            notes.remove(index + 1);
        }
        Move::Rest => {
            notes[index].pitch = None;
        }
        Move::Stay => {}
    }
}

/// One of the changes open to a note. Even-handed, each is as likely as
/// another. Otherwise those that add a note weigh `busy`, those that
/// take one away weigh what is left of it, and moving a note in time,
/// which does neither, weighs a half: at `1` nothing is ever taken away,
/// at `0` nothing is ever added.
fn chosen(open: &[Move], busy: f64, rng: &mut Rng) -> Move {
    if busy == f64::from(EVEN_HANDED) {
        return open[rng.below(open.len())];
    }
    let weight = |change: &Move| match change {
        Move::Passing | Move::Grace | Move::Twice | Move::Turn | Move::Fill => busy,
        Move::Tie | Move::Rest => 1.0 - busy,
        Move::Later | Move::Sooner => 0.5,
        Move::Stay => 0.0,
    };
    let whole: f64 = open.iter().map(weight).sum();
    let mut left = rng.unit() * whole;
    for change in open {
        left -= weight(change);
        if left < 0.0 && weight(change) > 0.0 {
            return *change;
        }
    }
    // Nothing open weighs anything: the note is left as it is.
    Move::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(degree: i32, steps: usize) -> Tone {
        Tone {
            pitch: Some((degree, 0)),
            steps,
            velocity: 0.6,
            slide: false,
        }
    }

    fn rest(steps: usize) -> Tone {
        Tone {
            pitch: None,
            steps,
            velocity: 0.6,
            slide: false,
        }
    }

    /// The tonic, its third and its fifth, in every octave.
    fn triad(degree: i32) -> bool {
        matches!(degree.rem_euclid(7), 0 | 2 | 4)
    }

    /// The harmonic minor, which has a step of three semitones between
    /// its sixth and its seventh.
    fn harmonic(degree: i32) -> i32 {
        12 * degree.div_euclid(7) + [0, 2, 3, 5, 7, 8, 11][degree.rem_euclid(7) as usize]
    }

    fn ground() -> Ground<'static> {
        Ground {
            octave: 7,
            in_chord: &triad,
            semitones: &harmonic,
        }
    }

    fn theme() -> Vec<Tone> {
        vec![
            tone(4, 6),
            tone(7, 2),
            tone(9, 4),
            tone(8, 4),
            tone(7, 12),
            rest(4),
        ]
    }

    #[test]
    fn no_note_is_said_again_faster_than_half_a_beat() {
        // A quick line, every note half a beat and no two alike in a row:
        // the dance, more or less. However much is asked, no take of it
        // stutters, by a note struck twice or by any other way there.
        let quick: Vec<Tone> = [0, 2, 4, 3, 1, 2, 0, 4]
            .into_iter()
            .map(|degree| tone(degree, 2))
            .collect();
        // A slow one, of whole beats, where a note struck twice belongs.
        let slow: Vec<Tone> = [0, 2, 4, 3]
            .into_iter()
            .map(|degree| tone(degree, 8))
            .collect();
        let length = |notes: &[Tone]| notes.iter().map(|note| note.steps).sum::<usize>();
        let mut twice_in_the_slow = 0;
        for amount in [0.3, 0.7, 1.0] {
            for seed in 0..400 {
                let take_of =
                    |line: &[Tone]| take(line, amount, EVEN_HANDED, &ground(), &mut Rng::new(seed));
                let taken = take_of(&quick);
                assert!(!repeats(&taken), "amount {amount}, seed {seed}: {taken:?}");
                assert_eq!(length(&taken), length(&quick));
                let taken = take_of(&slow);
                assert!(!repeats(&taken), "amount {amount}, seed {seed}: {taken:?}");
                twice_in_the_slow += usize::from(
                    taken
                        .windows(2)
                        .any(|pair| pair[0].pitch.is_some() && pair[0].pitch == pair[1].pitch),
                );
            }
        }
        assert!(twice_in_the_slow > 50, "{twice_in_the_slow}");
        // A line that repeats a short note by design keeps doing so.
        let throb: Vec<Tone> = [0, 0, 7, 0, 0, 7, 0, 0]
            .into_iter()
            .map(|degree| tone(degree, 1))
            .collect();
        let mut still = throb.clone();
        if !repeats(&throb) {
            unsay(&mut still);
        }
        assert_eq!(still, throb);
    }

    #[test]
    fn a_take_keeps_the_length_the_first_note_and_the_scale() {
        let written = theme();
        let length: usize = written.iter().map(|note| note.steps).sum();
        for amount in [0.1, 0.3, 0.6, 1.0] {
            for seed in 0..400 {
                let mut rng = Rng::new(seed);
                let take = take(&written, amount, EVEN_HANDED, &ground(), &mut rng);
                let said = format!("amount {amount}, seed {seed}: {take:?}");
                assert_eq!(
                    take.iter().map(|n| n.steps).sum::<usize>(),
                    length,
                    "{said}"
                );
                assert!(take.iter().all(|note| note.steps >= 1), "{said}");
                // The first note, unless the whole phrase moved an octave.
                let first = take.iter().find_map(|note| note.pitch).unwrap();
                assert!(matches!(first, (4 | -3 | 11, 0)), "{said}");
                // Nothing added is altered: all of it is in the scale.
                assert!(
                    take.iter().all(|n| n.pitch.is_none_or(|p| p.1 == 0)),
                    "{said}"
                );
                // Whatever amount above zero, something changed.
                assert_ne!(take, written, "{said}");
            }
        }
    }

    #[test]
    fn a_take_never_leaps_an_octave_nor_walks_a_step_wider_than_a_tone() {
        // A line that falls through the sixth and comes back by the
        // seventh lowered, as a minor melody does: the piece wrote that
        // lowered seventh, and it is not a note of the harmonic minor.
        let lowered = Tone {
            pitch: Some((6, -1)),
            ..tone(6, 8)
        };
        let mut landing = tone(7, 8);
        landing.slide = true;
        let written = vec![
            tone(10, 4),
            tone(9, 4),
            tone(7, 4),
            tone(5, 4),
            lowered,
            landing,
        ];
        let ground = ground();
        for amount in [0.2, 0.5, 1.0] {
            for seed in 0..400 {
                let take = take(&written, amount, EVEN_HANDED, &ground, &mut Rng::new(seed));
                let said = format!("amount {amount}, seed {seed}: {take:?}");
                let heard: Vec<(i32, i32)> = take.iter().filter_map(|note| note.pitch).collect();
                for pair in heard.windows(2) {
                    let apart = (ground.height(pair[1]) - ground.height(pair[0])).abs();
                    assert!(apart < 12, "{said}");
                    if (pair[1].0 - pair[0].0).abs() == 1 {
                        assert!(apart <= 2, "{said}");
                    }
                }
                // The seventh is never played raised here: where it is
                // still played, it is as the piece altered it.
                assert!(
                    heard
                        .iter()
                        .all(|pitch| pitch.0.rem_euclid(7) != 6 || pitch.1 == -1),
                    "{said}"
                );
            }
        }
        // The landing is slid into: the slide is the piece's, and ends
        // where the piece wrote it.
        for seed in 0..400 {
            let take = take(&written, 1.0, EVEN_HANDED, &ground, &mut Rng::new(seed));
            let last = take.iter().rev().find_map(|note| note.pitch).unwrap();
            assert_eq!(last.0.rem_euclid(7), 0, "seed {seed}: {take:?}");
        }
        // A light variation stays in its octave.
        for seed in 0..400 {
            let take = take(&written, 0.3, EVEN_HANDED, &ground, &mut Rng::new(seed));
            assert_eq!(take[0].pitch, Some((10, 0)), "seed {seed}");
        }
    }

    #[test]
    fn a_note_on_the_beat_is_struck_when_it_was_written() {
        let mut written = theme();
        written[4].slide = true;
        // Where each note of a line is struck, with its pitch.
        let struck = |notes: &[Tone]| -> Vec<(usize, (i32, i32))> {
            let mut at = 0;
            let mut struck = Vec::new();
            for note in notes {
                if let Some(pitch) = note.pitch {
                    struck.push((at, pitch));
                }
                at += note.steps;
            }
            struck
        };
        let on_the_beat: Vec<(usize, (i32, i32))> = struck(&written)
            .into_iter()
            .filter(|(at, _)| at % BEAT == 0)
            .collect();
        assert_eq!(on_the_beat.len(), 4);
        for seed in 0..600 {
            // Light enough for the phrase to stay in its octave.
            let take = take(&written, 0.45, EVEN_HANDED, &ground(), &mut Rng::new(seed));
            let taken = struck(&take);
            let said = format!("seed {seed}: {take:?}");
            // The last note above all: where the phrase arrives.
            assert_eq!(taken.last(), Some(&(16, (7, 0))), "{said}");
            for (at, pitch) in &on_the_beat {
                // It may have been tied into the note before or left
                // out, but it is never heard a step early or late.
                let near = taken
                    .iter()
                    .any(|(other, heard)| heard == pitch && other.abs_diff(*at) == 1);
                let there = taken.contains(&(*at, *pitch));
                assert!(there || !near, "{at}: {said}");
            }
        }
        // The one note between two beats is the one that moves.
        let moved = (0..600)
            .filter(|seed| {
                let take = take(&written, 0.45, EVEN_HANDED, &ground(), &mut Rng::new(*seed));
                let taken = struck(&take);
                taken.contains(&(5, (7, 0))) || taken.contains(&(7, (7, 0)))
            })
            .count();
        assert!(moved > 20, "{moved}");
    }

    #[test]
    fn nothing_is_asked_and_nothing_changes() {
        let written = theme();
        let mut rng = Rng::new(3);
        assert_eq!(
            take(&written, 0.0, EVEN_HANDED, &ground(), &mut rng),
            written
        );
    }

    #[test]
    fn the_more_is_asked_the_further_a_take_strays() {
        let written = theme();
        let strayed = |amount: f32| -> usize {
            (0..300)
                .map(|seed| {
                    let take = take(
                        &written,
                        amount,
                        EVEN_HANDED,
                        &ground(),
                        &mut Rng::new(seed),
                    );
                    // How many of the written notes are no longer found
                    // where they were.
                    let mut at = 0;
                    let starts = |notes: &[Tone]| -> Vec<(usize, Option<(i32, i32)>)> {
                        let mut at = 0;
                        notes
                            .iter()
                            .map(|note| {
                                at += note.steps;
                                (at - note.steps, note.pitch)
                            })
                            .collect()
                    };
                    let taken = starts(&take);
                    at += starts(&written)
                        .iter()
                        .filter(|start| !taken.contains(start))
                        .count();
                    at
                })
                .sum()
        };
        let (little, some, much) = (strayed(0.1), strayed(0.4), strayed(1.0));
        assert!(little < some && some < much, "{little} {some} {much}");
    }

    #[test]
    fn a_changed_ending_lands_on_the_chord() {
        // Ending on the second degree, which is no note of the chord.
        let written = vec![tone(0, 4), tone(2, 4), tone(3, 4), tone(1, 4)];
        let mut moved = 0;
        for seed in 0..300 {
            let take = take(&written, 0.5, EVEN_HANDED, &ground(), &mut Rng::new(seed));
            let (last, _) = take.iter().rev().find_map(|note| note.pitch).unwrap();
            // In whichever octave the phrase was played.
            let last = last.rem_euclid(7);
            if last != 1 {
                moved += 1;
                // The tonic or the third, the two nearest: never further.
                assert!(matches!(last, 0 | 2), "seed {seed}: {take:?}");
            }
        }
        assert!(moved > 60, "{moved}");
    }

    #[test]
    fn a_slide_keeps_both_its_notes() {
        let mut written = theme();
        written[4].slide = true;
        for seed in 0..300 {
            let take = take(&written, 1.0, EVEN_HANDED, &ground(), &mut Rng::new(seed));
            let slid = take.iter().position(|note| note.slide).unwrap();
            // The note it slides from is still there, right before it,
            // and is the one the piece wrote: the slide is between the
            // same two notes.
            assert_eq!(
                take[slid - 1].pitch.map(|pitch| pitch.0.rem_euclid(7)),
                Some(1),
                "seed {seed}: {take:?}"
            );
            assert_eq!(take.iter().filter(|note| note.slide).count(), 1);
        }
    }

    #[test]
    fn a_figure_of_even_notes_keeps_its_beats_and_its_ending() {
        let pulse: Vec<Tone> = [0, 4, 7, 4, 2, 4, 7, 4]
            .into_iter()
            .map(|degree| tone(degree, 2))
            .collect();
        let mut changed = 0;
        for seed in 1..=200 {
            let take = take(&pulse, 0.3, EVEN_HANDED, &ground(), &mut Rng::new(seed));
            changed += usize::from(take != pulse);
            assert_eq!(take.last(), pulse.last(), "seed {seed}: {take:?}");
            // No note of the pulse is struck off its eighth: what
            // begins between two of them is an added note, one step long.
            let mut at = 0;
            for note in &take {
                if at % 2 == 1 {
                    assert_eq!(note.steps, 1, "seed {seed}: {take:?}");
                    assert!(note.velocity < 0.6, "seed {seed}: {take:?}");
                }
                at += note.steps;
            }
            assert_eq!(at, 16);
        }
        assert!(changed > 150, "only {changed} takes of 200 differ");
    }

    #[test]
    fn a_busy_take_adds_notes_and_a_spare_one_takes_them_away() {
        let pulse: Vec<Tone> = [0, 4, 7, 4, 2, 4, 7, 4]
            .into_iter()
            .map(|degree| tone(degree, 2))
            .collect();
        let sounding = |notes: &[Tone]| notes.iter().filter(|note| note.pitch.is_some()).count();
        let (mut busy, mut spare) = (0, 0);
        for seed in 1..=200 {
            let take_busy = take(&pulse, 0.4, 1.0, &ground(), &mut Rng::new(seed));
            let take_spare = take(&pulse, 0.4, 0.0, &ground(), &mut Rng::new(seed));
            // Never the other way, and the length is kept.
            assert!(sounding(&take_busy) >= 8, "seed {seed}: {take_busy:?}");
            assert!(sounding(&take_spare) <= 8, "seed {seed}: {take_spare:?}");
            for take in [&take_busy, &take_spare] {
                assert_eq!(take.iter().map(|note| note.steps).sum::<usize>(), 16);
            }
            busy += sounding(&take_busy);
            spare += sounding(&take_spare);
        }
        // Eight notes written: well above when busy, well below when spare.
        assert!(busy > 200 * 9, "{busy}");
        assert!(spare < 200 * 7, "{spare}");
    }

    #[test]
    fn a_figure_in_three_three_two_keeps_its_rhythm() {
        // Six notes over a bar: three, three, two, two, three, three.
        let stride: Vec<Tone> = [(0, 3), (4, 3), (7, 2), (4, 2), (2, 3), (4, 3)]
            .into_iter()
            .map(|(degree, steps)| tone(degree, steps))
            .collect();
        let written = [0, 3, 6, 8, 10, 13];
        let mut changed = 0;
        for seed in 1..=200 {
            let take = take(&stride, 0.3, 0.8, &ground(), &mut Rng::new(seed));
            changed += usize::from(take != stride);
            assert_eq!(take.last(), stride.last(), "seed {seed}: {take:?}");
            // A note struck anywhere the figure does not strike is one
            // that was added: a step long, and softer.
            let mut at = 0;
            for note in &take {
                if note.pitch.is_some() && !written.contains(&at) {
                    assert_eq!(note.steps, 1, "seed {seed}: {take:?}");
                    assert!(note.velocity < 0.6, "seed {seed}: {take:?}");
                }
                at += note.steps;
            }
            assert_eq!(at, 16);
        }
        assert!(changed > 150, "only {changed} takes of 200 differ");
    }
}
