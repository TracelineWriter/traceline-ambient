"""Plays the measured piano back, twelve ways, beside its recording.

Every sketch plays the same notes, on one side only and with no room
added, so that what differs is the piano and nothing else:

    reference        the recording itself
    a-plain          a table a note; each partial one tone, dying at one pace
    b-tables         a table a note; each partial up to three tones:
                     it falls fast then lingers, and it beats
    c-tables-blow    the same, with the hammer's blow
    d-laws           no table: a few curves along the keyboard, and the blow
    e-laws-drawn     the same curves, each partial drawn a little off them,
                     as the strings of a real piano are
    f-laws-first     laws again, with another law for how a partial falls:
                     each of the first partials has a curve of its own
    g-laws-strings   the same, and what each recorded string keeps to
                     itself: its first partials a little louder or softer,
                     falling a little faster or slower than the laws say
    h-laws-faint     the same, from laws fitted again so that a faint
                     partial is not taken for a louder or a longer one
    i-laws-hammer    the same, where the strength acts as a hammer does:
                     a gain for the whole note, and a blow that lets
                     more through above its corner as it gets harder
    j-two-sides      `i` on the piano's two sides: on the right each
                     tone is as much louder, and as far ahead, as the
                     recording's right side has it
    k-laws-struck    `i` but for the partials above the fourth of the
                     strings above F#2: each string says whether it
                     shows where the hammer meets it, and what those
                     partials hold together, half an octave at a time
    l-laws-top       `k` but for the first partials of the strings from
                     A4 up, which each string tells for itself: how loud
                     at each strength it was recorded at, and how it
                     falls from its first tenth of a second on
    m-laws-blow      `l` with, from A4 up, each string's own blow: as
                     loud in each band, and falling as fast, as that
                     string was measured to
    n-laws-forte     `m` up to a firm blow, and above it what the three
                     hard layers of the recording add: each string's
                     partials louder by so much a step of strength, the
                     high ones far more than the first, and the blow
                     with them. It is not in the files of notes alone
                     and of the phrase, where nothing is struck harder
                     than a firm blow and it is `m`
    o-laws-low       `n` but for the strings under A2: above their
                     first partials each is told as the strings from A2
                     up are since `k`, half an octave of partials at a
                     time. It is not in the files of notes alone and of
                     the phrase either
    p-laws-deep      `o` with each of those groups moved by what the
                     recording holds in the span it lies in, where the
                     measure finds few of a low string's high partials:
                     see `deep.py`. Not in those files either
    q-laws-still     `p` with the two tones of a partial set apart only
                     where its recorded string was measured to beat:
                     elsewhere they share a frequency, and the partial
                     falls in two stages without dipping. Not in those
                     files either

`d-laws` was heard to hold beside the recording, with some notes dying
away sooner than they do there. It is kept as it was heard; `f` and `g`
are two answers to that, and of the two `g` was heard to follow the
recording as its notes ring on. Measured, `g` is too bright; `h` is the
answer to that, and heard after `g` it was the one kept. Measured in the
engine, the high partials of its low notes are too faint at a firm blow;
`i` is the answer to that, and heard after `h` it was the one kept. `j`
is `i` with the right side beside the left; played by the engine from a
table of it, it was heard to hold beside the bank's piano. Measured
against the recording, `i` is too bright above 4 kHz on the strings from
A2 up; `k` is the answer to that, and heard after `i` it was the one
kept.
Measured again, from A4 up its notes are too soft over their first
second at the medium strengths, and too loud at a firm one; `l` is the
answer to that. On a run of high notes `k` was heard a little better on
the last two, G7 and C8, which `l` has since left to the laws; and the
high notes of `k` were heard to die a little too soon. Heard after `k`,
`l` was the one kept. Its last note, C8, was heard to stay far from the
recording; `m` is the answer to that, and heard after `l` on its last
three notes it is the one kept. On its two sides it is what `table.py`
writes down for the engine.
Above a firm blow the bank keeps nothing, and `m` plays that blow made
louder. The recording has six layers more: measured at the hardest, it is
louder than `m` and brighter with it; `n` is the answer to that, and
heard after `m` on notes struck hard it is the one kept.
Measured against the recording, the strings under A2 start their eighth
to twenty-third partials 4 to 10 dB too loud, which `k` had put right
from A2 up and no lower; `o` is the answer to that. Heard on eight low
notes after `n`, it is the one kept, and its lowest note, A0, was heard
to stay different from the recording: measured, it holds too little
between 1250 and 2500 Hz. `p` is the answer to that. Heard after `o` on
eight of the lowest notes it is the one kept, and not yet right: a
vibration that does not belong was heard as a note ends, one that sings
a little. Measured, partials of A1, F#1 and D#1 dip and come back in `p`
that do not move in the recording: their two tones, set a fraction of a
hertz apart by a law for the whole piano, cancel as the first falls to
the level of the second. `q` is the answer to that, and heard after `p`
on six notes held three seconds it is the one kept.

    python3 tools/piano-model/piano.py

After `laws.py`. It writes `target/ambient/piano-model/listen/*.wav`,
each sketch as notes alone and as the phrase of the test card, and one
file of what the partials leave out. The files named `two-sides` hold
the recording, `j`, `k`, `l` and `m` on both sides, where every other
file is the left side alone. It prints how far each sketch is from the recording: a
measure, which says nothing of how it sounds.
"""

