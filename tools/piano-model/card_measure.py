"""Reads a recording of a test card and measures the piano in it.

    python3 tools/piano-model/card_measure.py take.wav tools/piano-model/cards/short.mid
    python3 tools/piano-model/card_measure.py take.wav tools/piano-model/cards/full.mid --side right

`--side` is `left` (the default), `right` or `mid`, the two added.

The recording may start before the card does and need not keep its
time to the millisecond: the clap and the notes themselves say where
the card is, and each note is then looked for near where it is due.
Only the notes played alone are measured; the rest of the card is for
later.

For each note it says whether it was found, where it sits, how stiff
its string is, and how well each of its partials is told as tones that
simply die away. A real string is known by the second and the third
together: its stiffness sits on a curve along the keyboard, and its
partials are told to some twenty decibels, not sixty. That its partials
sit where a stiff string puts them proves little alone: partials that
are whole multiples of the note do too.

Where the piano of the bank has been measured (`grid.py`, `knock.py`,
`laws.py`), each note is set beside the same note there. What is
measured is written beside the recording, as `take.measures.json`.

Convert anything that is not a WAV first: `ffmpeg -i take.mp3 take.wav`.
"""

import json
import math
import os
import sys

import numpy as np

from card import read
from laws import STRENGTH
from measure import WORK, measure_sound, name_of, read_wav
from reduce import level_at

LAYER_OF = {strength: layer for layer, strength in STRENGTH.items()}
# Each slice of the recording whose loudness is followed.
SLICE = 0.005


def rises(x, rate):
    """How sharply the recording gets louder, slice by slice, in dB."""
    hop = int(SLICE * rate)
    count = len(x) // hop
    energy = np.square(x[: count * hop]).reshape(count, hop).mean(axis=1)
    level = 10 * np.log10(energy + energy.max() * 1e-7)
    rise = np.zeros(count)
    rise[2:-2] = np.maximum(level[4:] - level[:-4], 0)
    # A blow is looked for a few slices either side of where it is due.
    wide = np.maximum.reduce([np.roll(rise, shift) for shift in range(-3, 4)])
    return rise, wide


def locate(x, rate, card):
    """Where the card starts in the recording and how its time runs
    against the card's, then each note alone near where it is due."""
    rise, wide = rises(x, rate)
    whens = np.array(sorted({note["when"] for note in card["notes"]}))
    best = (-1.0, 0.0, 1.0)
    longest = len(x) / rate
    for pace in np.linspace(0.97, 1.03, 13):
        starts = np.arange(-2.0, max(longest - card["seconds"] * pace + 5.0, 3.0), SLICE)
        at = ((whens[None, :] * pace + starts[:, None]) / SLICE).round().astype(int)
        inside = (at >= 0) & (at < len(wide))
        score = np.where(inside, wide[np.clip(at, 0, len(wide) - 1)], 0).sum(axis=1)
        top = int(np.argmax(score))
        if score[top] > best[0]:
            best = (float(score[top]), float(starts[top]), float(pace))
    _, start, pace = best

    found = []
    drift = 0.0
    alone = [note for note in card["notes"] if note["section"] == "notes"]
    for index, note in enumerate(alone):
        due = note["when"] * pace + start + drift
        low = max(0, int((due - 0.3) / SLICE))
        high = min(len(rise), int((due + 0.3) / SLICE) + 1)
        if high <= low:
            found.append(None)
            continue
        at = low + int(np.argmax(rise[low:high]))
        if rise[at] < 6.0:
            found.append(None)
            continue
        when = at * SLICE
        drift += 0.5 * (when - due)
        until = when + note["hold"] + 1.2
        if index + 1 < len(alone):
            until = min(until, alone[index + 1]["when"] * pace + start + drift - 0.15)
        found.append((when, until))
    return start, pace, alone, found


def bank(key, strength):
    """What was measured of the same note on the piano of the bank."""
    layer = LAYER_OF.get(strength)
    if layer is None or (key - 21) % 3:
        return None
    path = os.path.join(WORK, "measures", "%sv%d.json" % (name_of(key).replace("#", "s"), layer))
    if not os.path.exists(path):
        return None
    with open(path) as source:
        return json.load(source)


def told(measured):
    """How well the six loudest partials are told as dying tones: what
    is left of each, in dB under it. The lower, the more string-like."""
    loudest = sorted(measured["partials"], key=lambda partial: -partial["peak"])[:6]
    if not loudest:
        return float("nan")
    return float(np.mean([10 * math.log10(partial["left"] + 1e-12) for partial in loudest]))


def first_fall(measured):
    """How fast the first partial falls over its first half second."""
    for partial in measured["partials"]:
        if partial["n"] == 1:
            level = level_at(partial["tones"], np.array([0.0, 0.5]))
            return float((level[0] - level[1]) / 0.5)
    return float("nan")


