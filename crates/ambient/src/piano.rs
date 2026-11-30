//! The measured piano: a grand piano played from a table of its partials.
//!
//! A struck string is heard as partials that die away, each at its own
//! pace. A table says, key by key, where each partial sits, how loud it
//! starts and how it falls: as one tone, or as two that sit a fraction of
//! a hertz apart, one falling fast and one lingering, which is how a note
//! of a piano falls and why it slowly beats. Over them comes the hammer's
//! blow: a short noise, mostly low.
//!
//! The table is not the engine's. `tools/piano-model` measures a recorded
//! piano and writes one, and it is handed to the engine in a bank
//! ([`crate::SoundBank::measured_piano`]): a part that asks for a sampled
//! piano is then played from it. Nothing here is used without one.
//!
//! It is one side of a piano only, so it sits in the middle, the same on
//! both sides: the engine widens what is narrow by taking apart what its
//! two sides do not share, and a piano spread by making each partial
//! louder on one side comes out of that misshapen. And it was measured up
//! to a firm blow, not a hard one: a harder one is that firm blow made
//! louder, which is also what the bank does with its own.

use crate::dsp::{Filter, Noise};
use crate::rng::Rng;
use std::f64::consts::TAU;
use std::sync::Arc;

/// The first line of a table this engine reads.
const HEADING: &str = "measured-piano 1";

/// The lowest key of a piano, and how many it has.
const LOWEST: i32 = 21;
const KEYS: usize = 88;

/// The most partials a key may hold, and the most bands the blow may.
const PARTIALS: usize = 96;
const BANDS: usize = 12;

/// The strength the table tells its tones at, and a step of strength: the
/// level of a partial, and the blow's, bend with the steps away from it.
const MEDIUM: f32 = 48.0;
const STEP: f32 = 24.0;

/// The softest and the firmest blow that were measured.
const SOFTEST: f32 = 13.0;
const FIRMEST: f32 = 76.0;

/// A partial under this level, in decibels, is not played.
const UNHEARD: f32 = -100.0;

/// The slowest a tone may fall, in decibels a second.
const SLOWEST: f32 = 0.05;

/// One tone of a partial that lingers after the first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Linger {
    /// How far under the partial it starts, in decibels.
    under: f32,
    /// How fast it falls, in decibels a second.
    pace: f32,
    /// How many hertz from the first tone it sits.
    apart: f32,
    /// Whether it starts a quarter turn after the first (`1`) or before.
    turn: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Partial {
    hertz: f32,
    /// Its level at the medium strength, in decibels, and how that rises
    /// and bends with the steps of strength.
    level: f32,
    rise: f32,
    bend: f32,
    /// How fast it falls, in decibels a second.
    pace: f32,
    linger: Option<Linger>,
}

/// One band of the hammer's blow.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    from: f32,
    to: f32,
    /// Its level at middle C and the medium strength, in decibels; what
    /// an octave up adds, a step of strength, and that step's bend.
    level: f32,
    octave: f32,
    strength: f32,
    bend: f32,
    /// How fast it falls, in decibels a second.
    falls: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Key {
    /// How fast a note let go falls, in decibels a second.
    let_go: f32,
    partials: Vec<Partial>,
}

/// A piano written down as a table: what `tools/piano-model` measures.
#[derive(Debug, PartialEq)]
pub(crate) struct Table {
    /// By how many decibels a second every tone falls faster for a step
    /// of strength.
    firmer: f32,
    blow: Vec<Band>,
    /// The 88 keys, from the lowest.
    keys: Vec<Key>,
}

