//! Texture: the sounding voices.
//!
//! A [`Tone`] is the oscillator: two slightly detuned copies of a sum of
//! six harmonics. Harmonics summed from sines cannot alias, which keeps the
//! sound clean at any sample rate without an oversampled filter.
//!
//! A [`Timbre`] is what keeps that sum from sounding like an organ stop. A
//! held note on a real instrument is never still: its upper harmonics open
//! after the fundamental and close before it, each one wavers on its own,
//! and the pitch itself floats by a few cents. The timbre owns those three
//! motions and hands the oscillator a fresh set of harmonic levels.
//!
//! A [`LoopVoice`] is one of Eno's tape loops: a note, then silence, on a
//! period of its own. It adds the last thing a bare tone lacks, a breath of
//! filtered noise that swells with the attack.

use crate::conductor::Notes;
use crate::dsp::{Filter, Noise};
use crate::instrument::{Instrument, Outboard, Voicing};
use crate::rng::Rng;
use crate::score::LoopVoiceSpec;
use crate::spatial::Orbit;
use crate::tuning::Tuning;
use std::f32::consts::TAU;

pub(crate) const PARTIALS: usize = 6;

/// How fast the harmonic levels follow their targets, per frame.
const LEVEL_GLIDE: f32 = 0.004;

/// How far a part's `brightness` reaches: the setting is raised to this
/// power before it scales how fast the harmonics fall away, so that its
/// two ends are heard as dark and as bright rather than as a shade.
const BRIGHTNESS_REACH: f32 = 2.0;

/// The most a part can open its harmonics: above `1` each is stronger
/// than the one below it would let it be, which is where a tone turns
/// from bright to harsh.
const BRIGHTEST: f32 = 1.5;

/// Seconds a vibrato takes to come in once a note is held.
const VIBRATO_ONSET: f32 = 0.7;

/// Seconds a struck note takes to reach its full strength.
const STRIKE_SECONDS: f64 = 0.004;

/// How far a struck note has died away by the end of its hold: 30 dB.
const STRUCK_FLOOR: f64 = 0.0316;

pub(crate) fn midi_to_hz(note: i32) -> f64 {
    440.0 * 2f64.powf((note - 69) as f64 / 12.0)
}

pub(crate) struct Tone {
    phase: [f64; 2],
    /// Cycles per frame of each copy, before the pitch floats.
    centre: [f64; 2],
    step: [f64; 2],
    detune_cents: f64,
}

impl Tone {
    pub(crate) fn new(detune_cents: f64) -> Self {
        Self {
            phase: [0.0, 0.25],
            centre: [0.0; 2],
            step: [0.0; 2],
            detune_cents,
        }
    }

    pub(crate) fn set_frequency(&mut self, hz: f64, sample_rate: f64) {
        let ratio = 2f64.powf(self.detune_cents / 1200.0);
        self.centre = [hz / ratio / sample_rate, hz * ratio / sample_rate];
        self.step = self.centre;
    }

    /// Bends both copies by `ratio` around their set frequency.
    fn float(&mut self, ratio: f64) {
        self.step = [self.centre[0] * ratio, self.centre[1] * ratio];
    }

    /// One frame: the two detuned copies, each the sum of the harmonics at
    /// the given levels.
    pub(crate) fn tick(&mut self, levels: &[f32; PARTIALS]) -> (f32, f32) {
        let out = (
            harmonics(self.phase[0], levels),
            harmonics(self.phase[1], levels),
        );
        for (phase, step) in self.phase.iter_mut().zip(self.step) {
            *phase += step;
            if *phase >= 1.0 {
                *phase -= 1.0;
            }
        }
        out
    }
}

/// The sum of `sin(k × angle)` at the given levels. Only the first sine and
/// cosine are computed; each further harmonic follows from the two before
/// it (`sin((k+1)a) = 2 cos(a) sin(ka) − sin((k−1)a)`).
fn harmonics(phase: f64, levels: &[f32; PARTIALS]) -> f32 {
    let (sine, cosine) = (phase as f32 * TAU).sin_cos();
    let twice = 2.0 * cosine;
    let (mut before, mut current) = (0.0f32, sine);
    let mut sum = levels[0] * sine;
    for level in &levels[1..] {
        let next = twice * current - before;
        before = current;
        current = next;
        sum += level * next;
    }
    sum
}

