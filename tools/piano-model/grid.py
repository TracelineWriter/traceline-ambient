"""Measures the piano all along the keyboard, at several strengths.

    python3 tools/piano-model/grid.py

Every recorded note at the layers below: about two minutes on eight
cores. It is the first thing to run; the rest reads what it writes.
"""

import json
import os
import sys
from multiprocessing import Pool

from measure import WORK, measure

NOTES = [
    "%s%d" % (name, octave)
    for octave in range(0, 9)
    for name in ("C", "D#", "F#", "A")
    if 21 <= 12 * (octave + 1) + {"C": 0, "D#": 3, "F#": 6, "A": 9}[name] <= 108
]
# The bank keeps the layers up to the tenth: those are the strengths the
# engine plays.
LAYERS = [1, 2, 4, 6, 8, 10]


def one(note):
    path = os.path.join(WORK, "measures", note.replace("#", "s") + ".json")
    measured = measure(note)
    with open(path, "w") as out:
        json.dump(measured, out)
    return note, measured["f0"], measured["stiffness"], len(measured["partials"])


if __name__ == "__main__":
    os.makedirs(os.path.join(WORK, "measures"), exist_ok=True)
    notes = ["%sv%d" % (name, layer) for name in NOTES for layer in LAYERS]
    with Pool(8) as pool:
        for note, f0, b, count in pool.imap(one, notes):
            print("%-7s f0 %9.3f  B %.3e  partials %3d" % (note, f0, b, count), flush=True)