impl Table {
    /// Reads a table from its text. An error names the line, says what is
    /// wrong with it and what was expected there.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let mut lines = text
            .lines()
            .enumerate()
            .map(|(index, line)| (index + 1, line.trim()))
            .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'));
        match lines.next() {
            Some((_, HEADING)) => {}
            Some((number, line)) => {
                return Err(format!(
                    "line {number}: « {line} » is not a table of a measured piano this engine reads: it begins with « {HEADING} »"
                ));
            }
            None => {
                return Err(format!(
                    "an empty file is not a table of a measured piano: it begins with « {HEADING} »"
                ));
            }
        }
        let mut table = Self {
            firmer: 0.0,
            blow: Vec::new(),
            keys: vec![Key::default(); KEYS],
        };
        // The key the partials being read belong to.
        let mut key: Option<usize> = None;
        let mut seen = [false; KEYS];
        for (number, line) in lines {
            let mut words = line.split_whitespace();
            let first = words.next().unwrap_or_default();
            let numbers = |words: std::str::SplitWhitespace| -> Result<Vec<f32>, String> {
                words
                    .map(|word| {
                        word.parse::<f32>()
                            .ok()
                            .filter(|value| value.is_finite())
                            .ok_or_else(|| format!("line {number}: « {word} » is not a number"))
                    })
                    .collect()
            };
            match first {
                "firmer" => {
                    let values = numbers(words)?;
                    let [firmer] = values[..] else {
                        return Err(format!(
                            "line {number}: « firmer » is followed by one number, the decibels a second a step of strength adds"
                        ));
                    };
                    table.firmer = firmer;
                }
                "blow" => {
                    let values = numbers(words)?;
                    let [from, to, level, octave, strength, bend, falls] = values[..] else {
                        return Err(format!(
                            "line {number}: « blow » is followed by seven numbers: from and to in hertz, its level, what an octave and a step of strength add, the bend, and how fast it falls"
                        ));
                    };
                    if from <= 0.0 || to <= from || falls <= 0.0 {
                        return Err(format!(
                            "line {number}: a band of the blow goes from a frequency up to a higher one, and falls: write them in hertz and in decibels a second, above zero"
                        ));
                    }
                    if table.blow.len() == BANDS {
                        return Err(format!(
                            "line {number}: the blow has more than {BANDS} bands, which is the most this engine plays"
                        ));
                    }
                    table.blow.push(Band {
                        from,
                        to,
                        level,
                        octave,
                        strength,
                        bend,
                        falls,
                    });
                }
                "key" => {
                    let values = numbers(words)?;
                    let [which, let_go] = values[..] else {
                        return Err(format!(
                            "line {number}: « key » is followed by its number and by how fast a note let go falls, in decibels a second"
                        ));
                    };
                    let highest = LOWEST + KEYS as i32 - 1;
                    let index = which as i32 - LOWEST;
                    if which.fract() != 0.0 || !(0..KEYS as i32).contains(&index) {
                        return Err(format!(
                            "line {number}: a piano has the keys {LOWEST} to {highest}, 60 being middle C: « {which} » is not one of them"
                        ));
                    }
                    if let_go <= 0.0 {
                        return Err(format!(
                            "line {number}: a note let go falls: write how fast in decibels a second, above zero"
                        ));
                    }
                    let index = index as usize;
                    if seen[index] {
                        return Err(format!("line {number}: the key {which} is told twice"));
                    }
                    seen[index] = true;
                    table.keys[index].let_go = let_go;
                    key = Some(index);
                }
                _ => {
                    let values = numbers(line.split_whitespace())?;
                    let Some(key) = key else {
                        return Err(format!(
                            "line {number}: a partial belongs to a key: write « key », its number and how fast it is let go before its partials"
                        ));
                    };
                    let (partial, linger) = match values[..] {
                        [hertz, level, rise, bend, pace] => {
                            ((hertz, level, rise, bend, pace), None)
                        }
                        [hertz, level, rise, bend, pace, under, slow, apart, turn] => (
                            (hertz, level, rise, bend, pace),
                            Some(Linger {
                                under,
                                pace: slow,
                                apart,
                                turn,
                            }),
                        ),
                        _ => {
                            return Err(format!(
                                "line {number}: a partial is five numbers, or nine where a second tone lingers; this line has {}",
                                values.len()
                            ));
                        }
                    };
                    let (hertz, level, rise, bend, pace) = partial;
                    if hertz <= 0.0 || pace <= 0.0 {
                        return Err(format!(
                            "line {number}: a partial sits at a frequency and falls: write its hertz and its decibels a second above zero"
                        ));
                    }
                    if let Some(linger) = linger {
                        if linger.under < 0.0 || linger.pace <= 0.0 || linger.turn.abs() != 1.0 {
                            return Err(format!(
                                "line {number}: a tone that lingers starts under the partial, falls, and starts a quarter turn after the first tone (1) or before it (-1)"
                            ));
                        }
                    }
                    if table.keys[key].partials.len() == PARTIALS {
                        return Err(format!(
                            "line {number}: this key has more than {PARTIALS} partials, which is the most this engine plays"
                        ));
                    }
                    table.keys[key].partials.push(Partial {
                        hertz,
                        level,
                        rise,
                        bend,
                        pace,
                        linger,
                    });
                }
            }
        }
        if !seen.iter().any(|seen| *seen) {
            return Err(
                "this table of a measured piano tells no key: nothing could be played from it"
                    .into(),
            );
        }
        Ok(table)
    }
}

