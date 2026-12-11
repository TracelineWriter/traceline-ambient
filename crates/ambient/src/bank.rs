//! Building a bank of sampled instruments of our own.
//!
//! The engine plays sampled instruments from one SoundFont. The good ones
//! are spread over several files, each far larger than what this music
//! needs: a piano recorded at sixteen strengths weighs over a gigabyte,
//! and this music is played softly. This module reads SoundFonts, keeps
//! the chosen instruments of each, cuts them down, and writes them into
//! one file.
//!
//! A bank says how a recording is played as much as it holds it: how long
//! a note takes to rise, to die away, and where in the recording it
//! starts. A take may say those otherwise, and so make a second
//! instrument of the same recordings, which the file then holds once.
//!
//! A bank may also say how a recording is played by *modulators*: rules
//! that move a setting with the strength of a note or its height. The
//! engine's player reads none of them. A take can have them spelled out,
//! see [`Bank::spell_out`], so that the instrument is played as its bank
//! means it.
//!
//! What goes into that file is written down in a *recipe*, a text file
//! kept with the code: where each source is fetched from, how to know it
//! is the right file, its licence and credits, and which instruments are
//! taken from it and how. The sources themselves are never kept with the
//! code. [`build`] reads the recipe and the sources and returns the bank
//! and the notices that must travel with it.
//!
//! A SoundFont (SF2) is a RIFF file of three parts: some text, the
//! recordings end to end as 16-bit samples, and nine tables saying which
//! recording plays for which note and strength. An instrument of the
//! bank (a *preset*) is a list of zones, each pointing at an instrument
//! of the file, itself a list of zones each pointing at a recording.
//! Taking a preset is following those pointers and renumbering them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_INFO_TEXT_BYTES: usize = 60_000;

/// What a zone points at: in a preset, an instrument; in an instrument, a
/// recording. It is always the last entry of its zone.
const INSTRUMENT: u16 = 41;
const SAMPLE: u16 = 53;
/// The notes and the strengths a zone answers to, lowest in the low byte.
const KEY_RANGE: u16 = 43;
const VELOCITY_RANGE: u16 = 44;
/// The time a note takes to rise to its level, and the time it takes to
/// die away once let go.
const ATTACK: u16 = 34;
const RELEASE: u16 = 38;
/// How far into its recording a note starts, in samples: one entry counts
/// them, the other counts [`COARSE`] of them at a time.
const START: u16 = 0;
const START_COARSE: u16 = 4;
const COARSE: u32 = 32_768;
/// How much a zone turns its recording down, in tenths of a decibel, and
/// how sharp the peak of its filter is.
const ATTENUATION: u16 = 48;
const RESONANCE: u16 = 9;

/// How many strengths, and how many notes, a zone answers to once its
/// modulators are spelled out: what a modulator moves smoothly is then
/// moved by steps, this many strengths or notes at a time. Small enough
/// that a step is not a seam: on the general bank's piano the steps
/// between strengths are under half a decibel.
const SPELLED: u8 = 6;

/// What the engine's player does with the strength of a note, whatever
/// the bank says: it turns the note down as the format's own rule does, a
/// modulator of this amount on [`STRIKE`].
const PLAYER_STRIKE: f32 = 960.0;
/// And what it plays of the attenuation a zone says: four tenths.
const PLAYER_ATTENUATION: f32 = 0.4;
/// The modulator every instrument has unless it says otherwise: a softer
/// note is quieter, along the format's hollow curve. Its controller, what
/// it moves, and no second controller nor transform.
const STRIKE: (u16, u16, u16, u16) = (0x0502, ATTENUATION, 0, 0);

/// Silent samples the format wants after each recording.
const PADDING: usize = 46;

type Name = [u8; 20];

/// One entry of a zone: what it sets, and to what.
type Entry = (u16, u16);

#[derive(Debug, Clone, PartialEq)]
struct Zone {
    entries: Vec<Entry>,
    /// Modulators, kept as they are: ten bytes each.
    modulators: Vec<[u8; 10]>,
}

impl Zone {
    fn get(&self, what: u16) -> Option<u16> {
        self.entries
            .iter()
            .find(|(entry, _)| *entry == what)
            .map(|(_, amount)| *amount)
    }

    /// A range the zone answers to, as its lowest and highest value; a
    /// zone that does not say answers to everything.
    fn range(&self, what: u16) -> (u8, u8) {
        self.get(what).map_or((0, 127), |amount| {
            ((amount & 0xFF) as u8, (amount >> 8) as u8)
        })
    }

    fn set_range(&mut self, what: u16, range: (u8, u8)) {
        let amount = u16::from(range.0) | u16::from(range.1) << 8;
        if let Some(entry) = self.entries.iter_mut().find(|(entry, _)| *entry == what) {
            entry.1 = amount;
        }
    }

    /// Makes the zone say something of its own, whether it did or not.
    /// What a zone points at stays its last entry, as the format wants.
    fn say(&mut self, what: u16, amount: u16) {
        match self.entries.iter_mut().find(|(entry, _)| *entry == what) {
            Some(entry) => entry.1 = amount,
            None => {
                let last = self.entries.len().saturating_sub(1);
                self.entries.insert(last, (what, amount));
            }
        }
    }

    /// Leaves the zone with nothing to say of that, nor any modulator
    /// that would move it.
    fn silence(&mut self, what: u16) {
        self.entries.retain(|(entry, _)| *entry != what);
        self.modulators
            .retain(|modulator| u16_at(modulator, 2) != what);
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Preset {
    name: Name,
    program: u16,
    bank: u16,
    /// Three numbers the format keeps for later use.
    reserved: [u32; 3],
    zones: Vec<Zone>,
}

#[derive(Debug, Clone, PartialEq)]
struct Instrument {
    name: Name,
    zones: Vec<Zone>,
}

/// One recording. Its samples are borrowed from the file it was read
/// from: a bank of a gigabyte is not copied to be cut down.
#[derive(Debug, Clone, PartialEq)]
struct Recording<'a> {
    name: Name,
    /// The samples, 16 bits each, low byte first.
    data: &'a [u8],
    /// Where the loop starts and ends, in samples from the start.
    looped: (u32, u32),
    rate: u32,
    pitch: u8,
    correction: i8,
    /// The other side of a stereo pair, by its place in the bank.
    link: u16,
    kind: u16,
}

/// A SoundFont, read. Borrowed from the bytes of its file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bank<'a> {
    presets: Vec<Preset>,
    instruments: Vec<Instrument>,
    recordings: Vec<Recording<'a>>,
}

/// How an instrument is cut down as it is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cut {
    /// The hardest strength kept, from 1 to 127: recordings made only for
    /// harder ones are left out, and the hardest kept answers for them.
    pub loudest: Option<u8>,
    /// The lowest and highest note kept, as MIDI notes: recordings that
    /// serve only notes outside are left out.
    pub keys: Option<(u8, u8)>,
}

/// How a take has every note of an instrument played, in place of what
/// its bank says. A bank says how a recording is played as much as it
/// holds the recording, and the same strings are slow or quick by a few
/// numbers.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shape {
    /// The time a note takes to rise to its level, in seconds.
    pub attack: Option<f32>,
    /// The time it takes to die away once let go, in seconds.
    pub release: Option<f32>,
    /// Where in its recording a note starts: where the recording has
    /// first risen to this much of the level it holds, from 0 to 1. A
    /// section recorded as it swells into a note speaks at once when its
    /// notes start past the swell.
    pub past: Option<f32>,
}

/// How far a controller of a modulator has turned for a note, from 0 to
/// 1, or from -1 to 1 for one that goes both ways. `None` for a controller
/// that a note does not set, a wheel or a pedal, or a curve not read here.
/// No controller at all counts for one.
fn turned(controller: u16, key: f32, strength: f32) -> Option<f32> {
    if controller == 0 {
        return Some(1.0);
    }
    // The low byte names it; its top bit is set for a wheel or a pedal.
    let value = match controller & 0xFF {
        2 => strength,
        3 => key,
        _ => return None,
    };
    let falling = controller & 0x100 != 0;
    let along = match controller >> 10 {
        // A straight line.
        0 => {
            let along = value / 128.0;
            if falling {
                1.0 - along
            } else {
                along
            }
        }
        // The hollow curve: as decibels go, over a range of 96.
        1 => {
            let left = if falling { value } else { 127.0 - value };
            if left <= 0.0 {
                1.0
            } else {
                (-20.0 / 96.0 * (left * left / (127.0 * 127.0)).log10()).min(1.0)
            }
        }
        _ => return None,
    };
    Some(if controller & 0x200 != 0 {
        2.0 * along - 1.0
    } else {
        along
    })
}

/// What tells one modulator from another: its two controllers, what it
/// moves and its transform. Two of a kind do not add up: the one said
/// nearer the note stands for the other.
fn kind(modulator: &[u8; 10]) -> (u16, u16, u16, u16) {
    (
        u16_at(modulator, 0),
        u16_at(modulator, 2),
        u16_at(modulator, 6),
        u16_at(modulator, 8),
    )
}

/// What a modulator moves for a note and by how much, if it is one that a
/// note alone sets: led by the strength of the note or by its height, and
/// moving a plain setting. `None` for any other, which is left as it is.
fn moved(modulator: &[u8; 10], key: f32, strength: f32) -> Option<(u16, f32)> {
    let (first, what, second, transform) = kind(modulator);
    let plain = what < 0x8000 && ![KEY_RANGE, VELOCITY_RANGE, INSTRUMENT, SAMPLE].contains(&what);
    if first == 0 || transform != 0 || !plain {
        return None;
    }
    let amount = f32::from(u16_at(modulator, 4) as i16);
    Some((
        what,
        amount * turned(first, key, strength)? * turned(second, key, strength)?,
    ))
}

/// A range cut into stretches of [`SPELLED`].
fn stretches(range: (u8, u8)) -> impl Iterator<Item = (u8, u8)> {
    (range.0..=range.1)
        .step_by(usize::from(SPELLED))
        .map(move |from| (from, from.saturating_add(SPELLED - 1).min(range.1)))
}

/// A time in seconds as the format writes one: in « timecents », 1200 to
/// the doubling, 0 for a second.
fn timecents(seconds: f32) -> i16 {
    (1200.0 * seconds.log2()).round() as i16
}