def stiffness_law():
    """The stiffness of the bank's piano along the keyboard, if it has
    been looked for."""
    path = os.path.join(WORK, "laws.json")
    if not os.path.exists(path):
        return None
    with open(path) as source:
        law = json.load(source)["stiffness"]
    return lambda key: math.exp(law["wound"][0] + law["wound"][1] * (key - 60)) + math.exp(
        law["plain"][0] + law["plain"][1] * (key - 60)
    )


def main(path, card_path, side="left"):
    sound, rate = read_wav(path)
    if side == "mid":
        x = sound.mean(axis=1)
    else:
        x = sound[:, 0 if side == "left" or sound.shape[1] == 1 else 1]
    card = read(card_path)
    law = stiffness_law()
    start, pace, alone, found = locate(x, rate, card)
    print(
        "%s: %.1f s at %d Hz; the card %s starts at %.2f s and runs at %.3f of its own time"
        % (os.path.basename(path), len(x) / rate, rate, card["name"], start, pace)
    )
    print(
        "note  strength  found   cents      B       B/law  partials  off(cents)  told(dB)  falls(dB/s)"
        "  | bank: cents  B/B  partials  off  told  falls"
    )
    rows = []
    for note, where in zip(alone, found):
        label = "%-4s  %3d     " % (name_of(note["key"]), note["strength"])
        if where is None:
            print(label + "  no")
            rows.append({"key": note["key"], "strength": note["strength"], "found": False})
            continue
        when, until = where
        piece = x[max(0, int((when - 0.05) * rate)) : int(until * rate)]
        measured = measure_sound(piece, rate, note["key"], longest=max(note["hold"] - 0.15, 0.3))
        cents = 1200 * math.log2(measured["f0"] / (440 * 2 ** ((note["key"] - 69) / 12)))
        row = {
            "key": note["key"],
            "strength": note["strength"],
            "found": True,
            "when": when,
            "cents": cents,
            "stiffness": measured["stiffness"],
            "against_law": measured["stiffness"] / law(note["key"]) if law else float("nan"),
            "partials": len(measured["partials"]),
            "off": measured["off"],
            "told": told(measured),
            "falls": first_fall(measured),
            "measured": measured,
        }
        line = label + " yes  %+6.1f  %.2e  %5.2f  %6d  %9.1f  %8.1f  %10.1f" % (
            cents,
            row["stiffness"],
            row["against_law"],
            row["partials"],
            row["off"],
            row["told"],
            row["falls"],
        )
        same = bank(note["key"], note["strength"])
        if same is not None:
            theirs = 1200 * math.log2(same["f0"] / (440 * 2 ** ((note["key"] - 69) / 12)))
            line += "   | %+6.1f  %4.2f  %5d  %5.1f  %5.1f  %5.1f" % (
                theirs,
                row["stiffness"] / same["stiffness"],
                len(same["partials"]),
                same.get("off", float("nan")),
                told(same),
                first_fall(same),
            )
        print(line)
        rows.append(row)
    there = [row for row in rows if row["found"]]
    print()
    print("found %d notes of %d" % (len(there), len(rows)))
    if there:
        middle = lambda name: float(np.nanmedian([row[name] for row in there]))
        print(
            "in the middle of them: partials %.1f cents off a stiff string, told to %.1f dB"
            % (middle("off"), middle("told"))
        )
        if law:
            ratios = np.array([row["against_law"] for row in there])
            print(
                "stiffness against the law of the bank's piano: %.2f in the middle,"
                " from %.2f to %.2f" % (np.median(ratios), ratios.min(), ratios.max())
            )
        else:
            print(
                "the piano of the bank has not been measured here, so nothing is set"
                " beside it: run grid.py, knock.py and laws.py"
            )
    with open(os.path.splitext(path)[0] + ".measures.json", "w") as out:
        json.dump(
            {
                "recording": os.path.basename(path),
                "card": card["name"],
                "side": side,
                "start": start,
                "pace": pace,
                "notes": rows,
            },
            out,
        )


if __name__ == "__main__":
    words = sys.argv[1:]
    side = "left"
    if "--side" in words:
        at = words.index("--side")
        if at + 1 >= len(words) or words[at + 1] not in ("left", "right", "mid"):
            raise SystemExit("« --side » is followed by left, right or mid")
        side = words[at + 1]
        del words[at : at + 2]
    if len(words) != 2:
        raise SystemExit(
            "give a recording and the card it was made from, as in\n"
            "  python3 tools/piano-model/card_measure.py take.wav tools/piano-model/cards/short.mid"
        )
    main(words[0], words[1], side)