/// Frames rendered at a time: the engine's control block, so that the
/// sound does not depend on how the engine's caller cuts its buffers.
const BLOCK: usize = 32;

/// How many notes of a part may sound at once.
const NOTES: usize = 24;

/// The most tones a note is made of: two a partial.
const TONES: usize = 2 * PARTIALS;

/// How loud the measured piano is for a part, so that it takes the place
/// of the bank's piano at the level the bank's had. Set by measurement:
/// `pieces/sketches/piano.txt` is as loud played from the table as from
/// the bank the table was measured on.
const LEVEL: f32 = 0.94;

/// Seconds over which a note's tones come in, and its blow: a string
/// does not start from nothing in no time.
const TONES_IN: f64 = 0.002;
const BLOW_IN: f64 = 0.003;

/// How long the blow's noise is, in seconds: every band of it is far
/// gone by then.
const BLOW_SECONDS: f64 = 1.5;

/// A tone under this is taken away: it is far under anything heard, and
/// numbers this small are slow to work with.
const TONE_GONE: f64 = 1e-7;

/// A note let go is over once it is this far down.
const NOTE_GONE: f32 = 1e-5;

/// The seed of the stream the blow's noise is drawn from.
const GRAIN: u64 = 0x5EED_0F4A_3AA0;

/// The two sections of a filter that passes everything up to its
/// frequency flat and falls by 24 dB an octave above: their resonances.
const STEEP: [f32; 2] = [0.541_196_1, 1.306_563];

/// A decibel, as the natural logarithm counts.
const NEPER: f64 = std::f64::consts::LN_10 / 20.0;

/// One note: its tones, each a point turning and closing in on the
/// centre, and its blow.
struct Note {
    re: [f64; TONES],
    im: [f64; TONES],
    /// What a frame turns each tone by, and shrinks it by.
    cos: [f64; TONES],
    sin: [f64; TONES],
    tones: usize,
    /// Each band of the blow: how loud it is now, and what a frame leaves
    /// of it.
    band: [f32; BANDS],
    fall: [f32; BANDS],
    /// Where in the noise the blow is, and how many frames of it are left.
    grain: usize,
    blow_left: usize,
    /// Frames since the strike.
    age: usize,
    /// Frames before the note is let go.
    held: i64,
    /// What a frame leaves of the note once it is let go, and what
    /// remains of it so far.
    let_go: f32,
    remains: f32,
    live: bool,
}

impl Note {
    fn silent() -> Self {
        Self {
            re: [0.0; TONES],
            im: [0.0; TONES],
            cos: [0.0; TONES],
            sin: [0.0; TONES],
            tones: 0,
            band: [0.0; BANDS],
            fall: [0.0; BANDS],
            grain: 0,
            blow_left: 0,
            age: 0,
            held: 0,
            let_go: 0.0,
            remains: 0.0,
            live: false,
        }
    }

