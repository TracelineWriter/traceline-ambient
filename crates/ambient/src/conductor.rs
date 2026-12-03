//! Form: the slow state that turns an endless texture into something with
//! tides.
//!
//! The conductor owns three questions and is the only module that answers
//! them: which notes are allowed right now, which voices are currently
//! playing, and how bright the sound is.
//!
//! **Harmony.** A diatonic scale is seven consecutive steps on the chain of
//! fifths. `mode` says where that window sits relative to the root: `0` is
//! the root's Lydian mode, `-1` Ionian, `-2` Mixolydian, `-3` Dorian, `-4`
//! Aeolian, `-5` Phrygian. Moving `mode` by one therefore swaps exactly one note of the
//! scale, which is why a drift is never heard as a chord change. The root
//! itself never moves: it is what the drone holds.
//!
//! Most voices do not get the whole scale. They get a five-note window of
//! it that always holds the root and its fifth and never holds two notes a
//! semitone apart, so any overlap of loops is consonant. The two remaining
//! notes are the *colours*, reserved for a couple of quieter, rarer voices.
//!
//! **Atmosphere and intensity.** The drift is not blind: at each one the
//! conductor weighs staying against the mode on either side, using the
//! atmosphere's liking for each, tilted by the intensity. A mode the
//! atmosphere bans is never chosen; if the piece finds itself in one,
//! because the atmosphere just changed, it walks out a step every few
//! seconds until it is somewhere wanted.

use crate::atmosphere::Atmosphere;
use crate::rng::Rng;
use std::f64::consts::TAU;

/// The two sets of notes a voice may be asked to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notes {
    /// The five notes of the scale that never clash with one another.
    Consonant,
    /// The two remaining notes of the scale, which bring tension.
    Colour,
}

/// The harmony at one moment, for a style that builds chords: the root
/// and the seven notes of the scale above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Harmony {
    /// The root's pitch class, `0` for C.
    pub root: i32,
    /// Semitones above the root, lowest first; the first is always `0`.
    pub scale: [i32; 7],
}

impl Harmony {
    /// The note `degree` steps of the scale above the root in the octave
    /// of the MIDI note `base` (itself a C): degree 0 is the root, 7 the
    /// root an octave up.
    pub(crate) fn note(&self, base: i32, degree: usize) -> i32 {
        base + self.root + self.scale[degree % 7] + 12 * (degree / 7) as i32
    }
}

/// A scale a piece can name as its key.
///
/// The six modes are the ones the conductor drifts among when a piece
/// names no key, each a window on the chain of fifths. The others do not
/// fit on that chain: they are held as the notes they are, and a piece in
/// one of them never drifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scale {
    /// A mode of the major scale, by its place on the chain: `0` is
    /// Lydian, `-5` Phrygian.
    Mode(i32),
    /// The minor scale with its seventh raised, which gives it a major
    /// chord on its fifth: the minor of most tonal music.
    HarmonicMinor,
    /// The minor scale with its sixth and seventh raised.
    MelodicMinor,
    /// The fifth mode of the harmonic minor: a major chord over a flat
    /// second, the colour of flamenco and of much music of the East.
    PhrygianDominant,
    /// Five notes with no semitone among them: nothing in it can clash.
    Pentatonic,
    /// The same five from their minor side.
    MinorPentatonic,
    /// Six notes a tone apart: no fifth, no leading note, no home.
    WholeTone,
}

impl Scale {
    /// The scales by the names a piece writes them with.
    pub(crate) const NAMED: [(&'static str, Self); 12] = [
        ("lydian", Self::Mode(0)),
        ("major", Self::Mode(-1)),
        ("mixolydian", Self::Mode(-2)),
        ("dorian", Self::Mode(-3)),
        ("minor", Self::Mode(-4)),
        ("phrygian", Self::Mode(-5)),
        ("harmonic-minor", Self::HarmonicMinor),
        ("melodic-minor", Self::MelodicMinor),
        ("phrygian-dominant", Self::PhrygianDominant),
        ("pentatonic", Self::Pentatonic),
        ("minor-pentatonic", Self::MinorPentatonic),
        ("whole-tone", Self::WholeTone),
    ];

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::NAMED
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, scale)| *scale)
    }

    /// The mode it is nearest to, for whatever is decided by mode and
    /// not by notes.
    pub(crate) fn kin(self) -> Self {
        match self {
            Self::Mode(_) => self,
            Self::HarmonicMinor | Self::MinorPentatonic => Self::Mode(-4),
            Self::MelodicMinor => Self::Mode(-3),
            Self::PhrygianDominant => Self::Mode(-5),
            Self::Pentatonic => Self::Mode(-1),
            Self::WholeTone => Self::Mode(0),
        }
    }

    /// Its notes, in semitones above the tonic, lowest first. This is
    /// the one place that says what a scale is made of.
    pub(crate) fn steps(self) -> &'static [i32] {
        match self {
            Self::Mode(0) => &[0, 2, 4, 6, 7, 9, 11],
            Self::Mode(-1) => &[0, 2, 4, 5, 7, 9, 11],
            Self::Mode(-2) => &[0, 2, 4, 5, 7, 9, 10],
            Self::Mode(-3) => &[0, 2, 3, 5, 7, 9, 10],
            Self::Mode(-4) => &[0, 2, 3, 5, 7, 8, 10],
            Self::Mode(_) => &[0, 1, 3, 5, 7, 8, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Self::MelodicMinor => &[0, 2, 3, 5, 7, 9, 11],
            Self::PhrygianDominant => &[0, 1, 4, 5, 7, 8, 10],
            Self::Pentatonic => &[0, 2, 4, 7, 9],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
            Self::WholeTone => &[0, 2, 4, 6, 8, 10],
        }
    }
}