import json
import math
import os
import zlib

import numpy as np

from card import PHRASE
from knock import EDGES
from laws import (
    ALONE_PACE,
    FAST,
    FIRMEST,
    FIRST,
    GONE,
    HARD_STRENGTH,
    MOMENTS,
    NEAR,
    SIDE_OCTAVES,
    SLOW,
    STEP,
    STRENGTH,
    STRUCK_AT,
    UNDER,
    comb,
    dips,
    fall_design,
    hammer_level,
    hats,
    level_design,
    rate_design,
)
from measure import WORK, key_of, name_of, recording, write_wav
from reduce import level_at, load, tidy

RATE = 48000
SKETCHES = [
    "reference",
    "a-plain",
    "b-tables",
    "c-tables-blow",
    "d-laws",
    "e-laws-drawn",
    "f-laws-first",
    "g-laws-strings",
    "h-laws-faint",
    "i-laws-hammer",
    "k-laws-struck",
    "l-laws-top",
    "m-laws-blow",
]
# A decibel a second is this many nepers a second.
NEPER = math.log(10) / 20

if not os.path.exists(os.path.join(WORK, "laws.json")):
    raise SystemExit("no laws to play from: run tools/piano-model/laws.py first")
with open(os.path.join(WORK, "laws.json")) as source:
    LAWS = json.load(source)

LAYER_OF = {strength: layer for layer, strength in STRENGTH.items()}
# The recording above the firm blow, to hear a sketch beside it there.
LAYER_OF.update({strength: layer for layer, strength in HARD_STRENGTH.items()})


def recorded_key(key):
    """The recorded note a key is played from: one in three is recorded,
    and its two neighbours are that recording moved by a semitone."""
    return 21 + 3 * round((key - 21) / 3)


def table_tones(key, strength, most):
    """The tones of a key from the table of its recorded note."""
    root = recorded_key(key)
    measured = tidy(load("%sv%d" % (name_of(root), LAYER_OF[strength])))
    ratio = 2 ** ((key - root) / 12)
    tones = []
    for partial in measured["partials"]:
        told = partial["tones"]
        if most == 1:
            # One tone that starts as loud as the partial does and has
            # fallen by 20 dB when the partial has.
            start = float(np.sqrt(sum(tone["level"] ** 2 for tone in told)))
            times = np.linspace(0.0, 8.0, 801)
            level = level_at(told, times)
            fallen = np.nonzero(level < level[0] - 20)[0]
            at = times[fallen[0]] if len(fallen) else 8.0
            drop = level[0] - (level[fallen[0]] if len(fallen) else level[-1])
            dying = max(drop / at, 0.05) * NEPER
            tones.append((told[0]["frequency"] * ratio, dying, start, told[0]["phase"]))
        else:
            for tone in told[:most]:
                tones.append((tone["frequency"] * ratio, tone["dying"], tone["level"], tone["phase"]))
    return tones


def chance(key, n):
    """The same draws for a partial of a key, whenever it is asked."""
    return np.random.default_rng(zlib.crc32(b"piano %d %d" % (key, n)))


def where(key):
    """How far a key sits from the scale, and how stiff its string is."""
    stretch = LAWS["stretch"]
    cents = float(np.interp(key, stretch["keys"], stretch["cents"]))
    f0 = 440.0 * 2 ** ((key - 69) / 12 + cents / 1200)
    wound, plain = LAWS["stiffness"]["wound"], LAWS["stiffness"]["plain"]
    stiffness = math.exp(wound[0] + wound[1] * (key - 60)) + math.exp(plain[0] + plain[1] * (key - 60))
    return f0, stiffness


def law_tones(key, strength, drawn):
    """The tones of a key from the laws alone. With `drawn`, each partial
    is set a little off the laws, by as much as the measured ones are."""
    f0, stiffness = where(key)
    n = np.arange(1, 161, dtype=float)
    frequency = n * f0 * np.sqrt(1 + stiffness * n * n)
    n, frequency = n[frequency < 0.45 * RATE], frequency[frequency < 0.45 * RATE]
    keys = np.full(len(n), float(key))
    reach = np.full(len(n), float(strength))
    level = level_design(keys, reach, n, frequency) @ np.array(LAWS["level"]["law"]) + comb(n, STRUCK_AT)
    rates = rate_design(keys, n, reach)
    early = rates @ np.array(LAWS["early"]["law"])
    late = rates @ np.array(LAWS["late"]["law"])
    apart = rates @ np.array(LAWS["apart"]["law"])
    under = rates @ np.array(LAWS["under"]["law"])
    tones = []
    for at in range(len(n)):
        draw = chance(key, int(n[at]))
        off = np.clip(draw.standard_normal(5), -2, 2) if drawn else np.zeros(5)
        side = 1.0 if draw.random() < 0.5 else -1.0
        phase = draw.random() * 2 * math.pi
        # Two thirds of what the law of levels leaves stays the same from
        # one strength to another: that much belongs to the partial. The
        # first partials stray less from the law than those above.
        spread = LAWS["level"]["spread_first"] if n[at] <= FIRST else LAWS["level"]["spread_above"]
        loud = level[at] + off[0] * spread * 0.8
        if loud < -100:
            continue
        amplitude = 10 ** (loud / 20)
        first = 2 ** (early[at] + off[1] * LAWS["early"]["spread"])
        then = min(2 ** (late[at] + off[2] * LAWS["late"]["spread"]), first)
        gap = float(np.clip(under[at] + off[3] * LAWS["under"]["spread"], 0, 40))
        beat = 2 ** (apart[at] + off[4] * LAWS["apart"]["spread"] * 0.5)
        if gap < 1.0:
            # Nothing falls away first: the partial is its lingering part.
            tones.append((frequency[at], then * NEPER, amplitude, -math.pi / 2))
            continue
        if gap > 36.0:
            # Nothing lingers that counts.
            tones.append((frequency[at], first * NEPER, amplitude, -math.pi / 2))
            continue
        share = 10 ** (-gap / 10)
        # The fast tone carries what the lingering one does not, and
        # falls fast enough for the two together to start as measured.
        fast = max((first - share * then) / (1 - share), then)
        tones.append((frequency[at], fast * NEPER, amplitude * math.sqrt(1 - share), -math.pi / 2))
        tones.append((frequency[at] + side * beat, then * NEPER, amplitude * math.sqrt(share), phase))
    return tones


