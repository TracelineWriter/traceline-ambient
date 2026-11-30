"""Measures the right side of the piano against its left.

    python3 tools/piano-model/sides.py

After `grid.py` and `knock.py`; `laws.py` reads what it writes,
`target/ambient/piano-model/sides.json`.

Only the left side was measured into tones. The right side holds the
same tones: they are the string's, and a microphone does not change how
a string rings. What changes from one side to the other is how loud
each tone is there, and how far turned: later or sooner in its swing,
by as much as the sound travels further to one microphone than to the
other. So each partial is told again on the right with the tones the
left found, and for each tone two numbers come out: how much louder it
is on the right, and by what share of a turn it is ahead.

Those two numbers belong to the place the string and the microphones
are in, not to how the key is struck: they come out the same at every
strength. And they are far from the same from one partial to the next,
which is what the breadth of a recorded piano is made of.

The blow is set against itself the same way, band by band: how much
louder it is on the right, and how much of it the two sides share.
"""

import json
import math
import os
from multiprocessing import Pool

import numpy as np

from grid import LAYERS, NOTES
from knock import EDGES, FIRST, LOOK, between
from measure import PRE, WORK, Bands, key_of, recording, stiff
from reduce import load

# The octaves the two sides of a note are set against each other in.
OCTAVES = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]


def other_side(bands, partial, f0):
    """The tones of a partial as the other side holds them: for each, how
    much louder it is there in dB and by what share of a turn it is
    ahead; and how much of the band those tones leave untold there, as a
    share of its energy. The band and the stretch of it are those the
    partial was measured in: see `measure_partial`.
    """
    frequency, lasting, tones = partial["frequency"], partial["lasting"], partial["tones"]
    half = min(0.4 * f0, max(60.0, 0.03 * frequency))
    rate, _, _ = bands.band(frequency, half)
    slower = int(math.ceil(lasting * rate / 400))
    if slower > 1 and half / slower >= 3.0:
        half = max(3.0, half / slower)
    rate, centre, samples = bands.band(frequency, half)
    start = int(PRE * rate)
    end = start + int(lasting * rate)
    first = start + int(math.ceil(rate / half))
    piece = samples[first:end]
    if len(piece) < 12:
        return None
    poles = np.array(
        [np.exp((-tone["dying"] + 2j * math.pi * (tone["frequency"] - centre)) / rate) for tone in tones]
    )
    powers = poles[None, :] ** np.arange(len(piece))[:, None]
    starts, *_ = np.linalg.lstsq(powers, piece, rcond=None)
    untold = float(np.sum(np.abs(piece - powers @ starts) ** 2) / (np.sum(np.abs(piece) ** 2) + 1e-30))
    since = (first - start) / rate
    told = []
    for tone, begun in zip(tones, starts):
        loud = 2 * abs(begun) * math.exp(min(tone["dying"] * since, 12.0))
        phase = (
            2 * math.pi * centre * PRE
            - 2 * math.pi * (tone["frequency"] - centre) * since
            + float(np.angle(begun))
        )
        told.append(
            (20 * math.log10(loud / tone["level"] + 1e-30), ((phase - tone["phase"]) / (2 * math.pi)) % 1.0)
        )
    return told, untold


def lingering(tones):
    """Which of a partial's tones is the one that lingers: the slowest of
    those under the loudest, if it dies clearly slower than it does."""
    rest = range(1, len(tones))
    if not rest:
        return None
    slowest = min(rest, key=lambda at: tones[at]["dying"])
    return slowest if tones[slowest]["dying"] < 0.7 * tones[0]["dying"] else None


def by_octave(left, right, rate):
    """How much louder the right side is than the left, octave by
    octave, in dB; nothing where the left holds next to nothing."""
    sides = [np.abs(np.fft.rfft(side)) ** 2 for side in (left, right)]
    hertz = np.fft.rfftfreq(len(left), 1 / rate)
    whole = float(sides[0].sum())
    told = []
    for low, high in zip(OCTAVES, OCTAVES[1:]):
        band = (hertz >= low) & (hertz < high)
        here, there = float(sides[0][band].sum()), float(sides[1][band].sum())
        told.append(10 * math.log10(there / here) if here > 1e-6 * whole and there > 0 else None)
    return told


