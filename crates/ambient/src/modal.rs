//! Struck things: bars, tines, bowls and skins, made as they sound.
//!
//! A struck object rings at a few frequencies of its own, its *modes*,
//! each dying away at its own pace. What strikes it is a short push: the
//! softer the mallet, the longer the push, and the fewer of the high modes
//! it wakes. That is the whole of this module: a [`Body`] is a table of
//! modes and a mallet, and a [`Struck`] note is one push sent through one
//! resonator a mode.
//!
//! Nothing here is drawn by chance from the engine's own stream: the
//! little noise a blow carries comes from a stream of its own, so that an
//! instrument added to a piece never shifts what the others play.

use crate::dsp::Noise;
use crate::groove::Drum;
use crate::rng::Rng;
use crate::tuning::Tuning;
use std::f32::consts::{PI, TAU};

/// How many modes a body may have.
const MODES: usize = 6;

/// A mode: its frequency as a multiple of the note's, how strongly a blow
/// wakes it, and how long it rings against the lowest one.
type Mode = (f32, f32, f32);

const NO_MODE: Mode = (0.0, 0.0, 0.0);

/// What a struck instrument is made of.
#[derive(Debug, PartialEq)]
pub(crate) struct Body {
    modes: [Mode; MODES],
    /// How long the blow lasts at a middling strength, in cycles of the
    /// note: the hardness of the mallet. A long push leaves the high
    /// modes asleep; a push of one cycle wakes nothing above the note.
    blow: f32,
    /// How much of the blow is noise rather than a clean push: skin under
    /// a hand, against a mallet on a bar.
    rough: f32,
    /// How much of the blow is heard as it is, beside what it wakes: the
    /// slap of a hand on a skin. A mallet on a bar has none.
    slap: f32,
    /// How long the lowest mode rings, as a share of the time the part
    /// gives a note: wood is short, metal long. At `1` the note has all
    /// but died when that time is up.
    ring: f32,
    /// How loud it is against the engine's other instruments at the same
    /// level, set by measuring the same part on each.
    level: f32,
    /// How far above its pitch it starts, as a share of it: a skin struck
    /// is stretched by the blow, and comes down to its pitch as it
    /// settles. A bar or a bowl has none.
    bend: f32,
    /// The noise that goes on after the blow: the wires under a snare
    /// drum, the wash of a cymbal. How much of it there is, how long it
    /// lasts against the lowest mode, and the hertz under which it is
    /// taken away. Most bodies have none.
    hiss: Hiss,
    /// The metal of a cymbal, which is neither modes nor noise. Most
    /// bodies have none.
    metal: Metal,
}

/// The noise that goes on after a blow: how much, how long against the
/// lowest mode, and from how many hertz up.
type Hiss = (f32, f32, f32);

const NO_HISS: Hiss = (0.0, 0.0, 0.0);

/// The metal of a cymbal. A plate has so many modes, so close together
/// and so far from any tuning, that six resonators cannot stand for
/// them, and noise, which has no line at all, is heard as hiss: with it
/// alone the cymbal was heard as a squeak when its modes stood out, and
/// as saturated when they did not. So it is made as the drum machines
/// of the 1980s made theirs: six square waves at ratios of the note that
/// nothing tuned would choose, multiplied two by two, which gives every
/// sum and difference of their harmonics, a line every few hertz.
///
/// What is kept of that lies between two frequencies. The lower one
/// takes away the notes of the waves themselves; the upper one comes
/// down as the cymbal dies, since the top of a plate is the first to go.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Metal {
    /// How much of it there is. Most of what the waves make is under
    /// `from` and taken away, so this is far above one.
    amount: f32,
    /// How much noise goes with the waves, through the same filters:
    /// the grain of a stick on a plate.
    noise: f32,
    /// The hertz under which it is taken away.
    from: f32,
    /// The hertz above which it is taken away, as the cymbal is struck
    /// and once it has died down.
    top: (f32, f32),
}

const NO_METAL: Metal = Metal {
    amount: 0.0,
    noise: 0.0,
    from: 0.0,
    top: (0.0, 0.0),
};

/// How many square waves the metal is made of, the ratio of each to the
/// note written, and where in its cycle each starts, so that their edges
/// do not fall together on the stroke. The ratios are those of 205, 304,
/// 370, 523, 540 and 800 Hz to the A below middle C.
const WAVES: usize = 6;
const WAVE_RATIOS: [f32; WAVES] = [0.933, 1.384, 1.680, 2.376, 2.455, 3.636];
const WAVE_STARTS: [f32; WAVES] = [0.0, 0.37, 0.11, 0.71, 0.53, 0.29];

/// The seconds of the splash: the stroke on the metal, as loud again as
/// the wash and gone at once.
const SPLASH_SECONDS: f32 = 0.06;

