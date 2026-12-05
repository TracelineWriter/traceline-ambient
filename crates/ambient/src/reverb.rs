//! Space: a feedback delay network sized for sustained tones.
//!
//! A reverb built for speech or drums wants short delays, so that echoes
//! pile up fast after a transient. This music has no transients; it has
//! sines held for several seconds, and those expose the opposite weakness:
//! a network with little total delay has few resonances, and a held note
//! either lands on one and booms or falls between two and vanishes. The
//! cure is resonances packed closer than they are wide, which means a lot
//! of delay: sixteen lines of 0.1 to 0.3 seconds, about three seconds in
//! all, against a decay short enough to keep each resonance broad.
//!
//! The lines feed back through a Hadamard matrix, which is orthogonal:
//! with every line's gain below one the network cannot grow, whatever it
//! is fed and however long it runs.
//!
//! Half of the lines breathe: their length moves by a third of a
//! millisecond, each at its own slow rate. A network of fixed lengths has
//! fixed resonances, and a long tail through them takes on a metallic
//! ring; moving the lengths keeps the resonances from ever settling, and
//! detunes each pass through a line by a cent or two, which is the slow
//! chorus heard in a lush reverb. A moving line is read between two
//! samples by a weighted mean of them, which can only lose energy, so the
//! guarantee above holds.

const LINES: usize = 16;

/// Line lengths in seconds, each 7.6 % longer than the one before.
///
/// Not evenly spaced: lengths that grow by the same step all hold a whole
/// number of periods of the note whose period is that step, and the
/// network then rings on it. They once grew by about 12 ms, and a held
/// E2, 82 Hz, came back up to 28 dB louder than it was sent, where its
/// neighbours came back 7 to 20.
const LENGTHS: [f64; LINES] = [
    0.0971, 0.1045, 0.1125, 0.1211, 0.1303, 0.1403, 0.1510, 0.1625, 0.1749, 0.1883, 0.2026, 0.2181, 0.2347, 0.2527, 0.2719, 0.2927,
];

/// The even room: how many of the lines it uses, the length of the
/// shortest in seconds, each 7.6 % longer than the one before as above,
/// the seconds its lines alone would take to absorb 60 dB, and what its
/// answer is raised by to stand where the other room's does.
///
/// The room above absorbs in its lines and is heard at their ends, and a
/// held note comes back by what the lines make of its pitch: from 6 to
/// 24 dB louder than it was sent, semitone by semitone. This one is heard
/// through the matrix, with what is sent: fourteen lines and the two
/// sides make its sixteen, nothing is lost in going round, and what goes
/// in at a pitch comes out at that pitch, all of it. Its tail dies by
/// what leaves for the ears, which fixes its lines: a second and a
/// quarter in all for six seconds of tail. A little is absorbed all the
/// same, or the few resonances that hardly reach the ears would ring for
/// half a minute; with it a held note comes back within 3 dB of any
/// other.
const EVEN_LINES: usize = 14;
const EVEN_SHORTEST: f64 = 0.052;
const EVEN_DECAY_SECONDS: f64 = 25.0;
const EVEN_GAIN: f32 = 6.0;

/// Seconds for the tail to fall by 60 dB at low frequencies.
const DECAY_SECONDS: f64 = 7.0;

/// Above this frequency, in hertz, each pass through a line absorbs more
/// and more: the top of the tail dies first, as in a real room, but late
/// enough to leave it air.
const DAMPING_HERTZ: f64 = 9_000.0;

/// How far a breathing line's length moves either side of its middle, in
/// seconds. It only ever grows from its length at rest, by up to twice
/// this.
const BREATH_SECONDS: f64 = 0.0003;

/// The rate of the slowest breathing line and the step to the next one, in
/// hertz: eight rates from 0.23 to 1 Hz, none a multiple of another.
const BREATH_HERTZ: (f64, f64) = (0.23, 0.11);

/// Seconds the room takes to come to a new amount of that movement.
const SWAY_SECONDS: f64 = 0.5;

/// Whether line `index` breathes: two in four, so each channel has four
/// moving lines and four still ones.
fn breathes(index: usize) -> bool {
    (index / 2).is_multiple_of(2)
}