/// A set of pitch classes, and how many of its places are filled.
type Set = ([i32; 7], usize);

/// The notes of a scale held as it is, sorted into the two sets a voice
/// may be asked to play.
#[derive(Debug, Clone, Copy)]
struct Held {
    steps: &'static [i32],
    consonant: Set,
    colours: Set,
}

impl Held {
    /// Sorts a scale's notes. The consonant ones are its chord, the
    /// tonic with its third and its fifth, and then every other note
    /// that is not a semitone from one already taken, lowest first: any
    /// two of them may sound together. The rest are the colours.
    fn of(root: i32, steps: &'static [i32]) -> Self {
        let has = |step: i32| steps.contains(&step);
        // Kept in place, without a list of its own: a section may ask
        // for another scale while the piece plays.
        let mut taken = [0; 12];
        let mut count = 1;
        let third = [4, 3].into_iter().find(|third| has(*third));
        for step in third.into_iter().chain(has(7).then_some(7)) {
            taken[count] = step;
            count += 1;
        }
        for step in steps {
            let clashes = taken[..count]
                .iter()
                .any(|other| matches!((step - other).rem_euclid(12), 0 | 1 | 11));
            if !clashes {
                taken[count] = *step;
                count += 1;
            }
        }
        let taken = &taken[..count];
        let set = |keep: &dyn Fn(i32) -> bool| -> Set {
            let mut notes = [0; 7];
            let mut count = 0;
            for step in steps.iter().filter(|step| keep(**step)) {
                notes[count] = (root + step).rem_euclid(12);
                count += 1;
            }
            (notes, count)
        };
        Self {
            steps,
            consonant: set(&|step| taken.contains(&step)),
            colours: set(&|step| !taken.contains(&step)),
        }
    }
}

pub(crate) const MODE_MIN: i32 = -5;
pub(crate) const MODE_MAX: i32 = 0;

/// Seconds between two harmonic drifts.
const DRIFT_INTERVAL: (f64, f64) = (100.0, 260.0);

/// Seconds between two steps while walking out of a mode the atmosphere
/// does not want.
const LEAVING_INTERVAL: (f64, f64) = (6.0, 12.0);

/// How far the density dial moves the bar a loop's tide must clear. A
/// tide swings between about -1.5 and 1.5 and spends most of its time
/// within 1 of zero, so this reach takes the piece from nearly empty at
/// one end of the dial to nearly full at the other.
const DENSITY_REACH: f64 = 2.4;

#[derive(Clone, Copy)]
struct Lfo {
    /// In turns, kept in `[0, 1)` so it stays exact however long it runs.
    phase: f64,
    /// In hertz.
    rate: f64,
}

impl Lfo {
    fn new(rng: &mut Rng, min_period: f64, max_period: f64) -> Self {
        Self {
            phase: rng.unit(),
            rate: 1.0 / rng.range(min_period, max_period),
        }
    }

    fn advance(&mut self, dt: f64) {
        self.phase = (self.phase + self.rate * dt).fract();
    }

    fn value(&self) -> f64 {
        (self.phase * TAU).sin()
    }
}

pub(crate) struct Conductor {
    rng: Rng,
    root: i32,
    mode: i32,
    drift_in: f64,
    tide: Lfo,
    brightness: Lfo,
    drone: [Lfo; 5],
    activity: Vec<[Lfo; 2]>,
    atmosphere: Atmosphere,
    intensity: f64,
    density: f64,
    /// Whether the piece wrote its key down: the harmony then never drifts.
    pinned: bool,
    /// The scale the piece named, when it is not one of the six modes:
    /// its notes are then these, and the chain of fifths is not asked.
    held: Option<Held>,
}

