"""Brings what was measured of a partial down to a few numbers: how loud
it starts, how fast it first falls, how fast it falls later, and how far
under the start the lingering part sits."""

import json
import math
import os

import numpy as np

from measure import WORK

TIMES = np.array([0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 6.0])


def load(note):
    path = os.path.join(WORK, "measures", note.replace("#", "s") + ".json")
    if not os.path.exists(path):
        raise SystemExit("%s was not measured: run tools/piano-model/grid.py first" % note)
    with open(path) as source:
        return json.load(source)


def tidy(measured):
    """Tones brought back to the blow from far away can come out louder
    than the partial was ever heard: hold them to what was heard."""
    for partial in measured["partials"]:
        for tone in partial["tones"]:
            tone["level"] = min(tone["level"], 2.0 * partial["peak"])
    return measured


def level_at(tones, times):
    """The partial's level in dB at each time, its tones added as
    energies: the beating between them is left out on purpose."""
    energy = np.zeros(len(times))
    for tone in tones:
        energy += tone["level"] ** 2 * np.exp(-2 * tone["dying"] * times)
    return 10 * np.log10(energy + 1e-30)


def heard_at(tones, moments, wide=0.2):
    """The partial's level in dB around each moment, its tones added as
    they really add. A beat faster than the look averages out, as in
    `level_at`. A slow one stays: two tones nearly alike that take
    seconds to drift apart are a partial that falls, and adding their
    energies would tell it as one that lasts.
    """
    out = []
    for moment in moments:
        half = max(wide * moment, 0.05)
        times = np.linspace(max(moment - half, 0.0), moment + half, 65)
        together = np.zeros(len(times), dtype=complex)
        for tone in tones:
            turn = 2 * math.pi * (tone["frequency"] - tones[0]["frequency"]) * times + tone["phase"]
            together += tone["level"] * np.exp(-tone["dying"] * times + 1j * turn)
        out.append(10 * math.log10(float(np.mean(np.abs(together) ** 2)) + 1e-30))
    return np.array(out)


def heard_over(tones, stretches):
    """The partial's level in dB over each stretch of time, from its start
    to its end in seconds, its tones added as they really add: what it
    holds there on average."""
    out = []
    for start, end in stretches:
        times = np.linspace(start, end, 257)
        together = np.zeros(len(times), dtype=complex)
        for tone in tones:
            turn = 2 * math.pi * (tone["frequency"] - tones[0]["frequency"]) * times + tone["phase"]
            together += tone["level"] * np.exp(-tone["dying"] * times + 1j * turn)
        out.append(10 * math.log10(float(np.mean(np.abs(together) ** 2)) + 1e-30))
    return np.array(out)


def reduce(partial):
    tones = partial["tones"]
    level = level_at(tones, TIMES)
    start = level[0]
    early = (level[0] - level[2]) / 0.5
    lasting = partial["lasting"]
    if lasting >= 5.0:
        late = (level[4] - level[6]) / 4.0
        linger = level[5] + late * 4.0
    elif lasting >= 2.5:
        late = (level[3] - level[5]) / 3.0
        linger = level[4] + late * 2.0
    else:
        late = float("nan")
        linger = float("nan")
    return {
        "n": partial["n"],
        "frequency": partial["frequency"],
        "start": float(start),
        "early": float(early),
        "late": float(late),
        "under": float(start - linger),
        "lasting": lasting,
    }