pub(crate) struct Reverb {
    lines: [Box<[f32]>; LINES],
    /// Where each line is written next.
    position: [usize; LINES],
    /// Each line's length at rest, in frames.
    length: [usize; LINES],
    gain: [f32; LINES],
    damping: f32,
    damped: [f32; LINES],
    /// How far a breathing line moves, in frames.
    breath: f32,
    /// How much of that movement the piece asks for, from `0`, a room
    /// that holds still, to `1`: where it is, where it is going, and how
    /// fast it gets there, so that a change is not heard as a step.
    sway_now: f32,
    sway_goal: f32,
    sway_glide: f32,
    /// Each breathing line's slow oscillator, as a point turning on a
    /// circle, and how far it turns per frame.
    sway: [(f32, f32); LINES],
    turn: [f32; LINES],
    /// Whether this is the even room, and the rate it was made for.
    even: bool,
    sample_rate: f64,
}

/// The seconds of sound a grain of the shimmer is cut from, and the
/// frequency above which what climbs is let go, in hertz, twice over. An
/// octave up, that is 3 kHz and falling fast above it. With the top left
/// open, a held note came back as a thin whistle where the ear is most
/// tender, and each turn round put another above it.
const GRAIN_SECONDS: f64 = 0.085;
const SHIMMER_TOP_HERTZ: f64 = 1_500.0;

/// What is under this frequency does not climb: an octave above a bass is
/// mud, not light.
const SHIMMER_FLOOR_HERTZ: f64 = 250.0;

/// What makes a reverberation shimmer: it gives back what it is fed an
/// octave higher, to be sent round the reverberation again, so that a
/// tail climbs as it dies.
///
/// It reads its own memory twice as fast as it writes it, from two places
/// half a grain apart, each faded in and out as it runs out of memory, so
/// that the two together are always whole.
pub(crate) struct Shimmer {
    memory: [Box<[f32]>; 2],
    position: usize,
    /// How far through its grain the first reader is, in frames.
    grain: usize,
    /// One-pole memories: the top taken off and the bottom, for each side.
    top: [[f32; 2]; 2],
    floor: [f32; 2],
    top_share: f32,
    floor_share: f32,
}

impl Shimmer {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let frames = ((GRAIN_SECONDS * sample_rate) as usize).max(4) & !1;
        let share = |hertz: f64| (1.0 - (-std::f64::consts::TAU * hertz / sample_rate).exp()) as f32;
        Self {
            memory: [0, 1].map(|_| vec![0.0; frames + 1].into_boxed_slice()),
            position: 0,
            grain: 0,
            top: [[0.0; 2]; 2],
            floor: [0.0; 2],
            top_share: share(SHIMMER_TOP_HERTZ).min(1.0),
            floor_share: share(SHIMMER_FLOOR_HERTZ),
        }
    }

    /// One frame in, the same an octave higher out.
    pub(crate) fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        let size = self.memory[0].len();
        let frames = size - 1;
        for (side, input) in [left, right].into_iter().enumerate() {
            let mut kept = input;
            for pole in &mut self.top[side] {
                *pole += self.top_share * (kept - *pole);
                kept = *pole;
            }
            self.floor[side] += self.floor_share * (kept - self.floor[side]);
            self.memory[side][self.position] = kept - self.floor[side];
        }
        let mut out = [0.0f32; 2];
        for reader in 0..2 {
            // A reader starts a whole grain behind and catches up one
            // frame for each frame written: twice the speed, an octave.
            let through = (self.grain + reader * frames / 2) % frames;
            let behind = frames - through;
            let at = (self.position + size - behind) % size;
            let place = through as f32 / frames as f32;
            let fade = (std::f32::consts::PI * place).sin().powi(2);
            for (side, sample) in out.iter_mut().enumerate() {
                *sample += fade * self.memory[side][at];
            }
        }
        self.position = (self.position + 1) % size;
        self.grain = (self.grain + 1) % frames;
        (out[0], out[1])
    }
}