/// The struck instruments a part can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Struck {
    /// A tom: a skin under a stick. The note written is the drum, low
    /// or high.
    Tom,
    /// The same skin stretched by the blow: it starts above its pitch
    /// and comes down to it.
    TomTaut,
    /// A deep skin that falls a long way, as the drum machines of the
    /// 1980s made theirs.
    TomDeep,
    /// A snare drum: a skin over wires that rattle.
    Snare,
    /// The same drum deeper: longer, its wires looser and darker.
    SnareDeep,
    /// A cymbal: the metal of the drum machines of the 1980s, bright
    /// when struck and darker as it dies. Written long it is a crash.
    Cymbal,
    /// A dark wash of noise, as a cymbal heard from far off.
    CymbalWash,
    /// A closed hat: the same metal from higher up, and short.
    Hat,
    /// Wooden bars under a soft mallet: a round note that is soon gone.
    Marimba,
    /// Metal bars: the same tuning as the marimba, ringing on.
    Vibes,
    /// A thumbed tine over a small box: a clear note under a high chirp.
    Kalimba,
    /// A singing bowl: partials out of tune with one another, each a pair
    /// that beats slowly.
    Bowl,
}

// A bar is tuned by its maker so that its second mode is two octaves up
// and its third a little over three: the note is clear, unlike a bell's.
const MARIMBA: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (4.0, 0.3, 0.3),
        (9.9, 0.1, 0.12),
        NO_MODE,
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.35,
    rough: 0.05,
    slap: 0.0,
    ring: 0.2,
    level: 1.05,
    bend: 0.0,
    hiss: NO_HISS,
    metal: NO_METAL,
};

const VIBES: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (4.0, 0.28, 0.55),
        (10.0, 0.1, 0.25),
        NO_MODE,
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.25,
    rough: 0.02,
    slap: 0.0,
    ring: 0.6,
    level: 0.65,
    bend: 0.0,
    hiss: NO_HISS,
    metal: NO_METAL,
};

// A tine held at one end rings far above its note, at ratios nothing
// tuned would choose; the box under it adds an octave.
const KALIMBA: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (2.0, 0.1, 0.5),
        (6.27, 0.22, 0.2),
        (17.55, 0.06, 0.08),
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.12,
    rough: 0.08,
    slap: 0.0,
    ring: 0.3,
    level: 0.85,
    bend: 0.0,
    hiss: NO_HISS,
    metal: NO_METAL,
};

// Each partial of a bowl is two, a hair apart, since no bowl is perfectly
// round: they beat against each other, which is the slow wobble of it.
const BOWL: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (1.0035, 0.7, 1.0),
        (2.71, 0.55, 0.7),
        (2.722, 0.4, 0.7),
        (5.15, 0.25, 0.4),
        (8.25, 0.1, 0.22),
    ],
    blow: 0.3,
    rough: 0.04,
    slap: 0.0,
    ring: 1.6,
    level: 0.36,
    bend: 0.0,
    hiss: NO_HISS,
    metal: NO_METAL,
};

// A tom: the modes of a round skin, the lowest by far the strongest and
// the others soon gone.
const TOM: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (1.59, 0.5, 0.5),
        (2.14, 0.3, 0.35),
        (2.3, 0.22, 0.35),
        (2.65, 0.15, 0.25),
        (2.92, 0.1, 0.25),
    ],
    blow: 0.3,
    rough: 0.2,
    slap: 0.08,
    ring: 1.2,
    level: 1.75,
    bend: 0.0,
    hiss: NO_HISS,
    metal: NO_METAL,
};

const TOM_TAUT: Body = Body { bend: 0.12, ..TOM };

// Three modes only, the lowest nearly alone, and more of the stick.
const TOM_DEEP: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (1.5, 0.25, 0.3),
        (2.0, 0.12, 0.2),
        NO_MODE,
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.2,
    rough: 0.35,
    slap: 0.15,
    ring: 1.5,
    level: 2.55,
    bend: 0.5,
    hiss: NO_HISS,
    metal: NO_METAL,
};

// A snare drum: a small skin, struck hard, over wires that rattle against
// the skin under it for longer than the skin itself rings.
const SNARE: Body = Body {
    modes: [
        (1.0, 1.0, 1.0),
        (1.59, 0.6, 0.6),
        (2.14, 0.4, 0.5),
        (2.3, 0.3, 0.5),
        (2.65, 0.25, 0.4),
        (2.92, 0.2, 0.4),
    ],
    blow: 0.25,
    rough: 0.5,
    slap: 0.25,
    ring: 0.8,
    level: 1.5,
    bend: 0.04,
    hiss: (0.9, 1.6, 1200.0),
    metal: NO_METAL,
};

// The same drum deeper in its shell: it rings longer, its wires are
// looser and darker, and the blow stretches it further.
const SNARE_DEEP: Body = Body {
    ring: 1.2,
    level: 1.0,
    bend: 0.1,
    hiss: (1.2, 2.0, 700.0),
    ..SNARE
};

// A cymbal: metal, and the stick heard on it. It has no mode of its
// own. It had six, pure tones that rang as long as the wash, over white
// noise: see `Metal` for what was heard of that.
//
// Its numbers are set against recorded cymbals, a crash, a china, a
// splash and a ride, which are much alike: most of their sound lies
// between 2 and 4 kHz with a body from 200 Hz up, next to nothing is
// left above 12 kHz, and they have lost 14 dB half a second after the
// stroke and 22 after a second. That last is for a note of two bars at
// a moderate tempo, since how long a note is written is how long it
// rings.
const CYMBAL: Body = Body {
    modes: [NO_MODE; MODES],
    blow: 0.1,
    rough: 0.6,
    slap: 0.1,
    ring: 0.18,
    level: 0.35,
    bend: 0.0,
    hiss: NO_HISS,
    metal: Metal {
        amount: 10.0,
        noise: 0.15,
        from: 2500.0,
        top: (12_000.0, 6000.0),
    },
};

