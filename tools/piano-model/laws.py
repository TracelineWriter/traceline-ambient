"""Looks for the laws under what was measured: a few curves along the
keyboard and across the strengths, in place of a table a note.

    python3 tools/piano-model/laws.py

After `grid.py`, `knock.py` and `sides.py`. It fits, prints how well, and
writes `target/ambient/piano-model/laws.json`, which the sketches play
from.
"""

import json
import math
import os

import numpy as np

from grid import HARD, LAYERS, NOTES
from knock import EDGES
from measure import SOURCE, WORK, key_of, recording, split, stiff
from reduce import heard_at, heard_over, level_at, load, tidy

# The middle of the strengths each layer answers to, as the bank has them.
STRENGTH = {1: 13, 2: 30, 4: 40, 6: 48, 8: 60, 10: 76}
# The same for the layers measured above the firmest the bank keeps.
HARD_STRENGTH = {12: 92, 14: 108, 16: 124}
# The firmest blow of the bank, and a step of strength: what a harder
# blow adds is counted in steps above the one.
FIRMEST = STRENGTH[10]
STEP = 24
# A partial's fall is told by how far under its start it sits at each of
# these moments after the blow.
MOMENTS = [0.25, 0.5, 1.0, 2.0, 4.0]
# No partial is followed under this level: that far down it is not heard,
# and what the measure says of it there is a guess.
SILENCE = -90.0
# No fall is told beyond this: further down a partial is gone either way.
GONE = 60.0
# The octaves the two sides of a note are set against each other in: as
# in `sides.py`, which measures them.
SIDE_OCTAVES = [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]
# The partials a note is played with: no more than this many, and none
# above this frequency.
MOST = 160
HIGHEST = 0.45 * 48000


def gather():
    rows = []
    for name in NOTES:
        for layer in LAYERS:
            measured = tidy(load("%sv%d" % (name, layer)))
            for partial in measured["partials"]:
                tones = partial["tones"]
                times = np.array([0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 6.0])
                level = level_at(tones, times)
                lasting = partial["lasting"]
                early = (level[0] - level[2]) / 0.5
                if lasting < 0.5:
                    early = (level[0] - level[1]) / 0.25
                late = under = float("nan")
                if lasting >= 5.0:
                    late = (level[4] - level[6]) / 4.0
                    under = level[0] - (level[5] + late * 4.0)
                elif lasting >= 2.5:
                    late = (level[3] - level[5]) / 3.0
                    under = level[0] - (level[4] + late * 2.0)
                elif partial["peak"] > 10 ** (-70 / 20):
                    # Loud enough to have been followed down by 50 dB,
                    # and gone before 2.5 s: nothing lingers that counts.
                    under = 40.0
                apart = float("nan")
                if len(tones) >= 2 and tones[1]["level"] > 0.25 * tones[0]["level"]:
                    apart = abs(tones[0]["frequency"] - tones[1]["frequency"])
                # How far under the loudest it was heard the partial sits
                # at each moment, its tones added as they really add.
                loudest = 20 * math.log10(partial["peak"])
                heard = heard_at(tones, MOMENTS)
                falls = np.maximum(loudest - np.maximum(heard, SILENCE), 0.0)
                # The same fall, where a partial that goes out of hearing
                # is taken to go on falling as it was, and not to stop
                # there: stopped, a faint partial would seem to last.
                gone = np.clip(loudest - heard, 0.0, GONE)
                rows.append(
                    (
                        measured["key"],
                        STRENGTH[layer],
                        partial["n"],
                        partial["frequency"],
                        20 * math.log10(partial["peak"]),
                        early,
                        late,
                        under,
                        apart,
                        lasting,
                        measured["f0"],
                        measured["stiffness"],
                        *falls,
                        *gone,
                    )
                )
    names = "key strength n frequency start early late under apart lasting f0 stiffness".split()
    names += ["fall%d" % at for at in range(len(MOMENTS))]
    names += ["gone%d" % at for at in range(len(MOMENTS))]
    table = np.array(rows, dtype=float)
    return {name: table[:, at] for at, name in enumerate(names)}


def unfound():
    """The partials a note is played with that the measure did not find
    on it: for each, where a string that stiff puts it, and a level it
    cannot be above, that of the faintest partial found near it on the
    same note. Past the last one found, that is the faintest of the last
    few. A partial is found where it stands clear of what surrounds it,
    so one that was not found is no louder than its neighbours that
    were.
    """
    rows = []
    for name in NOTES:
        for layer in LAYERS:
            measured = tidy(load("%sv%d" % (name, layer)))
            found = {partial["n"]: 20 * math.log10(partial["peak"]) for partial in measured["partials"]}
            if not found:
                continue
            numbers = np.array(sorted(found))
            levels = np.array([found[n] for n in numbers])
            for n in range(1, MOST + 1):
                frequency = float(stiff(n, measured["f0"], measured["stiffness"]))
                if frequency >= HIGHEST:
                    break
                if n in found:
                    continue
                near = np.abs(numbers - n) <= 4
                cap = levels[near].min() if near.any() else levels[-4:].min()
                rows.append((measured["key"], STRENGTH[layer], n, frequency, cap))
    names = "key strength n frequency cap".split()
    table = np.array(rows, dtype=float)
    return {name: table[:, at] for at, name in enumerate(names)}


def robust(design, target, turns=8):
    """Least squares that does not follow the odd ones out."""
    weight = np.ones(len(target))
    for _ in range(turns):
        root = np.sqrt(weight)[:, None]
        found, *_ = np.linalg.lstsq(design * root, target * root[:, 0], rcond=None)
        error = target - design @ found
        spread = 1.4826 * np.median(np.abs(error)) + 1e-9
        weight = 1.0 / np.maximum(1.0, np.abs(error) / (1.5 * spread))
    return found, spread


KNOTS = np.array([21.0, 33.0, 45.0, 57.0, 69.0, 81.0, 96.0])


def hats(x, knots):
    """A curve given by its value at a few points and straight between
    them: one column a point."""
    x = np.clip(np.asarray(x, dtype=float), knots[0], knots[-1])
    out = np.zeros((len(x), len(knots)))
    at = np.clip(np.searchsorted(knots, x, side="right") - 1, 0, len(knots) - 2)
    share = (x - knots[at]) / (knots[at + 1] - knots[at])
    out[np.arange(len(x)), at] = 1 - share
    out[np.arange(len(x)), at + 1] = share
    return out


BODY = np.geomspace(25.0, 20000.0, 30)


def comb(n, where):
    """A string struck at a share `where` of its length barely wakes the
    partials that have a still point there."""
    return 20 * np.log10(np.maximum(np.abs(np.sin(math.pi * n * where)), 0.12))


# Sixteen keys out of seventeen, from the lowest to the middle of the
# keyboard, say the same: the hammer meets the string at 1/8.3 of it.
STRUCK_AT = 1 / 8.3


def dips(key, n, places=None):
    """What the place of the hammer takes from each partial of a key, in
    dB. With no `places` every string is struck at the same share of its
    length. With them, each recorded string says for itself whether its
    partials show that place (see `fit_struck`), and one that does not
    has no dip; a key that was not recorded goes by the recorded one
    nearest to it.
    """
    if places is None:
        return comb(n, STRUCK_AT)
    recorded = np.array(places["keys"], dtype=float)
    nearest = np.abs(np.asarray(key, dtype=float)[:, None] - recorded[None, :]).argmin(1)
    where = np.array(places["where"])[nearest]
    return np.where(where > 0, comb(n, where), 0.0)