/// How far into a recording its sound has first risen to `level` of what
/// it is once held, in samples. What it is once held is its loop: a
/// recording without one is a note struck or plucked, which is at its
/// loudest as it starts, and nothing of it is passed over. Nor is
/// anything past where the loop starts.
fn risen(recording: &Recording, level: f32) -> u32 {
    let samples = recording.data.len() / 2;
    let (from, to) = (recording.looped.0 as usize, recording.looped.1 as usize);
    // A fiftieth of a second: long enough to hold a period of a low note.
    let window = (recording.rate / 50) as usize;
    if window == 0 || to > samples || from + window > to {
        return 0;
    }
    let power = |from: usize, to: usize| {
        let sum: f64 = recording.data[2 * from..2 * to]
            .chunks_exact(2)
            .map(|bytes| f64::from(i16::from_le_bytes([bytes[0], bytes[1]])).powi(2))
            .sum();
        sum / (to - from) as f64
    };
    let wanted = f64::from(level).powi(2) * power(from, to);
    (0..from)
        .step_by((window / 4).max(1))
        .find(|start| power(*start, start + window) >= wanted)
        .unwrap_or(from) as u32
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn name_at(bytes: &[u8], at: usize) -> Name {
    let mut name = [0; 20];
    name.copy_from_slice(&bytes[at..at + 20]);
    name
}

fn text(name: &Name) -> String {
    let end = name.iter().position(|byte| *byte == 0).unwrap_or(20);
    String::from_utf8_lossy(&name[..end]).trim().to_string()
}

/// A chunk of a RIFF file: its four-letter name, and what it holds.
type Chunk<'a> = (&'a [u8], &'a [u8]);

/// The chunks of a RIFF list.
fn chunks(bytes: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let size = u32_at(bytes, at + 4) as usize;
        let end = at + 8 + size;
        if end > bytes.len() {
            return Err("the file is cut short".into());
        }
        found.push((&bytes[at..at + 4], &bytes[at + 8..end]));
        // Chunks start on even bytes.
        at = end + (size & 1);
    }
    Ok(found)
}

/// The records of a table, all of one size.
fn records<'a>(table: &'a [u8], size: usize, what: &str) -> Result<Vec<&'a [u8]>, String> {
    if table.is_empty() || !table.len().is_multiple_of(size) {
        return Err(format!("its table of {what} is not whole"));
    }
    Ok(table.chunks_exact(size).collect())
}

/// The zones of presets or of instruments: each owner says where its
/// zones start in the table of zones, and each zone where its entries
/// and its modulators start in theirs. The last record of every table
/// only marks the end.
fn zones(
    owners: &[usize],
    bags: &[&[u8]],
    entries: &[&[u8]],
    modulators: &[&[u8]],
) -> Result<Vec<Vec<Zone>>, String> {
    let broken = || "its tables do not agree with one another".to_string();
    let mut all = Vec::new();
    for pair in owners.windows(2) {
        let (first, last) = (pair[0], pair[1]);
        if first > last || last >= bags.len() {
            return Err(broken());
        }
        let mut owned = Vec::new();
        for bag in first..last {
            let entry = (
                u16_at(bags[bag], 0) as usize,
                u16_at(bags[bag + 1], 0) as usize,
            );
            let modulator = (
                u16_at(bags[bag], 2) as usize,
                u16_at(bags[bag + 1], 2) as usize,
            );
            if entry.0 > entry.1
                || entry.1 > entries.len()
                || modulator.0 > modulator.1
                || modulator.1 > modulators.len()
            {
                return Err(broken());
            }
            owned.push(Zone {
                entries: entries[entry.0..entry.1.min(entries.len())]
                    .iter()
                    .map(|record| (u16_at(record, 0), u16_at(record, 2)))
                    .collect(),
                modulators: modulators[modulator.0..modulator.1.min(modulators.len())]
                    .iter()
                    .map(|record| {
                        let mut bytes = [0; 10];
                        bytes.copy_from_slice(record);
                        bytes
                    })
                    .collect(),
            });
        }
        all.push(owned);
    }
    Ok(all)
}

impl<'a> Bank<'a> {
    /// Reads a SoundFont from the bytes of its file. Fails with a reason
    /// if the bytes are not an SF2 file whose tables hold together.
    pub fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let not = |why: &str| format!("not a SoundFont this tool reads: {why}");
        if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"sfbk" {
            return Err(not("it does not start as one"));
        }
        let mut samples: &[u8] = &[];
        let mut tables: BTreeMap<[u8; 4], &[u8]> = BTreeMap::new();
        for (name, list) in chunks(&bytes[12..]).map_err(|why| not(&why))? {
            if name != b"LIST" || list.len() < 4 {
                continue;
            }
            for (name, chunk) in chunks(&list[4..]).map_err(|why| not(&why))? {
                match (&list[..4], name) {
                    (b"sdta", b"smpl") => samples = chunk,
                    (b"pdta", name) => {
                        tables.insert([name[0], name[1], name[2], name[3]], chunk);
                    }
                    _ => {}
                }
            }
        }
        let table = |name: &[u8; 4], size: usize, what: &str| {
            let chunk = tables
                .get(name)
                .ok_or_else(|| not(&format!("it has no table of {what}")))?;
            records(chunk, size, what).map_err(|why| not(&why))
        };
        let phdr = table(b"phdr", 38, "presets")?;
        let pbag = table(b"pbag", 4, "preset zones")?;
        let pmod = table(b"pmod", 10, "preset modulators")?;
        let pgen = table(b"pgen", 4, "preset entries")?;
        let inst = table(b"inst", 22, "instruments")?;
        let ibag = table(b"ibag", 4, "instrument zones")?;
        let imod = table(b"imod", 10, "instrument modulators")?;
        let igen = table(b"igen", 4, "instrument entries")?;
        let shdr = table(b"shdr", 46, "recordings")?;

        // The last record of each table only marks its end.
        let ends = |records: &[&'a [u8]]| records[..records.len() - 1].to_vec();
        let preset_starts: Vec<usize> = phdr.iter().map(|r| u16_at(r, 24) as usize).collect();
        let instrument_starts: Vec<usize> = inst.iter().map(|r| u16_at(r, 20) as usize).collect();
        let preset_zones =
            zones(&preset_starts, &pbag, &ends(&pgen), &ends(&pmod)).map_err(|why| not(&why))?;
        let instrument_zones = zones(&instrument_starts, &ibag, &ends(&igen), &ends(&imod))
            .map_err(|why| not(&why))?;

        let presets = phdr[..phdr.len() - 1]
            .iter()
            .zip(preset_zones)
            .map(|(record, zones)| Preset {
                name: name_at(record, 0),
                program: u16_at(record, 20),
                bank: u16_at(record, 22),
                reserved: [u32_at(record, 26), u32_at(record, 30), u32_at(record, 34)],
                zones,
            })
            .collect();
        let instruments = inst[..inst.len() - 1]
            .iter()
            .zip(instrument_zones)
            .map(|(record, zones)| Instrument {
                name: name_at(record, 0),
                zones,
            })
            .collect();
        let mut recordings = Vec::new();
        for record in &shdr[..shdr.len() - 1] {
            let (start, end) = (u32_at(record, 20) as usize, u32_at(record, 24) as usize);
            let kind = u16_at(record, 44);
            // A recording kept in a sound card's memory has no samples
            // here: it is read as an empty one.
            let data = if kind & 0x8000 != 0 {
                &[][..]
            } else {
                if start > end || 2 * end > samples.len() {
                    return Err(not("a recording lies outside the file"));
                }
                &samples[2 * start..2 * end]
            };
            recordings.push(Recording {
                name: name_at(record, 0),
                data,
                looped: (
                    u32_at(record, 28).saturating_sub(start as u32),
                    u32_at(record, 32).saturating_sub(start as u32),
                ),
                rate: u32_at(record, 36),
                pitch: record[40],
                correction: record[41] as i8,
                link: u16_at(record, 42),
                kind,
            });
        }
        Ok(Self {
            presets,
            instruments,
            recordings,
        })
    }

    /// The instruments of the bank: for each, its General MIDI program,
    /// its bank number and its name.
    pub fn programs(&self) -> Vec<(u16, u16, String)> {
        self.presets
            .iter()
            .map(|preset| (preset.program, preset.bank, text(&preset.name)))
            .collect()
    }

    /// How many bytes of recordings the bank holds.
    pub fn weight(&self) -> usize {
        self.recordings.iter().map(|r| r.data.len()).sum()
    }

    /// A bank of one instrument: the one this bank has under the number
    /// `program`, with everything it needs and nothing else, cut down as
    /// asked and numbered `as_program`. `None` if the bank has no such
    /// instrument. A number says the bank of the SoundFont as well as
    /// the program: see the `soundfont` module.
    pub fn take(&self, program: u16, as_program: u16, cut: Cut) -> Option<Bank<'a>> {
        let place = crate::soundfont::place(program);
        let mut preset = self
            .presets
            .iter()
            .find(|preset| (preset.bank, preset.program) == place)?
            .clone();
        (preset.bank, preset.program) = crate::soundfont::place(as_program);

        // The instruments the preset points at, renumbered as met.
        let mut instruments: Vec<Instrument> = Vec::new();
        let mut seen: BTreeMap<u16, u16> = BTreeMap::new();
        for zone in &mut preset.zones {
            for entry in &mut zone.entries {
                if entry.0 != INSTRUMENT {
                    continue;
                }
                let place = match seen.get(&entry.1) {
                    Some(place) => *place,
                    None => {
                        let mut instrument = self.instruments.get(entry.1 as usize)?.clone();
                        trim(&mut instrument, cut);
                        instruments.push(instrument);
                        let place = (instruments.len() - 1) as u16;
                        seen.insert(entry.1, place);
                        place
                    }
                };
                entry.1 = place;
            }
        }