// A wash of noise with next to nothing standing out of it, and dark:
// what the cymbal was first made of. An ear did not take it for a
// cymbal; it is kept for the pieces that name it.
const CYMBAL_WASH: Body = Body {
    modes: [
        (5.9, 0.08, 1.0),
        (8.8, 0.08, 0.9),
        (10.7, 0.06, 0.8),
        NO_MODE,
        NO_MODE,
        NO_MODE,
    ],
    blow: 0.1,
    rough: 0.6,
    slap: 0.1,
    ring: 0.7,
    level: 1.4,
    bend: 0.0,
    hiss: (1.0, 1.0, 2500.0),
    metal: NO_METAL,
};

// A closed hat: the cymbal's metal from higher up, short, and dry of
// any body under it. Set against a recorded closed hat, whose sound
// lies level from 4 to 16 kHz and has lost 17 dB a tenth of a second
// after the stroke; a cymbal written short is darker than that, and
// dies twice as fast.
const HAT: Body = Body {
    modes: [NO_MODE; MODES],
    blow: 0.1,
    rough: 0.6,
    slap: 0.1,
    ring: 0.6,
    level: 0.5,
    bend: 0.0,
    hiss: NO_HISS,
    metal: Metal {
        amount: 10.0,
        noise: 0.15,
        from: 6000.0,
        top: (18_000.0, 14_000.0),
    },
};

impl Struck {
    /// All of them, in the order a piece's reference lists them. Their
    /// names are with the other instruments', in `instrument`.
    pub(crate) const ALL: [Self; 12] = [
        Self::Marimba,
        Self::Vibes,
        Self::Kalimba,
        Self::Bowl,
        Self::Tom,
        Self::TomTaut,
        Self::TomDeep,
        Self::Snare,
        Self::SnareDeep,
        Self::Cymbal,
        Self::CymbalWash,
        Self::Hat,
    ];

    fn body(self) -> &'static Body {
        match self {
            Self::Marimba => &MARIMBA,
            Self::Vibes => &VIBES,
            Self::Kalimba => &KALIMBA,
            Self::Bowl => &BOWL,
            Self::Tom => &TOM,
            Self::TomTaut => &TOM_TAUT,
            Self::TomDeep => &TOM_DEEP,
            Self::Snare => &SNARE,
            Self::SnareDeep => &SNARE_DEEP,
            Self::Cymbal => &CYMBAL,
            Self::CymbalWash => &CYMBAL_WASH,
            Self::Hat => &HAT,
        }
    }
}

// The modes of a round skin, which are not harmonics: a drum has a pitch
// one can hum and no note one can name.
//
// The low stroke of a hand drum: the palm on the middle of the skin.
const DOUM: (f32, Body) = (
    82.0,
    Body {
        modes: [
            (1.0, 1.0, 1.0),
            (1.59, 0.45, 0.55),
            (2.14, 0.25, 0.4),
            (2.3, 0.2, 0.4),
            (2.65, 0.12, 0.3),
            (2.92, 0.08, 0.3),
        ],
        blow: 0.33,
        rough: 0.15,
        slap: 0.04,
        ring: 0.16,
        level: 1.1,
        bend: 0.0,
        hiss: NO_HISS,
        metal: NO_METAL,
    },
);

// The high stroke: a finger on the rim, which wakes the upper modes and
// leaves the lowest nearly still.
const TEK: (f32, Body) = (
    520.0,
    Body {
        modes: [
            (1.0, 0.25, 1.0),
            (1.59, 0.6, 0.9),
            (2.14, 1.0, 0.8),
            (2.65, 0.7, 0.6),
            (3.16, 0.5, 0.5),
            (3.6, 0.35, 0.4),
        ],
        blow: 0.12,
        rough: 0.5,
        slap: 0.3,
        ring: 0.07,
        level: 0.9,
        bend: 0.0,
        hiss: NO_HISS,
        metal: NO_METAL,
    },
);

// The same stroke with the other hand, lighter and stopped short.
const KA: (f32, Body) = (
    610.0,
    Body {
        modes: [
            (1.0, 0.3, 1.0),
            (1.59, 0.7, 0.9),
            (2.14, 0.9, 0.7),
            (2.65, 0.6, 0.5),
            (3.16, 0.35, 0.4),
            NO_MODE,
        ],
        blow: 0.2,
        rough: 0.6,
        slap: 0.4,
        ring: 0.03,
        level: 0.8,
        bend: 0.0,
        hiss: NO_HISS,
        metal: NO_METAL,
    },
);

/// How long the slap of a hand lasts, in seconds.
const SLAP_SECONDS: f32 = 0.006;

/// How long a skin stretched by a blow takes to settle on its pitch, in
/// seconds: the time to come down to a third of how far it started.
const BEND_SECONDS: f32 = 0.05;