impl Conductor {
    pub(crate) fn new(mut rng: Rng, voices: usize, atmosphere: Atmosphere, intensity: f32) -> Self {
        let intensity = held_intensity(intensity);
        let root = rng.below(12) as i32;
        // Start where the atmosphere likes to be.
        let weights: Vec<f64> = (MODE_MIN..=MODE_MAX)
            .map(|mode| atmosphere.mode_weight(-mode, intensity))
            .collect();
        let mut pick = rng.unit() * weights.iter().sum::<f64>();
        let mut mode = -1;
        for (candidate, weight) in (MODE_MIN..=MODE_MAX).zip(&weights) {
            if *weight > 0.0 {
                mode = candidate;
                pick -= weight;
                if pick < 0.0 {
                    break;
                }
            }
        }
        let drift_in = rng.range(DRIFT_INTERVAL.0, DRIFT_INTERVAL.1);
        let tide = Lfo::new(&mut rng, 420.0, 900.0);
        let brightness = Lfo::new(&mut rng, 300.0, 560.0);
        let drone = [
            Lfo::new(&mut rng, 47.0, 71.0),
            Lfo::new(&mut rng, 59.0, 97.0),
            Lfo::new(&mut rng, 73.0, 113.0),
            Lfo::new(&mut rng, 83.0, 131.0),
            Lfo::new(&mut rng, 97.0, 149.0),
        ];
        let activity = (0..voices)
            .map(|_| {
                [
                    Lfo::new(&mut rng, 190.0, 420.0),
                    Lfo::new(&mut rng, 430.0, 680.0),
                ]
            })
            .collect();
        Self {
            rng,
            root,
            mode,
            drift_in,
            tide,
            brightness,
            drone,
            activity,
            atmosphere,
            intensity,
            density: 0.5,
            pinned: false,
            held: None,
        }
    }

    /// Holds the harmony where a piece wrote it: this root, this scale,
    /// and no drift, so that written notes and generated ones agree for
    /// the whole piece. To be called before anything is cast.
    pub(crate) fn pin(&mut self, root: i32, scale: Scale) {
        self.settle(root, Some(scale));
    }

    /// Moves the harmony while the piece plays: to this root, and to this
    /// scale if one is given, where it then stays. With no scale the root
    /// alone is held: the mode is kept as it stands and drifts again, as
    /// the mood has it. Nothing sounding is moved; the loops take their
    /// notes from the new harmony as they come round. Allocation-free.
    pub(crate) fn settle(&mut self, root: i32, scale: Option<Scale>) {
        self.root = root.rem_euclid(12);
        self.held = None;
        self.pinned = scale.is_some();
        match scale {
            Some(Scale::Mode(mode)) => self.mode = mode.clamp(MODE_MIN, MODE_MAX),
            Some(other) => self.held = Some(Held::of(self.root, other.steps())),
            // Held a long while, the harmony was due a step long ago:
            // it is given a moment in the new place first.
            None => self.drift_in = self.drift_in.max(LEAVING_INTERVAL.0),
        }
    }

    /// One of the two sets of notes, as the harmony stands. A scale with
    /// no colours at all gives its consonant notes to whoever asks for
    /// them: a part is not silenced for the key it is in.
    fn set(&self, notes: Notes) -> Set {
        let filled = |notes: &[i32]| -> Set {
            let mut set = [0; 7];
            set[..notes.len()].copy_from_slice(notes);
            (set, notes.len())
        };
        match (&self.held, notes) {
            (Some(held), Notes::Colour) if held.colours.1 > 0 => held.colours,
            (Some(held), _) => held.consonant,
            (None, Notes::Consonant) => filled(&self.consonant()),
            (None, Notes::Colour) => filled(&self.colours()),
        }
    }

    fn mode_weight(&self, mode: i32) -> f64 {
        if (MODE_MIN..=MODE_MAX).contains(&mode) {
            self.atmosphere.mode_weight(-mode, self.intensity)
        } else {
            0.0
        }
    }

    /// Changes the mood. The harmony follows by its usual single steps, a
    /// few seconds apart if the current mode is no longer wanted at all.
    pub(crate) fn set_atmosphere(&mut self, atmosphere: Atmosphere) {
        self.atmosphere = atmosphere;
        if self.mode_weight(self.mode) <= 0.0 {
            self.drift_in = self.drift_in.min(LEAVING_INTERVAL.0);
        }
    }

    pub(crate) fn set_intensity(&mut self, intensity: f32) {
        self.intensity = held_intensity(intensity);
    }

    /// Sets how full the piece is, from `0` (the drone and a note now and
    /// then) to `1` (every loop playing). `0.5` leaves the tides as they
    /// are.
    pub(crate) fn set_density(&mut self, density: f32) {
        self.density = held_intensity(density);
    }