        // The recordings those instruments point at, and the other side
        // of each stereo pair.
        let mut wanted: Vec<u16> = instruments
            .iter()
            .flat_map(|instrument| &instrument.zones)
            .filter_map(|zone| zone.get(SAMPLE))
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        let mut at = 0;
        while at < wanted.len() {
            let recording = self.recordings.get(wanted[at] as usize)?;
            // 1 is a recording alone; the others are one side of a pair.
            let paired = recording.kind & 0x7FFF != 1;
            if paired && (recording.link as usize) < self.recordings.len() {
                if let Err(place) = wanted.binary_search(&recording.link) {
                    wanted.insert(place, recording.link);
                    // Start again: the places have moved.
                    at = 0;
                    continue;
                }
            }
            at += 1;
        }
        let place_of = |old: u16| wanted.binary_search(&old).ok().map(|place| place as u16);
        let mut recordings = Vec::new();
        for old in &wanted {
            let mut recording = self.recordings[*old as usize].clone();
            recording.link = place_of(recording.link).unwrap_or(0);
            recordings.push(recording);
        }
        for instrument in &mut instruments {
            for zone in &mut instrument.zones {
                for entry in &mut zone.entries {
                    if entry.0 == SAMPLE {
                        entry.1 = place_of(entry.1)?;
                    }
                }
            }
        }
        Some(Bank {
            presets: vec![preset],
            instruments,
            recordings,
        })
    }

    /// Has every note of the bank's instruments played as asked, in place
    /// of what the bank says. It is meant for a bank of one instrument,
    /// as [`Bank::take`] returns.
    ///
    /// A time is said twice in a SoundFont: by the instrument, and by the
    /// preset, which adds to it. The preset is left with nothing to say,
    /// and each zone that plays a recording says the time itself, over
    /// whatever the instrument says for all of them. A modulator that
    /// would move the time, by the strength of a note for one, goes too:
    /// the time asked for is the time at every strength.
    pub fn shape(&mut self, shape: Shape) {
        for (what, time) in [(ATTACK, shape.attack), (RELEASE, shape.release)] {
            let Some(time) = time else {
                continue;
            };
            for zone in self.presets.iter_mut().flat_map(|preset| &mut preset.zones) {
                zone.silence(what);
            }
            let instruments = self.instruments.iter_mut();
            for zone in instruments.flat_map(|instrument| &mut instrument.zones) {
                zone.modulators
                    .retain(|modulator| u16_at(modulator, 2) != what);
                if zone.get(SAMPLE).is_some() {
                    zone.say(what, timecents(time) as u16);
                }
            }
        }
        let Some(level) = shape.past else {
            return;
        };
        // Each recording has its own way of rising: where a note starts
        // is said zone by zone, by the recording the zone plays.
        let recordings = &self.recordings;
        let instruments = self.instruments.iter_mut();
        for zone in instruments.flat_map(|instrument| &mut instrument.zones) {
            let recording = zone
                .get(SAMPLE)
                .and_then(|place| recordings.get(place as usize));
            if let Some(recording) = recording {
                let start = risen(recording, level);
                zone.say(START, (start % COARSE) as u16);
                zone.say(START_COARSE, (start / COARSE) as u16);
            }
        }
    }

    /// Spells out, zone by zone, what the bank's modulators say of a note
    /// by its strength and its height, and takes those modulators away.
    /// It is meant for a bank of one instrument, as [`Bank::take`]
    /// returns.
    ///
    /// The engine's player reads the settings of a zone and none of its
    /// modulators. A bank that opens its filter with the strength of a
    /// note is then played with the filter shut, and layers that its
    /// modulators join are a step apart. Each zone of the preset is cut
    /// into zones of a few strengths and a few notes, and each of those
    /// says what the modulators would have made of a note in its middle.
    /// The recordings weigh nothing more.
    ///
    /// Two things are the player's own and are allowed for: it turns a
    /// soft note down by the format's usual rule whatever the bank says
    /// in its place, and it plays four tenths of the attenuation a zone
    /// says. Read are the modulators of the preset's zones and those an
    /// instrument says for all its zones; one led by a wheel or a pedal
    /// stays, as does one said by a single zone of an instrument.
    pub fn spell_out(&mut self) {
        let read = |modulator: &[u8; 10]| moved(modulator, 0.0, 0.0).is_some();
        // What each instrument says for all its zones.
        let mut instruments: Vec<Vec<[u8; 10]>> = Vec::new();
        for instrument in &mut self.instruments {
            let own = instrument
                .zones
                .first_mut()
                .filter(|zone| zone.get(SAMPLE).is_none());
            instruments.push(own.map_or_else(Vec::new, |zone| {
                let said = zone.modulators.iter().copied().filter(read).collect();
                zone.modulators.retain(|modulator| !read(modulator));
                said
            }));
        }
        for preset in &mut self.presets {
            let shared = preset
                .zones
                .first()
                .filter(|zone| zone.get(INSTRUMENT).is_none())
                .cloned();
            let mut zones = Vec::new();
            for zone in &preset.zones {
                let mut kept = zone.modulators.clone();
                kept.retain(|modulator| !read(modulator));
                let Some(instrument) = zone.get(INSTRUMENT) else {
                    zones.push(Zone {
                        entries: zone.entries.clone(),
                        modulators: kept,
                    });
                    continue;
                };
                // The preset's modulators, the zone's own standing for
                // those of a kind said for all of them; then the
                // instrument's, which add to them.
                let mut moving: Vec<[u8; 10]> = shared
                    .iter()
                    .flat_map(|shared| &shared.modulators)
                    .copied()
                    .filter(read)
                    .collect();
                for modulator in zone.modulators.iter().filter(|modulator| read(modulator)) {
                    match moving
                        .iter_mut()
                        .find(|other| kind(other) == kind(modulator))
                    {
                        Some(other) => *other = *modulator,
                        None => moving.push(*modulator),
                    }
                }
                let said = instruments.get(instrument as usize);
                let said = said.map_or(&[][..], Vec::as_slice);
                // An instrument that says its own rule for the strength
                // of a note has it in place of the usual one.
                let usual = !said.iter().any(|modulator| kind(modulator) == STRIKE);
                moving.extend_from_slice(said);
                let own = |what: u16| {
                    let shared = shared.as_ref().and_then(|shared| shared.get(what));
                    zone.get(what).or(shared).map_or(0, |amount| amount as i16)
                };
                for strengths in stretches(zone.range(VELOCITY_RANGE)) {
                    for keys in stretches(zone.range(KEY_RANGE)) {
                        let key = (f32::from(keys.0) + f32::from(keys.1)) / 2.0;
                        let strength = (f32::from(strengths.0) + f32::from(strengths.1)) / 2.0;
                        let mut added: BTreeMap<u16, f32> = BTreeMap::new();
                        for modulator in &moving {
                            if let Some((what, by)) = moved(modulator, key, strength) {
                                *added.entry(what).or_default() += by;
                            }
                        }
                        // The player's rule for the strength of a note is
                        // the usual one: where the instrument has its own,
                        // the usual one is taken back out.
                        let quieter = added.entry(ATTENUATION).or_default();
                        if !usual {
                            let rule = turned(STRIKE.0, key, strength).unwrap_or(0.0);
                            *quieter -= PLAYER_STRIKE * rule;
                        }
                        *quieter /= PLAYER_ATTENUATION;
                        let range = |(from, to): (u8, u8)| u16::from(from) | u16::from(to) << 8;
                        let mut entries =
                            vec![(KEY_RANGE, range(keys)), (VELOCITY_RANGE, range(strengths))];
                        entries.extend(zone.entries.iter().filter(|(what, _)| {
                            ![KEY_RANGE, VELOCITY_RANGE, INSTRUMENT].contains(what)
                                && !added.contains_key(what)
                        }));
                        for (what, by) in added {
                            // Nothing moved, and nothing of its own to
                            // say: what is said for all zones stands.
                            if by.round() == 0.0 && zone.get(what).is_none() {
                                continue;
                            }
                            let mut amount = f32::from(own(what)) + by;
                            if what == RESONANCE {
                                amount = amount.max(0.0);
                            }
                            let amount = amount.round().clamp(-32_768.0, 32_767.0) as i16;
                            entries.push((what, amount as u16));
                        }
                        entries.push((INSTRUMENT, instrument));
                        zones.push(Zone {
                            entries,
                            modulators: kept.clone(),
                        });
                    }
                }
            }
            preset.zones = zones;
        }
    }

    /// Names the bank's instruments, as a bank of one is named once it is
    /// no longer the instrument its source called so. A name of the
    /// format is twenty letters at most.
    pub fn name(&mut self, name: &str) {
        let mut letters = [0; 20];
        for (letter, byte) in letters.iter_mut().zip(name.bytes().filter(u8::is_ascii)) {
            *letter = byte;
        }
        for preset in &mut self.presets {
            preset.name = letters;
        }
    }

    /// Adds another bank's instruments to this one. A recording this one
    /// already holds is not held twice: two instruments made of the same
    /// recordings weigh what one does. Fails if the two have an
    /// instrument under the same number, or if together they outgrow
    /// what the format can number.
    pub fn add(&mut self, other: Bank<'a>) -> Result<(), String> {
        for preset in &other.presets {
            if self
                .presets
                .iter()
                .any(|mine| (mine.bank, mine.program) == (preset.bank, preset.program))
            {
                return Err(format!(
                    "two instruments are taken as {}: number one of them otherwise with « as »",
                    crate::soundfont::program_name(crate::soundfont::number(
                        preset.bank,
                        preset.program
                    ))
                ));
            }
        }
        // Where each of the other's recordings goes: the place of the
        // same one if it is here already, a new place otherwise. The same
        // one is the same samples of the same file, said the same way.
        let mut places = Vec::with_capacity(other.recordings.len());
        let mut new = 0;
        for recording in &other.recordings {
            let held = self.recordings.iter().position(|mine| {
                std::ptr::eq(mine.data, recording.data)
                    && (mine.name, mine.looped, mine.rate)
                        == (recording.name, recording.looped, recording.rate)
                    && (mine.pitch, mine.correction, mine.kind)
                        == (recording.pitch, recording.correction, recording.kind)
            });
            places.push(held.unwrap_or_else(|| {
                new += 1;
                self.recordings.len() + new - 1
            }));
        }
        let instruments = self.instruments.len();
        if instruments + other.instruments.len() > 60_000 || self.recordings.len() + new > 60_000 {
            return Err("the bank outgrows what a SoundFont can number".into());
        }
        for mut preset in other.presets {
            for zone in &mut preset.zones {
                for entry in &mut zone.entries {
                    if entry.0 == INSTRUMENT {
                        entry.1 += instruments as u16;
                    }
                }
            }
            self.presets.push(preset);
        }
        for mut instrument in other.instruments {
            for zone in &mut instrument.zones {
                for entry in &mut zone.entries {
                    if entry.0 == SAMPLE {
                        // A zone pointing at no recording of its bank is
                        // left pointing at none.
                        entry.1 = places
                            .get(entry.1 as usize)
                            .map_or(u16::MAX, |place| *place as u16);
                    }
                }
            }
            self.instruments.push(instrument);
        }
        for (mut recording, place) in other.recordings.into_iter().zip(&places) {
            if *place >= self.recordings.len() {
                // The other side of a pair came with it, and is placed
                // as it is.
                recording.link = places
                    .get(recording.link as usize)
                    .map_or(0, |place| *place as u16);
                self.recordings.push(recording);
            }
        }
        Ok(())
    }

    /// Writes the bank as the bytes of an SF2 file. `title` and `comment`
    /// go into the file's own text. Fails if the bank outgrows what the
    /// format can number.
    pub fn write(&self, title: &str, comment: &str) -> Result<Vec<u8>, String> {
        let too_big = || "the bank outgrows what a SoundFont can number".to_string();

        // The recordings end to end, each followed by a little silence.
        let mut samples: Vec<u8> = Vec::with_capacity(self.weight() + 4096);
        let mut shdr = Vec::new();
        for recording in &self.recordings {
            let start = (samples.len() / 2) as u32;
            samples.extend_from_slice(recording.data);
            let end = (samples.len() / 2) as u32;
            samples.resize(samples.len() + 2 * PADDING, 0);
            shdr.extend_from_slice(&recording.name);
            for value in [
                start,
                end,
                start + recording.looped.0,
                start + recording.looped.1,
                recording.rate,
            ] {
                shdr.extend_from_slice(&value.to_le_bytes());
            }
            shdr.push(recording.pitch);
            shdr.push(recording.correction as u8);
            shdr.extend_from_slice(&recording.link.to_le_bytes());
            shdr.extend_from_slice(&recording.kind.to_le_bytes());
        }
        if samples.len() / 2 > u32::MAX as usize / 2 {
            return Err(too_big());
        }
        let mut last = [0u8; 46];
        last[..3].copy_from_slice(b"EOS");
        shdr.extend_from_slice(&last);

        // The zones of the presets, then of the instruments.
        let tables = |owners: &[&[Zone]]| -> Result<[Vec<u8>; 3], String> {
            let (mut bags, mut entries, mut modulators) = (Vec::new(), Vec::new(), Vec::new());
            let (mut entry_count, mut modulator_count) = (0usize, 0usize);
            for zone in owners.iter().flat_map(|zones| zones.iter()) {
                bags.extend_from_slice(
                    &u16::try_from(entry_count)
                        .map_err(|_| too_big())?
                        .to_le_bytes(),
                );
                bags.extend_from_slice(
                    &u16::try_from(modulator_count)
                        .map_err(|_| too_big())?
                        .to_le_bytes(),
                );
                for (what, amount) in &zone.entries {
                    entries.extend_from_slice(&what.to_le_bytes());
                    entries.extend_from_slice(&amount.to_le_bytes());
                }
                for modulator in &zone.modulators {
                    modulators.extend_from_slice(modulator);
                }
                entry_count += zone.entries.len();
                modulator_count += zone.modulators.len();
            }
            bags.extend_from_slice(
                &u16::try_from(entry_count)
                    .map_err(|_| too_big())?
                    .to_le_bytes(),
            );
            bags.extend_from_slice(
                &u16::try_from(modulator_count)
                    .map_err(|_| too_big())?
                    .to_le_bytes(),
            );
            entries.extend_from_slice(&[0; 4]);
            modulators.extend_from_slice(&[0; 10]);
            Ok([bags, entries, modulators])
        };
        let preset_zones: Vec<&[Zone]> = self.presets.iter().map(|p| p.zones.as_slice()).collect();
        let instrument_zones: Vec<&[Zone]> = self
            .instruments
            .iter()
            .map(|i| i.zones.as_slice())
            .collect();
        let [pbag, pgen, pmod] = tables(&preset_zones)?;
        let [ibag, igen, imod] = tables(&instrument_zones)?;

        let mut phdr = Vec::new();
        let mut zone = 0usize;
        for preset in &self.presets {
            phdr.extend_from_slice(&preset.name);
            phdr.extend_from_slice(&preset.program.to_le_bytes());
            phdr.extend_from_slice(&preset.bank.to_le_bytes());
            phdr.extend_from_slice(&u16::try_from(zone).map_err(|_| too_big())?.to_le_bytes());
            for value in preset.reserved {
                phdr.extend_from_slice(&value.to_le_bytes());
            }
            zone += preset.zones.len();
        }
        let mut last = [0u8; 38];
        last[..3].copy_from_slice(b"EOP");
        last[24..26].copy_from_slice(&u16::try_from(zone).map_err(|_| too_big())?.to_le_bytes());
        phdr.extend_from_slice(&last);

        let mut inst = Vec::new();
        let mut zone = 0usize;
        for instrument in &self.instruments {
            inst.extend_from_slice(&instrument.name);
            inst.extend_from_slice(&u16::try_from(zone).map_err(|_| too_big())?.to_le_bytes());
            zone += instrument.zones.len();
        }
        let mut last = [0u8; 22];
        last[..3].copy_from_slice(b"EOI");
        last[20..22].copy_from_slice(&u16::try_from(zone).map_err(|_| too_big())?.to_le_bytes());
        inst.extend_from_slice(&last);

        // A piece of text of the file: ended by a zero, of even length.
        let words = |text: &str| {
            let mut bytes: Vec<u8> = text
                .bytes()
                .filter(|byte| byte.is_ascii())
                .take(MAX_INFO_TEXT_BYTES)
                .collect();
            bytes.push(0);
            if bytes.len() % 2 == 1 {
                bytes.push(0);
            }
            bytes
        };
        let chunk = |name: &[u8; 4], body: &[u8]| {
            let mut bytes = Vec::with_capacity(body.len() + 9);
            bytes.extend_from_slice(name);
            bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
            bytes.extend_from_slice(body);
            if body.len() % 2 == 1 {
                bytes.push(0);
            }
            bytes
        };
        let list = |name: &[u8; 4], chunks: &[Vec<u8>]| {
            let mut body = name.to_vec();
            for chunk in chunks {
                body.extend_from_slice(chunk);
            }
            chunk(b"LIST", &body)
        };
        let info = list(
            b"INFO",
            &[
                // Version 2.01 of the format.
                chunk(b"ifil", &[2, 0, 1, 0]),
                chunk(b"isng", &words("EMU8000")),
                chunk(b"INAM", &words(title)),
                chunk(b"ICMT", &words(comment)),
            ],
        );
        let sdta = list(b"sdta", &[chunk(b"smpl", &samples)]);
        drop(samples);
        let pdta = list(
            b"pdta",
            &[
                chunk(b"phdr", &phdr),
                chunk(b"pbag", &pbag),
                chunk(b"pmod", &pmod),
                chunk(b"pgen", &pgen),
                chunk(b"inst", &inst),
                chunk(b"ibag", &ibag),
                chunk(b"imod", &imod),
                chunk(b"igen", &igen),
                chunk(b"shdr", &shdr),
            ],
        );
        let size = 4 + info.len() + sdta.len() + pdta.len();
        let size = u32::try_from(size)
            .map_err(|_| "the bank is over 4 GB, more than a SoundFont can be".to_string())?;
        let mut file = Vec::with_capacity(size as usize + 8);
        file.extend_from_slice(b"RIFF");
        file.extend_from_slice(&size.to_le_bytes());
        file.extend_from_slice(b"sfbk");
        file.extend_from_slice(&info);
        file.extend_from_slice(&sdta);
        file.extend_from_slice(&pdta);
        Ok(file)
    }
}