def solve(design, target, ridge_from=None, ridge=0.0, counts=None):
    rows = len(target)
    if counts is not None:
        design = design * np.sqrt(counts)[:, None]
        target = target * np.sqrt(counts)
    if ridge_from is not None:
        count = design.shape[1] - ridge_from
        extra = np.zeros((count, design.shape[1]))
        extra[np.arange(count), ridge_from + np.arange(count)] = ridge
        design = np.concatenate([design, extra])
        target = np.concatenate([target, np.zeros(count)])
    weight = np.ones(len(target))
    for _ in range(8):
        root = np.sqrt(weight)[:, None]
        found, *_ = np.linalg.lstsq(design * root, target * root[:, 0], rcond=None)
        error = target - design @ found
        spread = 1.4826 * np.median(np.abs(error[:rows])) + 1e-9
        weight = 1.0 / np.maximum(1.0, np.abs(error) / (1.5 * spread))
        weight[rows:] = 1.0
    if counts is not None:
        spread = 1.4826 * np.median(np.abs(error[:rows] / np.sqrt(counts)))
    return found, float(spread)


FIRST = 4


def level_design(key, strength, n, frequency):
    """The columns of the law of levels. The first partials are what a
    note is mostly made of, and each has a curve of its own along the
    keyboard; those above share a slope and a bend. All get louder with
    the strength at their own pace, fast at first and then less. The
    body is the same for every note.
    """
    reach = (np.asarray(strength, dtype=float) - 48) / 24
    order = np.log2(n)
    along = hats(key, KNOTS)
    body = hats(np.log2(np.clip(frequency, BODY[0], BODY[-1])), np.log2(BODY))
    columns = []
    for one in range(1, FIRST + 1):
        this = (n == one)[:, None]
        columns += [along * this, along * (reach[:, None] * this), along * ((reach**2)[:, None] * this)]
    above = (n > FIRST)[:, None]
    columns += [
        along * above,
        along * reach[:, None] * above,
        along * (reach**2)[:, None] * above,
        along * order[:, None] * above,
        along * (reach * order)[:, None] * above,
        along * (order**2)[:, None] * above,
        body,
    ]
    return np.concatenate(columns, 1)


def heard(start):
    """How much a partial counts in a fit: a loud one fully, one at the
    edge of hearing a fifth as much."""
    return np.clip(10 ** ((np.asarray(start) + 55) / 40), 0.2, 1.0)


def rate_design(key, n, strength):
    reach = (np.asarray(strength, dtype=float) - 48) / 24
    return np.concatenate([hats(key, KNOTS), np.log2(n)[:, None], reach[:, None]], 1)


def fall_design(key, n, strength, bent=False):
    """The columns of a law of falls. As for the levels, each of the
    first partials has a curve of its own along the keyboard: they are
    what is left of a note once it has rung a while, and they do not
    fall as the crowd above them does. Those above share a curve, and a
    slope from one partial to the next that changes along the keyboard.
    With `bent` the slope bends too: the partials just above the first
    few fall faster than a straight line drawn from the high ones says.
    """
    reach = (np.asarray(strength, dtype=float) - 48) / 24
    along = hats(key, KNOTS)
    columns = [along * (n == one)[:, None] for one in range(1, FIRST + 1)]
    above = (n > FIRST)[:, None]
    order = (np.log2(n) - 3)[:, None]
    columns += [along * above, along * order * above]
    if bent:
        columns.append(along * order**2 * above)
    columns.append(reach[:, None])
    return np.concatenate(columns, 1)


def strings(d, level_law, falls, fallen="fall", bent=False):
    """What each recorded string keeps to itself. The first partials of
    a note sit a little off the laws, in level and in fall, by much the
    same at every strength: one string is voiced or tuned a little
    unlike its neighbours. For each recorded key and each of its first
    partials, the middle of what the laws leave across the strengths.
    `fallen` names the fall the law of falls was fitted on, and `bent`
    says whether its slope bends.
    """
    key, n = d["key"], d["n"]
    level_left = d["start"] - comb(n, STRUCK_AT) - level_design(key, d["strength"], n, d["frequency"]) @ level_law
    design = fall_design(key, n, d["strength"], bent)
    fall_left = np.stack(
        [d["%s%d" % (fallen, at)] - design @ np.array(law["law"]) for at, law in enumerate(falls)], 1
    )
    keys = sorted(set(key))
    levels, fallen = [], []
    for one_key in keys:
        levels.append([])
        fallen.append([])
        for one in range(1, FIRST + 1):
            pick = (key == one_key) & (n == one) & (d["start"] > -85)
            if pick.any():
                levels[-1].append(float(np.median(level_left[pick])))
                fallen[-1].append(np.median(fall_left[pick], axis=0).tolist())
            else:
                levels[-1].append(0.0)
                fallen[-1].append([0.0] * len(falls))
    return {"keys": [int(k) for k in keys], "level": levels, "falls": fallen}


def fit_all():
    d = gather()
    key, strength, n, frequency = d["key"], d["strength"], d["n"], d["frequency"]
    out = {"knots": KNOTS.tolist(), "body": BODY.tolist(), "struck_at": STRUCK_AT}

    # Stiffness: the wound strings, stiffer as they get shorter going
    # down, and the plain ones, stiffer going up.
    keys = np.array(sorted(set(key[key <= 90])))
    measured = np.array([np.median(d["stiffness"][key == k]) for k in keys])
    best = None
    for a2 in np.linspace(-9.5, -7.0, 101):
        for b2 in np.linspace(0.07, 0.11, 41):
            plain = np.exp(a2 + b2 * (keys - 60))
            rest = measured - plain
            low = (rest > 0) & (keys < 45)
            if low.sum() < 4:
                continue
            (a1, b1), *_ = np.linalg.lstsq(
                np.stack([np.ones(low.sum()), keys[low] - 60], 1), np.log(rest[low]), rcond=None
            )
            told = np.exp(a1 + b1 * (keys - 60)) + plain
            error = float(np.sqrt(np.mean(np.log(told / measured) ** 2)))
            if best is None or error < best[0]:
                best = (error, float(a1), float(b1), float(a2), float(b2))
    out["stiffness"] = {"wound": best[1:3], "plain": best[3:5], "off": best[0]}

    # Where each key really sits: a piano is tuned wider than the scale.
    every = np.array(sorted(set(key)))
    cents = np.array(
        [1200 * np.log2(np.median(d["f0"][key == k]) / (440 * 2 ** ((k - 69) / 12))) for k in every]
    )
    out["stretch"] = {"keys": every.tolist(), "cents": cents.tolist()}

    # Levels.
    keep = (d["start"] > -100) & (key <= 96)
    struck = comb(n, STRUCK_AT)
    design = level_design(key, strength, n, frequency)
    found, spread = solve(
        design[keep],
        (d["start"] - struck)[keep],
        ridge_from=design.shape[1] - len(BODY),
        ridge=3.0,
        counts=heard(d["start"][keep]),
    )
    left = (d["start"] - struck - design @ found)[keep]
    low = n[keep] <= FIRST
    out["level"] = {
        "law": found.tolist(),
        "spread": spread,
        # What the law leaves, for the first partials and for the others.
        "spread_first": float(1.4826 * np.median(np.abs(left[low] - np.median(left[low])))),
        "spread_above": float(1.4826 * np.median(np.abs(left[~low] - np.median(left[~low])))),
    }

    # How fast a partial first falls, how fast later, how far under its
    # start the lingering part sits, how far apart its two tones are.
    loud = (d["start"] > -85) & (key <= 96)
    design = rate_design(key, n, strength)
    for name, floor, top in (("early", 0.2, 150.0), ("late", 0.1, 60.0), ("apart", 0.005, 30.0)):
        value = d[name]
        keep = loud & np.isfinite(value) & (value > floor) & (value < top)
        found, spread = solve(design[keep], np.log2(value[keep]), counts=heard(d["start"][keep]))
        out[name] = {"law": found.tolist(), "spread": spread}
    keep = loud & np.isfinite(d["under"])
    found, spread = solve(
        design[keep], np.clip(d["under"][keep], 0, 40), counts=heard(d["start"][keep])
    )
    out["under"] = {"law": found.tolist(), "spread": spread}

    # The same fall told another way, with no guess to make about the
    # partials that are gone early: how far under its start each partial
    # sits at a few moments. The four laws above take a partial that is
    # gone before 2.5 s to have nothing that lingers, and give the first
    # partials the curve of all the others: above the middle of the
    # keyboard that silences notes that are heard to ring on.
    design = fall_design(key, n, strength)
    out["falls"] = []
    for at, moment in enumerate(MOMENTS):
        found, spread = solve(design[loud], d["fall%d" % at][loud], counts=heard(d["start"][loud]))
        out["falls"].append({"after": moment, "law": found.tolist(), "spread": spread})
    out["strings"] = strings(d, np.array(out["level"]["law"]), out["falls"])
    out["faint"] = fit_faint(d, np.array(out["level"]["law"]))
    out["hammer"] = fit_hammer(d, out["faint"])
    out["struck"] = fit_struck(d)
    out["struck"]["hammer"] = fit_hammer(d, out["faint"], out["struck"])
    out["struck"]["above"] = fit_above(d, out["struck"]["hammer"], out["struck"])
    out["top"] = fit_top()
    out["sides"] = fit_sides()
    out["knock"] = fit_blow()
    out["blows"] = fit_blows(out["knock"])
    out["hard"] = fit_hard()
    out["beats"] = fit_beats(d)
    return out