    /// How full the piece is asked to be; see [`Conductor::set_density`].
    pub(crate) fn density(&self) -> f32 {
        self.density as f32
    }

    /// One harmonic step: stay, or move one fifth either way.
    fn drift(&mut self) {
        let steps = [-1, 0, 1];
        let weights = steps.map(|step| self.mode_weight(self.mode + step));
        let total: f64 = weights.iter().sum();
        let step = if total > 0.0 {
            let mut pick = self.rng.unit() * total;
            let mut chosen = 0;
            for (step, weight) in steps.into_iter().zip(weights) {
                if weight > 0.0 {
                    chosen = step;
                    pick -= weight;
                    if pick < 0.0 {
                        break;
                    }
                }
            }
            chosen
        } else {
            // Nothing within reach is wanted: head for the favourite.
            let favourite = (MODE_MIN..=MODE_MAX)
                .max_by(|a, b| self.mode_weight(*a).total_cmp(&self.mode_weight(*b)))
                .unwrap_or(self.mode);
            (favourite - self.mode).signum()
        };
        self.mode += step;
        let interval = if self.mode_weight(self.mode) > 0.0 {
            DRIFT_INTERVAL
        } else {
            LEAVING_INTERVAL
        };
        self.drift_in = self.rng.range(interval.0, interval.1);
    }

    /// Moves every slow process forward by `dt` seconds. Allocation-free.
    pub(crate) fn advance(&mut self, dt: f64) {
        self.tide.advance(dt);
        self.brightness.advance(dt);
        for lfo in &mut self.drone {
            lfo.advance(dt);
        }
        for pair in &mut self.activity {
            pair[0].advance(dt);
            pair[1].advance(dt);
        }
        self.drift_in -= dt;
        if self.drift_in <= 0.0 && !self.pinned {
            self.drift();
        }
    }

    /// The root's pitch class, `0` for C.
    pub(crate) fn root(&self) -> i32 {
        self.root
    }

    fn chain(&self, index: i32) -> i32 {
        (self.root + 7 * (self.mode + index)).rem_euclid(12)
    }

    /// Where the consonant five-note window starts on the seven-step chain.
    /// The root sits at `-mode` and its fifth one step above; starting no
    /// later than the root and no later than 2 keeps both inside.
    fn window_start(&self) -> i32 {
        (-self.mode).min(2)
    }

    /// The whole scale as it stands, for a style that builds chords.
    pub(crate) fn harmony(&self) -> Harmony {
        if let Some(held) = &self.held {
            // A scale of fewer than seven notes goes round again an
            // octave up: chords are not built on those, see the notation.
            let notes = held.steps.len() as i32;
            return Harmony {
                root: self.root,
                scale: std::array::from_fn(|index| {
                    let index = index as i32;
                    held.steps[(index % notes) as usize] + 12 * (index / notes)
                }),
            };
        }
        let mut scale: [i32; 7] =
            std::array::from_fn(|index| (self.chain(index as i32) - self.root).rem_euclid(12));
        scale.sort_unstable();
        Harmony {
            root: self.root,
            scale,
        }
    }

    /// How full the piece is right now, from `0` to `1`, for a style
    /// whose players enter one after another: the density dial, leaned by
    /// the atmosphere and the intensity, and breathing with the tide.
    pub(crate) fn fullness(&self) -> f64 {
        let (_, mood, _) = self.atmosphere.shading();
        let fullness = self.density
            + 0.25 * (f64::from(mood) - 1.0)
            + 0.2 * (self.intensity - 0.5)
            + 0.08 * self.tide.value();
        fullness.clamp(0.0, 1.0)
    }

    /// The five pitch classes any voice may sound against any other.
    fn consonant(&self) -> [i32; 5] {
        let start = self.window_start();
        std::array::from_fn(|n| self.chain(start + n as i32))
    }

    /// The two scale notes outside the consonant window.
    fn colours(&self) -> [i32; 2] {
        match self.window_start() {
            0 => [self.chain(5), self.chain(6)],
            1 => [self.chain(0), self.chain(6)],
            _ => [self.chain(0), self.chain(1)],
        }
    }

    /// The pitch classes of one set, as the harmony stands. Allocates:
    /// for casting a piece, not for the audio path.
    pub(crate) fn allowed(&self, notes: Notes) -> Vec<i32> {
        let (set, count) = self.set(notes);
        set[..count].to_vec()
    }

    /// The note a voice aiming at `target` plays now: the nearest one its
    /// set allows. A voice keeps its target for the whole piece, so a
    /// harmonic drift moves it by a step at most, and only if its note
    /// left the scale.
    pub(crate) fn note_for(&self, target: f32, notes: Notes) -> i32 {
        let (set, count) = self.set(notes);
        nearest_note(target, &set[..count])
    }