/// A slow sine advanced at control rate.
#[derive(Clone, Copy)]
struct Sway {
    phase: f32,
    rate: f32,
}

impl Sway {
    fn new(rng: &mut Rng, min_period: f64, max_period: f64) -> Self {
        Self {
            phase: rng.unit() as f32,
            rate: (1.0 / rng.range(min_period, max_period)) as f32,
        }
    }

    fn advance(&mut self, dt: f32) -> f32 {
        self.phase = (self.phase + self.rate * dt).fract();
        (self.phase * TAU).sin()
    }
}

/// The life inside a held note: see the module's introduction.
pub(crate) struct Timbre {
    waver: [Sway; PARTIALS],
    float: [Sway; 2],
    /// How open each harmonic is, `0` to `1`.
    open: [f32; PARTIALS],
    target: [f32; PARTIALS],
    now: [f32; PARTIALS],
    /// How many harmonics fit under the highest frequency the sample rate
    /// can carry; the rest stay silent rather than fold back.
    audible: usize,
    /// What the instrument is made of.
    voicing: &'static Voicing,
    /// The vibrato: its rate in hertz and its depth as a ratio.
    vibrato: (f32, f64),
    /// Where the vibrato is in its cycle, and how far it has come in.
    vibrato_phase: f32,
    vibrato_depth: f32,
}

impl Timbre {
    pub(crate) fn new(rng: &mut Rng, instrument: Instrument) -> Self {
        Self {
            waver: std::array::from_fn(|_| Sway::new(rng, 3.0, 11.0)),
            float: [Sway::new(rng, 5.0, 9.0), Sway::new(rng, 9.0, 14.0)],
            open: [0.0; PARTIALS],
            target: [0.0; PARTIALS],
            now: [0.0; PARTIALS],
            audible: PARTIALS,
            voicing: instrument.voicing(),
            vibrato: instrument.voicing().vibrato,
            vibrato_phase: 0.0,
            vibrato_depth: 0.0,
        }
    }

    /// Gives the note a vibrato other than its instrument's.
    fn set_vibrato(&mut self, vibrato: (f32, f64)) {
        self.vibrato = vibrato;
    }

    /// A note is struck: every harmonic is there at once, and from then
    /// on they close, the highest first.
    fn strike(&mut self) {
        self.open = [1.0; PARTIALS];
    }

    pub(crate) fn tune(&mut self, hz: f64, sample_rate: f64) {
        self.audible = ((0.45 * sample_rate / hz) as usize).clamp(1, PARTIALS);
    }

    /// Moves the timbre forward by `dt` seconds. `sounding` says whether
    /// the note is being held, which is what opens the upper harmonics.
    /// Returns the ratio by which the pitch currently floats.
    pub(crate) fn control(&mut self, dt: f32, brightness: f32, sounding: bool) -> f64 {
        let gate = if sounding { 1.0 } else { 0.0 };
        let mut strength = 1.0;
        for k in 0..PARTIALS {
            let order = k as f32;
            // Higher harmonics open later and close sooner.
            let seconds = if sounding {
                0.3 + 0.45 * order
            } else {
                2.4 / (1.0 + 0.5 * order)
            };
            self.open[k] += (gate - self.open[k]) * (dt / seconds).min(1.0);
            let open = if k == 0 { 1.0 } else { self.open[k] };
            let waver = 1.0 + self.voicing.waver[k] * self.waver[k].advance(dt);
            self.target[k] = if k < self.audible {
                self.voicing.harmonics[k] * strength * open * waver
            } else {
                0.0
            };
            strength *= brightness;
        }
        let float = 0.6 * self.float[0].advance(dt) + 0.4 * self.float[1].advance(dt);
        let ratio = 1.0 + self.voicing.float * f64::from(float);
        let (rate, depth) = self.vibrato;
        if depth <= 0.0 {
            return ratio;
        }
        // A player lets a note settle before it starts to sing.
        self.vibrato_depth += (gate - self.vibrato_depth) * (dt / VIBRATO_ONSET).min(1.0);
        self.vibrato_phase = (self.vibrato_phase + rate * dt).fract();
        let sway = f64::from(self.vibrato_depth * (self.vibrato_phase * TAU).sin());
        ratio * (1.0 + depth * sway)
    }

