"""Measures a recorded piano note: its partials, how each dies away, and
what is left once they are taken out.

A piano string does not ring at whole multiples of its note: it is stiff,
and partial `n` sits at `n * f0 * sqrt(1 + B * n * n)`. Each partial is
heard through a narrow band of its own, and what is in that band is told
as one, two or three tones very close together, each dying at its own
pace: that is how a note that falls fast and then lingers, or that beats
slowly, is written down.

    python3 tools/piano-model/measure.py A3v8 C4v8

measures those notes of the piano, prints how much of each its partials
tell, and writes them under `target/ambient/piano-model/measures/`.
"""

import json
import math
import os
import sys
import wave

import numpy as np

from sf2 import SoundFont

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
# Everything made here goes where the other tools put what they make.
WORK = os.path.join(ROOT, "target", "ambient", "piano-model")
# The piano that is measured: the source of the detailed bank, which
# `crates/ambient/bank/fetch.sh` fetches with `detailed.txt`. A worktree
# has none of its own: name the one to read.
SOURCE = os.environ.get(
    "AMBIENT_PIANO_SOURCE",
    os.path.join(
        ROOT,
        "target",
        "ambient",
        "bank-sources",
        "SalamanderGrandPiano-SF2-V3+20200602",
        "SalamanderGrandPiano-V3+20200602.sf2",
    ),
)
NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]

# Silence put before the note, so that a band's ringing before the blow
# has somewhere to go that is not the end of the note.
PRE = 0.5
# No partial is followed for longer than this: the engine never holds a
# note of the piano that long, and a recording ends on a fade.
LONGEST = 8.0


def key_of(name):
    """`D#4` is key 63."""
    return 12 * (int(name[-1]) + 1) + NAMES.index(name[:-1])