    /// Adds the next block of the note to `out`.
    fn render(&mut self, out: &mut [f32; BLOCK], noise: &Grain, tones_in: usize, blow_in: usize) {
        let count = self.tones;
        let mut tones = [0.0f64; BLOCK];
        for sum in &mut tones {
            *sum = self.re[..count].iter().sum();
            let turning = self.re[..count]
                .iter_mut()
                .zip(&mut self.im[..count])
                .zip(self.cos[..count].iter().zip(&self.sin[..count]));
            for ((re, im), (cos, sin)) in turning {
                let turned = *re * cos - *im * sin;
                *im = *re * sin + *im * cos;
                *re = turned;
            }
        }
        for (frame, sum) in out.iter_mut().zip(tones) {
            let mut value = sum as f32;
            if self.age < tones_in {
                value *= come_in(self.age, tones_in);
            }
            if self.blow_left > 0 {
                let mut blow = 0.0;
                for (band, (level, fall)) in self.band.iter_mut().zip(self.fall).enumerate() {
                    blow += *level * noise.at(band, self.grain);
                    *level *= fall;
                }
                if self.age < blow_in {
                    blow *= come_in(self.age, blow_in);
                }
                value += blow;
                self.grain = (self.grain + 1) % noise.frames;
                self.blow_left -= 1;
            }
            if self.held > 0 {
                self.held -= 1;
            } else {
                self.remains *= self.let_go;
            }
            *frame += self.remains * value;
            self.age += 1;
        }
        // Take away the tones that are gone, the last in the place of each.
        let mut index = 0;
        while index < self.tones {
            if self.re[index].abs() + self.im[index].abs() < TONE_GONE {
                self.tones -= 1;
                let last = self.tones;
                self.re[index] = self.re[last];
                self.im[index] = self.im[last];
                self.cos[index] = self.cos[last];
                self.sin[index] = self.sin[last];
            } else {
                index += 1;
            }
        }
        if self.remains < NOTE_GONE || (self.tones == 0 && self.blow_left == 0) {
            self.live = false;
        }
    }
}

/// How much of a sound that comes in over `over` frames is there at
/// `age`: half a cosine, from nothing to all of it.
fn come_in(age: usize, over: usize) -> f32 {
    0.5 - 0.5 * (std::f32::consts::PI * age as f32 / over as f32).cos()
}

/// The noise the blows are made of: the same noise heard through each
/// band of the blow, each as loud as the others.
struct Grain {
    /// Band after band, `frames` of each.
    noise: Vec<f32>,
    frames: usize,
}

impl Grain {
    fn new(bands: &[Band], sample_rate: f64) -> Self {
        let rate = sample_rate as f32;
        let frames = ((BLOW_SECONDS * sample_rate) as usize).max(1);
        // The filters ring before they settle: that much is thrown away.
        let settle = (0.25 * sample_rate) as usize;
        let mut noise = Vec::with_capacity(bands.len() * frames);
        for band in bands {
            let start = noise.len();
            // A band the sample rate cannot hold is silent.
            if band.from >= 0.45 * rate {
                noise.resize(start + frames, 0.0);
                continue;
            }
            let mut white = Noise::new(&mut Rng::new(GRAIN));
            let mut above = STEEP.map(|q| Filter::new(band.from, q, rate));
            let mut below = STEEP.map(|q| Filter::new(band.to, q, rate));
            for frame in 0..settle + frames {
                let mut value = white.white();
                for filter in &mut above {
                    value = filter.tick(value).high;
                }
                for filter in &mut below {
                    value = filter.tick(value).low;
                }
                if frame >= settle {
                    noise.push(value);
                }
            }
            // Each band as loud as the others: the table says how loud
            // each is in a note.
            let power = noise[start..]
                .iter()
                .map(|v| f64::from(*v).powi(2))
                .sum::<f64>()
                / frames as f64;
            let even = if power > 0.0 {
                (1.0 / power.sqrt()) as f32
            } else {
                0.0
            };
            for value in &mut noise[start..] {
                *value *= even;
            }
        }
        Self { noise, frames }
    }

    fn at(&self, band: usize, frame: usize) -> f32 {
        self.noise
            .get(band * self.frames + frame)
            .copied()
            .unwrap_or(0.0)
    }
}

/// How hard a key is struck for a velocity, as the table counts it, and
/// how loud the note then is over what the table says: a SoundFont
/// player makes a note louder as the square of its velocity, and the
/// table was measured on recordings played that way.
fn struck(velocity: f32) -> (f32, f32) {
    let reach = (velocity.clamp(SOFTEST, FIRMEST) - MEDIUM) / STEP;
    (reach, (velocity / 127.0).powi(2))
}