def fit_beats(d):
    """Which partials of each recorded string beat, and how fast.

    A partial that falls fast and then lingers is told as two tones, and
    the law of `apart` sets every such pair a fraction of a hertz apart.
    Two tones apart beat: where the first has fallen to the level of the
    second they cancel for a moment, and the partial drops and comes
    back. Most partials of the recording do not: they fall in two
    stages and never dip. Played from that law, the fifth partial of A1
    dips by 22 dB where the recording's does not move.

    So each recorded string says which of its partials were measured as
    two tones apart, at two strengths or more, and by how many hertz in
    the middle of those. Every other partial has its two tones on one
    frequency, a quarter turn from each other: they then add as energies
    do, and the partial falls in two stages without a dip.
    """
    keys = sorted(set(d["key"]))
    apart = []
    for one_key in keys:
        told = {}
        mine = d["key"] == one_key
        for n in sorted(set(d["n"][mine])):
            found = d["apart"][mine & (d["n"] == n)]
            found = found[np.isfinite(found)]
            if len(found) >= 2:
                told[str(int(n))] = float(np.median(found))
        apart.append(told)
    return {"keys": [int(one_key) for one_key in keys], "apart": apart}


# The partials a string's curve above the firm blow is told at: between
# them it runs straight, along the octaves of the partials.
HARD_AT = [1, 2, 4, 8, 16, 32, 64, 128]


def fit_hard():
    """What a blow harder than the firmest of the bank adds.

    The laws above are told from the layers the bank keeps, up to the
    tenth, and a harder blow was that one made louder. The recording has
    six layers more, and they are not that: at the hardest, a string's
    first partials start some 7 dB louder than at the tenth and its high
    ones 15 to 28, which is a brighter note and not only a louder one.
    Measured on three of those layers, the gain of a partial grows nearly
    as the strength does, so one number tells it: how many dB a step of
    strength above the firm blow adds. Each recorded string says it for
    itself, as a curve along its partials, told at a few of them; a
    partial that the tenth layer does not show is not counted, and the
    curve runs on past the last that is.

    The blow grows too, band by band: one number a band for the whole
    keyboard, the one in the middle of what the strings say.

    Nothing here reads or changes what the layers of the bank told: a
    note no harder than the firm blow is what it was.
    """
    def starts(note):
        return {partial["n"]: 20 * math.log10(partial["peak"]) for partial in tidy(load(note))["partials"]}

    at = np.log2(HARD_AT)
    second = np.diff(np.eye(len(at)), 2, axis=0)
    first = np.diff(np.eye(len(at)), 1, axis=0)
    keys, louder, left = [], [], []
    for name in NOTES:
        firm = starts("%sv10" % name)
        x, over, gain = [], [], []
        for layer in HARD:
            hard = starts("%sv%d" % (name, layer))
            for n in firm:
                if n in hard:
                    x.append(math.log2(n))
                    over.append((HARD_STRENGTH[layer] - FIRMEST) / STEP)
                    gain.append(hard[n] - firm[n])
        x, over, gain = np.array(x), np.array(over), np.array(gain)
        design = hats(np.clip(x, at[0], at[-1]), at) * over[:, None]
        # Smooth along the partials, a place that nothing tells taking
        # after its neighbours; and a partial far from the rest, a node
        # of the hammer's place or a slip of the measure, counts less.
        weights = np.ones(len(gain))
        for _ in range(6):
            law = np.linalg.lstsq(
                np.concatenate([design * weights[:, None], second, 0.3 * first]),
                np.concatenate([gain * weights, np.zeros(len(second) + len(first))]),
                rcond=None,
            )[0]
            weights = 1 / np.maximum(1.0, np.abs(design @ law - gain) / 3.0)
        keys.append(key_of(name))
        louder.append(law.tolist())
        left.append(float(np.sqrt(np.mean((design @ law - gain) ** 2))))
    with open(os.path.join(WORK, "knocks.json")) as source:
        knocks = json.load(source)
    rise = [[] for _ in EDGES[:-1]]
    for name in NOTES:
        firm = knocks["%sv10" % name]
        for layer in HARD:
            hard = knocks.get("%sv%d" % (name, layer))
            if hard is None:
                raise SystemExit("the blow was not measured at the hard layers: run tools/piano-model/knock.py again")
            for band, (a, b) in enumerate(zip(firm, hard)):
                if a and b:
                    rise[band].append((b["level"] - a["level"]) / ((HARD_STRENGTH[layer] - FIRMEST) / STEP))
    return {
        "from": FIRMEST,
        "step": STEP,
        "keys": keys,
        "partials": HARD_AT,
        "louder": louder,
        "left": left,
        # A band too few notes tell of grows as the others do not: not at all.
        "blow": [float(np.median(told)) if len(told) >= 6 else 0.0 for told in rise],
        "blow_told": [len(told) for told in rise],
    }


