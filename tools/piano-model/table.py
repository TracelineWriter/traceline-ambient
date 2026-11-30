"""Writes the piano down as the table the engine plays from.

    python3 tools/piano-model/table.py

After `laws.py`. The piano written down is `i-laws-hammer`, the sketch
kept by ear over the others played from the laws. For each of the 88
keys the table holds each partial as that sketch plays it at a medium
strength, as one tone or two, and how its level answers to the strength:
all a note needs to be played without working anything out. It is
written to `target/ambient/piano-model/piano.txt`, which `play` and
`render` take with `--piano`.

A table holds the level of a partial as a slope and a bend in the
strength, which is what the hammer's law comes to between a soft blow
and a firm one.

The laws hold the piano in some thirteen hundred numbers; the table is
those laws read out key by key, and is some ten times as long.

Two things are set as the bank sets them, so that the two pianos can be
heard one against the other in the same piece: each key is tuned as the
SoundFont tunes its recording, and a note let go falls as fast as the
SoundFont lets it fall.

Only the left side of the piano was measured, and the recording's two
sides are far from alike: the low strings are louder on the left, the
high ones on the right, by more than ten decibels for some keys. That
is so where a note is loudest, near its first partials, and not up
where it is bright: there the two sides are much alike. The engine
plays the one side it knows in the middle, the same on both sides, so
each partial is written as loud as the two sides of the recording hold
it together: by how much louder the octave it sits in was on the right,
on the recording of its key. The piano then has no breadth of its own,
and each key is as loud as the bank's.

Placing each partial by its level, louder on one side, was tried and
taken out: the engine widens what is narrow by turning up what its two
sides do not share, and a sound spread that way came out of it six
decibels off in some octaves.

Three things differ from the sketch, and the last lines printed say by
how much. Partials too far under the loudest of their key to be heard
are left out. A firmer note falls a little faster by one number for all
its tones, where the sketch works the fall out again at each strength.
And the hammer's blow is the engine's own noise, as loud in each band.
"""

import math
import os
from multiprocessing import Pool

import numpy as np

from card import PHRASE
from grid import LAYERS, NOTES
from measure import SOURCE, WORK, key_of, recording
from piano import LAWS, RATE, fall_partials, play, recorded_key, tones_of
from reduce import load
from sf2 import SoundFont

OUT = os.path.join(WORK, "piano.txt")
# The strength the tones are told at, a step of strength as the laws
# count it, and the firmest blow that was measured.
MEDIUM = 48
STEP = 24
FIRMEST = 76
# A partial this far under the loudest of its key, at the firmest blow,
# is left out: it is not heard under the others.
KEEP = 70.0
# The player of a SoundFont lets a note fall by this many dB over the
# time the SoundFont gives for letting it go.
LET_GO = 20 * 9.226 / math.log(10)
# The octaves the two sides of a note are set against each other in.
OCTAVES = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]


def as_the_bank(font):
    """For each key, how the bank's own piano is set: by how many cents
    the SoundFont moves its recording, and how long it takes to let a
    note go. The left side's, which is the side that was measured."""
    by_key = {}
    for zone in font.zones:
        if zone.get("pan", 0) >= 0:
            continue
        low, high = zone["keys"]
        for key in range(low, high + 1):
            cents = zone.get("fine", 0) + 100 * zone.get("coarse", 0)
            by_key[key] = (cents, 2 ** (zone.get("release", -12000) / 1200))
    return by_key


def right_side(name):
    """How much louder the right side of a recorded key is than its left,
    in dB: over the first three seconds of the note, in the middle of the
    strengths it was recorded at. For the whole note, with how much that
    moves from one strength to another, then octave by octave. An octave
    in which the note holds next to nothing takes what the nearest one
    that holds something says."""
    louder, by_octave = [], []
    for layer in LAYERS:
        note = "%sv%d" % (name, layer)
        left, right, rate = recording(note)
        onset = load(note)["onset"]
        span = slice(onset, onset + 3 * rate)
        louder.append(10 * math.log10(float(np.mean(right[span] ** 2)) / float(np.mean(left[span] ** 2))))
        sides = [np.abs(np.fft.rfft(side[span])) ** 2 for side in (left, right)]
        # A high note may be over before three seconds are.
        hertz = np.fft.rfftfreq(len(left[span]), 1 / rate)
        held = [
            [float(side[(hertz >= low) & (hertz < high)].sum()) for low, high in zip(OCTAVES, OCTAVES[1:])]
            for side in sides
        ]
        whole = float(sides[0].sum())
        by_octave.append(
            [
                10 * math.log10(there / here) if here > 1e-6 * whole and there > 0 else float("nan")
                for here, there in zip(*held)
            ]
        )
    by_octave = np.array(by_octave)
    octaves = np.array([np.nanmedian(column) if np.isfinite(column).any() else np.nan for column in by_octave.T])
    known = np.nonzero(np.isfinite(octaves))[0]
    octaves = np.array([octaves[known[np.argmin(np.abs(known - at))]] for at in range(len(octaves))])
    return key_of(name), (float(np.median(louder)), float(np.max(louder) - np.min(louder)), octaves.tolist())