def pairs():
    """Each pair of tones, and how far it has fallen at each moment."""
    under, slow, fast = (grid.ravel() for grid in np.meshgrid(UNDER, SLOW, FAST, indexing="ij"))
    keep = fast >= slow
    under, slow, fast = under[keep], slow[keep], fast[keep]
    share = 10 ** (-under / 10)
    moments = np.array(MOMENTS)
    energy = (1 - share)[:, None] * 10 ** (-fast[:, None] * moments / 10)
    energy += share[:, None] * 10 ** (-slow[:, None] * moments / 10)
    return under, slow, fast, np.minimum(-10 * np.log10(energy + 1e-30), GONE)


PAIRS = pairs()
# One tone alone, at every pace: how far it has fallen at each moment.
ALONE_FALLEN = np.minimum(ALONE_PACE[:, None] * np.array(MOMENTS), GONE)


def nearest(fallen, told):
    """For each partial, the telling that comes nearest to its fall, and
    how far off it is: the squares of the gaps in dB, added."""
    far_off = (fallen**2).sum(1)[:, None] - 2 * fallen @ told.T + (told**2).sum(1)[None, :]
    at = np.argmin(far_off, axis=1)
    return at, far_off[np.arange(len(fallen)), at]


def top_level(told, strength, law):
    """How loud a first partial of a high string starts at a strength, in
    dB: between two strengths it was recorded at, part of each; beyond
    the softest or the firmest that found it, as much softer or louder
    than there as `law` says, which gives the laws' level at a strength.
    """
    known = [(at, level) for at, level in zip(LAWS["top"]["strengths"], told["level"]) if level is not None]
    softest, firmest = known[0], known[-1]
    if strength <= softest[0]:
        return softest[1] + law(strength) - law(softest[0])
    if strength >= firmest[0]:
        return firmest[1] + law(strength) - law(firmest[0])
    return float(np.interp(strength, [at for at, _ in known], [level for _, level in known]))


def deep():
    """What `deep.py` wrote, read when a sketch first asks for it."""
    global DEEP
    if DEEP is None:
        path = os.path.join(WORK, "deep.json")
        if not os.path.exists(path):
            raise SystemExit("the low strings were not asked again: run tools/piano-model/deep.py first")
        with open(path) as source:
            DEEP = json.load(source)
    return DEEP


DEEP = None