/// The first echoes of a room: when each arrives, in seconds, how strong
/// it is, and whether it comes from the other side. Twelve between 11 and
/// 74 ms, six for each ear, none at a whole multiple of another, weaker as
/// they come later and turned over now and then so that a held tone does
/// not find them all in step.
///
/// The network above gives nothing back before its shortest line, 97 ms:
/// a tail with nothing in front of it, which is a hall heard from nowhere
/// in particular. These are the walls nearest the sound, what tells the
/// ear how far away it stands.
const EARLY: [[(f64, f32, bool); 6]; 2] = [
    [
        (0.0113, 0.80, false),
        (0.0197, -0.62, true),
        (0.0271, 0.55, false),
        (0.0379, 0.45, true),
        (0.0523, -0.36, false),
        (0.0689, 0.28, true),
    ],
    [
        (0.0131, 0.80, false),
        (0.0179, -0.64, true),
        (0.0293, 0.53, false),
        (0.0411, 0.44, true),
        (0.0557, -0.35, false),
        (0.0743, 0.27, true),
    ],
];

/// Above this frequency, in hertz, a wall gives back less and less.
const EARLY_TOP_HERTZ: f64 = 5_000.0;

/// The first echoes of a room, for what is sent to the reverberation:
/// heard only in a piece that asks for its `walls`.
pub(crate) struct Early {
    memory: [Box<[f32]>; 2],
    position: usize,
    /// Each echo of each side: how many frames back, and how strong.
    taps: [[(usize, f32, usize); 6]; 2],
    top: [f32; 2],
    top_share: f32,
}

impl Early {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let frames = |seconds: f64| ((seconds * sample_rate) as usize).max(1);
        let longest = EARLY
            .iter()
            .flatten()
            .map(|tap| frames(tap.0))
            .max()
            .unwrap_or(1);
        Self {
            memory: [0, 1].map(|_| vec![0.0; longest + 1].into_boxed_slice()),
            position: 0,
            taps: [0, 1].map(|side| {
                EARLY[side].map(|(seconds, gain, across)| {
                    (frames(seconds), gain, if across { 1 - side } else { side })
                })
            }),
            top: [0.0; 2],
            top_share: (1.0 - (-std::f64::consts::TAU * EARLY_TOP_HERTZ / sample_rate).exp())
                .min(1.0) as f32,
        }
    }

    /// One frame in, its first echoes out.
    pub(crate) fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        let size = self.memory[0].len();
        self.memory[0][self.position] = left;
        self.memory[1][self.position] = right;
        let mut out = [0.0f32; 2];
        for (side, sample) in out.iter_mut().enumerate() {
            let mut sum = 0.0;
            for (back, gain, from) in self.taps[side] {
                let at = self.position + size - back;
                sum += gain * self.memory[from][if at >= size { at - size } else { at }];
            }
            let top = self.top[side] + self.top_share * (sum - self.top[side]);
            self.top[side] = if top.abs() < 1e-20 { 0.0 } else { top };
            *sample = self.top[side];
        }
        self.position = (self.position + 1) % size;
        (out[0], out[1])
    }
}

fn next_prime(mut n: usize) -> usize {
    loop {
        if n >= 2
            && (2..)
                .take_while(|d| d * d <= n)
                .all(|d| !n.is_multiple_of(d))
        {
            return n;
        }
        n += 1;
    }
}

impl Reverb {
    pub(crate) fn new(sample_rate: f64) -> Self {
        let length = LENGTHS.map(|seconds| next_prime((seconds * sample_rate) as usize));
        let breath = (BREATH_SECONDS * sample_rate) as f32;
        // Room for the longest reach of a breathing line, and the sample
        // beyond it that the reading between samples needs.
        let room = (2.0 * breath).ceil() as usize + 2;
        let mut sway = [(0.0, 1.0); LINES];
        let mut turn = [0.0; LINES];
        let breathing_lines = (0..LINES).filter(|index| breathes(*index));
        for (breathing, index) in breathing_lines.enumerate() {
            let hertz = BREATH_HERTZ.0 + BREATH_HERTZ.1 * breathing as f64;
            turn[index] = (std::f64::consts::TAU * hertz / sample_rate) as f32;
            let start = 0.9 * breathing as f32;
            sway[index] = (start.sin(), start.cos());
        }
        Self {
            lines: std::array::from_fn(|index| {
                let extra = if breathes(index) { room } else { 0 };
                vec![0.0; length[index] + extra].into_boxed_slice()
            }),
            position: [0; LINES],
            length,
            gain: length.map(|length| {
                10f64.powf(-3.0 * length as f64 / sample_rate / DECAY_SECONDS) as f32
            }),
            damping: (1.0 - (-std::f64::consts::TAU * DAMPING_HERTZ / sample_rate).exp()).min(1.0)
                as f32,
            damped: [0.0; LINES],
            breath,
            sway_now: 1.0,
            sway_goal: 1.0,
            sway_glide: (1.0 - (-1.0 / (SWAY_SECONDS * sample_rate)).exp()) as f32,
            sway,
            turn,
            even: false,
            sample_rate,
        }
    }