/// Cuts an instrument down: leaves out the zones that serve only what is
/// not kept. The zone that says nothing of a recording is the
/// instrument's own settings, and always stays.
fn trim(instrument: &mut Instrument, cut: Cut) {
    if let Some((low, high)) = cut.keys {
        instrument.zones.retain(|zone| {
            let (from, to) = zone.range(KEY_RANGE);
            zone.get(SAMPLE).is_none() || (from <= high && to >= low)
        });
    }
    let Some(loudest) = cut.loudest else {
        return;
    };
    instrument
        .zones
        .retain(|zone| zone.get(SAMPLE).is_none() || zone.range(VELOCITY_RANGE).0 <= loudest);
    // The hardest strength kept now answers for all the harder ones, or
    // a hard note would find no recording and be silent. This is done
    // note by note: recordings are not made at the same strengths all
    // along the keyboard.
    let top_for = |zones: &[Zone], key: (u8, u8)| {
        zones
            .iter()
            .filter(|zone| zone.get(SAMPLE).is_some() && zone.range(KEY_RANGE) == key)
            .map(|zone| zone.range(VELOCITY_RANGE).1)
            .max()
            .unwrap_or(127)
    };
    let tops: Vec<u8> = instrument
        .zones
        .iter()
        .map(|zone| top_for(&instrument.zones, zone.range(KEY_RANGE)))
        .collect();
    for (zone, top) in instrument.zones.iter_mut().zip(tops) {
        let (from, to) = zone.range(VELOCITY_RANGE);
        if zone.get(SAMPLE).is_some() && to == top && top < 127 {
            zone.set_range(VELOCITY_RANGE, (from, 127));
        }
    }
}

/// One instrument a recipe takes from a source.
#[derive(Debug, Clone, PartialEq)]
pub struct Take {
    pub program: u16,
    pub as_program: u16,
    pub cut: Cut,
    pub shape: Shape,
    /// Whether its modulators are spelled out: see [`Bank::spell_out`].
    pub spelled: bool,
    /// The line of the recipe that asks for it.
    pub line: usize,
}

/// One source of a recipe: a SoundFont fetched from somewhere.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Source {
    pub name: String,
    /// The file, as a path under the folder the sources are kept in.
    pub file: String,
    /// Where it is fetched from. An archive is unpacked by the script
    /// that fetches it.
    pub url: String,
    /// Its size in bytes and its SHA-256, by which the right file is
    /// known from another.
    pub size: u64,
    pub sha256: String,
    pub licence: String,
    /// A complete notice to carry in both the bank and its companion file.
    pub notice_file: Option<PathBuf>,
    pub credits: Vec<String>,
    pub takes: Vec<Take>,
}

/// What goes into a bank: its name, and its sources.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recipe {
    pub name: String,
    pub sources: Vec<Source>,
}

impl Recipe {
    /// Reads a recipe and resolves notice paths beside the recipe file.
    pub fn read(path: &Path) -> Result<Self, String> {
        let at_path = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let text = std::fs::read_to_string(path).map_err(|error| at_path(&error))?;
        let mut recipe = Self::parse(&text).map_err(|error| at_path(&error))?;
        let directory = path.parent().unwrap_or_else(|| Path::new("."));
        for source in &mut recipe.sources {
            if let Some(notice) = &mut source.notice_file {
                *notice = directory.join(notice.as_path());
            }
        }
        Ok(recipe)
    }