def fall_partials(
    key, strength, own, faint=False, hammer=False, struck=False, top=False, low=False, deeper=False, still=False
):
    """The partials of a key from the laws, each falling as the law of
    falls says: where it sits, how loud it starts in dB, and the one tone
    or the two that come nearest to where the law puts it at each moment.
    With `own`, the first partials are moved by what the string keeps to
    itself; a key that was not recorded takes that of the recorded one
    the bank plays it from.

    One tone is told by its `pace`, in dB/s. Two are a first one at that
    `pace` and one that `lingers` at its own, `under` the partial's level
    by so many dB, `apart` from the first by so many hertz, and a quarter
    turn before or after it, as `turn` says.

    With `faint`, the laws are those fitted so that the faint partials
    are right too: see `fit_faint` in `laws.py`. With `hammer` they are
    those too, but for the level, where the strength acts as a hammer
    does: see `fit_hammer`. With `struck` they are those of `hammer`,
    but for the partials above the first few of the strings above the
    low ones: their level is from the law fitted once more, where each
    recorded string says whether its partials show the place the hammer
    meets it at: see `fit_struck`. With `top` they are those of `struck`,
    but for the first partials of the high strings, which each of those
    strings tells for itself: see `fit_top`. With `low` what `struck`
    does above the low strings is done on them too, down to the lowest.
    With `deeper` it is that, and each group of partials of a low string
    is then moved by what the recording holds in its span: see `deep.py`.
    With `still` it is that, and the two tones of a partial sit apart
    only where the recorded string was measured to beat there: see
    `fit_beats` in `laws.py`.
    """
    deeper = deeper or still
    low = low or deeper
    struck = struck or top
    hammer = hammer or struck
    faint = faint or hammer
    laws = LAWS["faint"] if faint else LAWS
    f0, stiffness = where(key)
    n = np.arange(1, 161, dtype=float)
    frequency = n * f0 * np.sqrt(1 + stiffness * n * n)
    n, frequency = n[frequency < 0.45 * RATE], frequency[frequency < 0.45 * RATE]
    keys = np.full(len(n), float(key))
    reach = np.full(len(n), float(strength))
    if hammer:
        level = hammer_level(keys, reach, n, frequency, LAWS["hammer"]) + comb(n, STRUCK_AT)
    else:
        level = level_design(keys, reach, n, frequency) @ np.array(laws["level"]["law"]) + comb(n, STRUCK_AT)
    design = fall_design(keys, n, reach, faint)
    fallen = np.stack([design @ np.array(law["law"]) for law in laws["falls"]], 1)
    if own:
        kept = laws["strings"]
        string = kept["keys"].index(recorded_key(key))
        louder = LAWS["hammer"]["strings"][string] if hammer else kept["level"][string]
        for one in range(1, FIRST + 1):
            level[n == one] += louder[one - 1]
            fallen[n == one] += np.array(kept["falls"][string][one - 1])
    if struck and recorded_key(key) >= (21 if low else LAWS["struck"]["from"]):
        # The low strings all show the hammer's place, and are left as
        # they were; so are the first partials of every string, which
        # each string already tells for itself.
        above = n > FIRST
        again = hammer_level(keys, reach, n, frequency, LAWS["struck"]["hammer"]) + dips(keys, n, LAWS["struck"])
        # And what the string keeps to itself there, half an octave of
        # partials at a time.
        told = LAWS["struck"]["above"]
        mine = np.array(told["level"][told["keys"].index(recorded_key(key))])
        group = np.clip(np.searchsorted(told["partials"], n, side="left") - 1, 0, len(mine) - 1)
        level[above] = (again + mine[group])[above]
        if deeper and recorded_key(key) < deep()["under"]:
            moved = np.array(deep()["level"][deep()["keys"].index(recorded_key(key))])
            level[above] += moved[group][above]
    # A partial does not come back: at each moment it has fallen at
    # least as far as at the one before.
    fallen = np.minimum(np.maximum.accumulate(np.maximum(fallen, 0.0), axis=1), GONE)
    apart = 2 ** (rate_design(keys, n, reach) @ np.array(LAWS["apart"]["law"]))
    if still:
        beats = LAWS["beats"]
        measured = beats["apart"][beats["keys"].index(recorded_key(key))]
        apart = np.array([measured.get(str(int(one)), 0.0) for one in n])
    under, slow, fast, told = PAIRS
    pair, pair_off = nearest(fallen, told)
    one, one_off = nearest(fallen, ALONE_FALLEN)
    # What a high string tells of its first partials itself; a key that
    # was not recorded is played as the recorded one nearest to it.
    direct = []
    if top and recorded_key(key) >= LAWS["top"]["from"]:
        direct = LAWS["top"]["partials"][LAWS["top"]["keys"].index(recorded_key(key))]
    partials = []
    for at in range(len(n)):
        draw = chance(key, int(n[at]))
        side = 1.0 if draw.random() < 0.5 else -1.0
        turn = 1.0 if draw.random() < 0.5 else -1.0
        gap, then, first = under[pair[at]], slow[pair[at]], fast[pair[at]]
        told = {"n": int(n[at]), "frequency": float(frequency[at]), "level": float(level[at])}
        if at < len(direct) and direct[at]:
            own_telling = direct[at]

            def law(firmness, at=at):
                return float(
                    hammer_level(keys[at : at + 1], np.array([float(firmness)]), n[at : at + 1], frequency[at : at + 1], LAWS["hammer"])[0]
                )

            told["level"] = top_level(own_telling, strength, law)
            told["pace"] = own_telling["pace"]
            # Told by its string, strength by strength: see `table.py`.
            told["stepped"] = True
            if "under" in own_telling:
                told.update(
                    under=own_telling["under"],
                    lingers=own_telling["lingers"],
                    apart=float(side * apart[at]),
                    turn=turn,
                )
            partials.append(told)
            continue
        # One tone unless two tell the fall clearly better, by more than
        # a decibel at each moment and twice as well: two tones dying at
        # much the same pace tell a plain fall as well as one does, and
        # then beat as that partial was never heard to.
        if pair_off[at] > one_off[at] - len(MOMENTS) or pair_off[at] > 0.5 * one_off[at] or gap > 40.0:
            told["pace"] = float(ALONE_PACE[one[at]])
        else:
            told.update(
                pace=float(first),
                under=float(gap),
                lingers=float(then),
                apart=float(side * apart[at]),
                turn=turn,
            )
        partials.append(told)
    return partials


def side_chance(key, n):
    """The same draws for where a partial of a recorded key sits between
    the two sides, whenever it is asked."""
    return np.random.default_rng(zlib.crc32(b"sides %d %d" % (key, n)))