def fit_faint(d, first):
    """The law of levels, the law of falls and what each string keeps,
    fitted again so that the faint partials are right too. The fits
    above take a faint partial for a louder and a longer one, three ways,
    and a piano played from them is too bright:

    - They hear only the partials the measure found, and a partial is
      found where it is loud: of a partial found on one note in three,
      the law learns the level it has on that one. Here a partial that
      was not found counts too, as no louder than the faintest found
      near it on the same note.
    - They count a loud partial for more than a faint one, by its level
      as measured: of two partials that should be alike, the one that
      came out louder weighs more. Here a partial counts by the level
      the law gives it.
    - A partial that fell out of hearing was taken to stop falling
      there, so that one that starts near silence seemed hardly to fall
      at all, and rang on for seconds. Here it goes on falling.

    That alone leaves the piano too dull once a note rings. A law says
    how far the partial in the middle has fallen; but what is heard of
    the many partials above the first few is their sum, and the sum is
    carried by those that fall slowest. So for them the law of falls is
    then moved to what is left of their energy on average, which is more
    than what is left of the one in the middle: by little for the
    partials just above the first few, by more for the high ones, whose
    falls are the most unlike one another. Only a partial the measure
    was still following at a moment says so for that moment: one it had
    lost by then is taken to be where the law puts it, since where its
    tones would be by then is a guess. The first partials need none of
    it: each string says how its own fall.

    `first` is the law of levels as fitted above, to start from.
    """
    key, strength, n, frequency = d["key"], d["strength"], d["n"], d["frequency"]
    found = (d["start"] > -100) & (key <= 96)
    missing = unfound()
    there = missing["key"] <= 96
    missing = {name: column[there] for name, column in missing.items()}
    struck = np.concatenate([comb(n[found], STRUCK_AT), comb(missing["n"], STRUCK_AT)])
    design = np.concatenate(
        [
            level_design(key, strength, n, frequency)[found],
            level_design(missing["key"], missing["strength"], missing["n"], missing["frequency"]),
        ]
    )
    count = int(found.sum())
    measured = (d["start"][found]) - struck[:count]
    cap = missing["cap"] - struck[count:]
    law = first
    for _ in range(8):
        told = design @ law
        # A partial that was not found pulls the law down to what it
        # cannot be above, and leaves it alone once it is under.
        target = np.concatenate([measured, np.minimum(told[count:], cap)])
        law, spread = solve(
            design,
            target,
            ridge_from=design.shape[1] - len(BODY),
            ridge=3.0,
            counts=heard(told + struck),
        )
    out = {"level": {"law": law.tolist(), "spread": spread, "unfound": int(len(cap))}}

    told = level_design(key, strength, n, frequency) @ law + comb(n, STRUCK_AT)
    design = fall_design(key, n, strength, True)
    out["falls"] = []
    knots = len(KNOTS)
    shared = slice(FIRST * knots, (FIRST + 1) * knots)
    slope = slice((FIRST + 1) * knots, (FIRST + 2) * knots)
    order = np.log2(n) - 3
    # The partials above the first few, from those next to them up.
    groups = [found & (n > low) & (n <= high) for low, high in ((FIRST, 8), (8, 16), (16, 32), (32, MOST))]
    for at, moment in enumerate(MOMENTS):
        fall, spread = solve(design[found], d["gone%d" % at][found], counts=heard(told[found]))
        where, kept, weight = [], [], []
        for group in groups:
            # How far each partial has fallen beyond what the law says,
            # held to twice what the law usually leaves so that no odd
            # one out carries the average by itself.
            beyond = np.clip(d["gone%d" % at][group] - design[group] @ fall, -2 * spread, 2 * spread)
            beyond[d["lasting"][group] < moment] = 0.0
            counts = heard(told[group])
            where.append(float(np.sum(counts * order[group]) / np.sum(counts)))
            kept.append(10 * math.log10(float(np.sum(counts * 10 ** (-beyond / 10)) / np.sum(counts))))
            weight.append(float(np.sum(counts)))
        # A straight line through what each group keeps: so much for a
        # partial at the eighth, and so much more an octave of partials
        # up. The curve and the slope those partials share along the
        # keyboard are one value a knot: taking the same from each takes
        # it from every partial.
        more, slower = np.polyfit(where, kept, 1, w=np.sqrt(weight))
        fall[shared] -= slower
        fall[slope] -= more
        out["falls"].append(
            {"after": moment, "law": fall.tolist(), "spread": spread, "slower": float(slower), "more": float(more)}
        )
    out["strings"] = strings(d, law, out["falls"], "gone", True)
    return out


def still_design(key, n, frequency):
    """The columns of what a partial's level owes to its key and to
    itself, whatever the strength: a curve along the keyboard for each
    of the first partials; a curve, a slope and a bend for those above;
    and the body, the same for every note, whose columns come last.
    """
    along = hats(key, KNOTS)
    order = np.log2(n)
    body = hats(np.log2(np.clip(frequency, BODY[0], BODY[-1])), np.log2(BODY))
    columns = [along * (n == one)[:, None] for one in range(1, FIRST + 1)]
    above = (n > FIRST)[:, None]
    columns += [along * above, along * order[:, None] * above, along * (order**2)[:, None] * above, body]
    return np.concatenate(columns, 1)


def hammer_shape(key, strength, frequency, blow):
    """What the hammer's blow lets through at a frequency, in dB. The
    hammer pushes on the string for a moment, and a push that lasts lets
    little through above a corner, which is about one over how long it
    lasts. A harder blow is a shorter one, and a hammer high on the
    keyboard is a lighter one that leaves the string sooner: the corner
    climbs with the strength and with the key. `blow` is the logarithm
    of the corner at middle C and at the medium strength, what an octave
    up adds to it, what a step of strength adds and how that bends, and
    how steep the fall above the corner is: 1 is 6 dB an octave.
    """
    reach = (np.asarray(strength, dtype=float) - 48) / 24
    at_c, octave, quicker, bend, steep = blow
    corner = np.exp(at_c + octave * (np.asarray(key, dtype=float) - 60) / 12 + quicker * reach + bend * reach**2)
    return -10 * np.log10(1 + (np.asarray(frequency) / corner) ** (2 * steep))


def hammer_level(key, strength, n, frequency, law):
    """The level of a partial where the strength acts as a hammer does:
    what the partial owes to its key and to itself, a gain for the whole
    note that the strength sets, and what the blow lets through."""
    reach = (np.asarray(strength, dtype=float) - 48) / 24
    along = hats(key, KNOTS)
    level = still_design(key, n, frequency) @ np.array(law["still"])
    level += (along @ np.array(law["louder"])) * reach + (along @ np.array(law["bend"])) * reach**2
    return level + hammer_shape(key, strength, frequency, law["blow"])


def fit_struck(d):
    """Which of the recorded strings show where the hammer meets them.

    A string struck at a share of its length barely wakes the partials
    that have a still point there, and the laws above take that share to
    be the same all along the keyboard. It was found on the low strings,
    and it is theirs: from the lowest key up to F#2 every recorded
    string shows it. Above, two strings do and the others do not. Their
    partials dip here and there, each string its own way, and a comb at
    the common place tells them worse than no comb at all: it digs a
    hole at the eighth partial where the string has none. On A4 the law
    then puts that partial fifteen to nineteen decibels under where it
    was measured, and those beside it too high.

    So each recorded string says for itself: it keeps the common place
    if its partials are told better with the comb there than with none,
    at every strength together, and has no comb otherwise. Told is a
    smooth curve through the levels of its first forty partials at each
    strength, and how far they sit from it; `gain` is by how many
    decibels the comb brings them nearer, on average.
    """
    keys = sorted(set(d["key"]))
    where, gains = [], []
    for key in keys:
        plain, combed = [], []
        for strength in sorted(set(d["strength"])):
            pick = (d["key"] == key) & (d["strength"] == strength) & (d["n"] <= 40) & (d["start"] > -95)
            # Too few partials to tell a dip from a slope.
            if pick.sum() < 6:
                continue
            n = d["n"][pick]
            order = np.log2(n)
            curve = np.stack([np.ones(len(n)), order, order**2, order**3], 1)
            for left, level in ((plain, d["start"][pick]), (combed, d["start"][pick] - comb(n, STRUCK_AT))):
                found, _ = robust(curve, level)
                left.append(np.abs(level - curve @ found))
        if not plain:
            where.append(0.0)
            gains.append(0.0)
            continue
        plain, combed = float(np.mean(np.concatenate(plain))), float(np.mean(np.concatenate(combed)))
        where.append(STRUCK_AT if combed < plain else 0.0)
        gains.append(plain - combed)
    # The lowest string that does not show the place: those under it
    # all do.
    lowest = min(int(key) for key, place in zip(keys, where) if place == 0.0)
    return {"keys": [int(key) for key in keys], "where": where, "gain": gains, "from": lowest}