def name_of(key):
    return "%s%d" % (NAMES[key % 12], key // 12 - 1)


def split(note):
    """`D#4v8` is the note `D#4` at layer 8."""
    name, layer = note.split("v")
    return name, int(layer)


_font = None


def recording(note):
    """Both sides of a recorded note, and its rate."""
    global _font
    if _font is None:
        if not os.path.exists(SOURCE):
            raise SystemExit(
                "%s: the piano to measure is not there. Fetch it with\n"
                "  crates/ambient/bank/fetch.sh crates/ambient/bank/detailed.txt"
                " target/ambient/bank-sources target/ambient/traceline-ambient-detailed.sf2\n"
                "or name the SoundFont to read with AMBIENT_PIANO_SOURCE." % SOURCE
            )
        _font = SoundFont(SOURCE)
        _font.index = {header["name"]: at for at, header in enumerate(_font.samples)}
    left = _font.index[note + "_L"]
    right = _font.index[note + "_R"]
    return _font.audio(left), _font.audio(right), _font.samples[left]["rate"]


def find_onset(x, rate):
    level = np.abs(x)
    first = int(np.argmax(level > 0.05 * level.max()))
    return max(0, first - int(0.004 * rate))


def spectrum(x, rate, start, seconds):
    count = int(seconds * rate)
    part = x[start : start + count]
    window = np.hanning(len(part))
    size = 1 << int(math.ceil(math.log2(len(part) * 4)))
    magnitude = np.abs(np.fft.rfft(part * window, size)) / (window.sum() / 2)
    return magnitude, rate / size


def peak_near(magnitude, step, frequency, reach):
    low = max(1, int((frequency - reach) / step))
    high = min(len(magnitude) - 2, int((frequency + reach) / step) + 1)
    if high <= low:
        return None
    at = low + int(np.argmax(magnitude[low : high + 1]))
    a, b, c = np.log(magnitude[at - 1 : at + 2] + 1e-15)
    bend = a - 2 * b + c
    shift = 0.5 * (a - c) / bend if bend < 0 else 0.0
    return (at + shift) * step, math.exp(b - 0.25 * (a - c) * shift)


def stiff(n, f0, b):
    return n * f0 * np.sqrt(1 + b * n * n)


def find_partials(x, rate, onset, nominal):
    """The note's own pitch, its stiffness, and where each partial sits."""
    seconds = min(1.5, max(0.4, 60 / nominal))
    magnitude, step = spectrum(x, rate, onset + int(0.02 * rate), seconds)
    decibels = 20 * np.log10(magnitude + 1e-12)
    top = min(0.45 * rate, 18000.0)

    # A first guess of pitch and stiffness: the pair under which the most
    # of the spectrum falls where partials are expected.
    best = (-1e9, nominal, 1e-4)
    count = np.arange(1, 41)
    for cents in range(-90, 91, 2):
        f0 = nominal * 2 ** (cents / 1200)
        for b in np.geomspace(2e-5, 4e-2, 90):
            where = stiff(count, f0, b)
            where = where[where < min(top, 10000.0)]
            if len(where) < 2:
                continue
            score = decibels[np.round(where / step).astype(int)].mean()
            if score > best[0]:
                best = (score, f0, b)
    _, f0, b = best

    found = {}
    for turn in range(3):
        found = {}
        missed = 0
        n = 0
        while missed < 8 and n < 160:
            n += 1
            expected = float(stiff(n, f0, b))
            if expected > top:
                break
            reach = min(0.25 * f0, max(2.0, 0.012 * expected))
            peak = peak_near(magnitude, step, expected, reach)
            if peak is None:
                missed += 1
                continue
            frequency, height = peak
            around = magnitude[
                max(0, int((expected - 0.5 * f0) / step)) : int((expected + 0.5 * f0) / step)
            ]
            if height < 4 * np.median(around):
                missed += 1
                continue
            missed = 0
            found[n] = (frequency, height)
            # The further up, the more a small error on the stiffness
            # moves a partial: learn it again on the way.
            if len(found) >= 6 and len(found) % 4 == 0:
                f0, b = fit_stiffness(found, f0, b)
        if len(found) >= 3:
            f0, b = fit_stiffness(found, f0, b)
    return f0, b, found


def fit_stiffness(found, f0, b):
    n = np.array(sorted(found), dtype=float)
    if len(n) < 3:
        return f0, b
    f = np.array([found[int(k)][0] for k in n])
    y = (f / n) ** 2
    keep = np.ones(len(n), dtype=bool)
    for _ in range(3):
        design = np.stack([np.ones(keep.sum()), n[keep] ** 2], axis=1)
        (a, slope), *_ = np.linalg.lstsq(design, y[keep], rcond=None)
        error = y - (a + slope * n * n)
        spread = 1.4826 * np.median(np.abs(error[keep])) + 1e-12
        keep = np.abs(error) < 4 * spread
        if keep.sum() < 3:
            break
    if a <= 0 or slope <= 0:
        return f0, b
    return math.sqrt(a), slope / a


class Bands:
    """A note cut into narrow bands, one a partial, each slowed down to a
    few samples a second: enough to say how the partial lives."""

    def __init__(self, x, rate, onset, longest=LONGEST):
        ahead = int(PRE * rate)
        self.rate = rate
        # Past this the note is no longer left to ring: it was let go.
        self.longest = longest
        self.signal = np.concatenate([np.zeros(ahead), x[onset:]])
        self.size = len(self.signal)
        self.transform = np.fft.fft(self.signal)

    def band(self, centre, half):
        """What lies within `half` hertz of `centre`, brought down to
        nothing: its rate, the exact centre, and the samples."""
        at = int(round(centre * self.size / self.rate))
        reach = max(4, int(round(half * self.size / self.rate)))
        window = np.hanning(2 * reach + 1)[:-1]
        piece = self.transform[at - reach : at + reach] * window
        samples = np.fft.ifft(np.fft.ifftshift(piece)) * (2 * reach / self.size)
        return 2 * reach * self.rate / self.size, at * self.rate / self.size, samples


def esprit(y, order):
    """The `order` dying tones that best tell `y`: each as the number it
    is multiplied by from one sample to the next, and where it starts."""
    count = len(y)
    width = max(order + 1, min(count // 3, 150))
    rows = count - width + 1
    table = np.lib.stride_tricks.sliding_window_view(y, width)[:rows]
    _, _, basis = np.linalg.svd(table, full_matrices=False)
    space = basis[:order].T
    turn = np.linalg.pinv(space[:-1]) @ space[1:]
    poles = np.linalg.eigvals(turn)
    powers = poles[None, :] ** np.arange(count)[:, None]
    starts, *_ = np.linalg.lstsq(powers, y, rcond=None)
    left = y - powers @ starts
    return poles, starts, float(np.sum(np.abs(left) ** 2) / (np.sum(np.abs(y) ** 2) + 1e-30))


def measure_partial(bands, frequency, f0, most):
    """One partial as up to `most` tones: for each, its pitch, how fast
    it dies (in nepers a second), how loud and at what phase it is at the
    blow. Tried with one tone, then two, then three; the richer telling
    is kept only where it tells the band clearly better."""
    half = min(0.4 * f0, max(60.0, 0.03 * frequency))
    rate, centre, samples = bands.band(frequency, half)
    level = np.abs(samples)
    start = int(PRE * rate)
    floor = float(np.median(level[-max(4, int(0.3 * rate)) :]))
    peak_at = start + int(np.argmax(level[start : start + max(2, int(0.5 * rate))]))
    peak = float(level[peak_at])
    limit = max(peak * 10 ** (-50 / 20), 2.5 * floor)
    below = np.nonzero(level[peak_at:] < limit)[0]
    end = peak_at + (int(below[0]) if len(below) else len(level) - peak_at)
    end = min(end, start + int(bands.longest * rate), int(0.75 * len(level)))
    lasting = (end - start) / rate

    # Long partials are listened to through a narrower band: fewer
    # samples tell them as well, and the neighbours are further away.
    slower = int(math.ceil((end - start) / 400))
    if slower > 1 and half / slower >= 3.0:
        half = max(3.0, half / slower)
        rate, centre, samples = bands.band(frequency, half)
        start = int(PRE * rate)
        end = start + int(lasting * rate)

    # The band rings for about 1/half before and after the blow: what is
    # told starts once that is over.
    wait = int(math.ceil(rate / half))
    first = start + wait
    piece = samples[first:end]
    if len(piece) < 12:
        return None

    told = None
    for order in range(1, most + 1):
        if len(piece) < 6 * order + 6:
            break
        poles, starts, left = esprit(piece, order)
        dying = -np.log(np.abs(poles) + 1e-30) * rate
        apart = np.angle(poles) * rate / (2 * math.pi)
        sane = np.all(dying > 0.02) and np.all(np.abs(apart) < 0.7 * half)
        if not sane:
            continue
        if told is None or left < 0.5 * told[0]:
            told = (left, poles, starts, dying, apart)
    if told is None:
        return None
    left, poles, starts, dying, apart = told

    since = (first - start) / rate
    tones = []
    for k in range(len(poles)):
        # Told from where the telling starts; brought back to the blow.
        loud = 2 * abs(starts[k]) * math.exp(min(dying[k] * since, 12.0))
        phase = (
            2 * math.pi * centre * PRE
            - 2 * math.pi * apart[k] * since
            + float(np.angle(starts[k]))
        )
        tones.append(
            {
                "frequency": centre + float(apart[k]),
                "dying": float(dying[k]),
                "level": float(loud),
                "phase": float(phase % (2 * math.pi)),
            }
        )
    tones.sort(key=lambda tone: -tone["level"])
    return {"tones": tones, "left": left, "lasting": lasting, "peak": 2 * peak}


def measure_sound(x, rate, key, most=3, longest=LONGEST):
    """A note measured from any recording of it: `x` holds the note and
    little else, and `longest` is how long it is left to ring."""
    nominal = 440.0 * 2 ** ((key - 69) / 12)
    onset = find_onset(x, rate)
    f0, b, found = find_partials(x, rate, onset, nominal)
    bands = Bands(x, rate, onset, longest)
    partials = []
    for n in sorted(found):
        told = measure_partial(bands, found[n][0], f0, most)
        if told is None:
            continue
        told["n"] = n
        told["frequency"] = found[n][0]
        partials.append(told)
    # How far the partials sit from where a stiff string puts them.
    off = [1200 * math.log2(found[n][0] / float(stiff(n, f0, b))) for n in found]
    return {
        "key": key,
        "rate": rate,
        "onset": onset,
        "f0": f0,
        "stiffness": b,
        "off": float(np.sqrt(np.mean(np.square(off)))) if off else float("nan"),
        "partials": partials,
    }


def measure(note, side="left", most=3):
    left, right, rate = recording(note)
    name, layer = split(note)
    measured = measure_sound(left if side == "left" else right, rate, key_of(name), most)
    measured.update({"note": note, "layer": layer, "side": side})
    return measured


def read_wav(path):
    """A WAV file as floats, one column a side, and its rate: 16-, 24-
    and 32-bit PCM, and 32-bit float."""
    with open(path, "rb") as source:
        data = source.read()
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError("%s: not a WAV file" % path)
    at = 12
    kind = sides = rate = bits = None
    while at + 8 <= len(data):
        name = data[at : at + 4]
        size = int.from_bytes(data[at + 4 : at + 8], "little")
        body = data[at + 8 : at + 8 + size]
        if name == b"fmt ":
            kind = int.from_bytes(body[0:2], "little")
            sides = int.from_bytes(body[2:4], "little")
            rate = int.from_bytes(body[4:8], "little")
            bits = int.from_bytes(body[14:16], "little")
            if kind == 0xFFFE:
                kind = int.from_bytes(body[24:26], "little")
        elif name == b"data":
            if kind == 3 and bits == 32:
                sound = np.frombuffer(body[: len(body) // 4 * 4], dtype="<f4").astype(np.float64)
            elif kind == 1 and bits == 16:
                sound = np.frombuffer(body[: len(body) // 2 * 2], dtype="<i2") / 32768.0
            elif kind == 1 and bits == 24:
                raw = np.frombuffer(body[: len(body) // 3 * 3], dtype=np.uint8).reshape(-1, 3)
                whole = (
                    raw[:, 0].astype(np.int32)
                    | (raw[:, 1].astype(np.int32) << 8)
                    | (raw[:, 2].astype(np.int8).astype(np.int32) << 16)
                )
                sound = whole / 8388608.0
            elif kind == 1 and bits == 32:
                sound = np.frombuffer(body[: len(body) // 4 * 4], dtype="<i4") / 2147483648.0
            else:
                raise ValueError(
                    "%s: a WAV of a kind not read here; make it 16- or 24-bit"
                    " with `ffmpeg -i in.wav -c:a pcm_s24le out.wav`" % path
                )
            return sound.reshape(-1, sides), rate
        at += 8 + size + (size & 1)
    raise ValueError("%s: no sound in it" % path)


def play_tones(measured, seconds, rate=None, most=3, rise=0.002):
    """The measured partials played back, alone."""
    rate = rate or measured["rate"]
    count = int(seconds * rate)
    time = np.arange(count) / rate
    out = np.zeros(count)
    for partial in measured["partials"]:
        for tone in partial["tones"][:most]:
            if tone["frequency"] > 0.48 * rate:
                continue
            # No need to go on once a tone is 100 dB down.
            until = min(count, int(rate * 11.5 / max(tone["dying"], 1e-3)) + 1)
            t = time[:until]
            out[:until] += (
                tone["level"]
                * np.exp(-tone["dying"] * t)
                * np.cos(2 * math.pi * tone["frequency"] * t + tone["phase"])
            )
    ramp = int(rise * rate)
    out[:ramp] *= 0.5 - 0.5 * np.cos(math.pi * np.arange(ramp) / ramp)
    return out


def write_wav(path, sound, rate):
    """Mono or two-sided, as 16-bit."""
    sound = np.asarray(sound)
    if sound.ndim == 1:
        sound = sound[:, None]
    pcm = np.clip(np.round(sound * 32767.0), -32768, 32767).astype("<i2")
    with wave.open(path, "wb") as out:
        out.setnchannels(sound.shape[1])
        out.setsampwidth(2)
        out.setframerate(rate)
        out.writeframes(pcm.tobytes())


def decibels(x):
    return 10 * math.log10(float(np.mean(np.square(x))) + 1e-30)


def report(note, measured, x):
    rate = measured["rate"]
    onset = measured["onset"]
    partials = measured["partials"]
    seconds = min(LONGEST, (len(x) - onset) / rate * 0.75)
    heard = x[onset : onset + int(seconds * rate)]
    print(
        "%-6s f0 %8.3f Hz  B %.3e  partials %3d  (to %5.0f Hz)"
        % (note, measured["f0"], measured["stiffness"], len(partials), partials[-1]["frequency"])
    )
    for most in (1, 2, 3):
        played = play_tones(measured, seconds, most=most)
        rest = heard - played[: len(heard)]
        spans = [(0.0, 0.1), (0.1, 1.0), (1.0, seconds)]
        told = []
        for a, c in spans:
            lo, hi = int(a * rate), int(c * rate)
            if hi > len(heard):
                hi = len(heard)
            if hi <= lo:
                continue
            told.append("%4.1f" % (decibels(rest[lo:hi]) - decibels(heard[lo:hi])))
        print(
            "   %d tone(s) a partial: what is left, in dB under the note, by span: %s"
            % (most, "  ".join(told))
        )


if __name__ == "__main__":
    os.makedirs(os.path.join(WORK, "measures"), exist_ok=True)
    for note in sys.argv[1:]:
        measured = measure(note)
        left, _, _ = recording(note)
        report(note, measured, left)
        with open(os.path.join(WORK, "measures", note.replace("#", "s") + ".json"), "w") as out:
            json.dump(measured, out)