/// One resonator: a mode ringing.
#[derive(Clone, Copy, Default)]
struct Ringing {
    /// The two numbers that make it ring at its frequency and die away
    /// at its pace.
    turn: f32,
    fade: f32,
    /// How much of the blow reaches it.
    gain: f32,
    /// Its last two values.
    past: [f32; 2],
    /// Where it rings once settled, as an angle a frame, and how much of
    /// itself it keeps from one frame to the next: what `turn` is made
    /// of again while the pitch comes down.
    angle: f32,
    keep: f32,
}

/// One note: a blow, and the modes it woke.
#[derive(Clone, Copy, Default)]
struct Note {
    modes: [Ringing; MODES],
    /// The blow still to come: its frames left, its length, its strength,
    /// and how much of it is noise.
    left: u32,
    length: u32,
    strength: f32,
    rough: f32,
    /// The slap still heard, and what is left of it a frame later.
    slap: f32,
    slap_fade: f32,
    /// How far above its pitch the note still is, and what is left of
    /// that a frame later.
    bend: f32,
    bend_fade: f32,
    /// The noise that goes on after the blow: how loud it still is, what
    /// is left of it a frame later, and the filter that takes its low
    /// part away, as how fast it follows and where it has got to.
    hiss: f32,
    hiss_fade: f32,
    hiss_follow: f32,
    hiss_low: f32,
    /// The metal: how loud its wash and its splash still are and what is
    /// left of each a frame later, where each wave is in its cycle and
    /// how far it goes in a frame, how much noise goes with them, and
    /// the filters that keep what lies between two frequencies, the
    /// upper of which comes down to its goal.
    metal: f32,
    metal_fade: f32,
    splash: f32,
    splash_fade: f32,
    wave: [f32; WAVES],
    wave_step: [f32; WAVES],
    metal_noise: f32,
    metal_low: [f32; 2],
    metal_low_share: f32,
    metal_top: [f32; 2],
    metal_top_share: f32,
    metal_top_goal: f32,
    metal_top_glide: f32,
    /// Frames to wait before the blow lands.
    wait: u32,
    /// Frames until the note is taken for silent, and how loud it is
    /// reckoned to be meanwhile, to choose which note to give up.
    life: u32,
    span: u32,
    /// Where it is heard, left and right.
    side: [f32; 2],
}

impl Note {
    /// Sets the note ringing at `hertz`. `ring` is how long its lowest
    /// mode takes to fall to a third of itself, in seconds.
    fn strike(
        &mut self,
        body: &Body,
        hertz: f32,
        strength: f32,
        ring: f32,
        wait: u32,
        sample_rate: f32,
    ) {
        let strength = strength.clamp(0.0, 1.5);
        for (mode, (ratio, gain, share)) in self.modes.iter_mut().zip(body.modes) {
            let pitch = ratio * hertz;
            // A mode too high to be made is left out, not folded back.
            if gain <= 0.0 || pitch >= 0.45 * sample_rate {
                *mode = Ringing::default();
                continue;
            }
            let angle = TAU * pitch / sample_rate;
            let keep = (-1.0 / (ring * share * sample_rate).max(1.0)).exp();
            *mode = Ringing {
                turn: 2.0 * keep * angle.cos(),
                fade: -keep * keep,
                // So that a clean blow gives the mode its own gain,
                // whatever its pitch.
                gain: gain * angle.sin(),
                past: [0.0; 2],
                angle,
                keep,
            };
        }
        // A harder blow is a shorter one: it is brighter, not only louder.
        let seconds = body.blow / hertz * (1.5 - 0.8 * strength.min(1.0));
        self.length = ((seconds * sample_rate) as u32).max(2);
        self.left = self.length;
        self.strength = strength * body.level;
        self.rough = body.rough;
        self.slap = self.strength * body.slap;
        self.slap_fade = (-1.0 / (SLAP_SECONDS * sample_rate)).exp();
        // A harder blow stretches the skin further.
        self.bend = body.bend * strength.min(1.0);
        self.bend_fade = (-1.0 / (BEND_SECONDS * sample_rate)).exp();
        let (hiss, share, from) = body.hiss;
        self.hiss = self.strength * hiss;
        self.hiss_fade = (-1.0 / (ring * share * sample_rate).max(1.0)).exp();
        self.hiss_follow = 1.0 - (-TAU * from / sample_rate).exp();
        self.hiss_low = 0.0;
        let metal = body.metal;
        self.metal = self.strength * metal.amount;
        self.metal_fade = (-1.0 / (ring * sample_rate).max(1.0)).exp();
        self.splash = self.metal;
        self.splash_fade = (-1.0 / (SPLASH_SECONDS * sample_rate)).exp();
        self.wave = WAVE_STARTS;
        self.wave_step = WAVE_RATIOS.map(|ratio| (ratio * hertz / sample_rate).min(0.25));
        self.metal_noise = metal.noise;
        self.metal_low = [0.0; 2];
        self.metal_top = [0.0; 2];
        let pole = |hertz: f32| 1.0 - (-TAU * hertz / sample_rate).exp();
        self.metal_low_share = pole(metal.from);
        self.metal_top_share = pole(metal.top.0);
        self.metal_top_goal = pole(metal.top.1);
        // The top is down in half the time the wash takes to fall.
        self.metal_top_glide = 1.0 - (-2.0 / (ring * sample_rate).max(1.0)).exp();
        self.wait = wait;
        // Seven times that fall is below anything heard.
        self.span = wait + self.length + (7.0 * ring * share.max(1.0) * sample_rate) as u32;
        self.life = self.span;
    }