    /// Reads recipe text and reports the line at fault. For recipes with
    /// paths relative to a recipe file, use [`Self::read`] instead.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut recipe = Recipe::default();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let fail = |message: String| format!("line {line}: {message}");
            let content = raw.split(" #").next().unwrap_or("").trim();
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            if let Some(name) = content.strip_prefix('[') {
                let name = name
                    .strip_suffix(']')
                    .and_then(|name| name.strip_prefix("source "))
                    .ok_or_else(|| fail("a source starts as [source NAME]".into()))?
                    .trim();
                if recipe.sources.iter().any(|source| source.name == name) {
                    return Err(fail(format!("there are two sources called « {name} »")));
                }
                recipe.sources.push(Source {
                    name: name.to_string(),
                    ..Source::default()
                });
                continue;
            }
            let (key, value) = content
                .split_once(char::is_whitespace)
                .map(|(key, value)| (key, value.trim()))
                .unwrap_or((content, ""));
            let Some(source) = recipe.sources.last_mut() else {
                match key {
                    "name" => recipe.name = value.to_string(),
                    _ => return Err(fail(format!("« {key} » means nothing before the first source: expected name, or [source NAME]"))),
                }
                continue;
            };
            match key {
                "file" => source.file = value.to_string(),
                "url" => source.url = value.to_string(),
                "size" => {
                    source.size = value
                        .parse()
                        .map_err(|_| fail(format!("« {value} » is not a size in bytes")))?;
                }
                "sha256" => {
                    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                        return Err(fail("a sha256 is 64 hexadecimal digits".into()));
                    }
                    source.sha256 = value.to_ascii_lowercase();
                }
                "licence" => source.licence = value.to_string(),
                "notice" if !value.is_empty() => source.notice_file = Some(value.into()),
                "notice" => return Err(fail("notice needs a path to the full licence and credits".into())),
                "credit" => source.credits.push(value.to_string()),
                "take" => source.takes.push(take(value, line).map_err(fail)?),
                _ => return Err(fail(format!("« {key} » means nothing in a source: expected file, url, size, sha256, licence, notice, credit or take"))),
            }
        }
        if recipe.name.is_empty() {
            return Err(
                "the recipe does not name its bank: add a line such as « name Our bank »".into(),
            );
        }
        for source in &recipe.sources {
            let missing = |what: &str| format!("source « {} » does not say {what}", source.name);
            if source.file.is_empty() {
                return Err(missing("its file"));
            }
            if source.url.is_empty() {
                return Err(missing("where it is fetched from (url)"));
            }
            if source.size == 0 || source.sha256.is_empty() {
                return Err(missing(
                    "its size and its sha256, by which the right file is known",
                ));
            }
            if source.licence.is_empty() || source.credits.is_empty() {
                return Err(missing("its licence and at least one credit"));
            }
            if source.takes.is_empty() {
                return Err(missing("what is taken from it"));
            }
        }
        if recipe.sources.is_empty() {
            return Err("the recipe has no source".into());
        }
        Ok(recipe)
    }
}

/// A MIDI note written as in a piece: a letter, a sharp or a flat, an
/// octave. Middle C is `c4`, note 60.
fn key(name: &str) -> Option<u8> {
    let name = name.to_ascii_lowercase();
    let mut letters = name.chars();
    let mut note: i32 = match letters.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = letters.as_str();
    let octave = match rest.strip_prefix('#') {
        Some(octave) => {
            note += 1;
            octave
        }
        None => match rest.strip_prefix('b') {
            Some(octave) => {
                note -= 1;
                octave
            }
            None => rest,
        },
    };
    let octave: i32 = octave.parse().ok()?;
    u8::try_from(note + 12 * (octave + 1))
        .ok()
        .filter(|key| *key < 128)
}

/// One « take » line: an instrument, and how it is taken.
fn take(value: &str, line: usize) -> Result<Take, String> {
    let wrong = || {
        "a take names an instrument and how it is taken, as in « take piano as 0 loudest 80 keys a0 c7 », and how its notes are played, with attack, release, past and spelled".to_string()
    };
    let program = |name: &str| {
        crate::soundfont::program(name).ok_or_else(|| {
            format!("« {name} » is not an instrument: write a name such as cello, or a General MIDI number from 0 to 127, with its bank after a dot when it is not in the first, as in 48.1")
        })
    };
    let mut words = value.split_whitespace();
    // A kit is taken whole, by its name or its number among the kits.
    let taken = match words.next().ok_or_else(wrong)? {
        "kit" => {
            let name = words.next().ok_or_else(wrong)?;
            let kit = crate::soundfont::kit(name).ok_or_else(|| {
                format!(
                    "« {name} » is not a kit: write one of {}, or its number among a bank's kits, from 0 to 127",
                    crate::soundfont::kit_names()
                )
            })?;
            crate::soundfont::kit_number(kit)
        }
        name => program(name)?,
    };
    let mut take = Take {
        program: taken,
        as_program: taken,
        cut: Cut::default(),
        shape: Shape::default(),
        spelled: false,
        line,
    };
    while let Some(word) = words.next() {
        match word {
            "as" => take.as_program = program(words.next().ok_or_else(wrong)?)?,
            "spelled" => take.spelled = true,
            "loudest" => {
                let loudest: u8 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .filter(|loudest| (1..=127).contains(loudest))
                    .ok_or("« loudest » is followed by a strength from 1 to 127")?;
                take.cut.loudest = Some(loudest);
            }
            "keys" => {
                let mut one = || words.next().and_then(key);
                let (low, high) = one().zip(one()).filter(|(low, high)| low <= high).ok_or(
                    "« keys » is followed by the lowest and the highest note kept, as in a0 c7",
                )?;
                take.cut.keys = Some((low, high));
            }
            "attack" | "release" => {
                let seconds: f32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .filter(|seconds| (0.001..=10.0).contains(seconds))
                    .ok_or_else(|| {
                        format!("« {word} » is followed by a time in seconds, from 0.001 to 10, as in « {word} 0.05 »")
                    })?;
                match word {
                    "attack" => take.shape.attack = Some(seconds),
                    _ => take.shape.release = Some(seconds),
                }
            }
            "past" => {
                let level: f32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .filter(|level| (0.0..=1.0).contains(level))
                    .ok_or("« past » is followed by how far a recording has risen where a note starts, from 0 to 1, as in « past 0.5 » for half the level it holds")?;
                take.shape.past = Some(level);
            }
            _ => return Err(wrong()),
        }
    }
    Ok(take)
}

