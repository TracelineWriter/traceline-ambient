"""Tells the low strings from what the recording holds, span by span.

Under A2 the partials of a string lie close together, and above its
fortieth or so the measure finds few of them: a group of partials is
then told from those few, and comes out too faint. On A0 the sketch
`o-laws-low` holds 7 to 9 dB too little between 1250 and 2500 Hz.

So each recorded string under A2 is asked again, without going through
its partials: for each group of them, half an octave at a time, how
much the recording holds in the span of frequencies the group lies in,
against what the sketch `o` holds there, once the blow is past. The
middle of that at three strengths is what the group is moved by.

    python3 tools/piano-model/deep.py

After `laws.py`; `piano.py` reads what it writes, `deep.json`, for the
sketch `p-laws-deep`. A group whose three strengths disagree by 6 dB or
more is left where it was, and so is the last, above the ninetieth
partial, where the sketch plays next to nothing to measure against.
"""

import json
import math
import os

import numpy as np

from grid import NOTES
from laws import HALVES
from measure import WORK, key_of
from piano import RATE, fall_partials, play, reference, tones_of, where

# The strings told this way: those under A2.
UNDER = 45
STRENGTHS = (48, 60, 76)
# The stretch of the note that is looked at, in seconds: past the blow.
FROM, TO = 0.15, 1.5
# Three strengths that disagree by this much say nothing, and no group
# is moved further than this.
AGREE = 6.0
MOST = 12.0


def held(sound, low, high):
    """The level of a sound between two frequencies, in dB."""
    power = np.abs(np.fft.rfft(sound * np.hanning(len(sound)))) ** 2
    hertz = np.fft.rfftfreq(len(sound), 1 / RATE)
    return 10 * math.log10(float(power[(hertz >= low) & (hertz < high)].sum()) + 1e-30)


def one(key):
    f0, stiffness = where(key)

    def at(n):
        return n * f0 * math.sqrt(1 + stiffness * n * n)

    cut = slice(int(FROM * RATE), int(TO * RATE))
    told = []
    for strength in STRENGTHS:
        heard = reference(key, strength, 2.0)[cut]
        played = play(tones_of(fall_partials(key, strength, True, top=True, low=True)), 2.0)[cut]
        told.append(
            [
                held(heard, at(low + 0.5), at(high + 0.5)) - held(played, at(low + 0.5), at(high + 0.5))
                for low, high in zip(HALVES, HALVES[1:])
            ]
        )
    told = np.array(told)
    moved = np.clip(np.median(told, axis=0), -MOST, MOST)
    moved[(told.max(axis=0) - told.min(axis=0)) >= AGREE] = 0.0
    moved[-1] = 0.0
    return moved.tolist()


if __name__ == "__main__":
    keys = [key_of(name) for name in NOTES if key_of(name) < UNDER]
    deep = {"under": UNDER, "keys": keys, "partials": HALVES, "level": [one(key) for key in keys]}
    with open(os.path.join(WORK, "deep.json"), "w") as out:
        json.dump(deep, out)
    print("what each low string's groups of partials are moved by, dB; groups above partial " + " ".join(str(n) for n in HALVES[:-1]))
    for key, moved in zip(keys, deep["level"]):
        print("key %2d  " % key + " ".join("%+5.1f" % value for value in moved))