    fn tick(&mut self, noise: &mut Noise) -> f32 {
        if self.life == 0 {
            return 0.0;
        }
        self.life -= 1;
        if self.wait > 0 {
            self.wait -= 1;
            return 0.0;
        }
        let push = if self.left > 0 {
            // A rounded push whose whole comes to one, so that a long
            // blow is a duller one and not a louder one.
            let at = (self.length - self.left) as f32 / self.length as f32;
            self.left -= 1;
            let shape = (1.0 - (TAU * at).cos()) / self.length as f32;
            let grain = 1.0 - self.rough + self.rough * 1.7 * noise.white();
            self.strength * shape * grain
        } else {
            0.0
        };
        let mut sum = 0.0;
        if self.slap > 1e-5 {
            sum += self.slap * noise.white();
            self.slap *= self.slap_fade;
        }
        // A body with no noise after its blow draws none.
        if self.hiss > 1e-5 {
            let white = noise.white();
            self.hiss_low += (white - self.hiss_low) * self.hiss_follow;
            sum += self.hiss * (white - self.hiss_low);
            self.hiss *= self.hiss_fade;
        }
        // A body with no metal turns no wave and draws no noise for it.
        if self.metal + self.splash > 1e-5 {
            let mut waves = [0.0f32; WAVES];
            for ((value, at), step) in waves.iter_mut().zip(&mut self.wave).zip(self.wave_step) {
                *at += step;
                if *at >= 1.0 {
                    *at -= 1.0;
                }
                *value = square(*at, step);
            }
            // Three products of two, each with a wave far from it.
            let mut metal =
                0.58 * (waves[0] * waves[3] + waves[1] * waves[4] + waves[2] * waves[5]);
            if self.metal_noise > 0.0 {
                metal += self.metal_noise * 1.7 * noise.white();
            }
            for low in &mut self.metal_low {
                *low += (metal - *low) * self.metal_low_share;
                metal -= *low;
            }
            self.metal_top_share +=
                (self.metal_top_goal - self.metal_top_share) * self.metal_top_glide;
            for top in &mut self.metal_top {
                *top += (metal - *top) * self.metal_top_share;
                metal = *top;
            }
            sum += (self.metal + self.splash) * metal;
            self.metal *= self.metal_fade;
            self.splash *= self.splash_fade;
        }
        // A note that has settled is asked nothing more: a bar, which
        // never bends, is played as it always was.
        let bent = self.bend > 1e-4;
        if bent {
            self.bend *= self.bend_fade;
        }
        for mode in &mut self.modes {
            if mode.gain == 0.0 {
                continue;
            }
            if bent {
                mode.turn = 2.0 * mode.keep * (mode.angle * (1.0 + self.bend)).cos();
            }
            let value = mode.gain * push + mode.turn * mode.past[0] + mode.fade * mode.past[1];
            mode.past = [value, mode.past[0]];
            sum += value;
        }
        sum
    }

    /// How much of the note is left, from `1` just struck to `0` gone.
    fn left(&self) -> f32 {
        if self.span == 0 {
            0.0
        } else {
            self.life as f32 / self.span as f32
        }
    }
}

/// A square wave at `at` of its cycle, going `step` of it a frame, with
/// its two edges rounded over a frame each: a plain square folds its
/// harmonics back from the top as tones that belong to nothing.
fn square(at: f32, step: f32) -> f32 {
    let edge = |t: f32| {
        if t < step {
            let x = t / step;
            2.0 * x - x * x - 1.0
        } else if t > 1.0 - step {
            let x = (t - 1.0) / step;
            x * x + 2.0 * x + 1.0
        } else {
            0.0
        }
    };
    let half = if at < 0.5 { at + 0.5 } else { at - 0.5 };
    (if at < 0.5 { 1.0 } else { -1.0 }) + edge(at) - edge(half)
}

/// How many notes of a struck instrument may ring at once.
const NOTES: usize = 10;

/// How far a part's level is from the strength of a blow: a part at the
/// usual `0.1` is struck at a middling strength.
const STRIKE: f32 = 5.0;

/// The seed of the stream a blow's noise is drawn from.
const GRAIN: u64 = 0x5EED_0FAB_1055;

/// A struck instrument, played by a part.
pub(crate) struct Modal {
    tuning: Tuning,
    body: &'static Body,
    notes: [Note; NOTES],
    noise: Noise,
    sample_rate: f32,
}

impl Modal {
    pub(crate) fn new(struck: Struck, sample_rate: f64) -> Self {
        Self {
            tuning: Tuning::EQUAL,
            body: struck.body(),
            notes: [Note::default(); NOTES],
            noise: Noise::new(&mut Rng::new(GRAIN)),
            sample_rate: sample_rate as f32,
        }
    }

    /// Puts the instrument in the piece's tuning.
    pub(crate) fn set_tuning(&mut self, tuning: Tuning) {
        self.tuning = tuning;
    }