def shared(left, right, rate, partials, f0):
    """How much of what lies between the partials, just after the blow,
    the two sides share, band by band of the blow: from nothing to all
    of it. The same look as `knock.between` takes."""
    count = int(LOOK * rate)
    start = int(FIRST * rate)
    if len(left) < start + count:
        return [None] * (len(EDGES) - 1)
    window = np.blackman(count)
    here = np.fft.rfft(left[start : start + count] * window)
    there = np.fft.rfft(right[start : start + count] * window)
    hertz = np.fft.rfftfreq(count, 1 / rate)
    clear = max(3.5 / LOOK, 0.12 * f0)
    free = np.min(np.abs(hertz[:, None] - partials[None, :]), axis=1) > clear
    told = []
    for low, high in zip(EDGES, EDGES[1:]):
        gaps = (hertz >= low) & (hertz < high) & free
        if gaps.sum() < 8:
            told.append(None)
            continue
        both = abs(np.sum(here[gaps] * np.conj(there[gaps])))
        told.append(float(both / math.sqrt(np.sum(np.abs(here[gaps]) ** 2) * np.sum(np.abs(there[gaps]) ** 2))))
    return told


def one(note):
    measured = load(note)
    left, right, rate = recording(note)
    f0 = measured["f0"]
    bands = Bands(right, rate, measured["onset"])
    partials = []
    for partial in measured["partials"]:
        told = other_side(bands, partial, f0)
        if told is None:
            continue
        tones, untold = told
        slow = lingering(partial["tones"])
        partials.append(
            {
                "n": partial["n"],
                "frequency": partial["frequency"],
                "first": tones[0],
                "lingers": tones[slow] if slow is not None else None,
                "untold": untold,
            }
        )
    span = slice(measured["onset"], measured["onset"] + 3 * rate)
    whole = 10 * math.log10(float(np.mean(right[span] ** 2)) / float(np.mean(left[span] ** 2)))
    # The blow, where no partial is: as `knock.py` looks for it.
    n = np.arange(1, 400)
    where = stiff(n, f0, measured["stiffness"])
    for partial in measured["partials"]:
        where[partial["n"] - 1] = partial["frequency"]
    here = between(left[measured["onset"] :], rate, where, f0, FIRST)
    there = between(right[measured["onset"] :], rate, where, f0, FIRST)
    blow = [b - a if a is not None and b is not None else None for a, b in zip(here, there)]
    return note, {
        "key": key_of(note.split("v")[0]),
        "whole": whole,
        "octaves": by_octave(left[span], right[span], rate),
        "partials": partials,
        "blow": blow,
        "shared": shared(left[measured["onset"] :], right[measured["onset"] :], rate, where, f0),
    }


if __name__ == "__main__":
    notes = ["%sv%d" % (name, layer) for name in NOTES for layer in LAYERS]
    with Pool(8) as pool:
        sides = dict(pool.imap(one, notes))
    with open(os.path.join(WORK, "sides.json"), "w") as out:
        json.dump(sides, out)
    count = sum(len(side["partials"]) for side in sides.values())
    untold = np.array([partial["untold"] for side in sides.values() for partial in side["partials"]])
    print(
        "%d partials of %d notes told again on the right; in the middle, the left's tones leave %.0f dB"
        " of a band untold there" % (count, len(sides), 10 * math.log10(float(np.median(untold)) + 1e-12))
    )
    # Does a partial sit in the same place at every strength?
    apart, turned = [], []
    for name in NOTES:
        seen = {}
        for layer in LAYERS:
            for partial in sides["%sv%d" % (name, layer)]["partials"]:
                if partial["n"] <= 8 and partial["untold"] < 0.25:
                    seen.setdefault(partial["n"], []).append(partial["first"])
        for told in seen.values():
            if len(told) >= 4:
                louder = np.array([one[0] for one in told])
                apart.append(float(np.max(louder) - np.min(louder)))
                turns = np.exp(2j * math.pi * np.array([one[1] for one in told]))
                turned.append(float(np.max(np.abs(np.angle(turns / np.mean(turns)))) / (2 * math.pi)))
    print(
        "the first eight partials of a key, from one strength to another: its place moves by %.1f dB"
        " and %.2f of a turn in the middle of the partials" % (float(np.median(apart)), float(np.median(turned)))
    )
    louder = np.array(
        [partial["first"][0] for side in sides.values() for partial in side["partials"] if partial["untold"] < 0.25]
    )
    print(
        "from one partial to another the right side is from %.0f dB softer to %.0f dB louder"
        " (nine in ten of them)" % (float(np.percentile(louder, 5)), float(np.percentile(louder, 95)))
    )