    /// Whether loop `index` sounds a note at the point it just reached.
    /// Decided only there, so a loop that leaves simply does not come back
    /// in: nothing is ever cut.
    ///
    /// Each loop has a tide of its own, slow and seeded, on top of one
    /// shared by all. It plays while its tide stands above a bar, and
    /// three things move that bar: the density dial most of all, then the
    /// atmosphere's own density and the intensity. `shyness` is how much
    /// higher the bar stands for this loop's part.
    pub(crate) fn loop_plays(&self, index: usize, notes: Notes, shyness: f64) -> bool {
        let own = &self.activity[index];
        let tide = 0.6 * own[0].value() + 0.4 * own[1].value() + 0.5 * self.tide.value();
        let (_, mood, _) = self.atmosphere.shading();
        let lean = self.intensity - 0.5;
        let mut bar = -0.3 + shyness
            - DENSITY_REACH * (self.density - 0.5)
            - 0.5 * (f64::from(mood) - 1.0)
            - 0.5 * lean;
        if notes == Notes::Colour {
            // Intensity brings the tense notes in more than the others.
            bar -= 0.4 * lean;
        }
        tide > bar
    }

    /// In `[0, 1]`.
    pub(crate) fn brightness(&self) -> f32 {
        (0.5 + 0.5 * self.brightness.value()) as f32
    }

    /// The level of drone layer `index`, in `[0, 1]`, never quite silent.
    /// There are five slow swells; a drone of more layers shares them.
    pub(crate) fn drone_level(&self, index: usize) -> f32 {
        (0.55 + 0.4 * self.drone[index % self.drone.len()].value()) as f32
    }

    /// The same swell, shallower: around the same level, and a third as
    /// far from it either way. For a drone that plays beside written
    /// sections.
    ///
    /// Alone, a drone's layers rise and fall between a sixth of their
    /// level and nearly all of it, and that is the breathing of a piece
    /// in which nothing else marks time. Beside written sections it makes
    /// the level of a section a matter of chance: the same quiet section
    /// of a piece, its drone alone, measured nine decibels apart from one
    /// seed to another. Here a layer keeps between 0.4 and 0.7, five
    /// decibels, so that it still breathes and a section is as loud as it
    /// was written.
    pub(crate) fn steady_drone_level(&self, index: usize) -> f32 {
        (0.55 + 0.15 * self.drone[index % self.drone.len()].value()) as f32
    }
}

/// The note nearest to `target` among the notes of a chord, given as a set
/// of pitch classes (bit `n` for `n` semitones above C). A tie goes to the
/// lower note. Allocates nothing: this is asked on the audio path.
pub(crate) fn nearest_in_chord(target: f32, chord: u16) -> i32 {
    let centre = target.round() as i32;
    for away in 0..=6 {
        for note in [centre - away, centre + away] {
            if chord & (1 << note.rem_euclid(12)) != 0 {
                return note;
            }
        }
    }
    centre
}

/// The notes that rub against a chord: those a semitone from one of its
/// notes that are not notes of it. Both are sets of pitch classes, bit `n`
/// for `n` semitones above C.
pub(crate) fn rubbing(chord: u16) -> u16 {
    const ALL: u16 = 0x0FFF;
    let above = (chord << 1 | chord >> 11) & ALL;
    let below = (chord >> 1 | chord << 11) & ALL;
    (above | below) & !chord
}

/// The note of a chord nearest to `target` that can be held while other
/// chords pass: `rubbed` is the set of notes that would rub against one of
/// them. A note taken on F major and held into C major is then an A or a
/// C, and not the F that would stand against the E.
///
/// Where every note of the chord would rub, the nearest is taken as if
/// nothing followed: a loop is not silenced for what comes after it.
pub(crate) fn nearest_to_hold(target: f32, chord: u16, rubbed: u16) -> i32 {
    let lasting = chord & !rubbed;
    nearest_in_chord(target, if lasting == 0 { chord } else { lasting })
}

fn held_intensity(intensity: f32) -> f64 {
    if intensity.is_finite() {
        f64::from(intensity.clamp(0.0, 1.0))
    } else {
        0.5
    }
}