    /// The harmonic levels for this frame.
    fn levels(&mut self) -> &[f32; PARTIALS] {
        for (now, target) in self.now.iter_mut().zip(self.target) {
            *now += (target - *now) * LEVEL_GLIDE;
        }
        &self.now
    }
}

/// A tone with its timbre: all a sustained layer such as the drone needs.
pub(crate) struct Sustained {
    tone: Tone,
    timbre: Timbre,
}

impl Sustained {
    pub(crate) fn new(
        rng: &mut Rng,
        hz: f64,
        detune_cents: f64,
        sample_rate: f64,
        instrument: Instrument,
    ) -> Self {
        let mut tone = Tone::new(detune_cents);
        tone.set_frequency(hz, sample_rate);
        let mut timbre = Timbre::new(rng, instrument);
        timbre.tune(hz, sample_rate);
        Self { tone, timbre }
    }

    /// Moves it to another pitch, at once: for a layer that is silent
    /// when it is asked. Allocation-free.
    pub(crate) fn retune(&mut self, hz: f64, sample_rate: f64) {
        self.tone.set_frequency(hz, sample_rate);
        self.timbre.tune(hz, sample_rate);
    }

    pub(crate) fn control(&mut self, dt: f32, brightness: f32) {
        let ratio = self.timbre.control(dt, brightness, true);
        self.tone.float(ratio);
    }

    pub(crate) fn tick(&mut self) -> (f32, f32) {
        self.tone.tick(self.timbre.levels())
    }
}

pub(crate) struct LoopVoice {
    /// Where the piece puts each of the twelve notes.
    pub(crate) tuning: Tuning,
    tone: Tone,
    timbre: Timbre,
    breath: Noise,
    breath_band: Filter,
    breath_level: f32,
    pub(crate) target: f32,
    pub(crate) notes: Notes,
    pub(crate) loop_index: usize,
    pub(crate) part: usize,
    /// The steps its notes wait for, `0` for none; see `Part::grid`.
    pub(crate) grid: usize,
    /// Whether its loop has come round and its note waits for the grid.
    pub(crate) waiting: bool,
    pub(crate) shyness: f64,
    level: f64,
    period: u64,
    countdown: u64,
    hold: u64,
    gate: u64,
    envelope: f32,
    attack: f32,
    release: f32,
    amplitude: f32,
    left: f32,
    right: f32,
    orbit: Option<Orbit>,
    /// What the instrument is made of.
    voicing: &'static Voicing,
    /// Who plays the note, when the voice itself does not.
    pub(crate) outboard: Option<Outboard>,
    /// What an outboard player needs to know of the note.
    pub(crate) note_level: f32,
    pub(crate) hold_seconds: f64,
    pub(crate) attack_seconds: f64,
    pub(crate) release_seconds: f64,
    /// How the part sets its instrument: brighter or darker, more breath
    /// or less; `1` leaves it as it is made.
    brightness: f32,
    breathiness: f32,
    /// For a struck note: whether it has reached its full strength, and
    /// what is left of it each frame after that.
    peaked: bool,
    ring: f32,
    strike: f32,
    /// The partials that are not harmonics: where each is in its cycle,
    /// its cycles per frame, and how much of it is left.
    overtone_phase: [f32; 3],
    overtone_step: [f32; 3],
    overtone_left: [f32; 3],
}

/// The per-frame coefficient of a one-pole smoother with that time constant.
fn smoothing(seconds: f64, sample_rate: f64) -> f32 {
    (1.0 - (-1.0 / (seconds * sample_rate)).exp()) as f32
}