    /// Strikes a note. `level` is the part's; `hold`, in seconds, is how
    /// long the part lets a note ring, of which each body takes its share.
    pub(crate) fn play(&mut self, note: i32, level: f32, hold: f64) {
        // The note nearest to gone gives way.
        let Some(free) = self
            .notes
            .iter_mut()
            .min_by(|a, b| a.left().total_cmp(&b.left()))
        else {
            return;
        };
        let hertz = 440.0 * 2f32.powf((note - 69) as f32 / 12.0) * self.tuning.bend(note);
        // Low bars ring longer than high ones, on any such instrument.
        let pitch = (261.6 / hertz).powf(0.35).clamp(0.5, 2.0);
        // A third of the time given is the time to fall to a third: at
        // the end of it the note is some thirty decibels down.
        let ring = self.body.ring * hold.max(0.2) as f32 * pitch / 3.0;
        free.strike(self.body, hertz, STRIKE * level, ring, 0, self.sample_rate);
        // Low notes to the left and high ones to the right, a little, as
        // the player sees the bars.
        let place = (0.5 + (note - 66) as f32 / 96.0).clamp(0.25, 0.75);
        free.side = [(place * PI / 2.0).cos(), (place * PI / 2.0).sin()];
    }

    pub(crate) fn tick(&mut self) -> (f32, f32) {
        let mut out = (0.0, 0.0);
        for note in &mut self.notes {
            let value = note.tick(&mut self.noise);
            out.0 += note.side[0] * value;
            out.1 += note.side[1] * value;
        }
        out
    }
}

/// A hand drum, for the grids of a written piece: the low stroke where a
/// kit has its kick, the high one where it has its snare, and the light
/// one where it has its hat.
pub(crate) struct HandDrum {
    strokes: [Note; 3],
    noise: Noise,
    sample_rate: f32,
}