/// The MIDI note nearest `target` whose pitch class is in `allowed`; the
/// lower one on a tie.
fn nearest_note(target: f32, allowed: &[i32]) -> i32 {
    let centre = target.round() as i32;
    let mut best = centre;
    let mut best_distance = f32::INFINITY;
    for note in centre - 6..=centre + 6 {
        let distance = (note as f32 - target).abs();
        if distance < best_distance && allowed.contains(&note.rem_euclid(12)) {
            best = note;
            best_distance = distance;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(conductor: &Conductor) -> Vec<i32> {
        let mut notes: Vec<i32> = (0..7).map(|i| conductor.chain(i)).collect();
        notes.sort_unstable();
        notes
    }

    fn conductor(seed: u64, atmosphere: Atmosphere, intensity: f32) -> Conductor {
        Conductor::new(Rng::new(seed), 8, atmosphere, intensity)
    }

    #[test]
    fn a_drift_swaps_exactly_one_note_of_the_scale() {
        for (name, atmosphere) in Atmosphere::NAMED {
            for seed in 0..6 {
                let mut conductor = conductor(seed, atmosphere, 0.5);
                let mut previous = scale(&conductor);
                let mut drifts = 0;
                // A day of music, one second at a time.
                for _ in 0..86_400 {
                    conductor.advance(1.0);
                    assert!(conductor.mode_weight(conductor.mode) > 0.0, "{name}");
                    let current = scale(&conductor);
                    if current != previous {
                        let kept = current.iter().filter(|n| previous.contains(n)).count();
                        assert_eq!(kept, 6, "{name} {seed}: {previous:?} -> {current:?}");
                        drifts += 1;
                        previous = current;
                    }
                }
                assert!(drifts > 60, "{name} {seed}: only {drifts} drifts in a day");
            }
        }
    }

    #[test]
    fn a_new_atmosphere_is_reached_step_by_step_within_two_minutes() {
        for seed in 0..10 {
            // The brightest start, then the darkest mood: five fifths away.
            let mut conductor = conductor(seed, Atmosphere::SCI_FI, 0.5);
            conductor.mode = MODE_MAX;
            conductor.set_atmosphere(Atmosphere::THRILLER);
            let mut previous = conductor.mode;
            let mut arrived_at = None;
            for second in 0..120 {
                conductor.advance(1.0);
                assert!((conductor.mode - previous).abs() <= 1);
                previous = conductor.mode;
                if arrived_at.is_none() && conductor.mode_weight(conductor.mode) > 0.0 {
                    arrived_at = Some(second);
                }
            }
            assert!(
                arrived_at.is_some(),
                "seed {seed} still at {}",
                conductor.mode
            );
        }
    }

    #[test]
    fn intensity_darkens_the_modes_and_brings_voices_in() {
        let survey = |intensity: f32| {
            let (mut mode_sum, mut playing, mut colours) = (0i64, 0u32, 0u32);
            for seed in 0..8 {
                let mut conductor = conductor(seed, Atmosphere::NEUTRAL, intensity);
                for _ in 0..40_000 {
                    conductor.advance(1.0);
                    mode_sum += i64::from(conductor.mode);
                    playing += u32::from(conductor.loop_plays(0, Notes::Consonant, 0.0));
                    colours += u32::from(conductor.loop_plays(7, Notes::Colour, 0.6));
                }
            }
            (mode_sum, playing, colours)
        };
        let (calm, tense) = (survey(0.0), survey(1.0));
        assert!(
            tense.0 < calm.0,
            "modes: calm {}, tense {}",
            calm.0,
            tense.0
        );
        assert!(tense.1 > calm.1 && tense.2 > calm.2);
    }

    #[test]
    fn the_density_dial_runs_from_nearly_empty_to_nearly_full_in_part_order() {
        // The share of loop points at which a part of that shyness plays.
        let share = |density: f32, shyness: f64| {
            let (mut playing, mut total) = (0u32, 0u32);
            for seed in 0..6 {
                let mut conductor = conductor(seed, Atmosphere::NEUTRAL, 0.5);
                conductor.set_density(density);
                for _ in 0..20_000 {
                    conductor.advance(1.0);
                    playing += u32::from(conductor.loop_plays(0, Notes::Consonant, shyness));
                    total += 1;
                }
            }
            f64::from(playing) / f64::from(total)
        };
        assert!(share(0.0, 0.0) < 0.15, "body at 0: {}", share(0.0, 0.0));
        assert!(share(0.0, 0.5) < 0.02);
        assert!(share(1.0, 0.0) > 0.95);
        assert!(share(1.0, 0.5) > 0.85, "arpeggio at 1: {}", share(1.0, 0.5));
        // At any setting a shyer part plays less.
        for density in [0.2, 0.5, 0.8] {
            assert!(share(density, 0.0) > share(density, 0.3));
            assert!(share(density, 0.3) > share(density, 0.6));
        }
    }

    #[test]
    fn the_harmony_is_the_mode_spelled_from_its_root() {
        let spelled = [
            (0, [0, 2, 4, 6, 7, 9, 11]),
            (-1, [0, 2, 4, 5, 7, 9, 11]),
            (-3, [0, 2, 3, 5, 7, 9, 10]),
            (-5, [0, 1, 3, 5, 7, 8, 10]),
        ];
        for (mode, scale) in spelled {
            let mut conductor = conductor(1, Atmosphere::NEUTRAL, 0.5);
            conductor.root = 9;
            conductor.mode = mode;
            let harmony = conductor.harmony();
            assert_eq!(harmony.scale, scale, "mode {mode}");
            assert_eq!(harmony.note(48, 0), 57);
            assert_eq!(harmony.note(48, 7), 69);
        }
    }

    #[test]
    fn the_consonant_window_holds_root_and_fifth_and_no_semitone() {
        for root in 0..12 {
            for mode in MODE_MIN..=MODE_MAX {
                let mut conductor = conductor(1, Atmosphere::NEUTRAL, 0.5);
                conductor.root = root;
                conductor.mode = mode;
                let window = conductor.consonant();
                assert!(window.contains(&root));
                assert!(window.contains(&((root + 7) % 12)));
                for a in window {
                    for b in window {
                        let gap = (a - b).rem_euclid(12);
                        assert!(gap != 1 && gap != 11, "mode {mode}: {window:?}");
                    }
                }
                // Window and colours together are the whole scale.
                let mut all: Vec<i32> = window.into_iter().chain(conductor.colours()).collect();
                all.sort_unstable();
                assert_eq!(all, scale(&conductor));
            }
        }
    }

    #[test]
    fn a_loop_on_a_chord_takes_the_chord_note_nearest_to_its_own() {
        // A minor: A, C and E.
        let chord = 1 << 9 | 1 | 1 << 4;
        // A note of the chord stays; any other moves by a tone at most.
        for (target, note) in [(69.0, 69), (60.0, 60), (62.0, 60), (63.0, 64), (67.0, 69)] {
            let found = nearest_in_chord(target, chord);
            assert_eq!(found, note, "from {target}");
            assert_ne!(chord & (1 << found.rem_euclid(12)), 0);
        }
        for target in 24..108 {
            let found = nearest_in_chord(target as f32, chord);
            assert!((found - target).abs() <= 2, "{target} went to {found}");
        }
        // No chord to speak of: the note is left where it was.
        assert_eq!(nearest_in_chord(61.2, 0), 61);
    }

    #[test]
    fn a_note_to_be_held_is_one_the_chords_to_come_leave_alone() {
        let chord = |notes: &[i32]| notes.iter().fold(0u16, |set, note| set | 1 << note);
        let (f_major, c_major) = (chord(&[5, 9, 0]), chord(&[0, 4, 7]));
        // What rubs against C major: the notes beside C, E and G, the F
        // among them. A note of the chord rubs against nothing in it.
        assert_eq!(rubbing(c_major), chord(&[11, 1, 3, 5, 6, 8]));
        assert_eq!(rubbing(c_major) & c_major, 0);
        assert_eq!(rubbing(0), 0);
        // With nothing to come, the nearest note of the chord, as ever.
        assert_eq!(nearest_to_hold(65.0, f_major, 0), 65);
        // Held into C major the F would stand against the E: the A is
        // taken, the nearest note of F major that C major leaves alone.
        assert_eq!(nearest_to_hold(65.0, f_major, rubbing(c_major)), 69);
        // And a note of both chords is as good as any.
        assert_eq!(nearest_to_hold(61.0, f_major, rubbing(c_major)), 60);
        // Where every note of the chord would rub, as an A with its fifth
        // before B flat major, the nearest is taken all the same.
        let (a_fifth, b_flat) = (chord(&[9, 4]), chord(&[10, 2, 5]));
        assert_eq!(a_fifth & !rubbing(b_flat), 0);
        assert_eq!(nearest_to_hold(63.0, a_fifth, rubbing(b_flat)), 64);
    }

    #[test]
    fn every_scale_starts_on_its_tonic_and_rises_within_the_octave() {
        for (name, scale) in Scale::NAMED {
            assert_eq!(Scale::named(name), Some(scale));
            let steps = scale.steps();
            assert_eq!(steps[0], 0, "{name}");
            assert!(steps.windows(2).all(|pair| pair[0] < pair[1]), "{name}");
            assert!(*steps.last().unwrap() < 12 && steps.len() >= 5, "{name}");
        }
        assert_eq!(Scale::named("blues"), None);
        // The six modes are what the chain of fifths gives the conductor
        // when it is left to drift: one owner, said twice in agreement.
        for mode in MODE_MIN..=MODE_MAX {
            let mut conductor = conductor(1, Atmosphere::NEUTRAL, 0.5);
            conductor.pin(2, Scale::Mode(mode));
            assert_eq!(
                conductor.harmony().scale,
                Scale::Mode(mode).steps(),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn a_scale_off_the_chain_is_held_as_it_is_and_sorted_by_what_can_sound_together() {
        let sets = |scale: Scale| {
            let mut conductor = conductor(1, Atmosphere::NEUTRAL, 0.5);
            // In D, so that pitch classes are not confused with steps.
            conductor.pin(2, scale);
            let above = |notes: Vec<i32>| -> Vec<i32> {
                let mut steps: Vec<i32> = notes.iter().map(|n| (n - 2).rem_euclid(12)).collect();
                steps.sort_unstable();
                steps
            };
            (
                above(conductor.allowed(Notes::Consonant)),
                above(conductor.allowed(Notes::Colour)),
                conductor,
            )
        };
        // Harmonic minor: its chord and its fourth may sound together;
        // the second, the sixth and the leading note each sit a semitone
        // from one of those, and are the colours.
        let (consonant, colours, conductor) = sets(Scale::HarmonicMinor);
        assert_eq!(consonant, [0, 3, 5, 7]);
        assert_eq!(colours, [2, 8, 11]);
        assert_eq!(conductor.harmony().scale, [0, 2, 3, 5, 7, 8, 11]);
        // It is held: no drift ever changes it.
        let mut held = conductor;
        for _ in 0..40_000 {
            held.advance(0.5);
        }
        assert_eq!(held.harmony().scale, [0, 2, 3, 5, 7, 8, 11]);
        // Phrygian dominant keeps its major chord and its seventh.
        let (consonant, colours, _) = sets(Scale::PhrygianDominant);
        assert_eq!((consonant, colours), (vec![0, 4, 7, 10], vec![1, 5, 8]));
        // No two consonant notes of any scale are a semitone apart.
        for (name, scale) in Scale::NAMED {
            let (consonant, colours, _) = sets(scale);
            for a in &consonant {
                for b in &consonant {
                    assert!(!matches!((a - b).rem_euclid(12), 1 | 11), "{name}: {a} {b}");
                }
            }
            assert!(consonant.contains(&0), "{name}");
            // Between them the two sets are the scale, each note once;
            // a scale with no colours gives its consonant notes twice.
            if colours != consonant {
                let mut all = [consonant.clone(), colours].concat();
                all.sort_unstable();
                assert_eq!(all, scale.steps(), "{name}");
            }
        }
        // A pentatonic scale has nothing that clashes: all five, and a
        // part asked for colours is given them too rather than silenced.
        let (consonant, colours, conductor) = sets(Scale::Pentatonic);
        assert_eq!(consonant, [0, 2, 4, 7, 9]);
        assert_eq!(colours, consonant);
        // A voice lands on a note of the scale, whichever it aims at.
        for target in 40..90 {
            let note = conductor.note_for(target as f32, Notes::Consonant);
            assert!(
                [0, 2, 4, 7, 9].contains(&(note - 2).rem_euclid(12)),
                "{target}"
            );
            assert!((note - target).abs() <= 2);
        }
    }

    #[test]
    fn nearest_note_stays_put_when_its_note_is_allowed() {
        // C major pentatonic.
        let allowed = [0, 2, 4, 7, 9];
        assert_eq!(nearest_note(64.0, &allowed), 64);
        // F is not in it: E and G are 1 and 2 away.
        assert_eq!(nearest_note(65.0, &allowed), 64);
        // B is not in it: A and C are 2 and 1 away.
        assert_eq!(nearest_note(71.0, &allowed), 72);
        // F sharp sits between E and G: the lower one wins.
        assert_eq!(nearest_note(65.5, &allowed), 64);
    }

    #[test]
    fn a_harmony_moved_to_a_tonic_alone_drifts_and_one_given_a_scale_stays() {
        let mut conductor = Conductor::new(Rng::new(5), 4, Atmosphere::NEUTRAL, 0.5);
        conductor.settle(9, Some(Scale::named("minor-pentatonic").unwrap()));
        let held = conductor.harmony();
        for _ in 0..3_600 {
            conductor.advance(1.0);
        }
        assert_eq!(conductor.harmony(), held);
        assert_eq!(conductor.allowed(Notes::Consonant).len(), 5);
        // The tonic alone: one of the six modes on it, and it moves.
        conductor.settle(2, None);
        assert_eq!(conductor.root(), 2);
        assert_eq!(conductor.allowed(Notes::Consonant).len(), 5);
        assert_eq!(conductor.allowed(Notes::Colour).len(), 2);
        let mut modes = std::collections::BTreeSet::new();
        for _ in 0..3_600 {
            conductor.advance(1.0);
            modes.insert(conductor.harmony().scale);
            assert_eq!(conductor.root(), 2);
        }
        assert!(modes.len() > 1, "{modes:?}");
    }
}