def fit_hammer(d, faint, places=None):
    """The law of levels once more, with the strength acting as a
    hammer does. The laws above give each partial a slope and a bend of
    its own in the strength: curves, which say nothing of a partial that
    was seldom found, and the high partials of the low notes are found
    at the firm strengths alone. Measured, those come out too faint.

    Here the strength does two things only. It makes the whole note
    louder, by a gain that changes along the keyboard. And it moves the
    corner above which the hammer's blow lets little through: five
    numbers for the whole piano, in `hammer_shape`. The same partial is
    measured to grow by some ten decibels from a soft blow to a firm one
    under the corner, and by thirty to forty above it.

    What is not found counts as in `fit_faint`, and a partial counts by
    the level the laws of `faint` give it. And as for the falls there,
    the law is then moved, for the partials above the first few, from
    the level of the one in the middle to the level they hold together:
    an octave full of partials is heard as their sum, which the loudest
    carry. That is where the low notes were short: they have the most
    partials to an octave.

    With `places`, each recorded string says whether its partials show
    the place of the hammer: see `fit_struck`. The law is then left at
    the level of the partial in the middle: what the partials of such a
    string hold together, the string says for itself, in `fit_above`.
    """
    key, strength, n, frequency = d["key"], d["strength"], d["n"], d["frequency"]
    found = (d["start"] > -100) & (key <= 96)
    missing = unfound()
    there = missing["key"] <= 96
    keys = np.concatenate([key[found], missing["key"][there]])
    strengths = np.concatenate([strength[found], missing["strength"][there]])
    numbers = np.concatenate([n[found], missing["n"][there]])
    hertz = np.concatenate([frequency[found], missing["frequency"][there]])
    count = int(found.sum())
    struck = dips(keys, numbers, places)
    measured = d["start"][found] - struck[:count]
    cap = missing["cap"][there] - struck[count:]
    before = level_design(keys, strengths, numbers, hertz) @ np.array(faint["level"]["law"])
    # A partial counts by the level the laws of `faint` give it, which
    # were fitted with the common place.
    counts = heard(before + comb(numbers, STRUCK_AT))

    reach = (strengths - 48) / 24
    along = hats(keys, KNOTS)
    still = still_design(keys, numbers, hertz)
    body = still.shape[1] - len(BODY)
    # The body's columns last, where they are held near nothing.
    design = np.concatenate([still[:, :body], along * reach[:, None], along * (reach**2)[:, None], still[:, body:]], 1)
    ridge_from = design.shape[1] - len(BODY)
    root = np.sqrt(counts)
    held = np.zeros((len(BODY), design.shape[1]))
    held[np.arange(len(BODY)), ridge_from + np.arange(len(BODY))] = 3.0
    weighted = np.concatenate([design * root[:, None], held])

    def fit(blow, told, turns):
        """The rest of the law for a blow, from where it was, and how
        far the whole then is from the measures: no partial counts for
        more than fifteen decibels off."""
        shape = hammer_shape(keys, strengths, hertz, blow)
        for _ in range(turns):
            target = np.concatenate([measured - shape[:count], np.minimum(told[count:], cap - shape[count:])])
            law, *_ = np.linalg.lstsq(weighted, np.concatenate([target * root, np.zeros(len(BODY))]), rcond=None)
            told = design @ law
        off = np.concatenate(
            [measured - shape[:count] - told[:count], np.minimum(cap - shape[count:] - told[count:], 0.0)]
        )
        return float(np.sum(counts * np.minimum(off**2, 15.0**2))), law, told

    # The five numbers of the blow are looked for one at a time, by
    # steps that halve when none of them helps any more.
    blow = np.array([math.log(1500.0), 0.3, 0.3, 0.0, 3.0])
    steps = np.array([0.3, 0.15, 0.1, 0.05, 0.5])
    best, law, told = fit(blow, before - hammer_shape(keys, strengths, hertz, blow), 4)
    for _ in range(18):
        moved = False
        for at in range(len(blow)):
            for way in (1.0, -1.0):
                trial = blow.copy()
                trial[at] += way * steps[at]
                if not 1.0 <= trial[4] <= 8.0:
                    continue
                off, trial_law, trial_told = fit(trial, told, 2)
                if off < best * (1 - 1e-5):
                    best, blow, law, told, moved = off, trial, trial_law, trial_told, True
                    break
        if not moved:
            steps = steps / 2

    shape = hammer_shape(keys, strengths, hertz, blow)
    for _ in range(4):
        target = np.concatenate([measured - shape[:count], np.minimum(told[count:], cap - shape[count:])])
        law, _ = solve(design, target, ridge_from=ridge_from, ridge=3.0, counts=counts)
        told = design @ law
    # What the law leaves, on the partials that were found.
    spread = float(1.4826 * np.median(np.abs(measured - shape[:count] - told[:count])))
    knots = len(KNOTS)
    # How far over the law each partial sits, held to twice what the law
    # usually leaves; one that was not found is taken to be where the
    # law puts it.
    over = np.concatenate([np.clip(measured - shape[:count] - told[:count], -2 * spread, 2 * spread), np.zeros(len(cap))])
    order = np.log2(numbers)
    where, louder, weight = [], [], []
    for low, high in ((FIRST, 8), (8, 16), (16, 32), (32, MOST)):
        group = (numbers > low) & (numbers <= high)
        where.append(float(np.sum(counts[group] * order[group]) / np.sum(counts[group])))
        louder.append(10 * math.log10(float(np.sum(counts[group] * 10 ** (over[group] / 10)) / np.sum(counts[group]))))
        weight.append(float(np.sum(counts[group])))
    # A straight line through what each group holds over the one in the
    # middle, added to the curve and the slope those partials share.
    # With `places` nothing is added: the law stays at the partial in
    # the middle, and each string says what its own hold together.
    more, base = np.polyfit(where, louder, 1, w=np.sqrt(weight))
    if places is None:
        law[FIRST * knots : (FIRST + 1) * knots] += base
        law[(FIRST + 1) * knots : (FIRST + 2) * knots] += more
    out = {
        "still": np.concatenate([law[:body], law[ridge_from:]]).tolist(),
        "louder": law[body : body + knots].tolist(),
        "bend": law[body + knots : body + 2 * knots].tolist(),
        "blow": blow.tolist(),
        "spread": spread,
    }
    if places is not None:
        # The first partials of a string are not played from this law.
        return out
    out["together"] = [float(base + more * math.log2(at)) for at in (6, 12, 24, 48)]
    # What each string keeps to itself against this law, in level: its
    # falls are those of `faint`.
    left = d["start"] - dips(key, n, places) - hammer_level(key, strength, n, frequency, out)
    out["strings"] = []
    for one_key in sorted(set(key)):
        out["strings"].append([])
        for one in range(1, FIRST + 1):
            pick = (key == one_key) & (n == one) & (d["start"] > -85)
            out["strings"][-1].append(float(np.median(left[pick])) if pick.any() else 0.0)
    return out


# Every way two tones can share a partial: how far under the start the
# lingering one sits, how fast it dies, how fast the other does.
UNDER = np.linspace(0.0, 45.0, 46)
SLOW = np.geomspace(0.2, 120.0, 48)
FAST = np.geomspace(0.5, 400.0, 48)
# One tone alone, at every pace.
ALONE_PACE = np.geomspace(0.2, 400.0, 96)
# The strings whose first partials are told one by one, with nothing
# from the laws: from this key up, A4, where a note is little more than
# its first partials and the laws are off for them. See `fit_top`.
TOP = 69
# The stretches of a note the fall of such a partial is told over, in
# seconds from the blow; and how much each counts: the first half second
# holds most of what is heard of a high note.
STRETCHES = [(0.0, 0.1), (0.1, 0.25), (0.25, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 3.0), (3.0, 5.0)]
COUNTS = np.array([2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0])
# A string tells its first partials only if the tones the measure gave
# it hold the note once the blow is past: over this stretch, in seconds,
# no more than this many dB under what the recording holds there.
PAST_THE_BLOW = (0.1, 0.5)
HELD = -3.0


def kept_over(pace):
    """How much of its energy a tone that falls by `pace` dB/s holds on
    average over each of the stretches: one row a pace."""
    rate = np.asarray(pace, dtype=float)[:, None] * math.log(10) / 10
    start = np.array([stretch[0] for stretch in STRETCHES])
    end = np.array([stretch[1] for stretch in STRETCHES])
    return (np.exp(-rate * start) - np.exp(-rate * end)) / (rate * (end - start))