def with_sides(key, partials):
    """The same partials, each with its place between the two sides:
    `right` is how much louder its first tone is on the right, in dB,
    and `ahead` the share of a turn it is ahead there; `right_lingers`
    and `ahead_lingers` say the same of its tone that lingers. A key
    that was not recorded sits where the recorded one the bank plays it
    from does, partial for partial. See `fit_sides` in `laws.py`.
    """
    told = LAWS["sides"]
    root = recorded_key(key)
    string = told["keys"].index(root)
    placed = []
    for partial in partials:
        n = partial["n"]
        draw = side_chance(root, n)
        # The octave the partial sits in on the recording of its key.
        recorded = partial["frequency"] * 2 ** ((root - key) / 12)
        octave = int(np.clip(np.searchsorted(SIDE_OCTAVES, recorded, side="right") - 1, 0, len(SIDE_OCTAVES) - 2))
        drawn = []
        for _ in range(2):
            stray = float(np.clip(draw.standard_normal(), -2, 2))
            louder = told["octaves"][string][octave] + told["spread"] * stray - told["over"]
            drawn.append([louder, float(draw.random())])
        first = told["first"][string][n - 1] if n <= NEAR else None
        slow = told["lingers"][string][n - 1] if n <= NEAR else None
        if first is None:
            first, slow = drawn
        elif slow is None:
            slow = first
        one = dict(partial)
        one["right"], one["ahead"] = first
        one["right_lingers"], one["ahead_lingers"] = slow
        placed.append(one)
    return placed


def tones_of(partials, right=False):
    """The tones a list of partials is played as: on the left, or with
    `right` on the right, where each tone is as much louder and as far
    ahead as its partial's place says (see `with_sides`)."""
    tones = []
    for partial in partials:
        if partial["level"] < -100:
            continue
        amplitude = 10 ** (partial["level"] / 20)
        louder = lingers = 1.0
        ahead = lingers_ahead = 0.0
        if right:
            louder = 10 ** (partial["right"] / 20)
            ahead = 2 * math.pi * partial["ahead"]
            lingers = 10 ** (partial["right_lingers"] / 20)
            lingers_ahead = 2 * math.pi * partial["ahead_lingers"]
        if "under" not in partial:
            tones.append((partial["frequency"], partial["pace"] * NEPER, amplitude * louder, -math.pi / 2 + ahead))
            continue
        share = 10 ** (-partial["under"] / 10)
        tones.append(
            (
                partial["frequency"],
                partial["pace"] * NEPER,
                amplitude * math.sqrt(1 - share) * louder,
                -math.pi / 2 + ahead,
            )
        )
        # The lingering tone starts a quarter turn from the other: the
        # two together then start as loud as the law says, whichever way
        # they go on to beat.
        tones.append(
            (
                partial["frequency"] + partial["apart"],
                partial["lingers"] * NEPER,
                amplitude * math.sqrt(share) * lingers,
                -math.pi / 2 + partial["turn"] * math.pi / 2 + lingers_ahead,
            )
        )
    return tones


def fall_tones(key, strength, own, faint=False, hammer=False, struck=False, top=False):
    return tones_of(fall_partials(key, strength, own, faint, hammer, struck, top))


def play(tones, seconds):
    count = int(seconds * RATE)
    time = np.arange(count) / RATE
    out = np.zeros(count)
    for frequency, dying, level, phase in tones:
        if frequency > 0.48 * RATE:
            continue
        until = min(count, int(RATE * 11.5 / max(dying, 1e-3)) + 1)
        t = time[:until]
        out[:until] += level * np.exp(-dying * t) * np.cos(2 * math.pi * frequency * t + phase)
    ramp = int(0.002 * RATE)
    out[:ramp] *= 0.5 - 0.5 * np.cos(math.pi * np.arange(ramp) / ramp)
    return out


def blow(key, strength, seconds, right=False, own=False, harder=0.0):
    """The hammer's blow from its law: noise in a few bands, each as
    loud as measured and falling as fast. The noise of a key is always
    the same noise. With `right` it is the blow as the right side has
    it: each band a little louder or softer, and made of the left's
    noise for the share the two sides were measured to share, of another
    noise for the rest. With `own`, a high string's blow is its own:
    each band as much louder than the law says, and falling as fast, as
    that string was measured to; a key that was not recorded takes the
    blow of the recorded one nearest to it. See `fit_blows` in
    `laws.py`. `harder` is how many steps of strength above the firm
    blow the key is struck: each band is then as much louder as the hard
    layers say, see `fit_hard` there."""
    kept = None
    if own and recorded_key(key) >= LAWS["blows"]["from"]:
        string = LAWS["blows"]["keys"].index(recorded_key(key))
        kept = LAWS["blows"]["level"][string], LAWS["blows"]["falls"][string]
    count = int(min(seconds, 1.5) * RATE)
    noise = np.random.default_rng(zlib.crc32(b"blow %d" % key)).standard_normal(count)
    spectrum = np.fft.rfft(noise)
    if right:
        another = np.random.default_rng(zlib.crc32(b"blow right %d" % key)).standard_normal(count)
        another = np.fft.rfft(another)
    hertz = np.fft.rfftfreq(count, 1 / RATE)
    time = np.arange(count) / RATE
    out = np.zeros(int(seconds * RATE))
    for number, band in enumerate(LAWS["knock"]):
        reach = (strength - 48) / 24
        level = (
            band["level"]
            + band["octave"] * (key - 60) / 12
            + band["strength"] * reach
            + band["bend"] * reach**2
        )
        falls = band["falls"]
        if kept and kept[1][number] is not None:
            level += kept[0][number]
            falls = kept[1][number]
        if harder:
            level += LAWS["hard"]["blow"][number] * harder
        inside = np.where((hertz >= band["from"]) & (hertz < band["to"]), spectrum, 0)
        if right:
            at = EDGES.index(band["from"])
            level += LAWS["sides"]["blow"]["louder"][at]
            shared = LAWS["sides"]["blow"]["shared"][at]
            rest = np.where((hertz >= band["from"]) & (hertz < band["to"]), another, 0)
            inside = shared * inside + math.sqrt(1 - shared**2) * rest
        sound = np.fft.irfft(inside, count)
        sound /= math.sqrt(float(np.mean(sound**2))) + 1e-30
        shape = 10 ** ((level - falls * time) / 20)
        out[:count] += sound * shape
    ramp = int(0.003 * RATE)
    out[:ramp] *= 0.5 - 0.5 * np.cos(math.pi * np.arange(ramp) / ramp)
    return out


