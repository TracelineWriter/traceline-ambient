//! The band: the instruments of the lofi style.
//!
//! The groove says what is played; this module makes the sound of it. The
//! keys are a recorded Rhodes electric piano and the drums a recorded kit,
//! played back by the sampler; the bass is synthesised, which a low, round
//! note allows. On top sits what gives the style its name: everything
//! passes through a worn tape — the pitch wobbles a little, the top end is
//! rolled off — and a record crackles underneath.
//!
//! The recordings are listed, with their licences, in
//! `assets/lofi/README.md`.

use crate::dsp::{Filter, Noise, Pink, Widen};
use crate::groove::{Drum, Event, Tape};
use crate::rng::Rng;
use crate::sample::{Hit, Sample, Sampler};
use crate::spatial::Pair;
use crate::tuning::Tuning;
use std::f32::consts::TAU;

/// The Rhodes notes that were recorded, by MIDI note, each played softly
/// and played firmly: a tine struck harder is not only louder, it barks.
/// Any other note is the nearest of these read faster or slower, never by
/// more than three semitones.
const RHODES: [(i32, &[u8], &[u8]); 9] = [
    (
        45,
        include_bytes!("../assets/lofi/rhodes_045_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_045_medium.wav"),
    ),
    (
        50,
        include_bytes!("../assets/lofi/rhodes_050_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_050_medium.wav"),
    ),
    (
        55,
        include_bytes!("../assets/lofi/rhodes_055_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_055_medium.wav"),
    ),
    (
        59,
        include_bytes!("../assets/lofi/rhodes_059_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_059_medium.wav"),
    ),
    (
        65,
        include_bytes!("../assets/lofi/rhodes_065_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_065_medium.wav"),
    ),
    (
        71,
        include_bytes!("../assets/lofi/rhodes_071_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_071_medium.wav"),
    ),
    (
        76,
        include_bytes!("../assets/lofi/rhodes_076_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_076_medium.wav"),
    ),
    (
        81,
        include_bytes!("../assets/lofi/rhodes_081_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_081_medium.wav"),
    ),
    (
        86,
        include_bytes!("../assets/lofi/rhodes_086_soft.wav"),
        include_bytes!("../assets/lofi/rhodes_086_medium.wav"),
    ),
];

/// A key struck at least this hard is played from the firm recording.
const FIRM_KEY: f32 = 0.27;