def fit_top():
    """What the high strings keep of their first partials: all of it.

    From A4 up a note is little more than its first partials, and the
    laws are off for them. Against the recording, over its first
    second, a note comes out two decibels too soft at the medium
    strengths from A4 to G5 and four to five from A5 to G6; at a firm
    blow it is one to two too loud from A4 to G5, and three to seven
    above A6. Two things are under it.

    - The level of such a partial does not follow the strength as a
      curve does: from one recorded strength to the next it goes up by
      anything from one decibel to fourteen. So its level is kept at
      each strength it was recorded at.
    - Its fall is told from its peak, by how far under it the partial
      sits a quarter of a second later and on from there. But the peak
      of a high partial is a moment: the hammer's knock in its band, or
      two strings that start together and then drift. A fall told from
      there starts with a tone that dies at once and takes most of the
      partial with it. Here the fall is told by what the partial holds
      over each stretch of the note, from its first tenth of a second
      on: one shape for all the strengths, one tone or two, the one
      that comes nearest to what was measured at each of them.

    A stretch says what the partial holds while the measure was still
    following it. Past that, the partial is only known to be no louder
    than when it was lost: a telling may sit under that but not over
    it. Where the tones the measure gave it would be by then is a guess,
    and a soft blow that loses a partial early says nothing against the
    firm ones that follow it for seconds.

    Nor does anything say how a partial falls after the last stretch,
    so a tone that lingers is not let to die slower than the slowest
    tone the measure found on that partial, at any strength.

    A partial that fewer than two strengths found, or that none followed
    for a quarter of a second, is left to the laws: nothing says how it
    falls.

    And a whole string is left to the laws where its measured tones do
    not hold its note: where, from a tenth of a second after the blow
    to half a second, all of them together sit three decibels or more
    under the recording, in the middle of the strengths from 40 up. That
    is so of F#7 and of C8, by 7 and 15 dB: what the recording holds
    there is not those strings' partials. Told from such tones, a note
    is a tick with nothing after it, and the laws were heard to do a
    little better on both.
    """
    under, slow, fast = (grid.ravel() for grid in np.meshgrid(UNDER, SLOW, FAST, indexing="ij"))
    keep = fast >= slow
    under, slow, fast = under[keep], slow[keep], fast[keep]
    share = (10 ** (-under / 10))[:, None]
    two = 10 * np.log10((1 - share) * kept_over(fast) + share * kept_over(slow) + 1e-30)
    one = 10 * np.log10(kept_over(ALONE_PACE) + 1e-30)
    starts = np.array([stretch[0] for stretch in STRETCHES])
    strengths = sorted(STRENGTH.values())
    layer_of = {strength: layer for layer, strength in STRENGTH.items()}

    def nearest(shapes, heard):
        """For every shape, the level at each strength that suits it
        best, and how far the whole then sits from what was heard."""
        left, levels = 0.0, []
        for level, counted in heard:
            gap = level[None, counted] - shapes[:, counted]
            suited = (gap * COUNTS[counted]).sum(1) / COUNTS[counted].sum()
            left = left + (COUNTS[counted] * (gap - suited[:, None]) ** 2).sum(1)
            # Past the last stretch that counts, no louder than there.
            later = ~counted
            most = max(float(level[counted][-1]), SILENCE)
            over = np.maximum(suited[:, None] + shapes[:, later] - most, 0.0)
            left = left + (COUNTS[later] * over**2).sum(1)
            levels.append(suited)
        return left, levels

    keys, told, held = [], [], []
    for name in NOTES:
        if key_of(name) < TOP:
            continue
        whole = {strength: tidy(load("%sv%d" % (name, layer_of[strength]))) for strength in strengths}
        measured = {
            strength: {partial["n"]: partial for partial in whole[strength]["partials"]} for strength in strengths
        }
        # How much of the note the measured tones hold once the blow is
        # past, against the recording.
        lacking = []
        for strength in strengths:
            if strength < 40 or not whole[strength]["partials"]:
                continue
            left, _, rate = recording("%sv%d" % (name, layer_of[strength]))
            onset = whole[strength]["onset"]
            heard = left[onset + int(PAST_THE_BLOW[0] * rate) : onset + int(PAST_THE_BLOW[1] * rate)]
            tones = sum(
                10 ** (heard_over(partial["tones"], [PAST_THE_BLOW])[0] / 10) / 2
                for partial in whole[strength]["partials"]
            )
            lacking.append(10 * math.log10(tones + 1e-30) - 10 * math.log10(float(np.mean(heard**2)) + 1e-30))
        keys.append(key_of(name))
        held.append(float(np.median(lacking)))
        told.append([])
        for n in range(1, FIRST + 1):
            if held[-1] <= HELD:
                told[-1].append(None)
                continue
            heard, found, slowest = [], [], float("inf")
            for strength in strengths:
                partial = measured[strength].get(n)
                if partial is None:
                    continue
                # The slowest of its tones, of those within 40 dB of the
                # loudest, in dB/s.
                loudest = max(tone["level"] for tone in partial["tones"])
                dying = [tone["dying"] for tone in partial["tones"] if tone["level"] > 0.01 * loudest]
                slowest = min(slowest, min(dying) * 20 / math.log(10))
                level = heard_over(partial["tones"], STRETCHES)
                # A stretch counts while the measure was following the
                # partial and it could still be heard; the first always.
                counted = (level > SILENCE) & (starts < partial["lasting"])
                counted[0] = True
                counted = np.cumsum(~counted) == 0
                heard.append((level, counted))
                found.append(strength)
            if len(found) < 2 or max(int(counted.sum()) for _, counted in heard) < 3:
                told[-1].append(None)
                continue
            left_one, levels_one = nearest(one, heard)
            left_two, levels_two = nearest(two, heard)
            left_two = np.where(slow >= slowest, left_two, np.inf)
            single, pair = int(np.argmin(left_one)), int(np.argmin(left_two))
            # One tone unless two tell the fall twice as well, as for the
            # partials played from the laws.
            if left_two[pair] < 0.5 * left_one[single] and under[pair] <= 40.0:
                shape = {"pace": float(fast[pair]), "under": float(under[pair]), "lingers": float(slow[pair])}
                levels, left = levels_two, float(left_two[pair])
                at = pair
            else:
                shape = {"pace": float(ALONE_PACE[single])}
                levels, left = levels_one, float(left_one[single])
                at = single
            known = dict(zip(found, (float(level[at]) for level in levels)))
            shape["level"] = [known.get(strength) for strength in strengths]
            # How far the telling sits from the stretches that count.
            shapes = two if "under" in shape else one
            apart = [
                COUNTS[counted] * (level[counted] - shapes[at, counted] - known[strength]) ** 2
                for (level, counted), strength in zip(heard, found)
            ]
            shape["left"] = math.sqrt(
                float(np.concatenate(apart).sum()) / sum(float(COUNTS[counted].sum()) for _, counted in heard)
            )
            told[-1].append(shape)
    return {"from": TOP, "keys": keys, "strengths": strengths, "held": held, "partials": told}


# The partials above the first few are told to a string half an octave
# of them at a time: from one of these partials to the next.
HALVES = [FIRST, 6, 8, 11, 16, 23, 32, 45, 64, 90, MOST]