def moved(sound, ratio):
    """A recording played faster or slower, as a sampler moves a note."""
    if ratio == 1.0:
        return sound
    at = np.arange(int((len(sound) - 3) / ratio)) * ratio
    whole = at.astype(int)
    part = at - whole
    a, b, c, d = sound[whole - 1], sound[whole], sound[whole + 1], sound[whole + 2]
    a[0] = sound[0]
    return b + 0.5 * part * (c - a + part * (2 * a - 5 * b + 4 * c - d + part * (3 * (b - c) + d - a)))


def reference(key, strength, seconds, right=False):
    root = recorded_key(key)
    note = "%sv%d" % (name_of(root), LAYER_OF[strength])
    left, other, rate = recording(note)
    onset = tidy(load(note))["onset"]
    sound = moved((other if right else left)[onset:], 2 ** ((key - root) / 12))
    out = np.zeros(int(seconds * RATE))
    count = min(len(out), len(sound))
    out[:count] = sound[:count]
    return out


def forte_partials(key, strength, low=False, deeper=False, still=False):
    """The partials of `m` at a firm blow, each as much louder as a
    blow that hard makes it: so many dB a step of strength above the
    firm one, by the curve of the recorded string the key is played
    from. See `fit_hard` in `laws.py`."""
    hard = LAWS["hard"]
    over = (strength - FIRMEST) / STEP
    at = np.log2(hard["partials"])
    curve = np.array(hard["louder"][hard["keys"].index(recorded_key(key))])
    partials = fall_partials(
        key, FIRMEST, True, hammer=True, struck=True, top=True, low=low, deeper=deeper, still=still
    )
    for partial in partials:
        place = np.clip(np.array([math.log2(partial["n"])]), at[0], at[-1])
        partial["level"] += over * float((hats(place, at) @ curve)[0])
    return partials


def note(sketch, key, strength, seconds):
    if sketch == "reference":
        return reference(key, strength, seconds)
    if sketch == "n-laws-forte" and strength > FIRMEST:
        harder = (strength - FIRMEST) / STEP
        return play(tones_of(forte_partials(key, strength)), seconds) + blow(
            key, FIRMEST, seconds, own=True, harder=harder
        )
    if sketch == "n-laws-forte":
        sketch = "m-laws-blow"
    if sketch == "a-plain":
        return play(table_tones(key, strength, 1), seconds)
    if sketch == "b-tables":
        return play(table_tones(key, strength, 3), seconds)
    if sketch == "c-tables-blow":
        return play(table_tones(key, strength, 3), seconds) + blow(key, strength, seconds)
    if sketch == "d-laws":
        return play(law_tones(key, strength, False), seconds) + blow(key, strength, seconds)
    if sketch == "e-laws-drawn":
        return play(law_tones(key, strength, True), seconds) + blow(key, strength, seconds)
    if sketch == "f-laws-first":
        return play(fall_tones(key, strength, False), seconds) + blow(key, strength, seconds)
    if sketch == "g-laws-strings":
        return play(fall_tones(key, strength, True), seconds) + blow(key, strength, seconds)
    if sketch == "h-laws-faint":
        return play(fall_tones(key, strength, True, faint=True), seconds) + blow(key, strength, seconds)
    if sketch == "i-laws-hammer":
        return play(fall_tones(key, strength, True, hammer=True), seconds) + blow(key, strength, seconds)
    if sketch == "k-laws-struck":
        return play(fall_tones(key, strength, True, struck=True), seconds) + blow(key, strength, seconds)
    if sketch == "l-laws-top":
        return play(fall_tones(key, strength, True, top=True), seconds) + blow(key, strength, seconds)
    if sketch == "m-laws-blow":
        return play(fall_tones(key, strength, True, top=True), seconds) + blow(key, strength, seconds, own=True)
    raise ValueError(sketch)


def held(sound, hold, release=1.6):
    """A note let go: after `hold` seconds it falls by 60 dB in
    `release` seconds, whatever plays it."""
    time = np.arange(len(sound)) / RATE
    return sound * 10 ** (-3 * np.maximum(time - hold, 0) / release)