def on_the_right(sides, hertz):
    """How much louder a partial at `hertz` on the recording is on its
    right side: what the octave it sits in says."""
    at = int(np.clip(np.searchsorted(OCTAVES, hertz, side="right") - 1, 0, len(OCTAVES) - 2))
    return sides[2][at]


def firmer():
    """By how many dB/s every tone falls faster for a step of strength:
    the one pace that comes nearest to what the law of falls adds at
    each of its moments."""
    falls = LAWS["faint"]["falls"]
    moments = np.array([law["after"] for law in falls])
    added = np.array([law["law"][-1] for law in falls])
    return float(np.sum(moments * added) / np.sum(moments**2))


def one_key(key):
    """The partials of a key as the table holds them: those of the
    sketch at the medium strength, each with how its level bends with
    the strength, and without those that are not heard."""
    soft, medium, firm, firmest = (
        fall_partials(key, strength, True, hammer=True)
        for strength in (MEDIUM - STEP, MEDIUM, MEDIUM + STEP, FIRMEST)
    )
    heard = max(partial["level"] for partial in firmest) - KEEP
    kept = []
    for low, partial, high, top in zip(soft, medium, firm, firmest):
        if top["level"] < heard:
            continue
        told = dict(partial)
        # The law of levels is a slope and a bend in the strength: three
        # strengths say both exactly.
        told["rise"] = (high["level"] - low["level"]) / 2
        told["bend"] = (high["level"] + low["level"]) / 2 - partial["level"]
        kept.append(told)
    return key, kept


def at_strength(partials, strength, faster):
    """The partials of a key as the engine plays them at a strength."""
    reach = (strength - MEDIUM) / STEP
    played = []
    for partial in partials:
        told = dict(partial)
        told["level"] = partial["level"] + partial["rise"] * reach + partial["bend"] * reach**2
        told["pace"] = max(partial["pace"] + faster * reach, 0.05)
        if "lingers" in partial:
            told["lingers"] = max(partial["lingers"] + faster * reach, 0.05)
        played.append(told)
    return played


def level(sound, at, wide=0.2):
    a, b = int((at - wide / 2) * RATE), int((at + wide / 2) * RATE)
    return 10 * math.log10(float(np.mean(sound[max(a, 0) : b] ** 2)) + 1e-14)


def number(value):
    return "%.6g" % value