impl LoopVoice {
    pub(crate) fn new(spec: &LoopVoiceSpec, sample_rate: f64) -> Self {
        let rng = &mut Rng::new(spec.seed);
        let mut timbre = Timbre::new(rng, spec.instrument);
        if let Some(vibrato) = spec.vibrato {
            timbre.set_vibrato(vibrato);
        }
        let period = ((spec.period_seconds * sample_rate) as u64).max(1);
        let angle = (spec.pan + 1.0) * std::f64::consts::FRAC_PI_4;
        Self {
            tuning: Tuning::EQUAL,
            tone: Tone::new(spec.detune_cents),
            timbre,
            breath: Noise::new(rng),
            breath_band: Filter::new(1_000.0, 1.2, sample_rate as f32),
            breath_level: 0.0,
            target: spec.target,
            notes: spec.notes,
            loop_index: spec.loop_index,
            part: spec.part,
            grid: spec.grid,
            waiting: false,
            shyness: spec.shyness,
            level: spec.level,
            period,
            countdown: ((spec.offset * period as f64) as u64).min(period - 1),
            hold: (spec.hold_seconds * sample_rate) as u64,
            gate: 0,
            envelope: 0.0,
            attack: smoothing(spec.attack_seconds, sample_rate),
            release: smoothing(spec.release_seconds, sample_rate),
            amplitude: 0.0,
            left: angle.cos() as f32,
            right: angle.sin() as f32,
            orbit: spec
                .orbit
                .map(|(turn, speed)| Orbit::new(turn, speed, sample_rate)),
            voicing: spec.instrument.voicing(),
            outboard: spec.instrument.outboard(),
            note_level: spec.level as f32,
            hold_seconds: spec.hold_seconds,
            attack_seconds: spec.attack_seconds,
            release_seconds: spec.release_seconds,
            // Felt evenly: half is clearly dark, twice clearly bright.
            brightness: spec.brightness.powf(BRIGHTNESS_REACH),
            breathiness: spec.breath,
            peaked: false,
            // Down to the floor by the end of the hold.
            ring: (STRUCK_FLOOR.ln() / (spec.hold_seconds * sample_rate).max(1.0)).exp() as f32,
            strike: smoothing(STRIKE_SECONDS, sample_rate),
            overtone_phase: [0.0; 3],
            overtone_step: [0.0; 3],
            overtone_left: [0.0; 3],
        }
    }

    /// Counts one frame of the loop; `true` on the frame the loop comes
    /// round, which is the only moment a note may start.
    pub(crate) fn at_loop_point(&mut self) -> bool {
        if self.countdown == 0 {
            self.countdown = self.period - 1;
            true
        } else {
            self.countdown -= 1;
            false
        }
    }

    /// The frames to count before the loop comes round: none on the
    /// frame it does.
    pub(crate) fn frames_to_loop_point(&self) -> u64 {
        self.countdown
    }

    /// Counts `frames` at once, as `at_loop_point` does one by one; never
    /// more than `frames_to_loop_point` says, so that no turn is missed.
    pub(crate) fn count(&mut self, frames: u64) {
        self.countdown -= frames.min(self.countdown);
    }

    /// Moves the voice's slow parts forward by `dt` seconds: its timbre,
    /// the float of its pitch, and its orbit if it has one.
    pub(crate) fn control(&mut self, dt: f64, brightness: f32) {
        // A struck note is let go the moment it is struck.
        let held = self.gate > 0 && !self.voicing.struck;
        let brightness = (brightness * self.brightness).min(BRIGHTEST);
        let ratio = self.timbre.control(dt as f32, brightness, held);
        self.tone.float(ratio);
        if let Some(orbit) = &mut self.orbit {
            orbit.advance(dt);
        }
    }

    /// Starts the loop's note. `gain` is what the section makes of the
    /// part's level, `1` leaving it as it is.
    pub(crate) fn start(&mut self, note: i32, sample_rate: f64, gain: f32) {
        let hz = midi_to_hz(note) * f64::from(self.tuning.bend(note));
        self.tone.set_frequency(hz, sample_rate);
        self.timbre.tune(hz, sample_rate);
        // The breath sits above the note, like air across a pipe.
        let breath_hz = (self.voicing.breath_pitch * hz as f32).min(0.4 * sample_rate as f32);
        self.breath_band.set(breath_hz, 1.2, sample_rate as f32);
        // Equal amplitude makes high notes pierce: lean them back a little.
        self.amplitude =
            gain * self.voicing.level * (self.level * (220.0 / hz).powf(0.35).min(1.6)) as f32;
        self.gate = self.hold;
        if self.voicing.struck {
            self.peaked = false;
            self.timbre.strike();
            for (index, (ratio, _)) in self.voicing.overtones.into_iter().enumerate() {
                let step = ratio * (hz / sample_rate) as f32;
                // One the sample rate cannot carry stays silent.
                self.overtone_step[index] = if step < 0.45 { step } else { 0.0 };
                self.overtone_left[index] = 1.0;
            }
        }
    }