/// One part played on the measured piano.
pub(crate) struct Piano {
    table: Arc<Table>,
    notes: Vec<Note>,
    grain: Grain,
    out: [f32; BLOCK],
    at: usize,
    sample_rate: f64,
    tones_in: usize,
    blow_in: usize,
}

impl Piano {
    pub(crate) fn new(table: Arc<Table>, sample_rate: f64) -> Self {
        let grain = Grain::new(&table.blow, sample_rate);
        Self {
            table,
            notes: (0..NOTES).map(|_| Note::silent()).collect(),
            grain,
            out: [0.0; BLOCK],
            at: BLOCK,
            sample_rate,
            tones_in: ((TONES_IN * sample_rate) as usize).max(1),
            blow_in: ((BLOW_IN * sample_rate) as usize).max(1),
        }
    }

    /// Strikes a key, held for `hold` seconds. `velocity` is how hard, as
    /// a keyboard counts it: from 1 to 127.
    pub(crate) fn play(&mut self, note: i32, velocity: f32, hold: f64) {
        let key = note.clamp(LOWEST, LOWEST + KEYS as i32 - 1);
        let told = &self.table.keys[(key - LOWEST) as usize];
        // A free place, or that of the note with the least left to live.
        let Some(place) =
            self.notes
                .iter_mut()
                .min_by_key(|note| if note.live { note.held } else { i64::MIN })
        else {
            return;
        };
        let (reach, louder) = struck(velocity);
        let rate = self.sample_rate;
        let faster = self.table.firmer * reach;
        let mut tones = 0;
        for partial in &told.partials {
            let level = partial.level + partial.rise * reach + partial.bend * reach * reach;
            // Not heard, or too high for this sample rate to hold.
            if level < UNHEARD || f64::from(partial.hertz) >= 0.45 * rate {
                continue;
            }
            let loud = f64::from(louder) * 10f64.powf(f64::from(level) / 20.0);
            let mut tone = |hertz: f64, pace: f32, re: f64, im: f64| {
                let shrink = (-NEPER * f64::from(pace.max(SLOWEST)) / rate).exp();
                let turn = TAU * hertz / rate;
                place.re[tones] = re;
                place.im[tones] = im;
                place.cos[tones] = shrink * turn.cos();
                place.sin[tones] = shrink * turn.sin();
                tones += 1;
            };
            // The first tone starts from nothing, on its way up.
            match partial.linger {
                None => tone(f64::from(partial.hertz), partial.pace + faster, 0.0, -loud),
                Some(linger) => {
                    let share = 10f64.powf(-f64::from(linger.under) / 10.0);
                    tone(
                        f64::from(partial.hertz),
                        partial.pace + faster,
                        0.0,
                        -loud * (1.0 - share).max(0.0).sqrt(),
                    );
                    // The one that lingers starts a quarter turn from
                    // it: the two together start as loud as the table
                    // says, whichever way they go on to beat.
                    tone(
                        f64::from(partial.hertz + linger.apart),
                        linger.pace + faster,
                        f64::from(linger.turn) * loud * share.sqrt(),
                        0.0,
                    );
                }
            }
        }
        place.tones = tones;
        let octaves = (key - 60) as f32 / 12.0;
        place.band = [0.0; BANDS];
        place.fall = [0.0; BANDS];
        for (index, band) in self.table.blow.iter().enumerate() {
            let level = band.level
                + band.octave * octaves
                + band.strength * reach
                + band.bend * reach * reach;
            place.band[index] = louder * 10f32.powf(level / 20.0);
            place.fall[index] = 10f32.powf(-band.falls / 20.0 / rate as f32);
        }
        // Each key has a stretch of the noise of its own.
        place.grain = (key as usize * 7919) % self.grain.frames;
        place.blow_left = if self.table.blow.is_empty() {
            0
        } else {
            self.grain.frames
        };
        place.age = 0;
        place.held = (hold * rate) as i64;
        place.let_go = 10f32.powf(-told.let_go / 20.0 / rate as f32);
        place.remains = 1.0;
        place.live = true;
    }