/// One drum recorded at three strengths, twice each. A drummer never hits
/// the same way twice; playing one recording over and over is what makes
/// a programmed beat sound like a machine.
type Takes = [[&'static [u8]; 2]; 3];

const KICK: Takes = [
    [
        include_bytes!("../assets/lofi/kick_1a.wav"),
        include_bytes!("../assets/lofi/kick_1b.wav"),
    ],
    [
        include_bytes!("../assets/lofi/kick_2a.wav"),
        include_bytes!("../assets/lofi/kick_2b.wav"),
    ],
    [
        include_bytes!("../assets/lofi/kick_3a.wav"),
        include_bytes!("../assets/lofi/kick_3b.wav"),
    ],
];
const SNARE: Takes = [
    [
        include_bytes!("../assets/lofi/snare_1a.wav"),
        include_bytes!("../assets/lofi/snare_1b.wav"),
    ],
    [
        include_bytes!("../assets/lofi/snare_2a.wav"),
        include_bytes!("../assets/lofi/snare_2b.wav"),
    ],
    [
        include_bytes!("../assets/lofi/snare_3a.wav"),
        include_bytes!("../assets/lofi/snare_3b.wav"),
    ],
];
const HAT: Takes = [
    [
        include_bytes!("../assets/lofi/hat_1a.wav"),
        include_bytes!("../assets/lofi/hat_1b.wav"),
    ],
    [
        include_bytes!("../assets/lofi/hat_2a.wav"),
        include_bytes!("../assets/lofi/hat_2b.wav"),
    ],
    [
        include_bytes!("../assets/lofi/hat_3a.wav"),
        include_bytes!("../assets/lofi/hat_3b.wav"),
    ],
];
const PEDAL: [&[u8]; 2] = [
    include_bytes!("../assets/lofi/pedal_a.wav"),
    include_bytes!("../assets/lofi/pedal_b.wav"),
];

/// How a drum is played: where its recordings start in the bank, the two
/// strengths at which the next harder recording takes over, where it sits
/// from left (`-1`) to right (`1`), and how loud it is against the others.
struct Seat {
    first: usize,
    harder: [f32; 2],
    pan: f32,
    level: f32,
}

fn seat(drum: Drum) -> Seat {
    match drum {
        Drum::Kick => Seat {
            first: 0,
            harder: [0.62, 0.76],
            pan: 0.0,
            level: 0.85,
        },
        // Below the first strength is the ghost note.
        Drum::Snare => Seat {
            first: 6,
            harder: [0.2, 0.42],
            pan: 0.1,
            level: 0.6,
        },
        Drum::Hat => Seat {
            first: 12,
            harder: [0.08, 0.135],
            pan: -0.3,
            level: 2.4,
        },
        // The pedal was recorded at one strength only.
        Drum::HatPedal => Seat {
            first: 18,
            harder: [f32::INFINITY; 2],
            pan: -0.3,
            level: 1.9,
        },
    }
}

/// The kit's recordings, in the order the seats count them.
fn kit() -> Vec<&'static [u8]> {
    [KICK, SNARE, HAT]
        .into_iter()
        .flatten()
        .flatten()
        .chain(PEDAL)
        .collect()
}

// Levels, set by measurement rather than by ear: together they put a full
// band near the level of the ambient style.
const KEYS_LEVEL: f32 = 0.85;
pub(crate) const DRUMS_LEVEL: f32 = 0.8;
const BASS_LEVEL: f32 = 0.6;
const CRACKLE_LEVEL: f32 = 0.16;

/// How much of the keys and of the drums reaches the reverberation.
const KEYS_SEND: f32 = 0.35;
pub(crate) const DRUMS_SEND: f32 = 0.08;

/// How loud the hiss of a tape at its worst is: some fifty decibels under
/// the band, heard in the silences and not over the music.
const HISS_LEVEL: f32 = 0.006;

/// How much harder than clean a tape at its worst is driven.
const DRIVE: f32 = 5.0;

/// What a driven tape does to the sound: loud passages are squeezed, which
/// thickens them, and not quite evenly either side of silence, which is
/// the warmth of it. A quiet sound comes through as it went in.
fn saturated(input: f32, saturation: f32) -> f32 {
    let drive = 1.0 + DRIVE * saturation;
    let lean = 0.15 * saturation;
    let rest = lean.tanh();
    // What is squeezed is given back in level, as the engineer would
    // turn the tape's output up: a driven tape is thicker, not quieter.
    let makeup = 1.0 + 0.3 * saturation;
    makeup * ((drive * input + lean).tanh() - rest) / (drive * (1.0 - rest * rest))
}

/// The chorus an electric piano is played through: each side is joined by
/// a copy of itself on a delay that drifts, the two sides a quarter turn
/// apart, so that the sound is doubled and moves between them.
struct Chorus {
    lines: [Box<[f32]>; 2],
    write: usize,
    turn: f32,
    sample_rate: f32,
}

impl Chorus {
    /// The delay each copy drifts around, how far it drifts, in seconds,
    /// and how many times a second.
    const DELAY: f32 = 0.009;
    const DEPTH: f32 = 0.0025;
    const RATE: f32 = 0.7;

    fn new(sample_rate: f32) -> Self {
        let size = ((Self::DELAY + Self::DEPTH) * sample_rate) as usize + 4;
        Self {
            lines: [0, 1].map(|_| vec![0.0; size].into_boxed_slice()),
            write: 0,
            turn: 0.0,
            sample_rate,
        }
    }

    /// One frame. `amount`, from `0` to `1`, is how much of the copies is
    /// heard beside the sound itself.
    fn tick(&mut self, input: (f32, f32), amount: f32) -> (f32, f32) {
        let size = self.lines[0].len();
        self.turn = (self.turn + Self::RATE / self.sample_rate).fract();
        let mut out = [input.0, input.1];
        for (side, dry) in [input.0, input.1].into_iter().enumerate() {
            let line = &mut self.lines[side];
            line[self.write] = dry;
            let swing = ((self.turn + 0.25 * side as f32) * TAU).sin();
            let back = (Self::DELAY + Self::DEPTH * swing) * self.sample_rate;
            let whole = back as usize;
            let between = back - whole as f32;
            let at = |frames: usize| line[(self.write + size - frames) % size];
            let copy = at(whole) + (at(whole + 1) - at(whole)) * between;
            // Two voices are louder than one: what is added is partly
            // taken back, so that a chorus is not a way to be louder.
            out[side] = (dry + 0.7 * amount * copy) / (1.0 + 0.3 * amount);
        }
        self.write = (self.write + 1) % size;
        (out[0], out[1])
    }
}

/// The two wobbles of a tape, slow and slower: rate in hertz, and depth
/// as a ratio of pitch (about one cent each). More than that and a held
/// note is heard to waver, which is unsettling rather than warm.
const WOW: [(f32, f64); 2] = [(0.4, 0.0006), (0.09, 0.0008)];

/// A plain synthesised bass: a sine with a little of its octave, a quick
/// rise and a slow fall.
struct Bass {
    tuning: Tuning,
    sample_rate: f64,
    phase: f64,
    step: f64,
    level: f32,
    /// The level the note is rising to, and how fast it then falls.
    peak: f32,
    rise: f32,
    fall: f32,
    hold: u32,
    low: f32,
    low_cut: f32,
    /// A note waiting for its moment: frames to wait, then its values.
    next: Option<(u32, f64, f32, f64)>,
}

impl Bass {
    fn new(sample_rate: f64) -> Self {
        Self {
            tuning: Tuning::EQUAL,
            sample_rate,
            phase: 0.0,
            step: 0.0,
            level: 0.0,
            peak: 0.0,
            rise: (1.0 - (-1.0 / (0.012 * sample_rate)).exp()) as f32,
            fall: 1.0,
            hold: 0,
            low: 0.0,
            low_cut: (1.0 - (-std::f64::consts::TAU * 380.0 / sample_rate).exp()) as f32,
            next: None,
        }
    }

    fn play(&mut self, note: i32, velocity: f32, seconds: f64, late: f64) {
        let hz = 440.0 * 2f64.powf(f64::from(note - 69) / 12.0) * f64::from(self.tuning.bend(note));
        self.next = Some(((late * self.sample_rate) as u32, hz, velocity, seconds));
    }

    fn tick(&mut self) -> f32 {
        if let Some((wait, hz, velocity, seconds)) = self.next {
            if wait == 0 {
                self.step = hz / self.sample_rate;
                self.peak = velocity;
                self.hold = (seconds * self.sample_rate) as u32;
                // Down to a quarter by the end of the note.
                self.fall = 0.25f64.powf(1.0 / (seconds.max(0.05) * self.sample_rate)) as f32;
                self.next = None;
            } else {
                self.next = Some((wait - 1, hz, velocity, seconds));
            }
        }
        if self.hold > 0 {
            self.hold -= 1;
            self.level += (self.peak - self.level) * self.rise;
            self.peak *= self.fall;
        } else {
            // Let go: gone in a tenth of a second.
            self.level -= self.level * self.rise * 0.2;
            if self.level < 1e-5 {
                self.level = 0.0;
                self.low = 0.0;
                return 0.0;
            }
        }
        let angle = self.phase as f32 * TAU;
        let tone = angle.sin() + 0.35 * (2.0 * angle).sin() + 0.12 * (3.0 * angle).sin();
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.low += self.low_cut * (tone * self.level - self.low);
        self.low
    }
}

/// What the band adds to one frame.
/// How wide the band's stereo mix is made for loudspeakers; see the
/// machines'. Less is asked and less allowed: a small band recorded to
/// tape is a narrow sound, and that is part of what it is.
const STEREO_BREADTH: (f32, f32) = (-8.0, 1.4);

/// Where the band is heard from on headphones: the players in front, as
/// from two loudspeakers, and the record's crackle beside the ears.
///
/// The players are placed as the stereo mix they make, not one by one. A
/// written piece's machines are each one sound, and each has a place of
/// its own; the piano here is already a mix, every note set somewhere
/// between left and right. Its two sides placed apart were tried: a note
/// in the middle then reaches each ear twice, and the band measured 4 dB
/// down around 2 kHz and narrower than before. A pair leaves the middle
/// as it is.
struct Stage {
    players: Pair,
    record: Pair,
}

pub(crate) struct BandFrame {
    /// Straight to the listener.
    pub direct: (f32, f32),
    /// Into the reverberation.
    pub send: (f32, f32),
}

/// The recorded drum kit on its own, for whoever has drums to play: the
/// lofi band, and a written piece that asks for it.
pub(crate) struct Kit {
    drums: Sampler,
    /// Which of a drum's two takes was played last, per drum.
    last_take: [usize; 4],
}

impl Kit {
    pub(crate) fn new(sample_rate: f64) -> Self {
        Self {
            drums: Sampler::new(decode(kit()), sample_rate),
            last_take: [0; 4],
        }
    }

    /// Plays one hit. `velocity` picks the recording as well as the
    /// loudness: a drum hit harder is another sound, not the same louder.
    pub(crate) fn play(&mut self, drum: Drum, velocity: f32, late: f64, level: f32) {
        let seat = seat(drum);
        let strength = seat.harder.iter().filter(|at| velocity >= **at).count();
        // Never the same take twice running.
        let take = &mut self.last_take[drum as usize];
        *take = 1 - *take;
        self.drums.play(&Hit {
            sample: seat.first + 2 * strength + *take,
            speed: 1.0,
            gain: level * seat.level * velocity,
            pan: seat.pan,
            late,
            hold: 4.0,
            release: 0.05,
        });
    }

    pub(crate) fn tick(&mut self, drift: f64) -> (f32, f32) {
        self.drums.tick(drift)
    }
}

/// The recorded electric piano on its own, for whoever has notes for it:
/// the lofi band, and a generated part that asks for it.
pub(crate) struct Keys {
    keys: Sampler,
    tuning: Tuning,
}

impl Keys {
    pub(crate) fn new(sample_rate: f64) -> Self {
        Self {
            keys: Sampler::new(
                decode(RHODES.into_iter().flat_map(|(_, soft, firm)| [soft, firm])),
                sample_rate,
            ),
            tuning: Tuning::EQUAL,
        }
    }

    /// Puts the piano in the piece's tuning: a recording is played a
    /// little faster or slower than its note on the keyboard asks.
    pub(crate) fn set_tuning(&mut self, tuning: Tuning) {
        self.tuning = tuning;
    }

    /// Another piano of the same recordings, with notes of its own.
    pub(crate) fn another(&self) -> Self {
        Self {
            keys: self.keys.another(),
            tuning: self.tuning,
        }
    }

    /// Plays one note. `velocity` picks the recording as well as the
    /// loudness: a tine struck harder barks. `release` is the seconds the
    /// note takes to die away once let go.
    pub(crate) fn play(
        &mut self,
        note: i32,
        velocity: f32,
        seconds: f64,
        late: f64,
        release: f64,
        level: f32,
    ) {
        let (index, recorded) = RHODES
            .iter()
            .enumerate()
            .map(|(index, (recorded, _, _))| (index, *recorded))
            .min_by_key(|(_, recorded)| (recorded - note).abs())
            .expect("the Rhodes has recorded notes");
        self.keys.play(&Hit {
            sample: 2 * index + usize::from(velocity >= FIRM_KEY),
            speed: 2f64.powf(f64::from(note - recorded) / 12.0) * f64::from(self.tuning.bend(note)),
            gain: level * velocity,
            // Low notes to the left, high to the right, as from
            // the player's seat.
            pan: ((note - 64) as f32 / 30.0).clamp(-0.5, 0.5),
            late,
            hold: seconds,
            release,
        });
    }

    pub(crate) fn tick(&mut self, drift: f64) -> (f32, f32) {
        self.keys.tick(drift)
    }
}

pub(crate) struct Band {
    rng: Rng,
    sample_rate: f32,
    keys: Keys,
    kit: Kit,
    bass: Bass,
    tone: [Filter; 2],
    wow: [f32; 2],
    drift: f64,
    crackle: Noise,
    crackle_band: [Filter; 2],
    crackle_level: [f32; 2],
    crackle_fade: f32,
    /// How worn the tape and the record are, as the groove says.
    tape: Tape,
    hiss: [Pink; 2],
    chorus: Chorus,
    /// Where the band is heard from, when the piece is for headphones.
    stage: Option<Stage>,
    /// What makes its stereo mix wider, when it is for loudspeakers.
    widen: Widen,
}

/// Decodes embedded recordings. They are part of the crate, so one that
/// does not decode is a build mistake, caught by this module's tests.
fn decode(files: impl IntoIterator<Item = &'static [u8]>) -> Vec<Sample> {
    files
        .into_iter()
        .map(|bytes| Sample::from_wav(bytes).expect("an embedded sample is a valid WAV file"))
        .collect()
}

impl Band {
    /// Puts the piano and the bass in the piece's tuning.
    pub(crate) fn set_tuning(&mut self, tuning: Tuning) {
        self.keys.set_tuning(tuning);
        self.bass.tuning = tuning;
    }

    pub(crate) fn new(mut rng: Rng, sample_rate: f64, tape: Tape) -> Self {
        let rate = sample_rate as f32;
        // The hiss has a stream of chance of its own, so that a tape made
        // to hiss does not change what the band plays.
        let mut grain = Rng::new(0x7A9E_0F15);
        Self {
            tape,
            hiss: [Pink::new(&mut grain), Pink::new(&mut grain)],
            chorus: Chorus::new(rate),
            sample_rate: rate,
            keys: Keys::new(sample_rate),
            kit: Kit::new(sample_rate),
            bass: Bass::new(sample_rate),
            tone: [0, 1].map(|_| Filter::new(tape.tone, 0.6, rate)),
            wow: [rng.unit() as f32, rng.unit() as f32],
            drift: 1.0,
            crackle: Noise::new(&mut rng),
            crackle_band: [0, 1].map(|_| Filter::new(3_200.0, 0.9, rate)),
            crackle_level: [0.0; 2],
            crackle_fade: 0.9,
            stage: None,
            widen: Widen::new(STEREO_BREADTH.0, STEREO_BREADTH.1, rate),
            rng,
        }
    }

    /// Places the band around the listener, for headphones. Without this
    /// it plays in plain stereo, which is what loudspeakers want.
    pub(crate) fn for_headphones(&mut self) {
        let rate = f64::from(self.sample_rate);
        self.stage = Some(Stage {
            players: Pair::new(35.0, rate),
            record: Pair::new(90.0, rate),
        });
    }

    /// Hands one event of the groove to the instrument it is for.
    pub(crate) fn play(&mut self, event: &Event) {
        match *event {
            Event::Key {
                note,
                velocity,
                seconds,
                late,
            } => self
                .keys
                .play(note, velocity, seconds, late, 0.4, KEYS_LEVEL),
            Event::Bass {
                note,
                velocity,
                seconds,
                late,
            } => self.bass.play(note, velocity, seconds, late),
            Event::Drum {
                drum,
                velocity,
                late,
            } => self.kit.play(drum, velocity, late, DRUMS_LEVEL),
        }
    }

    /// Moves the tape and the record forward by `dt` seconds.
    pub(crate) fn control(&mut self, dt: f64) {
        let dt = dt as f32;
        let mut drift = 1.0;
        for (phase, (hertz, depth)) in self.wow.iter_mut().zip(WOW) {
            *phase = (*phase + hertz * dt).fract();
            drift += f64::from(self.tape.wow) * depth * f64::from((*phase * TAU).sin());
        }
        self.drift = drift;
        // A few crackles a second, most of them faint.
        if self.rng.unit() < f64::from(7.0 * dt) {
            let strength = self.rng.unit().powi(3) as f32;
            let side = self.rng.below(2);
            self.crackle_level[side] += strength;
            let milliseconds = self.rng.range(0.6, 2.5) as f32;
            self.crackle_fade = (-1.0 / (milliseconds * 0.001 * self.sample_rate)).exp();
        }
    }

    /// One frame of the band.
    pub(crate) fn tick(&mut self) -> BandFrame {
        let mut keys = self.keys.tick(self.drift);
        if self.tape.chorus > 0.0 {
            keys = self.chorus.tick(keys, self.tape.chorus);
        }
        let drums = self.kit.tick(self.drift);
        let bass = BASS_LEVEL * self.bass.tick();
        let spark = self.crackle.white();

        let played = [keys.0 + drums.0, keys.1 + drums.1];
        let mut direct = [0.0f32; 2];
        let mut players = [0.0f32; 2];
        let mut surface = [0.0f32; 2];
        for side in 0..2 {
            let taped = self.tone[side].tick(played[side]).low;
            let crackle = self.crackle_band[side]
                .tick(spark * self.crackle_level[side])
                .band;
            self.crackle_level[side] *= self.crackle_fade;
            // The bass stays off the driven tape. A deep note is the
            // loudest thing in the band, and squeezed with the rest it
            // is what gives way first: it was heard to break up.
            let mut music = taped;
            if self.tape.saturation > 0.0 {
                music = saturated(music, self.tape.saturation);
            }
            music += bass;
            let mut wear = self.tape.crackle * CRACKLE_LEVEL * crackle;
            if self.tape.hiss > 0.0 {
                wear += self.tape.hiss * HISS_LEVEL * self.hiss[side].tick();
            }
            direct[side] = music + wear;
            players[side] = music;
            surface[side] = wear;
        }
        match &mut self.stage {
            Some(stage) => {
                let music = stage.players.tick(players[0], players[1]);
                let record = stage.record.tick(surface[0], surface[1]);
                direct = [music.0 + record.0, music.1 + record.1];
            }
            // For loudspeakers: the plain mix, widened if it is narrow.
            None => {
                let wide = self.widen.tick(direct[0], direct[1]);
                direct = [wide.0, wide.1];
            }
        }
        BandFrame {
            direct: (direct[0], direct[1]),
            send: (
                KEYS_SEND * keys.0 + DRUMS_SEND * drums.0,
                KEYS_SEND * keys.1 + DRUMS_SEND * drums.1,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The tape as it was before it could be set: a slight wobble, a dull
    /// top, a crackle, and nothing else.
    const AS_BEFORE: Tape = Tape {
        wow: 1.0,
        saturation: 0.0,
        hiss: 0.0,
        crackle: 1.0,
        tone: 7_000.0,
        chorus: 0.0,
    };

    #[test]
    fn a_driven_tape_squeezes_what_is_loud_and_leaves_silence_alone() {
        assert_eq!(saturated(0.0, 0.8), 0.0);
        // A loud sound is held back against a quiet one, more so on a
        // tape driven harder, and never beyond the tape's own ceiling.
        let squeeze = |saturation: f32| saturated(0.6, saturation) / saturated(0.06, saturation);
        assert!(
            squeeze(0.3) < 9.0 && squeeze(0.8) < squeeze(0.3),
            "{}",
            squeeze(0.3)
        );
        for input in [-2.0, -0.5, 0.5, 2.0] {
            assert!(saturated(input, 1.0).abs() < 0.4, "{input}");
        }
        // Not quite the same either side of silence: that is its warmth.
        assert!(saturated(0.5, 0.8) != -saturated(-0.5, 0.8));
        // And a tape that is not driven is not in the way at all.
        let mut clean = Band::new(Rng::new(3), RATE, AS_BEFORE);
        let mut worn = Band::new(
            Rng::new(3),
            RATE,
            Tape {
                saturation: 0.5,
                hiss: 0.5,
                chorus: 0.5,
                ..AS_BEFORE
            },
        );
        // Before a note is played, a worn tape already hisses.
        let (mut quiet, mut hiss) = (0.0f32, 0.0f32);
        for _ in 0..4_800 {
            quiet += clean.tick().direct.0.abs();
            hiss += worn.tick().direct.0.abs();
        }
        assert_eq!(quiet, 0.0);
        assert!(hiss > 0.0 && hiss / 4_800.0 < 0.01, "{hiss}");
    }

    #[test]
    fn a_chorus_doubles_the_sound_and_moves_it_between_the_sides() {
        let mut chorus = Chorus::new(RATE as f32);
        let tone = |frame: usize| (frame as f32 * TAU * 440.0 / RATE as f32).sin();
        // None of it, and the sound passes as it is.
        for frame in 0..100 {
            let dry = tone(frame);
            assert_eq!(chorus.tick((dry, dry), 0.0), (dry, dry));
        }
        // With it, the two sides, fed the same, no longer are the same,
        // and neither is louder than what went in by much.
        let (mut apart, mut peak) = (0.0f32, 0.0f32);
        for frame in 0..96_000 {
            let dry = tone(frame);
            let (left, right) = chorus.tick((dry, dry), 1.0);
            apart += (left - right).abs();
            peak = peak.max(left.abs()).max(right.abs());
        }
        assert!(apart / 96_000.0 > 0.05, "{apart}");
        assert!(peak < 1.35, "{peak}");
    }

    fn loudest(band: &mut Band, seconds: f64) -> f32 {
        let mut peak = 0.0f32;
        for frame in 0..(seconds * RATE) as usize {
            if frame % 32 == 0 {
                band.control(32.0 / RATE);
            }
            let out = band.tick();
            for value in [out.direct.0, out.direct.1, out.send.0, out.send.1] {
                assert!(value.is_finite());
                peak = peak.max(value.abs());
            }
        }
        peak
    }

    #[test]
    fn every_embedded_recording_decodes() {
        let keys = decode(RHODES.into_iter().flat_map(|(_, soft, firm)| [soft, firm]));
        assert_eq!(keys.len(), 2 * RHODES.len());
        // Three strengths of two takes for three drums, and two pedals.
        assert_eq!(decode(kit()).len(), 20);
    }

    #[test]
    fn every_key_is_within_three_semitones_of_a_recorded_note() {
        for note in 45..=88 {
            let nearest = RHODES
                .iter()
                .map(|(recorded, _, _)| (recorded - note).abs())
                .min()
                .unwrap();
            assert!(nearest <= 3, "note {note} is {nearest} semitones away");
        }
    }

    #[test]
    fn each_instrument_sounds_when_played_and_stops_afterwards() {
        let events = [
            Event::Key {
                note: 64,
                velocity: 0.3,
                seconds: 0.5,
                late: 0.0,
            },
            Event::Bass {
                note: 38,
                velocity: 0.45,
                seconds: 0.5,
                late: 0.01,
            },
            Event::Drum {
                drum: Drum::Kick,
                velocity: 0.8,
                late: 0.0,
            },
            Event::Drum {
                drum: Drum::Hat,
                velocity: 0.15,
                late: 0.0,
            },
        ];
        for event in events {
            let mut band = Band::new(Rng::new(1), RATE, AS_BEFORE);
            // Mute the record so that only the instrument is heard.
            band.crackle_level = [0.0; 2];
            let quiet = {
                let mut silent = Band::new(Rng::new(1), RATE, AS_BEFORE);
                loudest(&mut silent, 1.0)
            };
            band.play(&event);
            let sounding = loudest(&mut band, 1.0);
            assert!(
                sounding > quiet + 0.01,
                "{event:?}: {sounding} against {quiet}"
            );
            assert!(sounding < 1.0, "{event:?} peaks at {sounding}");
            loudest(&mut band, 6.0);
            assert!(
                loudest(&mut band, 1.0) < quiet + 0.01,
                "{event:?} never stops"
            );
        }
    }

    /// The recording a drum hit of that strength would be played from.
    fn recording(band: &mut Band, drum: Drum, velocity: f32) -> usize {
        band.play(&Event::Drum {
            drum,
            velocity,
            late: 0.0,
        });
        let seat = seat(drum);
        let strength = seat.harder.iter().filter(|at| velocity >= **at).count();
        seat.first + 2 * strength + band.kit.last_take[drum as usize]
    }

    #[test]
    fn a_harder_hit_uses_a_harder_recording_and_no_take_is_played_twice_running() {
        let mut band = Band::new(Rng::new(1), RATE, AS_BEFORE);
        for drum in [Drum::Kick, Drum::Snare, Drum::Hat] {
            let seat = seat(drum);
            let soft = recording(&mut band, drum, seat.harder[0] * 0.5);
            let firm = recording(&mut band, drum, seat.harder[1] * 1.2);
            assert!(soft < seat.first + 2 && firm >= seat.first + 4, "{drum:?}");
            let again = recording(&mut band, drum, seat.harder[1] * 1.2);
            assert_ne!(firm, again, "{drum:?} repeated a take");
        }
        // Every seat points inside the kit.
        let size = kit().len();
        for drum in [Drum::Kick, Drum::Snare, Drum::Hat, Drum::HatPedal] {
            for velocity in [0.0, 0.1, 0.3, 0.5, 1.0] {
                assert!(recording(&mut band, drum, velocity) < size);
            }
        }
    }
}