def fit_above(d, law, places):
    """What each recorded string keeps to itself above its first
    partials. The first few are told to a string one by one, in
    `strings`. Those above are too many for that, and what is heard of
    them is what they hold together: so for each recorded string, and
    half an octave of its partials at a time, how far the energies of
    the measured partials, added, sit from what the law gives the same
    partials; the middle of that across the strengths, which from a
    medium one up say much the same. A string is brighter or duller
    than its neighbours by several decibels in one group of partials
    and not in the next, and no curve along the keyboard says that.

    The partials that were not found count for nothing in what a group
    holds, though the law gives each of them a level: the found ones
    alone, played back, hold what the recording does in every octave up
    to 8 kHz, within a decibel. So a group the measure found one partial
    in of nine is brought down to that one.

    `law` is the law of levels fitted with `places`, which say where
    each string shows the hammer. A group with no partial found at two
    strengths or more is left where the law puts it.
    """
    key, strength, n, frequency = d["key"], d["strength"], d["n"], d["frequency"]
    missing = unfound()
    keys = sorted(set(key))
    kept = []
    for one_key in keys:
        told = [[] for _ in HALVES[1:]]
        for one_strength in sorted(set(strength)):
            found = (key == one_key) & (strength == one_strength) & (d["start"] > -100)
            lost = (missing["key"] == one_key) & (missing["strength"] == one_strength)
            numbers = np.concatenate([n[found], missing["n"][lost]])
            hertz = np.concatenate([frequency[found], missing["frequency"][lost]])
            note = np.full(len(numbers), one_key)
            level = hammer_level(note, np.full(len(numbers), one_strength), numbers, hertz, law)
            level += dips(note, numbers, places)
            heard_at_all = np.concatenate([np.ones(int(found.sum()), bool), np.zeros(int(lost.sum()), bool)])
            loud = np.concatenate([d["start"][found], np.full(int(lost.sum()), -300.0)])
            for at, (low, high) in enumerate(zip(HALVES, HALVES[1:])):
                group = (numbers > low) & (numbers <= high)
                if not (group & heard_at_all).any():
                    continue
                known = float(np.sum(10 ** (loud[group] / 10)))
                told[at].append(10 * math.log10(known / float(np.sum(10 ** (level[group] / 10)))))
        kept.append([float(np.median(one)) if len(one) >= 2 else 0.0 for one in told])
    return {"keys": [int(one_key) for one_key in keys], "partials": HALVES, "level": kept}


# The partials of a key whose place between the two sides is told one by
# one: those above take the place of their octave, a little off it.
NEAR = 8


def fit_sides():
    """What each recorded string's two sides hold apart, from what
    `sides.py` measured: a partial is not as loud on the right as on the
    left, nor at the same point of its swing, and that is the same at
    every strength, so the middle of the strengths is kept.

    For each recorded key, each of its first partials has its place told:
    how much louder on the right, and by what share of a turn ahead; and
    again for its tone that lingers, which does not sit where the first
    does. The partials above are too many to tell one by one, and what
    matters of them is that they do not sit together: each takes how much
    louder its octave is on the right, a little off it by as much as the
    measured ones stray, and a turn of its own. The blow has, band by
    band, how much louder it is on the right and how much of it the two
    sides share.
    """
    path = os.path.join(WORK, "sides.json")
    if not os.path.exists(path):
        raise SystemExit("the right side was not measured: run tools/piano-model/sides.py first")
    with open(path) as source:
        sides = json.load(source)

    def middle(told):
        """The middle of a place told at several strengths: of how much
        louder, and of the turn, which goes round."""
        if len(told) < 2:
            return None
        turns = np.exp(2j * math.pi * np.array([one[1] for one in told]))
        return [
            float(np.median([one[0] for one in told])),
            float((np.angle(np.mean(turns)) / (2 * math.pi)) % 1.0),
        ]

    keys, first, lingers, octaves, strays = [], [], [], [], []
    for name in NOTES:
        notes = [sides["%sv%d" % (name, layer)] for layer in LAYERS]
        keys.append(key_of(name))
        by_octave = np.array([[np.nan if value is None else value for value in note["octaves"]] for note in notes])
        known = np.array([np.nanmedian(column) if np.isfinite(column).any() else np.nan for column in by_octave.T])
        there = np.nonzero(np.isfinite(known))[0]
        octave = [float(known[there[np.argmin(np.abs(there - at))]]) for at in range(len(known))]
        octaves.append(octave)
        told, slow = {}, {}
        for note in notes:
            for partial in note["partials"]:
                # A band the left's tones tell badly on the right says
                # little of where they sit there.
                if partial["untold"] > 0.25:
                    continue
                told.setdefault(partial["n"], []).append(partial["first"])
                if partial["lingers"] is not None:
                    slow.setdefault(partial["n"], []).append(partial["lingers"])
                if partial["n"] > NEAR:
                    at = int(np.clip(np.searchsorted(SIDE_OCTAVES, partial["frequency"], side="right") - 1, 0, 8))
                    strays.append(partial["first"][0] - octave[at])
        first.append([middle(told.get(n, [])) for n in range(1, NEAR + 1)])
        lingers.append([middle(slow.get(n, [])) for n in range(1, NEAR + 1)])
    spread = float(1.4826 * np.median(np.abs(np.array(strays) - np.median(strays))))
    # A partial set off its octave's place by chance, never further than
    # twice what the measured ones stray, holds more on average than one
    # that sits on it: that much is taken off, so that an octave is as
    # loud on the right as it was measured.
    chance = np.clip(np.random.default_rng(0).standard_normal(100000), -2, 2)
    over = float(10 * math.log10(np.mean(10 ** (spread * chance / 10))))

    louder, alike = [], []
    for at in range(len(EDGES) - 1):
        told = [note["blow"][at] for note in sides.values() if note["blow"][at] is not None]
        both = [note["shared"][at] for note in sides.values() if note["shared"][at] is not None]
        louder.append(float(np.median(told)) if len(told) >= 30 else 0.0)
        alike.append(float(np.median(both)) if len(both) >= 30 else None)
    # A band too narrow for the look to say takes what the nearest says.
    known = [at for at, value in enumerate(alike) if value is not None]
    alike = [alike[min(known, key=lambda other: abs(other - at))] for at in range(len(alike))]
    return {
        "keys": keys,
        "octaves": octaves,
        "first": first,
        "lingers": lingers,
        "spread": spread,
        "over": over,
        "blow": {"louder": louder, "shared": alike},
    }


def fit_blow():
    """The law of the blow: for each band, how loud it is at middle C,
    how that changes along the keyboard and with the strength, and how
    fast it falls. Every note speaks for every band in which its
    partials leave room to hear what lies between them."""
    path = os.path.join(WORK, "knocks.json")
    if not os.path.exists(path):
        raise SystemExit("the blow was not measured: run tools/piano-model/knock.py first")
    with open(path) as source:
        knocks = json.load(source)
    rows = []
    for note, bands in knocks.items():
        name, layer = split(note)
        # The layers above the bank's tell the hard blow, apart: see
        # `fit_hard`.
        if layer not in STRENGTH:
            continue
        for at, band in enumerate(bands):
            if band:
                rows.append((at, key_of(name), STRENGTH[layer], band["level"], band["falls"]))
    rows = np.array(rows)
    law = []
    for at in range(len(EDGES) - 1):
        pick = rows[:, 0] == at
        # A band few notes speak for has no law.
        if pick.sum() < 30:
            continue
        reach = (rows[pick, 2] - 48) / 24
        # Like the partials, the blow gets louder with the strength fast
        # at first and then less: a slope and a bend.
        design = np.stack([np.ones(pick.sum()), (rows[pick, 1] - 60) / 12, reach, reach**2], 1)
        found, spread = robust(design, rows[pick, 3])
        law.append(
            {
                "from": EDGES[at],
                "to": EDGES[at + 1],
                "level": float(found[0]),
                "octave": float(found[1]),
                "strength": float(found[2]),
                "bend": float(found[3]),
                "falls": float(np.median(rows[pick, 4])),
                "spread": float(spread),
                "notes": int(pick.sum()),
            }
        )
    return law