    /// Renders the next block. To be called once every [`BLOCK`] frames.
    pub(crate) fn control(&mut self) {
        self.out = [0.0; BLOCK];
        for note in self.notes.iter_mut().filter(|note| note.live) {
            note.render(&mut self.out, &self.grain, self.tones_in, self.blow_in);
        }
        self.at = 0;
    }

    pub(crate) fn tick(&mut self) -> (f32, f32) {
        if self.at >= BLOCK {
            return (0.0, 0.0);
        }
        let value = LEVEL * self.out[self.at];
        self.at += 1;
        (value, value)
    }
}

/// A table small enough to read, for the tests here and elsewhere: every
/// key with two partials, the second as two tones, and one band of blow.
#[cfg(test)]
pub(crate) fn small_table() -> String {
    let mut text =
        format!("{HEADING}\n# A table for the tests.\nfirmer 1\nblow 315 630 -40 0 6 0 60\n");
    for key in LOWEST..LOWEST + KEYS as i32 {
        let hertz = 440.0 * 2f64.powf(f64::from(key - 69) / 12.0);
        text += &format!(
            "key {key} 80\n{hertz} -20 6 -1 4\n{} -30 8 0 20 10 2 0.5 1\n",
            2.0 * hertz
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// `seconds` of a piano, from a note struck at its start.
    fn played(table: &str, note: i32, velocity: f32, hold: f64, seconds: f64) -> Vec<f32> {
        let table = Arc::new(Table::read(table).expect("a table"));
        let mut piano = Piano::new(table, RATE);
        piano.play(note, velocity, hold);
        (0..(seconds * RATE) as usize)
            .map(|frame| {
                if frame % BLOCK == 0 {
                    piano.control();
                }
                piano.tick().0
            })
            .collect()
    }

    fn decibels(sound: &[f32]) -> f64 {
        let power = sound.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / sound.len() as f64;
        10.0 * power.max(1e-30).log10()
    }

    #[test]
    fn a_table_is_read_and_a_wrong_line_is_named() {
        let table = Table::read(&small_table()).expect("a table");
        assert_eq!(table.firmer, 1.0);
        assert_eq!(table.blow.len(), 1);
        assert_eq!(table.keys.len(), KEYS);
        let a4 = &table.keys[(69 - LOWEST) as usize];
        assert_eq!(a4.let_go, 80.0);
        assert_eq!(a4.partials[0].hertz, 440.0);
        assert_eq!(a4.partials[0].linger, None);
        assert_eq!(
            a4.partials[1].linger,
            Some(Linger {
                under: 10.0,
                pace: 2.0,
                apart: 0.5,
                turn: 1.0
            })
        );
        // Comments and empty lines are skipped, and still counted.
        for (text, line, about) in [
            ("", "", "empty file"),
            ("format 1\n", "line 1", "measured-piano 1"),
            ("measured-piano 1\n", "", "no key"),
            (
                "measured-piano 1\n\n# said\n440 -20 6 -1 4\n",
                "line 4",
                "belongs to a key",
            ),
            ("measured-piano 1\nkey 20 80\n", "line 2", "21 to 108"),
            (
                "measured-piano 1\nkey 60 80\nkey 60 80\n",
                "line 3",
                "twice",
            ),
            ("measured-piano 1\nkey 60 0\n", "line 2", "above zero"),
            (
                "measured-piano 1\nkey 60 80\n440 -20 6\n",
                "line 3",
                "this line has 3",
            ),
            (
                "measured-piano 1\nkey 60 80\n440 -20 6 -1 4 10 2\n",
                "line 3",
                "this line has 7",
            ),
            (
                "measured-piano 1\nkey 60 80\n440 -20 six -1 4\n",
                "line 3",
                "« six » is not a number",
            ),
            (
                "measured-piano 1\nkey 60 80\n440 -20 6 -1 4 10 2 0.5 2\n",
                "line 3",
                "quarter turn",
            ),
            ("measured-piano 1\nfirmer\n", "line 2", "one number"),
            (
                "measured-piano 1\nblow 630 315 -40 0 6 0 60\n",
                "line 2",
                "higher one",
            ),
        ] {
            let error = Table::read(text).expect_err(about);
            assert!(
                error.contains(line) && error.contains(about),
                "{about}: {error}"
            );
        }
    }

    #[test]
    fn a_note_is_the_tones_its_table_tells_to_the_sample() {
        // No blow: the tones alone, against what the table says of them
        // worked out another way.
        let table =
            "measured-piano 1\nfirmer 1\nkey 69 80\n440 -20 6 -1 4\n880 -30 8 0 20 10 2 0.5 1\n";
        let hold = 0.25;
        for velocity in [30.0f32, 48.0, 72.0, 100.0] {
            let sound = played(table, 69, velocity, hold, 0.5);
            // A blow harder than the firmest measured is that one, louder.
            let reach = f64::from((velocity.min(FIRMEST) - MEDIUM) / STEP);
            let louder = f64::from(LEVEL) * f64::from(velocity / 127.0).powi(2);
            let tone = |level: f64, pace: f64, hertz: f64, quarter: f64, seconds: f64| {
                louder
                    * 10f64.powf(level / 20.0)
                    * (-NEPER * pace * seconds).exp()
                    * (TAU * hertz * seconds - TAU / 4.0 + quarter * TAU / 4.0).cos()
            };
            let share = 10f64.powf(-1.0);
            let held = (hold * RATE) as usize;
            let mut worst = 0.0f64;
            let mut loudest = 0.0f64;
            for (frame, heard) in sound.iter().enumerate() {
                let seconds = frame as f64 / RATE;
                let first = -20.0 + 6.0 * reach - reach * reach;
                let second = -30.0 + 8.0 * reach;
                let mut told = tone(first, 4.0 + reach, 440.0, 0.0, seconds)
                    + (1.0 - share).sqrt() * tone(second, 20.0 + reach, 880.0, 0.0, seconds)
                    + share.sqrt() * tone(second, 2.0 + reach, 880.5, 1.0, seconds);
                // It comes in over two milliseconds, and once let go
                // falls by eighty decibels a second.
                let coming = (TONES_IN * RATE) as usize;
                if frame < coming {
                    told *= 0.5 - 0.5 * (std::f64::consts::PI * frame as f64 / coming as f64).cos();
                }
                if frame >= held {
                    told *= 10f64.powf(-80.0 / 20.0 / RATE * (frame - held + 1) as f64);
                }
                worst = worst.max((f64::from(*heard) - told).abs());
                loudest = loudest.max(told.abs());
            }
            assert!(loudest > 1e-3, "{velocity}: nothing told");
            assert!(
                worst < 1e-4 * loudest,
                "{velocity}: off by {worst} of {loudest}"
            );
        }
    }

    #[test]
    fn the_blow_is_as_loud_as_the_table_says_and_stays_in_its_band() {
        // A key with nothing but its blow.
        let table = "measured-piano 1\nblow 315 630 -40 0 6 0 60\nkey 60 80\n";
        let sound = played(table, 60, 48.0, 2.0, 0.5);
        let (from, to) = ((0.01 * RATE) as usize, (0.21 * RATE) as usize);
        // What a noise at -40 dB that falls by 60 dB a second holds
        // between those two moments.
        let fallen = (from..to)
            .map(|frame| 10f64.powf(-60.0 / 10.0 * frame as f64 / RATE))
            .sum::<f64>()
            / (to - from) as f64;
        let told = 20.0 * (f64::from(LEVEL) * f64::from(48.0f32 / 127.0).powi(2)).log10() - 40.0
            + 10.0 * fallen.log10();
        let heard = decibels(&sound[from..to]);
        assert!((heard - told).abs() < 1.5, "{heard} against {told}");
        // Heard through a filter well above the band, little is left.
        let mut above = STEEP.map(|q| Filter::new(2_500.0, q, RATE as f32));
        let high: Vec<f32> = sound
            .iter()
            .map(|value| {
                above
                    .iter_mut()
                    .fold(*value, |value, filter| filter.tick(value).high)
            })
            .collect();
        assert!(decibels(&high[from..to]) < heard - 30.0);
        // A firmer blow is louder by what the table says a step adds,
        // over what its velocity alone makes it.
        let firm = played(table, 60, 72.0, 2.0, 0.5);
        let more = decibels(&firm[from..to]) - heard;
        let told = 6.0 + 40.0 * f64::from(72.0f32 / 48.0).log10();
        assert!((more - told).abs() < 0.01, "{more} against {told}");
    }

    #[test]
    fn the_piano_is_silent_until_played_and_falls_silent_again() {
        let table = Arc::new(Table::read(&small_table()).expect("a table"));
        let mut piano = Piano::new(table, RATE);
        let next = |piano: &mut Piano, frames: usize| -> Vec<f32> {
            (0..frames)
                .map(|frame| {
                    if frame % BLOCK == 0 {
                        piano.control();
                    }
                    piano.tick().0
                })
                .collect()
        };
        assert!(next(&mut piano, 4_800).iter().all(|value| *value == 0.0));
        piano.play(60, 60.0, 0.5);
        let ringing = next(&mut piano, 24_000);
        assert!(decibels(&ringing) > -60.0);
        // Let go, a note is a hundred decibels down within two seconds,
        // and then it is nothing at all.
        next(&mut piano, 96_000);
        assert!(next(&mut piano, 4_800).iter().all(|value| *value == 0.0));
        // More notes than there are places: the oldest give way, and
        // nothing breaks.
        for note in 0..3 * NOTES as i32 {
            piano.play(30 + note, 60.0, 4.0);
            next(&mut piano, BLOCK);
        }
        assert!(next(&mut piano, 4_800)
            .iter()
            .all(|value| value.is_finite()));
        // A key off the piano is the nearest one on it.
        piano.play(200, 60.0, 0.1);
        piano.play(-5, 60.0, 0.1);
        assert!(next(&mut piano, 4_800)
            .iter()
            .all(|value| value.is_finite()));
    }

    /// A measurement, run by hand: how loud a few notes of the table on
    /// this machine are as they ring on, to set beside what the tool that
    /// wrote the table says of the same notes. Name the table with
    /// `AMBIENT_PIANO`.
    #[test]
    #[ignore]
    fn the_table_on_this_machine_note_by_note() {
        let Ok(path) = std::env::var("AMBIENT_PIANO") else {
            eprintln!("no table named with AMBIENT_PIANO: nothing measured");
            return;
        };
        let text = std::fs::read_to_string(&path).expect("the table named is a file");
        println!("key velocity: level in dB at 0.1 s, 0.5 s, 1 s and 2 s");
        for (key, velocity) in [
            (33, 48.0),
            (45, 48.0),
            (57, 40.0),
            (60, 48.0),
            (64, 48.0),
            (69, 60.0),
            (74, 76.0),
            (76, 48.0),
        ] {
            let sound = played(&text, key, velocity, 3.0, 2.2);
            let levels: Vec<String> = [0.1, 0.5, 1.0, 2.0]
                .iter()
                .map(|at| {
                    let (from, to) = (((at - 0.1) * RATE) as usize, ((at + 0.1) * RATE) as usize);
                    format!("{:6.1}", decibels(&sound[from..to]))
                })
                .collect();
            println!("{key:3} {velocity:3}: {}", levels.join(" "));
        }
    }

    #[test]
    fn a_rate_too_low_for_a_partial_leaves_it_out() {
        // At 8 kHz the highest key's partials cannot be held: the note
        // is its blow and no more, and nothing folds back.
        let table = Arc::new(Table::read(&small_table()).expect("a table"));
        let mut piano = Piano::new(table, 8_000.0);
        piano.play(108, 60.0, 1.0);
        assert_eq!(
            piano
                .notes
                .iter()
                .find(|note| note.live)
                .map(|note| note.tones),
            Some(0)
        );
        piano.play(60, 60.0, 1.0);
        assert!(piano.notes.iter().any(|note| note.live && note.tones == 3));
    }
}