    /// Makes this the even room, or the usual one again: for a room that
    /// has not sounded yet, since what it holds is let go.
    pub(crate) fn set_even(&mut self, even: bool) {
        if even == self.even {
            return;
        }
        self.even = even;
        let seconds = |index: usize| {
            if even {
                EVEN_SHORTEST * (LENGTHS[1] / LENGTHS[0]).powi(index as i32)
            } else {
                LENGTHS[index]
            }
        };
        let decay = if even {
            EVEN_DECAY_SECONDS
        } else {
            DECAY_SECONDS
        };
        for index in 0..LINES {
            self.length[index] = next_prime((seconds(index) * self.sample_rate) as usize);
            self.gain[index] =
                10f64.powf(-3.0 * self.length[index] as f64 / self.sample_rate / decay) as f32;
            self.lines[index].fill(0.0);
            self.damped[index] = 0.0;
        }
    }

    /// Sets how much the room's lengths move, from `0`, not at all, to
    /// `1`, as they are made to. `at_once` is for a room that has not
    /// sounded yet; otherwise it comes to it over a moment.
    ///
    /// The lengths move so that a long tail does not ring like metal.
    /// The price is paid by a tone that dies in the room: what comes
    /// back of it drifts in and out of step with the tone itself, which
    /// falls and returns by several decibels, and is heard to be played
    /// again. A piece of long dark lines may ask for a room that holds
    /// still.
    pub(crate) fn set_sway(&mut self, amount: f32, at_once: bool) {
        self.sway_goal = amount.clamp(0.0, 1.0);
        if at_once {
            self.sway_now = self.sway_goal;
        }
    }

    /// What line `index` holds from one length ago.
    fn read(&mut self, index: usize) -> f32 {
        let line = &self.lines[index];
        let size = line.len();
        let back = |frames: usize| {
            let at = self.position[index] + size - frames;
            line[if at >= size { at - size } else { at }]
        };
        if self.turn[index] == 0.0 {
            return back(self.length[index]);
        }
        // Turn the oscillator: a rotation by a small angle, which neither
        // grows nor decays over any length of time that matters here.
        let (sine, cosine) = &mut self.sway[index];
        *sine += self.turn[index] * *cosine;
        *cosine -= self.turn[index] * *sine;
        let reach = self.breath * self.sway_now * (1.0 + sine.clamp(-1.0, 1.0));
        let whole = reach as usize;
        let between = reach - whole as f32;
        let near = back(self.length[index] + whole);
        let far = back(self.length[index] + whole + 1);
        near + (far - near) * between
    }

    /// One frame in, one fully wet frame out.
    // Each line is several parallel arrays read at one index: clearer than
    // a zip.
    #[allow(clippy::needless_range_loop)]
    pub(crate) fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.sway_now += (self.sway_goal - self.sway_now) * self.sway_glide;
        if self.even {
            return self.tick_even(left, right);
        }
        let mut taps = [0.0f32; LINES];
        let (mut out_left, mut out_right) = (0.0, 0.0);
        for i in 0..LINES {
            let tap = self.read(i);
            let damped = self.damped[i] + self.damping * (tap - self.damped[i]);
            // A tail left alone decays for ever towards zero; cut it off
            // before the numbers turn denormal and slow.
            self.damped[i] = if damped.abs() < 1e-20 { 0.0 } else { damped };
            taps[i] = self.damped[i] * self.gain[i];
            if i % 2 == 0 {
                out_left += tap;
            } else {
                out_right += tap;
            }
        }
        hadamard(&mut taps);
        for i in 0..LINES {
            let input = if i % 2 == 0 { left } else { right };
            self.lines[i][self.position[i]] = input + taps[i];
            self.position[i] += 1;
            if self.position[i] == self.lines[i].len() {
                self.position[i] = 0;
            }
        }
        (out_left, out_right)
    }
}