# One note after another, to hear each alone: the key, how hard, and
# for how long it is held.
ALONE = [
    ("A1", 60, 4.0),
    ("A2", 60, 4.0),
    ("A3", 60, 4.0),
    ("C4", 30, 3.5),
    ("C4", 60, 3.5),
    ("C4", 76, 3.5),
    ("A4", 60, 3.5),
    ("C5", 60, 3.0),
    ("C6", 60, 2.5),
    # Two keys that were not recorded: the bank plays them from their
    # neighbour, the laws play them as themselves.
    ("D3", 48, 4.0),
    ("E4", 48, 3.5),
]

def alone(sketch):
    parts = []
    for name, strength, hold in ALONE:
        sound = held(note(sketch, key_of(name), strength, hold + 2.0), hold)
        parts += [sound, np.zeros(int(0.4 * RATE))]
    return np.concatenate(parts)


def phrase(sketch):
    seconds = max(when + hold for when, _, _, hold in PHRASE) + 3.0
    out = np.zeros(int(seconds * RATE))
    for when, name, strength, hold in PHRASE:
        sound = held(note(sketch, key_of(name), strength, hold + 2.5), hold)
        at = int(when * RATE)
        out[at : at + len(sound)] += sound[: len(out) - at]
    return out


def both_sides(sketch, key, strength, seconds):
    """A note on its two sides: the recording's, those of the sketch
    `j`, which is `i` on two sides, or those of `k`, of `l`, of `m` or
    of `n`, which is `m` up to a firm blow."""
    if sketch == "reference":
        return reference(key, strength, seconds), reference(key, strength, seconds, right=True)
    if sketch in ("o", "p", "q") and strength <= FIRMEST:
        partials = with_sides(
            key,
            fall_partials(key, strength, True, top=True, low=True, deeper=sketch != "o", still=sketch == "q"),
        )
        return (
            play(tones_of(partials), seconds) + blow(key, strength, seconds, own=True),
            play(tones_of(partials, right=True), seconds) + blow(key, strength, seconds, right=True, own=True),
        )
    if sketch in ("n", "o", "p", "q") and strength > FIRMEST:
        partials = with_sides(
            key,
            forte_partials(
                key, strength, low=sketch != "n", deeper=sketch in ("p", "q"), still=sketch == "q"
            ),
        )
        harder = (strength - FIRMEST) / STEP
        return (
            play(tones_of(partials), seconds) + blow(key, FIRMEST, seconds, own=True, harder=harder),
            play(tones_of(partials, right=True), seconds)
            + blow(key, FIRMEST, seconds, right=True, own=True, harder=harder),
        )
    if sketch == "n":
        sketch = "m"
    partials = with_sides(
        key, fall_partials(key, strength, True, hammer=True, struck=sketch in ("k", "l", "m"), top=sketch in ("l", "m"))
    )
    own = sketch == "m"
    return (
        play(tones_of(partials), seconds) + blow(key, strength, seconds, own=own),
        play(tones_of(partials, right=True), seconds) + blow(key, strength, seconds, right=True, own=own),
    )


def alone_sides(sketch):
    """The notes of `alone` on two sides: one column a side."""
    parts = []
    for name, strength, hold in ALONE:
        sides = both_sides(sketch, key_of(name), strength, hold + 2.0)
        parts += [np.stack([held(side, hold) for side in sides], 1), np.zeros((int(0.4 * RATE), 2))]
    return np.concatenate(parts)


def phrase_sides(sketch):
    """The phrase on two sides: one column a side."""
    seconds = max(when + hold for when, _, _, hold in PHRASE) + 3.0
    out = np.zeros((int(seconds * RATE), 2))
    for when, name, strength, hold in PHRASE:
        sides = both_sides(sketch, key_of(name), strength, hold + 2.5)
        sound = np.stack([held(side, hold) for side in sides], 1)
        at = int(when * RATE)
        out[at : at + len(sound)] += sound[: len(out) - at]
    return out


# Notes struck harder than the firm blow, to hear what a sketch makes of
# a forte: along the keyboard at the hardest layer that was measured,
# then one key from a medium blow up through the three hard ones.
FORTE = [
    ("A1", 124),
    ("A2", 124),
    ("D3", 124),
    ("A3", 124),
    ("C4", 124),
    ("E4", 124),
    ("A4", 124),
    ("C5", 124),
    ("A5", 124),
    ("C6", 124),
    ("C4", 48),
    ("C4", 76),
    ("C4", 92),
    ("C4", 108),
    ("C4", 124),
]


def forte_sides(sketch):
    """The notes of `FORTE` on two sides, each held a second. The sketch
    `m` is given as the engine plays it above a firm blow: that firm
    blow. The engine then makes it louder as hard as the key is struck,
    as it does every note, the recording's too: that is left out of all
    three alike, so what is heard here is what differs."""
    parts = []
    for name, strength in FORTE:
        played = min(strength, FIRMEST) if sketch == "m" else strength
        sides = both_sides(sketch, key_of(name), played, 2.0)
        parts += [np.stack([held(side, 1.0, 0.8)[: int(1.4 * RATE)] for side in sides], 1)]
    return np.concatenate(parts)