if __name__ == "__main__":
    if not os.path.exists(SOURCE):
        raise SystemExit(
            "the piano of the bank is not here: %s\n"
            "fetch it with crates/ambient/bank/fetch.sh and detailed.txt, or name it with AMBIENT_PIANO_SOURCE" % SOURCE
        )
    bank = as_the_bank(SoundFont(SOURCE))
    faster = firmer()
    with Pool(8) as pool:
        keys = dict(pool.imap(one_key, range(21, 109)))
        sides = dict(pool.imap(right_side, NOTES))

    lines = [
        "measured-piano 1",
        "# A grand piano as a table of its partials, for traceline-ambient:",
        "# play and render take it with --piano. Made by tools/piano-model/table.py.",
        "#",
        "# Measured on the Salamander Grand Piano by Alexander Holm, in the SF2",
        "# version assembled by roberto@zenvoid.org for the FreePats project,",
        "# under the Creative Commons Attribution 3.0 licence (CC BY 3.0): this",
        "# table is drawn from it, and that credit goes where the table goes.",
        "#",
        "# firmer: dB/s by which every tone falls faster for a step of strength.",
        "# A step of strength is 24 of the 127 a key can be struck at; the",
        "# tones are told at 48.",
        "firmer %s" % number(faster),
        "# blow: a band of the hammer's noise, from and to in hertz; its level",
        "# in dB at middle C, per octave up, per step of strength and its bend;",
        "# how fast it falls in dB/s.",
    ]
    for band in LAWS["knock"]:
        lines.append(
            "blow "
            + " ".join(
                number(band[name]) for name in ("from", "to", "level", "octave", "strength", "bend", "falls")
            )
        )
    lines += [
        "# key: its number, 60 being middle C, and how fast a note let go",
        "# falls, in dB/s. Then a line a partial: hertz, level in dB, its rise",
        "# per step of strength and its bend, how fast it falls in dB/s; and",
        "# where a second tone lingers, how far under the partial it starts in",
        "# dB, how fast it falls, how many hertz from the first it sits, and",
        "# whether it starts a quarter turn after it (1) or before (-1). The",
        "# level is that of the two sides of the piano together, for a piano",
        "# played in the middle.",
    ]
    count = pairs = 0
    for key in range(21, 109):
        cents, seconds = bank[key]
        # A key that was not recorded sits where the recorded one the
        # bank plays it from does.
        side = sides[recorded_key(key)]
        lines.append("key %d %s" % (key, number(LET_GO / seconds)))
        for partial in keys[key]:
            told = [
                partial["frequency"] * 2 ** (cents / 1200),
                partial["level"],
                partial["rise"],
                partial["bend"],
                partial["pace"],
            ]
            if "under" in partial:
                told += [partial["under"], partial["lingers"], partial["apart"], partial["turn"]]
                pairs += 1
            # In the middle, as loud as the two sides together hold it:
            # by the octave the partial sits in on the recording, which
            # for a key that was not recorded is that of its neighbour,
            # a semitone off.
            recorded = partial["frequency"] * 2 ** ((recorded_key(key) - key) / 12)
            told[1] += 10 * math.log10((1 + 10 ** (on_the_right(side, recorded) / 10)) / 2)
            lines.append(" ".join(number(value) for value in told))
            count += 1
    with open(OUT, "w") as out:
        out.write("\n".join(lines) + "\n")
    print(
        "%s: %d partials for 88 keys, %d of them as two tones; %d kB"
        % (os.path.relpath(OUT), count, pairs, os.path.getsize(OUT) // 1000)
    )
    print("a firmer note falls faster by %.2f dB/s a step of strength" % faster)
    print(
        "the right side against the left, from the lowest recorded key up, in dB: "
        + " ".join("%+.0f" % sides[key][0] for key in sorted(sides))
    )
    print(
        "  from one strength to another that moves by %.1f dB in the middle of the keys, %.1f at the most"
        % (float(np.median([side[1] for side in sides.values()])), max(side[1] for side in sides.values()))
    )
    octaves = np.array([side[2] for side in sides.values()])
    print(
        "  octave by octave from %g Hz up, in the middle of the keys: " % OCTAVES[0]
        + " ".join("%+.0f" % value for value in np.median(octaves, axis=0))
    )

    # How far the table is from the sketch it writes down, on the notes
    # of the phrase: a measure, not a judgement.
    notes = sorted({(key_of(name), strength) for _, name, strength, _ in PHRASE})
    cut, moved = [], []
    for key, strength in notes:
        whole = fall_partials(key, strength, True, hammer=True)
        sketch = play(tones_of(whole), 3.0)
        # The same partials as the sketch has them, less those left out.
        names = {partial["n"] for partial in keys[key]}
        left_out = play(tones_of([partial for partial in whole if partial["n"] not in names]), 3.0)
        cut.append(level(left_out, 0.5, 1.0) - level(sketch, 0.5, 1.0))
        table = play(tones_of(at_strength(keys[key], strength, faster)), 3.0)
        moved.append(max(abs(level(table, at) - level(sketch, at)) for at in (0.1, 0.5, 1.0, 2.0)))
    print(
        "against the sketch, on the %d notes of the phrase: what is left out sits %.0f dB"
        " under the note at the least; a note's level is off by %.1f dB in the middle"
        " over its first two seconds, %.1f at the most" % (len(notes), -max(cut), float(np.median(moved)), max(moved))
    )