impl Reverb {
    /// The even room's frame: what is sent goes through the matrix with
    /// what the lines give back, and what is heard comes out of it.
    #[allow(clippy::needless_range_loop)]
    fn tick_even(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut taps = [0.0f32; LINES];
        for i in 0..EVEN_LINES {
            let tap = self.read(i);
            let damped = self.damped[i] + self.damping * (tap - self.damped[i]);
            self.damped[i] = if damped.abs() < 1e-20 { 0.0 } else { damped };
            taps[i] = self.damped[i] * self.gain[i];
        }
        taps[EVEN_LINES] = left;
        taps[EVEN_LINES + 1] = right;
        hadamard(&mut taps);
        for i in 0..EVEN_LINES {
            self.lines[i][self.position[i]] = taps[i];
            self.position[i] += 1;
            if self.position[i] == self.lines[i].len() {
                self.position[i] = 0;
            }
        }
        (
            EVEN_GAIN * taps[EVEN_LINES],
            EVEN_GAIN * taps[EVEN_LINES + 1],
        )
    }
}

/// In-place fast Walsh–Hadamard transform, scaled to be orthonormal.
fn hadamard(values: &mut [f32; LINES]) {
    let mut span = 1;
    while span < LINES {
        for block in (0..LINES).step_by(span * 2) {
            for i in block..block + span {
                let (a, b) = (values[i], values[i + span]);
                values[i] = a + b;
                values[i + span] = a - b;
            }
        }
        span *= 2;
    }
    for value in values {
        *value *= 0.25;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_echoes_come_before_the_network_answers_and_are_over_by_then() {
        let rate = 48_000.0;
        let mut early = Early::new(rate);
        let shortest = (LENGTHS[0] * rate) as usize;
        let (mut first, mut last, mut energy) = (None, 0, 0.0f64);
        for frame in 0..shortest * 2 {
            let click = if frame == 0 { 1.0 } else { 0.0 };
            let (left, right) = early.tick(click, click);
            if left.abs() + right.abs() > 1e-4 {
                first.get_or_insert(frame);
                last = frame;
            }
            energy += f64::from(left * left + right * right);
        }
        // Nothing for the first hundredth of a second: a wall is not
        // the instrument.
        assert!(first.unwrap() > (0.010 * rate) as usize, "{first:?}");
        assert!(last < shortest, "{last} {shortest}");
        // About as much as went in, a little less for the top it loses.
        assert!((1.0..4.0).contains(&energy), "{energy}");
    }

    /// How much louder than it went in a held sine comes back, in
    /// decibels, once the network has settled on it.
    fn answer(hz: f64, even: bool) -> f64 {
        let rate = 48_000.0;
        let mut reverb = Reverb::new(rate);
        reverb.set_even(even);
        let (mut sent, mut back) = (0.0f64, 0.0f64);
        for frame in 0..(14.0 * rate) as usize {
            let sample = (frame as f64 * hz * std::f64::consts::TAU / rate).sin() as f32;
            let (left, right) = reverb.tick(sample, sample);
            if frame as f64 > 10.0 * rate {
                sent += 2.0 * f64::from(sample * sample);
                back += f64::from(left * left + right * right);
            }
        }
        10.0 * (back / sent).log10()
    }

    #[test]
    #[ignore = "a measure, printed"]
    fn how_unevenly_low_held_notes_come_back() {
        for (name, even, notes) in [
            ("low", false, 36..60),
            ("middle", false, 60..84),
            ("low, even", true, 36..60),
            ("middle, even", true, 60..84),
        ] {
            let answers: Vec<f64> = notes
                .map(|note| answer(440.0 * 2f64.powf((f64::from(note) - 69.0) / 12.0), even))
                .collect();
            let mean = answers.iter().sum::<f64>() / answers.len() as f64;
            let most = answers.iter().copied().fold(f64::MIN, f64::max);
            let least = answers.iter().copied().fold(f64::MAX, f64::min);
            eprintln!("{name}: mean {mean:.1} dB, from {least:.1} to {most:.1}: {answers:.0?}");
        }
    }

    #[test]
    fn the_even_room_gives_back_held_notes_alike() {
        // Eight notes from C2 up, a fourth and a bit apart: the usual
        // room gives them back 12 dB apart, the even one within 3.
        let spread = |even: bool| {
            let answers: Vec<f64> = (0..8)
                .map(|step| answer(65.41 * 2f64.powf(f64::from(step) * 5.3 / 12.0), even))
                .collect();
            let most = answers.iter().copied().fold(f64::MIN, f64::max);
            let least = answers.iter().copied().fold(f64::MAX, f64::min);
            println!("even {even}: {answers:.1?}");
            (most - least, answers.iter().sum::<f64>() / 8.0)
        };
        let (usual, even) = (spread(false), spread(true));
        assert!(even.0 < 4.0, "{}", even.0);
        assert!(usual.0 > 2.0 * even.0, "{} {}", usual.0, even.0);
        // And as loud as the other does, on the whole.
        assert!((usual.1 - even.1).abs() < 3.0, "{} {}", usual.1, even.1);
    }

    #[test]
    fn the_even_room_dies_away() {
        let sample_rate = 8_000.0;
        let mut reverb = Reverb::new(sample_rate);
        reverb.set_even(true);
        reverb.tick(1.0, 1.0);
        let mut loudest_over = |seconds: f64| {
            (0..(seconds * sample_rate) as usize)
                .map(|_| {
                    let (l, r) = reverb.tick(0.0, 0.0);
                    l.abs().max(r.abs())
                })
                .fold(0.0f32, f32::max)
        };
        let early = loudest_over(2.0);
        loudest_over(DECAY_SECONDS);
        let late = loudest_over(1.0);
        assert!(early > 0.0);
        assert!(late < early * 0.02, "early {early}, late {late}");
    }

    #[test]
    fn the_shimmer_gives_back_a_note_an_octave_higher() {
        let rate = 48_000.0;
        let mut shimmer = Shimmer::new(rate);
        // How much of `hz` there is in what comes back of a note at 440.
        let mut heard = Vec::new();
        for frame in 0..(2.0 * rate) as usize {
            let sample = (frame as f64 * 440.0 * std::f64::consts::TAU / rate).sin() as f32;
            let (left, right) = shimmer.tick(sample, sample);
            assert_eq!(left, right);
            if frame as f64 > rate {
                heard.push(left);
            }
        }
        let at = |hz: f64| {
            let (mut sine, mut cosine) = (0.0f64, 0.0f64);
            for (frame, sample) in heard.iter().enumerate() {
                let angle = frame as f64 * hz * std::f64::consts::TAU / rate;
                sine += f64::from(*sample) * angle.sin();
                cosine += f64::from(*sample) * angle.cos();
            }
            (sine * sine + cosine * cosine).sqrt() / heard.len() as f64
        };
        // Its bands, a few hertz wide: grains do not line up to the cycle.
        let around = |hz: f64| (-6..=6).map(|step| at(hz + 2.0 * f64::from(step))).sum::<f64>();
        let (octave, same) = (around(880.0), around(440.0));
        assert!(octave > 0.05, "{octave}");
        assert!(octave > 8.0 * same, "{octave} against {same}");
    }

    #[test]
    fn no_low_note_fits_most_of_the_lines() {
        // A line rings on a note when it holds a whole number of its
        // periods. Sixteen lines taken at random hold one, to within a
        // twelfth of a period, for two or three of them.
        let fitting = |hz: f64| {
            LENGTHS
                .iter()
                .filter(|&&seconds| {
                    let periods = seconds * hz;
                    (periods - periods.round()).abs() < 1.0 / 12.0
                })
                .count()
        };
        let (worst, hz) = (400..4000)
            .map(|tenth| f64::from(tenth) / 10.0)
            .map(|hz| (fitting(hz), hz))
            .max_by_key(|&(count, _)| count)
            .unwrap();
        assert!(worst <= 8, "{worst} lines of {LINES} ring on {hz} Hz");
    }

    #[test]
    fn the_feedback_matrix_preserves_energy() {
        let mut values: [f32; LINES] = std::array::from_fn(|i| (i as f32 * 0.37).sin());
        let before: f32 = values.iter().map(|v| v * v).sum();
        hadamard(&mut values);
        let after: f32 = values.iter().map(|v| v * v).sum();
        assert!((before - after).abs() < 1e-4, "{before} -> {after}");
    }

    #[test]
    fn an_impulse_dies_away() {
        let sample_rate = 8_000.0;
        let mut reverb = Reverb::new(sample_rate);
        reverb.tick(1.0, 1.0);
        let mut loudest_over = |seconds: f64| {
            (0..(seconds * sample_rate) as usize)
                .map(|_| {
                    let (l, r) = reverb.tick(0.0, 0.0);
                    l.abs().max(r.abs())
                })
                .fold(0.0f32, f32::max)
        };
        let early = loudest_over(2.0);
        loudest_over(DECAY_SECONDS);
        let late = loudest_over(1.0);
        assert!(early > 0.0);
        assert!(late < early * 0.01, "early {early}, late {late}");
    }

    #[test]
    fn a_room_that_holds_still_leaves_a_dying_note_alone() {
        // A note of eight seconds that dies away, and what is heard of
        // it with as much again from the room: how far it comes back.
        let back = |sway: Option<f32>| -> f64 {
            let mut reverb = Reverb::new(48_000.0);
            if let Some(sway) = sway {
                reverb.set_sway(sway, true);
            }
            let mut heard = Vec::with_capacity(2 * 8 * 48_000);
            for frame in 0..8 * 48_000 {
                let seconds = frame as f64 / 48_000.0;
                let note = (0.2
                    * (-0.35 * seconds).exp()
                    * (seconds * 392.0 * std::f64::consts::TAU).sin())
                    as f32;
                let (left, right) = reverb.tick(note, note);
                heard.extend([note + left, note + right]);
            }
            crate::levels::comes_back(&heard, 48_000, 1.0, 7.5)
        };
        // As it is made, the room moves, and the note with it.
        let moving = back(None);
        assert!(moving > 1.5, "{moving}");
        // Asked for all of its movement, it is the same room to the bit.
        assert_eq!(back(Some(1.0)), moving);
        // Held still, it leaves the note to die as it does alone.
        let still = back(Some(0.0));
        assert!(still < 0.5, "{still}");
    }

    #[test]
    fn breathing_lines_never_make_the_network_grow() {
        let sample_rate = 8_000.0;
        let mut reverb = Reverb::new(sample_rate);
        let mut state = 1u32;
        let mut loudest = 0.0f32;
        // A minute of full-scale noise: far longer than the decay, so the
        // network is as full as it can get.
        for _ in 0..60 * sample_rate as usize {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = state as i32 as f32 / 2_147_483_648.0;
            let (l, r) = reverb.tick(noise, -noise);
            assert!(l.is_finite() && r.is_finite());
            loudest = loudest.max(l.abs()).max(r.abs());
        }
        assert!(loudest < 60.0, "peak {loudest}");
        // The oscillators are still on their circle.
        for (index, (sine, cosine)) in reverb.sway.iter().enumerate() {
            if breathes(index) {
                let radius = (sine * sine + cosine * cosine).sqrt();
                assert!((0.9..1.1).contains(&radius), "line {index}: {radius}");
            }
        }
    }

    #[test]
    fn a_breathing_line_reaches_no_further_than_its_buffer() {
        for sample_rate in [8_000.0, 44_100.0, 96_000.0, 384_000.0] {
            let mut reverb = Reverb::new(sample_rate);
            // Ten seconds of turning covers every rate's full swing.
            for _ in 0..(10.0 * sample_rate) as usize {
                reverb.tick(0.1, 0.1);
            }
        }
    }

    /// The correlation between the two outputs for a given input.
    fn width_of(mut input: impl FnMut(usize) -> (f32, f32)) -> f64 {
        let sample_rate = 48_000.0;
        let mut reverb = Reverb::new(sample_rate);
        let (mut ll, mut rr, mut lr) = (0.0f64, 0.0f64, 0.0f64);
        for frame in 0..20 * sample_rate as usize {
            let (x, y) = input(frame);
            let (l, r) = reverb.tick(x, y);
            let (l, r) = (f64::from(l), f64::from(r));
            ll += l * l;
            rr += r * r;
            lr += l * r;
        }
        lr / (ll * rr).sqrt()
    }

    #[test]
    fn a_centred_sound_comes_back_wide_but_not_opposed() {
        // Noise has no fixed pitch, so this measures the network itself.
        // A held tone would not: each frequency comes back with its own
        // fixed phase in each ear, anywhere from the same to opposite.
        let mut state = 7u32;
        let noise = width_of(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let x = state as i32 as f32 / 2_147_483_648.0;
            (x, x)
        });
        assert!(noise.abs() < 0.15, "correlation {noise}");
    }
}