def breadth(sound):
    """How much the two sides of a sound do not share, against what they
    do, in dB: nothing shared apart is a sound in the middle, as much
    apart as shared is two sides with nothing in common."""
    middle = 0.5 * (sound[:, 0] + sound[:, 1])
    apart = 0.5 * (sound[:, 0] - sound[:, 1])
    return 10 * math.log10(float(np.mean(apart**2)) / float(np.mean(middle**2)))


def bands(x):
    """Level in dB in forty bands from 40 Hz to 16 kHz, frame by frame."""
    size, hop = 4096, 1024
    window = np.hanning(size)
    frames = np.lib.stride_tricks.sliding_window_view(x, size)[::hop]
    power = np.abs(np.fft.rfft(frames * window, axis=1)) ** 2 * 2 / (size * np.sum(window**2))
    hertz = np.fft.rfftfreq(size, 1 / RATE)
    edges = np.geomspace(40.0, 16000.0, 41)
    return 10 * np.log10(
        np.stack([power[:, (hertz >= low) & (hertz < high)].sum(axis=1) for low, high in zip(edges, edges[1:])], 1)
        + 1e-14
    )


def far(heard, played):
    """How far a sketch is from the recording: the mean gap in dB over
    every band and moment where either is above -75 dB."""
    a, b = bands(heard), bands(played)
    counted = np.maximum(a, b) > -75
    return float(np.mean(np.abs(np.maximum(a, -90) - np.maximum(b, -90))[counted]))


if __name__ == "__main__":
    os.makedirs(os.path.join(WORK, "listen"), exist_ok=True)
    made = {}
    for sketch in SKETCHES:
        made[sketch] = (alone(sketch), phrase(sketch))
    # One gain for every file, so that nothing is louder for being a
    # sketch: the loudest of them all is brought just under full scale.
    top = max(float(np.abs(sound).max()) for pair in made.values() for sound in pair)
    gain = 0.89 / top
    print("gain given to every file: %+.1f dB" % (20 * math.log10(gain)))
    print("how far from the recording, in dB (0 is the same; a measure, not a judgement)")
    print("%-16s %8s %8s" % ("", "alone", "phrase"))
    for sketch in SKETCHES:
        notes, music = made[sketch]
        write_wav(os.path.join(WORK, "listen", "alone-%s.wav" % sketch), notes * gain, RATE)
        write_wav(os.path.join(WORK, "listen", "phrase-%s.wav" % sketch), music * gain, RATE)
        print(
            "%-16s %8.1f %8.1f"
            % (sketch, far(made["reference"][0], notes), far(made["reference"][1], music))
        )
    # What the partials do not tell, heard alone: the recording less
    # sketch b, note by note, at the same gain.
    rest = made["reference"][0] - made["b-tables"][0]
    write_wav(os.path.join(WORK, "listen", "alone-what-is-left.wav"), rest * gain, RATE)
    # The two sides: the recording's, and those of the sketches j, k, l
    # and m. One gain for these files, no louder than the others': a
    # side may be louder than the left alone.
    sided = {sketch: (alone_sides(sketch), phrase_sides(sketch)) for sketch in ("reference", "j", "k", "l", "m")}
    top = max(float(np.abs(sound).max()) for pair in sided.values() for sound in pair)
    both = min(gain, 0.89 / top)
    print("gain given to the files on two sides: %+.1f dB" % (20 * math.log10(both)))
    print("the two sides: what they do not share against what they do, and the right against the left, dB")
    for sketch, name in (("reference", "reference"), ("j", "j"), ("k", "k"), ("l", "l"), ("m", "m")):
        notes, music = sided[sketch]
        write_wav(os.path.join(WORK, "listen", "alone-%s-two-sides.wav" % name), notes * both, RATE)
        write_wav(os.path.join(WORK, "listen", "phrase-%s-two-sides.wav" % name), music * both, RATE)
        right = 10 * math.log10(float(np.mean(music[:, 1] ** 2)) / float(np.mean(music[:, 0] ** 2)))
        print("%-16s apart %+5.1f, right %+5.1f" % (name, breadth(music), right))
    # Above the firm blow: the recording at its hard layers, `m` as the
    # engine plays it there, and `n`. One gain for these three, no
    # louder than the others': a forte may be louder than any of them.
    forte = {sketch: forte_sides(sketch) for sketch in ("reference", "m", "n")}
    top = max(float(np.abs(sound).max()) for sound in forte.values())
    hard = min(both, 0.89 / top)
    print("gain given to the files of notes struck hard: %+.1f dB" % (20 * math.log10(hard)))
    print("above the firm blow: how far from the recording, and how much louder the recording is, dB")
    for sketch in ("reference", "m", "n"):
        write_wav(os.path.join(WORK, "listen", "forte-%s-two-sides.wav" % sketch), forte[sketch] * hard, RATE)
        if sketch != "reference":
            heard, played = forte["reference"][:, 0], forte[sketch][:, 0]
            louder = 10 * math.log10(float(np.mean(heard**2)) / float(np.mean(played**2)))
            print("%-16s %5.1f away, %+5.1f louder" % (sketch, far(heard, played), louder))
