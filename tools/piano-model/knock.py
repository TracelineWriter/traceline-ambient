"""Measures the blow: what a note holds that its partials do not tell.

The hammer's thump, the key, the wood answering: a short burst, mostly
low, the same kind of sound under every note. It is measured where no
partial can be mistaken for it: between the partials, band by band, a
moment after the blow and again a moment later, which says how loud it
is and how fast it falls.

    python3 tools/piano-model/knock.py

Every measured note, after `grid.py`; `laws.py` reads what it writes.

Measuring it only in the bands lying wholly under a note, and lending
the rest of the keyboard the blow of the highest keys, where it is loud
in the middle of the spectrum, made it fifteen to twenty-five decibels
too loud from 630 to 2500 Hz: a burst of noise on every note, heard as
a crackle in the short ones. Between the partials, every band of every
note speaks for itself.
"""

import json
import math
import os
from multiprocessing import Pool

import numpy as np

from grid import HARD, LAYERS, NOTES
from measure import WORK, recording, stiff
from reduce import load

EDGES = [30.0, 80.0, 160.0, 315.0, 630.0, 1250.0, 2500.0, 5000.0, 10000.0, 20000.0]
# Two looks at the note, each this long, and where each begins after
# the blow; then a late one, for what is there whether or not a hammer
# fell: the room and the recording.
LOOK = 0.120
FIRST = 0.010
THEN = 0.130
LATE = 1.2
# The hammer meets the string a few milliseconds after a recording is
# taken to begin.
BLOW = 0.004


def between(x, rate, partials, f0, start, seconds=LOOK):
    """The level in each band of what lies between the partials, as if
    it filled the band: dB, or nothing where the partials leave no room.
    """
    count = int(seconds * rate)
    piece = x[int(start * rate) : int(start * rate) + count]
    if len(piece) < count:
        return [None] * (len(EDGES) - 1)
    window = np.blackman(count)
    power = np.abs(np.fft.rfft(piece * window)) ** 2 * 2 / (count * np.sum(window**2))
    hertz = np.fft.rfftfreq(count, 1 / rate)
    # A partial spreads over a few bins of the look, and its tones sit a
    # little apart: keep well clear of it.
    clear = max(3.5 / seconds, 0.12 * f0)
    free = np.min(np.abs(hertz[:, None] - partials[None, :]), axis=1) > clear
    levels = []
    for low, high in zip(EDGES, EDGES[1:]):
        band = (hertz >= low) & (hertz < high)
        gaps = band & free
        if gaps.sum() < 4:
            levels.append(None)
        else:
            levels.append(10 * math.log10(float(power[gaps].mean()) * band.sum() + 1e-16))
    return levels


def one(note):
    measured = load(note)
    left, _, rate = recording(note)
    x = left[measured["onset"] :]
    f0, stiffness = measured["f0"], measured["stiffness"]
    # Where the partials are: as measured, and above the last one found,
    # where a string that stiff puts them.
    n = np.arange(1, 400)
    partials = stiff(n, f0, stiffness)
    for partial in measured["partials"]:
        partials[partial["n"] - 1] = partial["frequency"]
    first = between(x, rate, partials, f0, FIRST)
    then = between(x, rate, partials, f0, THEN)
    late = between(x, rate, partials, f0, LATE, 0.3)
    bands = []
    for a, b, floor in zip(first, then, late):
        if a is None or b is None:
            bands.append(None)
            continue
        # No louder after the blow than long after it: no blow there,
        # only the room.
        if floor is not None and a < floor + 6.0:
            bands.append(None)
            continue
        falls = float(np.clip((a - b) / (THEN - FIRST), 30.0, 600.0))
        # Brought back from the middle of the first look to the blow.
        level = a + falls * (FIRST + LOOK / 2 - BLOW)
        bands.append({"level": float(level), "falls": falls, "heard": float(a)})
    return note, bands


if __name__ == "__main__":
    notes = ["%sv%d" % (name, layer) for name in NOTES for layer in LAYERS + HARD]
    with Pool(8) as pool:
        knocks = dict(pool.imap(one, notes))
    with open(os.path.join(WORK, "knocks.json"), "w") as out:
        json.dump(knocks, out)
    print("the blow between the partials, band by band: level at the blow in dB, and how fast it falls in dB/s")
    print("band from (Hz)  " + "".join("%11d" % low for low in EDGES[:-1]))
    for note in ("A1v8", "A2v8", "A3v8", "C4v2", "C4v8", "C4v10", "A4v8", "C5v8", "C6v8", "C7v8"):
        print(
            "%-7s         " % note
            + "".join(
                "  %4.0f /%3.0f" % (band["level"], band["falls"]) if band else "          ."
                for band in knocks[note]
            )
        )