/// SHA-256 of some bytes, as lower-case hexadecimal: how a source is
/// known to be the file the recipe means.
pub fn sha256(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut block = |chunk: &[u8]| {
        let mut w = [0u32; 64];
        for (word, bytes) in w.iter_mut().zip(chunk.chunks_exact(4)) {
            *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for t in 16..64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16]
                .wrapping_add(s0)
                .wrapping_add(w[t - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for t in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let first = h
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(K[t])
                .wrapping_add(w[t]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let second = s0.wrapping_add(majority);
            (h, g, f, e, d, c, b, a) = (
                g,
                f,
                e,
                d.wrapping_add(first),
                c,
                b,
                a,
                first.wrapping_add(second),
            );
        }
        for (now, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *now = now.wrapping_add(add);
        }
    };
    let whole = bytes.len() - bytes.len() % 64;
    for chunk in bytes[..whole].chunks_exact(64) {
        block(chunk);
    }
    // The end: a one bit, zeros, and the length in bits.
    let mut tail = bytes[whole..].to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend_from_slice(&(8 * bytes.len() as u64).to_be_bytes());
    for chunk in tail.chunks_exact(64) {
        block(chunk);
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

/// A bank built from a recipe.
pub struct Built {
    /// The bytes of the SF2 file.
    pub file: Vec<u8>,
    /// The licences and credits of what is in it, to be shipped with it.
    pub notices: String,
    /// What was taken, in words, a line for each instrument.
    pub report: Vec<String>,
}

/// Builds the bank a recipe describes, from the sources in `folder`. A
/// source that is missing, or that is not the file the recipe means, is
/// refused: a bank is never built from something else than what the
/// recipe says.
pub fn build(recipe: &Recipe, folder: &Path) -> Result<Built, String> {
    let mut full_notices = String::new();
    for path in recipe.sources.iter().filter_map(|s| s.notice_file.as_ref()) {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        // INFO text is ASCII and zero-terminated. Never silently lose notice text.
        if text.trim().is_empty() || !text.is_ascii() || text.contains('\0') {
            return Err(format!(
                "{}: expected a nonempty ASCII notice without NULs",
                path.display()
            ));
        }
        full_notices.push_str("\n\n");
        full_notices.push_str(&text);
    }
    let comment = if full_notices.is_empty() {
        "Assembled from several SoundFonts; see the notices shipped with this file for their licences and credits.".into()
    } else {
        format!("See the notices shipped with this file for its sources, licences and credits.{full_notices}")
    };
    if comment.len() > MAX_INFO_TEXT_BYTES {
        return Err("the complete notices do not fit in the SoundFont comment".into());
    }

    // Every source is read and checked before anything is built.
    let mut files = Vec::new();
    for source in &recipe.sources {
        let path = folder.join(&source.file);
        let bytes = std::fs::read(&path).map_err(|error| {
            format!(
                "{}: {error}: fetch the sources first, with the fetch script beside the recipe",
                path.display()
            )
        })?;
        if bytes.len() as u64 != source.size {
            return Err(format!(
                "{}: this is not the file the recipe means: it is {} bytes, not {}",
                path.display(),
                bytes.len(),
                source.size
            ));
        }
        let found = sha256(&bytes);
        if found != source.sha256 {
            return Err(format!(
                "{}: this is not the file the recipe means: its sha256 is {found}, not {}",
                path.display(),
                source.sha256
            ));
        }
        files.push(bytes);
    }
    let mut bank = Bank::default();
    let mut report = Vec::new();
    for (source, bytes) in recipe.sources.iter().zip(&files) {
        let read = Bank::read(bytes).map_err(|error| format!("{}: {error}", source.file))?;
        for take in &source.takes {
            let mut taken = read
                .take(take.program, take.as_program, take.cut)
                .ok_or_else(|| {
                    let (bank, program) = crate::soundfont::place(take.program);
                    let wherever = match bank {
                        0 => String::new(),
                        _ => format!(" in its bank {bank}"),
                    };
                    format!(
                        "line {}: source « {} » has no instrument numbered {program}{wherever}",
                        take.line, source.name
                    )
                })?;
            taken.shape(take.shape);
            // After the shape: a time a take sets is the time at every
            // strength, and its modulators are gone by now.
            if take.spelled {
                taken.spell_out();
            }
            let mut said = format!(
                "{} from {}: {}",
                crate::soundfont::program_name(take.as_program),
                source.name,
                taken
                    .programs()
                    .first()
                    .map_or(String::new(), |(_, _, name)| name.clone()),
            );
            for (what, time) in [
                ("attack", take.shape.attack),
                ("release", take.shape.release),
            ] {
                if let Some(time) = time {
                    said.push_str(&format!(", {what} {:.0} ms", 1000.0 * time));
                }
            }
            if let Some(level) = take.shape.past {
                said.push_str(&format!(", past {level} of its level"));
            }
            if take.spelled {
                said.push_str(", its modulators spelled out");
            }
            // Played otherwise, it is no longer what its source names.
            if take.shape != Shape::default() {
                taken.name(&crate::soundfont::program_name(take.as_program));
            }
            // What it adds to the bank: nothing for the recordings another
            // instrument brought already.
            let before = bank.weight();
            bank.add(taken)
                .map_err(|error| format!("line {}: {error}", take.line))?;
            said.push_str(&format!(
                ", {:.1} MB",
                (bank.weight() - before) as f64 / 1e6
            ));
            report.push(said);
        }
    }
    let mut notices = format!(
        "{}\n\nThis bank of sampled instruments was assembled from the sources below.\nEach keeps its own licence, and its credits must travel with the bank.\n",
        recipe.name
    );
    for source in &recipe.sources {
        notices.push_str(&format!(
            "\n{}\n  from {}\n  licence: {}\n",
            source.name, source.url, source.licence
        ));
        for credit in &source.credits {
            notices.push_str(&format!("  {credit}\n"));
        }
        let taken: Vec<String> = source
            .takes
            .iter()
            .map(|take| crate::soundfont::program_name(take.as_program))
            .collect();
        notices.push_str(&format!("  instruments taken: {}\n", taken.join(", ")));
    }
    notices.push_str(&full_notices);
    let file = bank.write(&recipe.name, &comment)?;
    Ok(Built {
        file,
        notices,
        report,
    })
}

/// The file of a bank of one instrument, for the tests of what plays a
/// bank, which have none on a machine that built none: where a general
/// bank has its horns, one recording that sounds for as long as its key is
/// down, and is gone a hundredth of a second after the key is let go.
#[cfg(test)]
pub(crate) fn held_note() -> Vec<u8> {
    /// What says how a recording is played round its loop: `1` is for as
    /// long as the note lasts.
    const LOOPED: u16 = 54;
    // A square wave, a hundred samples to the cycle: at its own note it
    // is as loud all along, so that a note is heard or is not.
    let data: Vec<u8> = (0..4000)
        .flat_map(|at| (if at / 50 % 2 == 0 { 8000i16 } else { -8000 }).to_le_bytes())
        .collect();
    let mut name = [0; 20];
    name[..4].copy_from_slice(b"held");
    let zone = |entries: Vec<Entry>| Zone {
        entries,
        modulators: Vec::new(),
    };
    let bank = Bank {
        presets: vec![Preset {
            name,
            program: 60,
            bank: 0,
            reserved: [0; 3],
            zones: vec![zone(vec![(INSTRUMENT, 0)])],
        }],
        instruments: vec![Instrument {
            name,
            zones: vec![zone(vec![
                (RELEASE, timecents(0.01) as u16),
                (LOOPED, 1),
                (SAMPLE, 0),
            ])],
        }],
        recordings: vec![Recording {
            name,
            data: &data,
            looped: (1000, 3000),
            rate: 32_000,
            pitch: 60,
            correction: 0,
            link: 0,
            kind: 1,
        }],
    };
    bank.write("Held", "").expect("a SoundFont")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(text: &str) -> Name {
        let mut name = [0; 20];
        name[..text.len()].copy_from_slice(text.as_bytes());
        name
    }

    fn range(what: u16, low: u8, high: u8) -> Entry {
        (what, u16::from(low) | u16::from(high) << 8)
    }

    /// Recordings of `frames` samples, each filled with its own number.
    fn sounds(count: u8, frames: usize) -> Vec<Vec<u8>> {
        (0..count).map(|n| vec![n + 1; 2 * frames]).collect()
    }

    /// A small bank: two instruments. The piano has a note recorded at
    /// three strengths and another at two; the bell has a stereo pair.
    fn small(sounds: &[Vec<u8>]) -> Bank<'_> {
        let recording = |index: usize, kind: u16, link: u16| Recording {
            name: named(&format!("rec{index}")),
            data: &sounds[index],
            looped: (2, 6),
            rate: 44_100,
            pitch: 60,
            correction: 0,
            link,
            kind,
        };
        let zone = |entries: Vec<Entry>| Zone {
            entries,
            modulators: Vec::new(),
        };
        Bank {
            presets: vec![
                Preset {
                    name: named("Piano"),
                    program: 0,
                    bank: 0,
                    reserved: [0; 3],
                    zones: vec![zone(vec![(INSTRUMENT, 0)])],
                },
                Preset {
                    name: named("Bell"),
                    program: 14,
                    bank: 0,
                    reserved: [0; 3],
                    zones: vec![zone(vec![(INSTRUMENT, 1)])],
                },
            ],
            instruments: vec![
                Instrument {
                    name: named("piano"),
                    zones: vec![
                        // The instrument's own settings: no recording.
                        zone(vec![(8, 9000)]),
                        zone(vec![
                            range(KEY_RANGE, 0, 59),
                            range(VELOCITY_RANGE, 0, 40),
                            (SAMPLE, 0),
                        ]),
                        zone(vec![
                            range(KEY_RANGE, 0, 59),
                            range(VELOCITY_RANGE, 41, 90),
                            (SAMPLE, 1),
                        ]),
                        zone(vec![
                            range(KEY_RANGE, 0, 59),
                            range(VELOCITY_RANGE, 91, 127),
                            (SAMPLE, 2),
                        ]),
                        zone(vec![
                            range(KEY_RANGE, 60, 127),
                            range(VELOCITY_RANGE, 0, 70),
                            (SAMPLE, 3),
                        ]),
                        zone(vec![
                            range(KEY_RANGE, 60, 127),
                            range(VELOCITY_RANGE, 71, 127),
                            (SAMPLE, 4),
                        ]),
                    ],
                },
                Instrument {
                    name: named("bell"),
                    // Only the left side is pointed at: the right comes
                    // with it.
                    zones: vec![zone(vec![(SAMPLE, 5)])],
                },
            ],
            recordings: vec![
                recording(0, 1, 0),
                recording(1, 1, 0),
                recording(2, 1, 0),
                recording(3, 1, 0),
                recording(4, 1, 0),
                recording(5, 4, 6),
                recording(6, 2, 5),
            ],
        }
    }

    #[test]
    fn a_bank_written_is_the_bank_read_back() {
        let sounds = sounds(7, 50);
        let bank = small(&sounds);
        let file = bank.write("Small", "A test").expect("a file");
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(u32_at(&file, 4) as usize, file.len() - 8);
        let read = Bank::read(&file).expect("the file is a SoundFont");
        assert_eq!(read, bank);
        assert_eq!(
            read.programs(),
            vec![(0, 0, "Piano".to_string()), (14, 0, "Bell".to_string())]
        );
        // Written again, it is the same file: nothing is lost on the way.
        assert_eq!(read.write("Small", "A test").unwrap(), file);
    }

    #[test]
    fn an_instrument_is_taken_with_what_it_needs_and_nothing_else() {
        let sounds = sounds(7, 50);
        let bank = small(&sounds);
        // The bell alone: its two sides, renumbered, and no piano.
        let bell = bank.take(14, 9, Cut::default()).expect("a bell");
        assert_eq!(bell.programs(), vec![(9, 0, "Bell".to_string())]);
        assert_eq!(bell.instruments.len(), 1);
        assert_eq!(bell.recordings.len(), 2);
        assert_eq!(bell.instruments[0].zones[0].get(SAMPLE), Some(0));
        assert_eq!((bell.recordings[0].link, bell.recordings[1].link), (1, 0));
        assert_eq!(bell.recordings[0].data, sounds[5].as_slice());
        // What is taken is a SoundFont in its own right.
        let file = bell.write("Bell", "").unwrap();
        assert_eq!(Bank::read(&file).unwrap(), bell);
        assert!(bank.take(77, 77, Cut::default()).is_none());
    }

    #[test]
    fn the_strengths_never_played_are_left_out_and_the_hardest_kept_answers_for_them() {
        let sounds = sounds(7, 50);
        let bank = small(&sounds);
        let whole = bank.take(0, 0, Cut::default()).unwrap();
        assert_eq!(whole.recordings.len(), 5);
        // Nothing harder than 60: the low note loses its hardest
        // recording, the high note keeps one of two.
        let soft = bank
            .take(
                0,
                0,
                Cut {
                    loudest: Some(60),
                    ..Cut::default()
                },
            )
            .unwrap();
        assert_eq!(soft.recordings.len(), 3);
        assert!(soft.weight() < whole.weight());
        let zones = &soft.instruments[0].zones;
        // Its own settings stay.
        assert_eq!(zones[0].get(SAMPLE), None);
        assert_eq!(zones[0].get(8), Some(9000));
        let ranges: Vec<((u8, u8), (u8, u8))> = zones[1..]
            .iter()
            .map(|zone| (zone.range(KEY_RANGE), zone.range(VELOCITY_RANGE)))
            .collect();
        // Each note's hardest kept recording now reaches 127, so that a
        // hard note still sounds.
        assert_eq!(
            ranges,
            vec![
                ((0, 59), (0, 40)),
                ((0, 59), (41, 127)),
                ((60, 127), (0, 127))
            ]
        );
        // A range of notes: only the recordings that serve it.
        let low = bank
            .take(
                0,
                0,
                Cut {
                    keys: Some((20, 50)),
                    ..Cut::default()
                },
            )
            .unwrap();
        assert_eq!(low.recordings.len(), 3);
    }

    #[test]
    fn what_modulators_say_of_a_note_is_spelled_out_zone_by_zone() {
        let modulator = |first: u16, what: u16, amount: i16| {
            let mut bytes = [0; 10];
            bytes[..2].copy_from_slice(&first.to_le_bytes());
            bytes[2..4].copy_from_slice(&what.to_le_bytes());
            bytes[4..6].copy_from_slice(&amount.to_le_bytes());
            bytes
        };
        // The strength of a note, rising along a line, and falling along
        // the hollow curve; and the wheel, which no note sets.
        let (harder, softer, wheel) = (0x0002, STRIKE.0, 0x0081);
        // How far the filter's envelope opens it.
        const OPENED: u16 = 11;
        let sounds = sounds(1, 50);
        let bank = |own_rule: bool| Bank {
            presets: vec![Preset {
                name: named("Piano"),
                program: 0,
                bank: 0,
                reserved: [0; 3],
                zones: vec![
                    // For every zone: an attenuation, and a filter that a
                    // harder note opens.
                    Zone {
                        entries: vec![(ATTENUATION, 130)],
                        modulators: vec![modulator(harder, OPENED, 6400)],
                    },
                    // One layer, with its own rule for a soft note.
                    Zone {
                        entries: vec![
                            (KEY_RANGE, 60 | 71 << 8),
                            (VELOCITY_RANGE, 74 << 8),
                            (ATTACK, 5),
                            (INSTRUMENT, 0),
                        ],
                        modulators: vec![
                            modulator(softer, ATTENUATION, 700),
                            modulator(wheel, OPENED, 100),
                        ],
                    },
                ],
            }],
            instruments: vec![Instrument {
                name: named("Piano"),
                zones: vec![
                    Zone {
                        entries: vec![(8, 6237)],
                        // The usual rule, set to nothing: the preset's
                        // stands in its place.
                        modulators: if own_rule {
                            vec![modulator(softer, ATTENUATION, 0)]
                        } else {
                            Vec::new()
                        },
                    },
                    Zone {
                        entries: vec![(SAMPLE, 0)],
                        modulators: Vec::new(),
                    },
                ],
            }],
            recordings: vec![Recording {
                name: named("rec"),
                data: &sounds[0],
                looped: (2, 6),
                rate: 44_100,
                pitch: 60,
                correction: 0,
                link: 0,
                kind: 1,
            }],
        };
        let mut spelled = bank(true);
        spelled.spell_out();
        let zones = &spelled.presets[0].zones;
        // What is said for all zones stays, without its modulator.
        assert_eq!(zones[0].entries, vec![(ATTENUATION, 130)]);
        assert!(zones[0].modulators.is_empty());
        // Thirteen stretches of strengths by two of notes, end to end.
        assert_eq!(zones.len(), 1 + 13 * 2);
        let ranges: Vec<((u8, u8), (u8, u8))> = zones[1..]
            .iter()
            .map(|zone| (zone.range(VELOCITY_RANGE), zone.range(KEY_RANGE)))
            .collect();
        assert_eq!(ranges[0], ((0, 5), (60, 65)));
        assert_eq!(ranges[1], ((0, 5), (66, 71)));
        assert_eq!(ranges[25], ((72, 74), (66, 71)));
        for zone in &zones[1..] {
            // The ranges first and the instrument last, as the format
            // wants; what the zone said besides is kept, and so is the
            // modulator a note does not set.
            assert_eq!(zone.entries[0].0, KEY_RANGE);
            assert_eq!(zone.entries[1].0, VELOCITY_RANGE);
            assert_eq!(zone.entries.last(), Some(&(INSTRUMENT, 0)));
            assert_eq!(zone.get(ATTACK), Some(5));
            assert_eq!(zone.modulators, vec![modulator(wheel, OPENED, 100)]);
        }
        // The hardest stretch, a note of strength 73: the filter opens by
        // 6400 x 73 / 128. The bank turns it down by 700 along the curve
        // where the player turns it down by 960: the difference is taken
        // back, as the player plays four tenths of what a zone says.
        let hardest = &zones[26];
        assert_eq!(hardest.get(OPENED), Some(3650));
        assert_eq!(hardest.get(ATTENUATION), Some(65));
        // A softer note opens the filter less.
        assert_eq!(zones[1].get(OPENED), Some(125));
        // The instrument's rule is gone with the rest: the file says the
        // same to a player that reads modulators.
        assert!(spelled.instruments[0].zones[0].modulators.is_empty());
        // What is spelled out is a SoundFont in its own right.
        let file = spelled.write("Spelled", "").unwrap();
        assert_eq!(Bank::read(&file).unwrap(), spelled);

        // Where the instrument keeps the usual rule, the preset's adds to
        // it, and nothing is taken back.
        let mut added = bank(false);
        added.spell_out();
        assert_eq!(added.presets[0].zones[26].get(ATTENUATION), Some(305));
    }

    #[test]
    fn instruments_of_several_banks_make_one() {
        let sounds = sounds(7, 50);
        let bank = small(&sounds);
        let mut ours = Bank::default();
        ours.add(bank.take(14, 14, Cut::default()).unwrap())
            .unwrap();
        ours.add(bank.take(0, 0, Cut::default()).unwrap()).unwrap();
        assert_eq!(ours.programs().len(), 2);
        assert_eq!((ours.instruments.len(), ours.recordings.len()), (2, 7));
        // The piano came second: its pointers moved past the bell's.
        assert_eq!(ours.presets[1].zones[0].get(INSTRUMENT), Some(1));
        assert_eq!(ours.instruments[1].zones[1].get(SAMPLE), Some(2));
        assert_eq!(ours.recordings[2].data, sounds[0].as_slice());
        let file = ours.write("Ours", "").unwrap();
        assert_eq!(Bank::read(&file).unwrap(), ours);
        // Two instruments cannot share a number.
        let twice = ours.add(bank.take(0, 0, Cut::default()).unwrap());
        assert!(twice.unwrap_err().contains("number one of them otherwise"));
        assert!(ours.add(bank.take(0, 1, Cut::default()).unwrap()).is_ok());
        // Under another number it is a third instrument, made of the
        // recordings the bank holds already: it weighs nothing more.
        assert_eq!((ours.instruments.len(), ours.recordings.len()), (3, 7));
        assert_eq!(ours.instruments[2].zones, ours.instruments[1].zones);
        // So does one in another bank of the file, and the bell with it:
        // the two sides of its pair are found again, each at its place.
        let mut again = bank.take(14, crate::soundfont::number(1, 14), Cut::default());
        ours.add(again.take().unwrap()).unwrap();
        assert_eq!(ours.programs()[3], (14, 1, "Bell".to_string()));
        assert_eq!(ours.recordings.len(), 7);
        assert_eq!(ours.instruments[3].zones[0].get(SAMPLE), Some(0));
        assert_eq!((ours.recordings[0].link, ours.recordings[1].link), (1, 0));
        let file = ours.write("Ours", "").unwrap();
        assert_eq!(Bank::read(&file).unwrap(), ours);
        // The same instrument is found by the number it was given.
        assert!(ours
            .take(crate::soundfont::number(1, 14), 14, Cut::default())
            .is_some());
        assert!(ours
            .take(crate::soundfont::number(2, 14), 14, Cut::default())
            .is_none());
    }

    /// A recording that swells: silent, then faint, then at the level it
    /// holds from `loud` on, which is where its loop is.
    fn swelling(loud: usize) -> Vec<u8> {
        (0..loud + 2000)
            .flat_map(|at| {
                let level: i16 = match at {
                    at if at < 500 => 0,
                    at if at < loud => 1000,
                    _ => 10_000,
                };
                // A square wave, so that its power is its level squared.
                (if at % 2 == 0 { level } else { -level }).to_le_bytes()
            })
            .collect()
    }

    fn swell(data: &[u8], loud: usize) -> Recording<'_> {
        Recording {
            name: named("swell"),
            data,
            looped: (loud as u32 + 1000, loud as u32 + 2000),
            // A window of a hundred samples, tried every twenty-five.
            rate: 5000,
            pitch: 60,
            correction: 0,
            link: 0,
            kind: 1,
        }
    }

    #[test]
    fn a_recording_is_passed_over_as_far_as_it_has_risen() {
        let data = swelling(1000);
        let recording = swell(&data, 1000);
        // All of its level: the first window that is wholly at it.
        assert_eq!(risen(&recording, 1.0), 1000);
        // Half of it: a quarter of a window at its level is enough.
        assert_eq!(risen(&recording, 0.5), 925);
        // A twenty-fifth: the faint part will do.
        assert_eq!(risen(&recording, 0.04), 425);
        // Nothing asked, nothing passed over.
        assert_eq!(risen(&recording, 0.0), 0);
        // A recording that never rises that far is passed over to its
        // loop and no further.
        let mut faint = swell(&data, 1000);
        faint.looped = (600, 900);
        assert_eq!(risen(&faint, 5.0), 600);
        // One without a loop is a note struck: it starts as it starts.
        let mut struck = swell(&data, 1000);
        struck.looped = (0, 0);
        assert_eq!(risen(&struck, 1.0), 0);
        // And one whose loop lies outside it is left alone, not read.
        let mut broken = swell(&data, 1000);
        broken.looped = (2000, 9000);
        assert_eq!(risen(&broken, 1.0), 0);
    }

    #[test]
    fn a_take_has_its_notes_played_otherwise_than_the_bank_says() {
        // Far enough in that the start does not fit one entry.
        let data = swelling(40_000);
        let zone = |entries: Vec<Entry>, modulators: Vec<[u8; 10]>| Zone {
            entries,
            modulators,
        };
        // A modulator: what moves it, what it moves, and by how much.
        let moves = |what: u16| {
            let mut bytes = [0; 10];
            bytes[..2].copy_from_slice(&2u16.to_le_bytes());
            bytes[2..4].copy_from_slice(&what.to_le_bytes());
            bytes
        };
        let bank = Bank {
            presets: vec![Preset {
                name: named("Strings"),
                program: 48,
                bank: 0,
                reserved: [0; 3],
                zones: vec![
                    // What the preset adds for all its zones: a longer
                    // release, and a rise that shortens with strength.
                    zone(
                        vec![(16, 100), (RELEASE, 454)],
                        vec![moves(ATTACK), moves(8)],
                    ),
                    zone(vec![(ATTACK, 900), (INSTRUMENT, 0)], Vec::new()),
                ],
            }],
            instruments: vec![Instrument {
                name: named("strings"),
                zones: vec![
                    zone(vec![(ATTACK, 0xF7DC), (RELEASE, 0)], vec![moves(RELEASE)]),
                    zone(vec![range(KEY_RANGE, 0, 59), (SAMPLE, 0)], Vec::new()),
                    zone(
                        vec![range(KEY_RANGE, 60, 127), (ATTACK, 50), (SAMPLE, 0)],
                        Vec::new(),
                    ),
                ],
            }],
            recordings: vec![swell(&data, 40_000)],
        };
        let mut short = bank.take(48, 48, Cut::default()).unwrap();
        // Nothing asked, nothing changed.
        short.shape(Shape::default());
        assert_eq!(short, bank);
        short.shape(Shape {
            attack: Some(0.5),
            release: Some(0.25),
            past: Some(1.0),
        });
        // The preset has nothing more to say of either time, by itself
        // or by a modulator; what it says of other things stays.
        let preset = &short.presets[0];
        assert_eq!(preset.zones[0].entries, vec![(16, 100)]);
        assert_eq!(preset.zones[0].modulators, vec![moves(8)]);
        assert_eq!(preset.zones[1].entries, vec![(INSTRUMENT, 0)]);
        // The instrument's own settings stay but for its modulator, and
        // each zone that plays a recording says the times itself: half a
        // second is 1200 under a second, a quarter 2400.
        let zones = &short.instruments[0].zones;
        assert_eq!(zones[0].entries, bank.instruments[0].zones[0].entries);
        assert!(zones[0].modulators.is_empty());
        for zone in &zones[1..] {
            assert_eq!(zone.get(ATTACK), Some(-1200i16 as u16));
            assert_eq!(zone.get(RELEASE), Some(-2400i16 as u16));
            // The note starts where the recording is at its level: one
            // time what a single entry can count, and the rest.
            assert_eq!(zone.get(START_COARSE), Some(1));
            assert_eq!(zone.get(START), Some(40_000 - 32_768));
            // What a zone points at is still its last entry.
            assert_eq!(zone.entries.last(), Some(&(SAMPLE, 0)));
        }
        assert_eq!(zones[2].entries[0], range(KEY_RANGE, 60, 127));
        // Shaped, it is still a SoundFont, the same read back.
        let file = short.write("Short", "").unwrap();
        assert_eq!(Bank::read(&file).unwrap(), short);
    }

    /// A second bank laid over the first: what it holds is played from
    /// it, and the rest still from the first.
    #[cfg(feature = "soundfont")]
    #[test]
    fn a_bank_laid_over_another_plays_its_own_and_leaves_the_rest() {
        use crate::soundfont::{Sampled, SoundBank};
        const RATE: f64 = 44_100.0;
        let quiet = sounds(7, 400);
        let general = small(&quiet);
        // The same piano, recorded otherwise, alone in a bank of its own.
        let loud: Vec<Vec<u8>> = (0..7).map(|_| vec![90; 800]).collect();
        let detailed = small(&loud).take(0, 0, Cut::default()).unwrap();
        let read = |bank: &Bank| SoundBank::read(&bank.write("Test", "").unwrap()).unwrap();
        let (under, over) = (read(&general), read(&detailed));
        let both = under.clone().improved_by(over.clone());

        let play = |bank: &SoundBank, program: u16| {
            let mut part = Sampled::new(bank, program, 0.0, RATE)?;
            part.play(48, 0.1, 1.0, RATE);
            let mut out = Vec::new();
            for _ in 0..40 {
                part.control();
                for _ in 0..32 {
                    out.push(part.tick());
                }
            }
            Some(out)
        };
        let heard = |out: &[(f32, f32)]| out.iter().any(|(left, _)| *left != 0.0);

        // The piano is the second bank's, not the first's.
        let piano = play(&both, 0).expect("a piano");
        assert!(heard(&piano));
        assert_eq!(piano, play(&over, 0).unwrap());
        assert_ne!(piano, play(&under, 0).unwrap());
        // The bell, which the second lacks, is still the first's.
        let bell = play(&both, 14).expect("a bell");
        assert!(heard(&bell));
        assert_eq!(bell, play(&under, 14).unwrap());
        assert!(!over.has(14) && play(&over, 14).is_none());
        // What neither holds is held by neither.
        assert!(both.has(0) && both.has(14) && !both.has(40));
        // Laid the other way round, the first given is at the bottom.
        let reversed = over.improved_by(under.clone());
        assert_eq!(play(&reversed, 0).unwrap(), play(&under, 0).unwrap());

        // An instrument of our own making: the piano again, slow to
        // rise, in another bank of the file under the piano's number.
        let ours = crate::soundfont::number(1, 0);
        let mut slow = general.take(0, ours, Cut::default()).unwrap();
        slow.shape(Shape {
            attack: Some(0.5),
            ..Shape::default()
        });
        let mut made = general.take(0, 0, Cut::default()).unwrap();
        made.add(slow).unwrap();
        let made = read(&made);
        // It is played from where it is, and is not the piano.
        let risen = play(&made, ours).expect("ours");
        assert!(heard(&risen));
        assert_eq!(play(&made, 0).unwrap(), play(&under, 0).unwrap());
        assert_ne!(risen, play(&made, 0).unwrap());
        // A bank that lacks it is not asked for the piano in its place:
        // it has none, and the stand-in plays.
        assert!(made.has(ours) && !under.has(ours));
        assert!(play(&under, ours).is_none());
        let asked = crate::instrument::Instrument::Sampled(ours);
        let played = |bank| crate::soundfont::played_by(asked, None, Some(bank), RATE);
        assert_eq!(played(&made), asked);
        assert_eq!(played(&under), crate::instrument::Instrument::Piano);
    }

    #[test]
    fn what_is_not_a_soundfont_is_refused_and_never_panics() {
        assert!(Bank::read(b"").is_err());
        assert!(Bank::read(b"RIFF\0\0\0\0WAVE").is_err());
        let sounds = sounds(7, 50);
        let file = small(&sounds).write("Small", "").unwrap();
        // Cut anywhere, it is refused with a reason rather than read
        // wrong.
        for cut in (0..file.len()).step_by(37) {
            let _ = Bank::read(&file[..cut]);
        }
        assert!(Bank::read(&file[..file.len() - 30]).is_err());
    }

    #[test]
    fn sha256_is_the_usual_one() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Longer than a block, and the length that needs a second one.
        assert_eq!(
            sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256(&[b'a'; 1_000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    const RECIPE: &str = "# A bank
        name Test bank

        [source small]
        file small.sf2
        url https://example.org/small.sf2
        size SIZE
        sha256 SHA
        licence MIT
        credit Somebody, 2020
        credit Somebody else
        take piano loudest 60 keys c1 c7   # the soft piano
        take tubular-bells as glockenspiel spelled
        take piano as 0.3 past 0.5 attack 0.02 release 0.3";

    #[test]
    fn a_recipe_reads_as_it_is_written_and_says_what_is_wrong() {
        let text = RECIPE
            .replace("SIZE", "1234")
            .replace("SHA", &"ab".repeat(32));
        let recipe = Recipe::parse(&text).expect("a recipe");
        assert_eq!(recipe.name, "Test bank");
        let source = &recipe.sources[0];
        assert_eq!((source.name.as_str(), source.size), ("small", 1234));
        assert_eq!(source.credits.len(), 2);
        assert_eq!(
            source.takes[0].cut,
            Cut {
                loudest: Some(60),
                keys: Some((24, 96)),
            }
        );
        assert_eq!(
            (source.takes[1].program, source.takes[1].as_program),
            (14, 9)
        );
        assert_eq!(source.takes[1].shape, Shape::default());
        // Its modulators spelled out, and the piano's left as they are.
        assert!(source.takes[1].spelled && !source.takes[0].spelled);
        // One made otherwise than the bank says, in another bank of ours.
        assert_eq!(
            (source.takes[2].program, source.takes[2].as_program),
            (0, crate::soundfont::number(3, 0))
        );
        assert_eq!(
            source.takes[2].shape,
            Shape {
                attack: Some(0.02),
                release: Some(0.3),
                past: Some(0.5),
            }
        );
        // A kit is taken from where a bank keeps its kits.
        let kit = Recipe::parse(&format!("{text}\n        take kit power")).expect("a recipe");
        let kit = kit.sources[0].takes[3].program;
        assert_eq!(kit, crate::soundfont::kit_number(16));
        assert_eq!(crate::soundfont::place(kit), (128, 16));
        let loud = Recipe::parse(&format!("{text}\n        take kit loud")).expect_err("a kit");
        assert!(loud.contains("is not a kit"), "{loud}");
        for (from, to, said) in [
            ("take piano", "take kazoo", "is not an instrument"),
            ("as 0.3", "as 0.128", "with its bank after a dot"),
            (
                "attack 0.02",
                "attack 20",
                "« attack » is followed by a time",
            ),
            (
                "release 0.3",
                "release soon",
                "« release » is followed by a time",
            ),
            ("past 0.5", "past 2", "« past » is followed by"),
            ("past 0.5", "skip 0.5", "attack, release, past and spelled"),
            ("loudest 60", "loudest 200", "from 1 to 127"),
            ("keys c1 c7", "keys c7 c1", "the lowest and the highest"),
            ("size 1234", "size big", "is not a size"),
            ("licence MIT", "", "its licence"),
            (
                "url https://example.org/small.sf2",
                "",
                "where it is fetched from",
            ),
            ("[source small]", "[small]", "a source starts as"),
            ("name Test bank", "", "does not name its bank"),
            ("licence MIT", "colour blue", "means nothing in a source"),
        ] {
            let error = Recipe::parse(&text.replace(from, to)).expect_err(said);
            assert!(error.contains(said), "{said}: {error}");
        }
    }

    #[test]
    fn a_bank_is_built_only_from_the_files_the_recipe_means() {
        let sounds = sounds(7, 50);
        let source = small(&sounds).write("Small", "").unwrap();
        let folder = std::env::temp_dir().join(format!("traceline-bank-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("small.sf2"), &source).unwrap();
        let text = RECIPE
            .replace("SIZE", &source.len().to_string())
            .replace("SHA", &sha256(&source));
        let built = build(&Recipe::parse(&text).unwrap(), &folder).expect("a bank");
        let bank = Bank::read(&built.file).expect("a SoundFont");
        // The piano, soft, the bells under another number, and the piano
        // again in another bank of the file.
        assert_eq!(
            bank.programs(),
            vec![
                (0, 0, "Piano".to_string()),
                (9, 0, "Bell".to_string()),
                // Played otherwise, it bears the name it was taken as.
                (0, 3, "0.3".to_string())
            ]
        );
        // The second piano is whole: it brings only the two recordings
        // the soft one left out.
        assert_eq!(bank.recordings.len(), 3 + 2 + 2);
        assert_eq!(built.report.len(), 3);
        // The report says how it is played, and what it adds.
        let said = &built.report[2];
        assert!(
            said.starts_with("0.3 from small: Piano, attack 20 ms, release 300 ms, past 0.5"),
            "{said}"
        );
        assert!(said.ends_with(", 0.0 MB"), "{said}");
        let zone = &bank.instruments[2].zones[1];
        assert_eq!(zone.get(ATTACK), Some(timecents(0.02) as u16));
        for said in [
            "Test bank",
            "licence: MIT",
            "Somebody, 2020",
            "Somebody else",
            "https://example.org/small.sf2",
            "piano, glockenspiel, 0.3",
        ] {
            assert!(built.notices.contains(said), "{said}:\n{}", built.notices);
        }
        // Another file of the same name is not the source.
        let wrong_size = text.replace(&source.len().to_string(), "5");
        let error = build(&Recipe::parse(&wrong_size).unwrap(), &folder)
            .err()
            .unwrap();
        assert!(error.contains("not the file the recipe means"), "{error}");
        let wrong_sum = text.replace(&sha256(&source), &"0".repeat(64));
        let error = build(&Recipe::parse(&wrong_sum).unwrap(), &folder)
            .err()
            .unwrap();
        assert!(error.contains("its sha256 is"), "{error}");
        // A missing source says how to get it, and one without the
        // instrument says which line asks for it.
        let missing = text.replace("small.sf2", "absent.sf2");
        let error = build(&Recipe::parse(&missing).unwrap(), &folder)
            .err()
            .unwrap();
        assert!(error.contains("fetch the sources first"), "{error}");
        let absent = text.replace("take piano", "take cello");
        let error = build(&Recipe::parse(&absent).unwrap(), &folder)
            .err()
            .unwrap();
        assert!(
            error.contains("line 12") && error.contains("no instrument numbered 42"),
            "{error}"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