def fit_blows(blow):
    """What each recorded string keeps of its blow. The law of the blow
    is one line along the keyboard for each band, and a blow is not
    that: it is the hammer, the key and the wood under one string, and
    it sits where it sits. From one strength to another of the same
    string it stays within a decibel of itself once the strength is
    taken off; from one string to the next it is four decibels from the
    line in a band, and nine to fifteen for one band in ten.

    High on the keyboard that is most of a note. The last string hardly
    gets to ring: its recording is a thud more than a tone, loudest
    under 300 Hz, and the line gives it ten decibels too little there.

    So for each recorded string and each band of the blow: how much
    louder it is than the line says, the middle of that across the
    strengths, and how fast it falls there, the middle again. A band
    that fewer than two strengths tell is left on the line. `blow` is
    the law of `fit_blow`. Strings tell their blow from the same key up
    as they tell their first partials: see `TOP`.
    """
    with open(os.path.join(WORK, "knocks.json")) as source:
        knocks = json.load(source)
    keys, louder, paces = [], [], []
    for name in NOTES:
        key = key_of(name)
        keys.append(key)
        louder.append([])
        paces.append([])
        for band in blow:
            at = EDGES.index(band["from"])
            over, falls = [], []
            for layer in LAYERS:
                heard = knocks["%sv%d" % (name, layer)][at]
                if not heard:
                    continue
                reach = (STRENGTH[layer] - 48) / 24
                line = band["level"] + band["octave"] * (key - 60) / 12 + band["strength"] * reach + band["bend"] * reach**2
                over.append(heard["level"] - line)
                falls.append(heard["falls"])
            told = len(over) >= 2
            louder[-1].append(float(np.median(over)) if told else 0.0)
            paces[-1].append(float(np.median(falls)) if told else None)
    return {"from": TOP, "keys": keys, "level": louder, "falls": paces}


if __name__ == "__main__":
    if not os.path.exists(SOURCE):
        raise SystemExit(
            "the piano of the bank is not here: %s\n"
            "fetch it with crates/ambient/bank/fetch.sh and detailed.txt, or name it with AMBIENT_PIANO_SOURCE" % SOURCE
        )
    laws = fit_all()
    with open(os.path.join(WORK, "laws.json"), "w") as out:
        json.dump(laws, out, indent=1)
    wound, plain = laws["stiffness"]["wound"], laws["stiffness"]["plain"]
    print(
        "stiffness  B = exp(%.2f %+.4f (key-60)) + exp(%.2f %+.4f (key-60)), off by %.0f %%"
        % (wound[0], wound[1], plain[0], plain[1], 100 * laws["stiffness"]["off"])
    )
    print(
        "level      what the law leaves: %.1f dB on the first %d partials, %.1f dB above"
        % (laws["level"]["spread_first"], FIRST, laws["level"]["spread_above"])
    )
    count = len(KNOTS)
    print("           at keys          " + "".join("%7d" % k for k in KNOTS))
    for name, unit in (("early", "dB/s"), ("late", "dB/s"), ("apart", "Hz")):
        law = np.array(laws[name]["law"])
        print(
            "%-6s %-5s first partial  " % (name, unit)
            + "".join("%7.2f" % 2**v for v in law[:count])
            + "   x %.2f an octave of partials, x %.2f from soft to medium; left: x %.2f"
            % (2 ** law[count], 2 ** law[count + 1], 2 ** laws[name]["spread"])
        )
    law = np.array(laws["under"]["law"])
    print(
        "under  dB    first partial  "
        + "".join("%7.1f" % v for v in law[:count])
        + "   %+.1f an octave of partials, %+.1f from soft to medium; left: %.1f dB"
        % (law[count], law[count + 1], laws["under"]["spread"])
    )
    for one in (1, 2):
        for fall in laws["falls"]:
            law = np.array(fall["law"])
            print(
                "fallen dB    partial %d      " % one
                + "".join("%7.1f" % v for v in law[(one - 1) * count : one * count])
                + "   %.2f s after the blow; left: %.1f dB" % (fall["after"], fall["spread"])
            )
    left = np.array(laws["strings"]["falls"])
    print(
        "strings      what each keeps to itself, in the middle: %.1f dB of level,"
        " %.1f dB of fall after a second"
        % (
            float(np.median(np.abs(laws["strings"]["level"]))),
            float(np.median(np.abs(left[:, :, MOMENTS.index(1.0)]))),
        )
    )
    struck = laws["struck"]
    shown = [key for key, place in zip(struck["keys"], struck["where"]) if place > 0]
    told = [
        level
        for key, groups in zip(struck["above"]["keys"], struck["above"]["level"])
        if key >= struck["from"]
        for level in groups
        if level != 0.0
    ]
    print(
        "struck       %d strings of %d show the hammer at 1/%.1f of their length, all those under key %d and %d"
        " above; from there up, %d groups of partials are told string by string, %.1f dB from the law in the middle"
        % (
            len(shown),
            len(struck["keys"]),
            1 / STRUCK_AT,
            struck["from"],
            sum(key > struck["from"] for key in shown),
            len(told),
            float(np.median(np.abs(told))),
        )
    )
    top = [partial for string in laws["top"]["partials"] for partial in string if partial]
    print(
        "top          from key %d up, %d first partials told one by one, %d of them as two tones;"
        " their telling sits %.1f dB from what was measured, in the middle; %d strings are left"
        " to the laws, their tones holding too little of the note"
        % (
            laws["top"]["from"],
            len(top),
            sum("under" in partial for partial in top),
            float(np.median([partial["left"] for partial in top])),
            sum(lacking <= HELD for lacking in laws["top"]["held"]),
        )
    )
    blows = laws["blows"]
    told = [
        level
        for key, levels, falls in zip(blows["keys"], blows["level"], blows["falls"])
        if key >= blows["from"]
        for level, pace in zip(levels, falls)
        if pace is not None
    ]
    print(
        "blows        from key %d up, %d bands of the blow told string by string: %.1f dB from the line"
        " in the middle, %.1f for one in ten"
        % (blows["from"], len(told), float(np.median(np.abs(told))), float(np.percentile(np.abs(told), 90)))
    )
    hard = laws["hard"]
    curves = np.array(hard["louder"])
    print(
        "hard         above a blow of %d, a step of strength adds %.1f dB to a string's first partial and %.1f"
        " to its sixteenth, in the middle of the %d strings; their curves sit %.1f dB from what was measured;"
        " the blow grows by %s dB, band by band"
        % (
            hard["from"],
            float(np.median(curves[:, 0])),
            float(np.median(curves[:, hard["partials"].index(16)])),
            len(hard["keys"]),
            float(np.median(hard["left"])),
            " ".join("%.1f" % value for value in hard["blow"]),
        )
    )
    blow = laws["hammer"]["blow"]
    print(
        "hammer       lets little through above %.0f Hz at middle C and a medium blow, x %.2f an octave up;"
        " x %.2f a step of strength firmer and x %.2f softer; %.0f dB an octave above it; left: %.1f dB"
        % (
            math.exp(blow[0]),
            math.exp(blow[1]),
            math.exp(blow[2] + blow[3]),
            math.exp(-blow[2] + blow[3]),
            6 * blow[4],
            laws["hammer"]["spread"],
        )
    )
    sides = laws["sides"]
    told = [place for key in sides["first"] for place in key if place is not None]
    print(
        "sides        %d first partials told one by one, from %.0f dB softer on the right to %.0f dB louder;"
        " above them a partial strays %.1f dB from its octave; the blow shares %s of itself, band by band"
        % (
            len(told),
            -min(place[0] for place in told),
            max(place[0] for place in told),
            sides["spread"],
            " ".join("%.1f" % value for value in sides["blow"]["shared"]),
        )
    )
    for band in laws["knock"]:
        print(
            "blow   %5d-%5d Hz: %.1f dB at middle C, %+.1f an octave up,"
            " %+.1f a step of strength (bend %+.1f), falls %.0f dB/s, left %.1f dB"
            % (
                band["from"],
                band["to"],
                band["level"],
                band["octave"],
                band["strength"],
                band["bend"],
                band["falls"],
                band["spread"],
            )
        )