impl HandDrum {
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            strokes: [Note::default(); 3],
            noise: Noise::new(&mut Rng::new(GRAIN ^ 1)),
            sample_rate,
        }
    }

    /// A stroke, `late` seconds from now.
    pub(crate) fn play(&mut self, drum: Drum, velocity: f32, late: f64) {
        let (index, (hertz, body)) = match drum {
            Drum::Kick => (0, &DOUM),
            Drum::Snare => (1, &TEK),
            Drum::Hat | Drum::HatPedal => (2, &KA),
            // A hand drum has three strokes, and none of these.
            Drum::Clap | Drum::Open | Drum::Crash => return,
        };
        let wait = (late.max(0.0) * f64::from(self.sample_rate)) as u32;
        // A harder stroke tightens the skin under the hand: it rings a
        // little higher.
        let hertz = hertz * (1.0 + 0.04 * (velocity - 0.6));
        self.strokes[index].strike(body, hertz, velocity, body.ring, wait, self.sample_rate);
    }

    /// One frame of each stroke: low, high, light.
    pub(crate) fn tick(&mut self) -> [f32; 3] {
        let mut out = [0.0; 3];
        for (value, stroke) in out.iter_mut().zip(&mut self.strokes) {
            *value = stroke.tick(&mut self.noise);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// How strongly `sound` holds the frequency `hertz`.
    fn held(sound: &[f32], hertz: f32) -> f32 {
        let (mut real, mut imaginary) = (0.0f64, 0.0f64);
        for (index, value) in sound.iter().enumerate() {
            let angle = f64::from(TAU * hertz) * index as f64 / RATE;
            real += f64::from(*value) * angle.cos();
            imaginary += f64::from(*value) * angle.sin();
        }
        (real.hypot(imaginary) / sound.len() as f64) as f32
    }

    fn played(struck: Struck, note: i32, level: f32, hold: f64, seconds: f64) -> Vec<f32> {
        let mut modal = Modal::new(struck, RATE);
        modal.play(note, level, hold);
        (0..(seconds * RATE) as usize)
            .map(|_| {
                let (left, right) = modal.tick();
                left + right
            })
            .collect()
    }

    fn loudness(sound: &[f32]) -> f32 {
        (sound.iter().map(|value| value * value).sum::<f32>() / sound.len() as f32).sqrt()
    }

    #[test]
    fn a_struck_note_rings_at_its_modes_and_at_nothing_between() {
        // A4 on the vibraphone: the note, two octaves above it, and
        // nothing at the octave, which a string would have.
        let sound = played(Struck::Vibes, 69, 0.1, 4.0, 0.5);
        let (note, octave, second) = (
            held(&sound, 440.0),
            held(&sound, 880.0),
            held(&sound, 1760.0),
        );
        assert!(note > 20.0 * octave, "{note} {octave}");
        assert!(second > 5.0 * octave, "{second} {octave}");
        assert!(note > second);
        // Every body gives the note asked for before anything else,
        // but three kinds: the skin that falls a long way, which passes
        // through the pitches between on its way down; the snare drums,
        // whose wires are noise; and the cymbals, which have no note.
        for struck in Struck::ALL {
            if matches!(
                struck,
                Struck::TomDeep
                    | Struck::Snare
                    | Struck::SnareDeep
                    | Struck::Cymbal
                    | Struck::CymbalWash
                    | Struck::Hat
            ) {
                continue;
            }
            let sound = played(struck, 60, 0.1, 3.0, 0.4);
            let note = held(&sound, 261.63);
            for other in [200.0, 300.0, 392.0] {
                assert!(note > 8.0 * held(&sound, other), "{struck:?} at {other}");
            }
        }
    }

    #[test]
    fn a_skin_stretched_by_the_blow_comes_down_to_its_pitch() {
        // The pitch of the lowest mode in a stretch of sound, in hertz:
        // what is above it is filtered out, and the time from the first
        // rise through silence to the last is shared among the cycles
        // between.
        let pitch = |sound: &[f32]| {
            let ease = 1.0 - (-TAU * 200.0 / RATE as f32).exp();
            let (mut once, mut twice) = (0.0f32, 0.0f32);
            let mut rises = Vec::new();
            for (at, value) in sound.iter().enumerate() {
                let before = twice;
                once += (value - once) * ease;
                twice += (once - twice) * ease;
                if before <= 0.0 && twice > 0.0 {
                    rises.push(at);
                }
            }
            let cycles = (rises.len() - 1) as f32;
            cycles * RATE as f32 / (rises[rises.len() - 1] - rises[0]) as f32
        };
        // A low G, 98 Hz, struck hard: its first twentieth of a second,
        // and a twentieth a fifth of a second on.
        let early_and_late = |struck: Struck| {
            let sound = played(struck, 43, 0.2, 1.0, 0.5);
            (pitch(&sound[240..2640]), pitch(&sound[9600..14400]))
        };
        let (plain_early, plain_late) = early_and_late(Struck::Tom);
        let (deep_early, deep_late) = early_and_late(Struck::TomDeep);
        // The plain skin stays where it is; the deep one starts well
        // above its pitch and has settled on it a fifth of a second on.
        assert!((plain_late - 98.0).abs() < 5.0, "{plain_late}");
        assert!((plain_early - plain_late).abs() < 8.0, "{plain_early}");
        assert!((deep_late - 98.0).abs() < 5.0, "{deep_late}");
        assert!(deep_early > 1.2 * deep_late, "{deep_early} {deep_late}");
    }

    #[test]
    fn wires_and_a_wash_go_on_after_the_blow_and_a_bar_has_none() {
        // What is heard above 3 kHz, roughly: the sound less what a
        // slow follower keeps of it.
        let top = |sound: &[f32]| {
            let ease = 1.0 - (-TAU * 3000.0 / RATE as f32).exp();
            let mut low = 0.0f32;
            let high: Vec<f32> = sound
                .iter()
                .map(|value| {
                    low += (value - low) * ease;
                    value - low
                })
                .collect();
            loudness(&high)
        };
        // A twentieth of a second, a tenth of a second after the blow,
        // which has long ended: a tom has nothing up there by then, a
        // snare drum has its wires and a cymbal its wash. The follower
        // lets some of a tom's own note through, so the measure is coarse.
        let after = |struck: Struck| {
            let sound = played(struck, 54, 0.2, 1.0, 0.5);
            top(&sound[4800..7200])
        };
        let tom = after(Struck::Tom);
        for noisy in [Struck::Snare, Struck::SnareDeep, Struck::CymbalWash] {
            assert!(
                after(noisy) > 4.0 * tom,
                "{noisy:?}: {} {tom}",
                after(noisy)
            );
        }
        // A cymbal written long rings on where one written short has
        // gone.
        let tail = |hold: f64| {
            let sound = played(Struck::Cymbal, 57, 0.2, hold, 1.0);
            loudness(&sound[24_000..])
        };
        assert!(tail(4.0) > 20.0 * tail(0.1), "{} {}", tail(4.0), tail(0.1));
    }

    #[test]
    fn a_cymbal_is_brightest_as_it_is_struck() {
        // How bright a stretch of sound is: how far it moves from one
        // sample to the next, against how large it is. A high sound
        // moves far, a low one hardly at all.
        let bright = |sound: &[f32]| {
            let moves: Vec<f32> = sound.windows(2).map(|pair| pair[1] - pair[0]).collect();
            loudness(&moves) / loudness(sound)
        };
        // A cymbal held four seconds: a tenth of a second of it just
        // after the splash, and a tenth a second on. The top of a
        // plate is the first to go.
        let sound = played(Struck::Cymbal, 57, 0.2, 4.0, 1.5);
        let (struck, dying) = (bright(&sound[4800..9600]), bright(&sound[48_000..52_800]));
        assert!(struck > 1.05 * dying, "{struck} {dying}");
    }

    #[test]
    fn a_hat_is_brighter_than_a_cymbal_written_short_and_does_not_ring_on() {
        // How far a sound moves from one sample to the next, against
        // how large it is: a high sound moves far.
        let bright = |sound: &[f32]| {
            let moves: Vec<f32> = sound.windows(2).map(|pair| pair[1] - pair[0]).collect();
            loudness(&moves) / loudness(sound)
        };
        // An eighth note, a tenth of a second long: its first twentieth
        // of a second.
        let short = |struck: Struck| played(struck, 60, 0.2, 0.1, 0.5);
        let (hat, cymbal) = (short(Struck::Hat), short(Struck::Cymbal));
        assert!(
            bright(&hat[..2400]) > 1.3 * bright(&cymbal[..2400]),
            "{} {}",
            bright(&hat[..2400]),
            bright(&cymbal[..2400])
        );
        // A fifth of a second on, a hat is thirty decibels down.
        let (struck, later) = (loudness(&hat[..960]), loudness(&hat[9600..10_560]));
        assert!(later < 0.03 * struck, "{later} {struck}");
    }

    #[test]
    fn wood_is_gone_while_metal_still_rings() {
        let tail = |struck: Struck| {
            let sound = played(struck, 60, 0.1, 3.0, 2.0);
            let half = sound.len() / 2;
            loudness(&sound[half..]) / loudness(&sound[..half / 8])
        };
        let (wood, metal, bowl) = (
            tail(Struck::Marimba),
            tail(Struck::Vibes),
            tail(Struck::Bowl),
        );
        assert!(wood < 0.02, "{wood}");
        assert!(metal > 4.0 * wood, "{metal} {wood}");
        assert!(bowl > metal, "{bowl} {metal}");
        // The part's hold is how long a note rings: a longer one lasts.
        let short = played(Struck::Vibes, 60, 0.1, 1.0, 2.0);
        let long = played(Struck::Vibes, 60, 0.1, 6.0, 2.0);
        let end = |sound: &[f32]| loudness(&sound[sound.len() * 3 / 4..]);
        assert!(end(&long) > 5.0 * end(&short));
    }

    #[test]
    fn a_harder_blow_is_brighter_and_not_only_louder() {
        let share = |level: f32| {
            let sound = played(Struck::Marimba, 57, level, 3.0, 0.3);
            held(&sound, 4.0 * 220.0) / held(&sound, 220.0)
        };
        assert!(
            share(0.16) > 1.15 * share(0.04),
            "{} {}",
            share(0.16),
            share(0.04)
        );
        let soft = loudness(&played(Struck::Marimba, 57, 0.04, 3.0, 0.3));
        let hard = loudness(&played(Struck::Marimba, 57, 0.16, 3.0, 0.3));
        assert!(hard > 2.0 * soft);
    }

    #[test]
    fn a_struck_instrument_is_silent_until_played_and_falls_silent_again() {
        let mut modal = Modal::new(Struck::Kalimba, RATE);
        assert_eq!(modal.tick(), (0.0, 0.0));
        modal.play(72, 0.1, 1.0);
        let peak = (0..4_800).fold(0.0f32, |peak, _| peak.max(modal.tick().0.abs()));
        assert!(peak > 0.01 && peak < 1.0, "{peak}");
        for _ in 0..(8.0 * RATE) as usize {
            modal.tick();
        }
        assert_eq!(modal.tick(), (0.0, 0.0));
        // More notes than it can hold at once do no harm: the oldest go.
        for note in 48..72 {
            modal.play(note, 0.1, 2.0);
            modal.tick();
        }
        let peak = (0..4_800).fold(0.0f32, |peak, _| peak.max(modal.tick().0.abs()));
        assert!(peak.is_finite() && peak < 10.0, "{peak}");
    }

    #[test]
    fn the_three_strokes_of_a_hand_drum_are_low_high_and_short() {
        let stroke = |drum: Drum, velocity: f32| -> Vec<f32> {
            let mut hand = HandDrum::new(RATE as f32);
            hand.play(drum, velocity, 0.0);
            let index = match drum {
                Drum::Kick => 0,
                Drum::Snare => 1,
                _ => 2,
            };
            (0..(0.5 * RATE) as usize)
                .map(|_| hand.tick()[index])
                .collect()
        };
        let centre = |sound: &[f32]| {
            let bands = [60.0, 90.0, 150.0, 250.0, 400.0, 650.0, 1000.0, 1600.0];
            let weights: Vec<f32> = bands.iter().map(|hz| held(sound, *hz)).collect();
            let total: f32 = weights.iter().sum();
            bands
                .iter()
                .zip(&weights)
                .map(|(hz, weight)| hz * weight)
                .sum::<f32>()
                / total
        };
        let (doum, tek, ka) = (
            stroke(Drum::Kick, 0.6),
            stroke(Drum::Snare, 0.6),
            stroke(Drum::Hat, 0.6),
        );
        assert!(
            centre(&tek) > 3.0 * centre(&doum),
            "{} {}",
            centre(&tek),
            centre(&doum)
        );
        // The low stroke rings longest and the light one is stopped short.
        let late = |sound: &[f32]| loudness(&sound[4_800..9_600]) / loudness(&sound[..2_400]);
        assert!(late(&doum) > late(&tek) && late(&tek) > late(&ka));
        // A stroke asked late lands late, and the others stay silent.
        let mut hand = HandDrum::new(RATE as f32);
        hand.play(Drum::Kick, 0.6, 0.01);
        let early: f32 = (0..470).map(|_| hand.tick()[0].abs()).sum();
        assert_eq!(early, 0.0);
        let after = (0..2_400).fold([0.0f32; 3], |mut sum, _| {
            let frame = hand.tick();
            for (total, value) in sum.iter_mut().zip(frame) {
                *total += value.abs();
            }
            sum
        });
        assert!(after[0] > 0.0 && after[1] == 0.0 && after[2] == 0.0);
    }
}