    /// One frame of the partials that are not harmonics. Each dies away
    /// faster than the one before, so a struck note starts bright and
    /// ends as its fundamental alone.
    fn overtones(&mut self) -> f32 {
        let mut sum = 0.0;
        let mut fade = self.ring;
        for (index, (_, level)) in self.voicing.overtones.into_iter().enumerate() {
            fade *= self.ring * self.ring;
            let step = self.overtone_step[index];
            if step <= 0.0 || level <= 0.0 {
                continue;
            }
            let phase = &mut self.overtone_phase[index];
            *phase = (*phase + step).fract();
            self.overtone_left[index] *= fade;
            sum += level * self.overtone_left[index] * (*phase * TAU).sin();
        }
        sum
    }

    pub(crate) fn tick(&mut self) -> (f32, f32) {
        // The breath peaks while the note is half risen, then leaves a
        // trace under the held tone.
        let breath_target;
        if self.gate > 0 && self.voicing.struck {
            self.gate -= 1;
            if self.peaked {
                self.envelope *= self.ring;
            } else {
                self.envelope += (1.0 - self.envelope) * self.strike;
                self.peaked = self.envelope > 0.98;
            }
            // The mallet, or the nail on the string: a burst at the start.
            breath_target = if self.peaked { 0.0 } else { 3.0 };
        } else if self.gate > 0 {
            self.gate -= 1;
            self.envelope += (1.0 - self.envelope) * self.attack;
            breath_target = 4.0 * self.envelope * (1.0 - self.envelope) + 0.1 * self.envelope;
        } else {
            self.envelope -= self.envelope * self.release;
            breath_target = 0.1 * self.envelope;
            if self.envelope < 1e-6 {
                // Fully faded: stop here rather than decay into denormals.
                self.envelope = 0.0;
                self.breath_level = 0.0;
                return (0.0, 0.0);
            }
        }
        self.breath_level += (breath_target - self.breath_level) * self.attack;
        let breath = self.voicing.breath
            * self.breathiness
            * self.breath_level
            * self.breath_band.tick(self.breath.white()).band;

        let (a, b) = self.tone.tick(self.timbre.levels());
        let overtones = if self.voicing.struck {
            self.overtones()
        } else {
            0.0
        };
        let (a, b) = (
            self.envelope * (a + overtones) + breath,
            self.envelope * (b + overtones) + breath,
        );
        if let Some(orbit) = &mut self.orbit {
            return orbit.tick(self.amplitude * 0.8 * (a + b));
        }
        (
            self.amplitude * self.left * (a + 0.4 * b),
            self.amplitude * self.right * (b + 0.4 * a),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recurrence_matches_six_real_sines() {
        let levels = [1.0, 0.5, 0.3, 0.2, 0.13, 0.09];
        for step in 0..1_000 {
            let phase = step as f64 / 1_000.0;
            let angle = phase as f32 * TAU;
            let direct: f32 = levels
                .iter()
                .enumerate()
                .map(|(k, level)| level * ((k + 1) as f32 * angle).sin())
                .sum();
            assert!((harmonics(phase, &levels) - direct).abs() < 1e-4);
        }
    }

    #[test]
    fn harmonics_the_sample_rate_cannot_carry_stay_silent() {
        let mut timbre = Timbre::new(&mut Rng::new(3), Instrument::Pad);
        // 1 kHz at 8 kHz: only the first three harmonics sit below 3.6 kHz.
        timbre.tune(1_000.0, 8_000.0);
        for _ in 0..2_000 {
            timbre.control(0.01, 1.0, true);
        }
        assert!(timbre.target[..3].iter().all(|level| *level > 0.0));
        assert!(timbre.target[3..].iter().all(|level| *level == 0.0));
    }

    #[test]
    fn upper_harmonics_open_after_the_note_starts_and_close_after_it_ends() {
        let mut timbre = Timbre::new(&mut Rng::new(3), Instrument::Pad);
        timbre.tune(220.0, 48_000.0);
        timbre.control(0.01, 0.8, true);
        // The fundamental is there at once; the sixth harmonic is not yet.
        assert!(timbre.target[0] > 0.8);
        assert!(timbre.open[5] < 0.05);
        for _ in 0..1_000 {
            timbre.control(0.01, 0.8, true);
        }
        assert!(timbre.open[5] > 0.9);
        for _ in 0..1_000 {
            timbre.control(0.01, 0.8, false);
        }
        assert!(timbre.open[5] < 0.05);
    }

    /// One loop voice on an instrument, started on A 440 and held for a
    /// second: its samples (left side) over `seconds`.
    fn note(instrument: Instrument, seconds: f64) -> Vec<f32> {
        const RATE: f64 = 48_000.0;
        let spec = LoopVoiceSpec {
            loop_index: 0,
            part: 0,
            grid: 0,
            instrument,
            stand_in: None,
            brightness: 1.0,
            breath: 1.0,
            vibrato: None,
            target: 69.0,
            notes: Notes::Consonant,
            level: 0.2,
            shyness: 0.0,
            period_seconds: 60.0,
            offset: 0.0,
            hold_seconds: 1.0,
            attack_seconds: 0.3,
            release_seconds: 0.5,
            detune_cents: 3.0,
            pan: 0.0,
            orbit: None,
            seed: 5,
        };
        let mut voice = LoopVoice::new(&spec, RATE);
        voice.start(69, RATE, 1.0);
        (0..(seconds * RATE) as usize)
            .map(|frame| {
                if frame % 32 == 0 {
                    voice.control(32.0 / RATE, 0.6);
                }
                voice.tick().0
            })
            .collect()
    }

    fn loudest(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
    }

    #[test]
    fn every_instrument_sounds_stays_bounded_and_falls_silent() {
        for (name, instrument) in Instrument::NAMED {
            // The outboard ones are not the voice's to play.
            if instrument.outboard().is_some() {
                continue;
            }
            let out = note(instrument, 12.0);
            assert!(out.iter().all(|sample| sample.is_finite()), "{name}");
            let peak = loudest(&out);
            assert!(peak > 0.02 && peak < 1.0, "{name}: {peak}");
            // Long after its hold and its release, nothing is left.
            assert_eq!(loudest(&out[out.len() - 4_800..]), 0.0, "{name}");
        }
    }

    #[test]
    fn a_struck_note_is_there_at_once_and_a_held_one_rises() {
        // The first 20 ms against the stretch around half a second.
        let early = |instrument| loudest(&note(instrument, 1.0)[..960]);
        let later = |instrument| loudest(&note(instrument, 1.0)[21_600..26_400]);
        for struck in [Instrument::Glass, Instrument::Pluck] {
            assert!(early(struck) > later(struck), "{struck:?} did not die away");
        }
        for held in [
            Instrument::Pad,
            Instrument::Strings,
            Instrument::Flute,
            Instrument::Reed,
        ] {
            assert!(early(held) < 0.5 * later(held), "{held:?} did not rise");
        }
    }

    #[test]
    fn the_pad_is_the_sound_the_voice_always_had() {
        // The palette's first entry is the constants this module used to
        // hold: the ambient style depends on it bit for bit.
        let pad = Instrument::Pad.voicing();
        assert_eq!(pad.harmonics, [1.0, 0.5, 0.3, 0.2, 0.13, 0.09]);
        assert_eq!(pad.waver, [0.08, 0.35, 0.45, 0.5, 0.55, 0.6]);
        assert_eq!(
            (pad.breath, pad.breath_pitch, pad.float),
            (0.1, 2.0, 0.0015)
        );
        assert_eq!((pad.vibrato.1, pad.struck, pad.level), (0.0, false, 1.0));
    }

    #[test]
    fn the_pitch_floats_by_a_few_cents_at_most() {
        let mut timbre = Timbre::new(&mut Rng::new(3), Instrument::Pad);
        let (mut low, mut high) = (1.0f64, 1.0f64);
        for _ in 0..20_000 {
            let ratio = timbre.control(0.01, 0.5, true);
            low = low.min(ratio);
            high = high.max(ratio);
        }
        let cents = |ratio: f64| 1200.0 * ratio.log2();
        assert!(cents(high) > 1.0 && cents(high) < 3.0);
        assert!(cents(low) < -1.0 && cents(low) > -3.0);
    }
}
