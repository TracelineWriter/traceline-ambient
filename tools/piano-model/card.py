"""The test card: every situation the measure needs, in one take.

A piano is measured from notes played alone, at several strengths, left
to ring and then let go. Played in one take, by one instrument, in one
room, through microphones that do not move, they fix everything but the
note. The same card serves a player piano, which is given the MIDI
file, and a generator, which is given a short one to play again.

    python3 tools/piano-model/card.py
    python3 tools/piano-model/card.py --bank

Three cards, kept in `cards/` beside this file:

    full     all 88 keys at six strengths, then the pedal, the letting
             go, the struck-again and the chords: for a player piano
    thirds   one key in three, the same otherwise: under half the time
    short    ten keys at three strengths and a phrase, in a little over
             three minutes: for a generator

Each card opens with three short high notes, a clap to find where it
starts in a recording. A card is its MIDI file and nothing else: it is
what the piano plays and what `card_measure.py` reads. A recording made
from a card is read with that card, so a card that has been played is
not changed: a new one is given a new name.

The guides are sound, under `target/ambient/piano-model/card/`:
`short-guide.wav` says what to play and not how a piano sounds, and
with `--bank`, once the piano of the bank is measured, `short-bank.wav`
is the short card as that piano plays it.
"""

import os
import struct
import sys

import numpy as np

from measure import HERE, WORK, key_of, write_wav

CARDS = os.path.join(HERE, "cards")
RATE = 48000
# The clap: one key, how hard, for how long, and how far apart.
CLAP = (84, 90, 0.12, 0.5)
# What follows the clap waits for it to be quite gone.
AFTER_CLAP = 3.0
# What a player piano is asked: from soft to rather loud. The softest a
# given instrument can play at all is for its owner to say.
STRENGTHS = (28, 40, 52, 64, 80, 100)

# A slow phrase in D dorian, two hands, soft: when, the key, how hard,
# how long held.
PHRASE = [
    (0.0, "D2", 48, 5.0),
    (0.6, "A3", 40, 3.0),
    (1.5, "D4", 48, 2.5),
    (2.3, "F4", 40, 2.5),
    (3.1, "A4", 60, 3.0),
    (4.6, "G4", 40, 1.2),
    (5.4, "E4", 48, 3.5),
    (7.0, "A1", 48, 6.0),
    (7.6, "E3", 40, 3.0),
    (8.4, "C4", 48, 2.5),
    (9.2, "E4", 40, 2.0),
    (10.0, "G4", 48, 1.5),
    (10.8, "C5", 60, 1.5),
    (11.6, "B4", 48, 3.5),
    (14.0, "F2", 48, 5.5),
    (14.5, "C3", 40, 4.5),
    (15.0, "A3", 40, 4.0),
    (15.5, "C4", 48, 4.0),
    (16.0, "F4", 48, 4.0),
    (16.5, "A4", 60, 4.0),
    (17.0, "D5", 76, 3.4),
    (19.0, "E5", 48, 1.0),
    (19.8, "C5", 40, 1.0),
    (20.6, "D5", 48, 5.0),
    (21.0, "D2", 60, 6.0),
    (21.2, "A2", 48, 5.5),
    (21.4, "D4", 40, 5.0),
]


def ring(key):
    """How long a note alone is left to ring: the low strings take
    eight seconds to say how they die, the high ones three."""
    return float(np.interp(key, [48, 96], [8.0, 3.0]))


class Card:
    def __init__(self, name):
        self.name = name
        self.now = 0.0
        self.notes = []
        self.pedals = []
        self.marks = []
        for _ in range(3):
            self.play("clap", CLAP[0], CLAP[1], CLAP[2], CLAP[3] - CLAP[2])
        self.now += AFTER_CLAP - CLAP[3]

    def mark(self, name):
        self.marks.append((self.now, name))

    def play(self, section, key, strength, hold, gap, pedal=False, more=()):
        """A note, or several struck together, then silence."""
        if pedal:
            self.pedals.append((self.now - 0.5, self.now + hold))
        for one in (key, *more):
            self.notes.append(
                {
                    "section": section,
                    "when": self.now,
                    "key": int(one),
                    "strength": int(strength),
                    "hold": hold,
                    "pedal": bool(pedal),
                    "together": len(more) + 1,
                }
            )
        self.now += hold + gap

    def alone(self, keys, strengths, hold=None, gap=2.0):
        """Each key at each strength, alone, left to ring."""
        self.mark("notes")
        for key in keys:
            for strength in strengths:
                self.play("notes", key, strength, hold or ring(key), gap)

    def pedal(self, keys, strength=60):
        """The same notes with every string free to answer."""
        self.mark("pedal")
        self.now += 1.0
        for key in keys:
            self.play("pedal", key, strength, min(ring(key), 6.0), 3.0, pedal=True)

    def letting_go(self, keys, strength=60):
        """How a note stops: let go at once, soon, and a little later."""
        self.mark("release")
        for key in keys:
            for hold in (0.15, 0.5, 1.5):
                self.play("release", key, strength, hold, 3.0)

    def again(self, keys, strength=60):
        """A key struck while its string still moves."""
        self.mark("repeat")
        for key in keys:
            for _ in range(2):
                self.play("repeat", key, strength, 0.9, 0.1)
            self.play("repeat", key, strength, 3.0, 2.5)

    def chords(self, strength=56):
        """Notes struck together: is the whole the sum of its notes?"""
        self.mark("chords")
        for root in (36, 48, 60, 72):
            for steps in ((12,), (7,), (4, 7), (7, 12, 16)):
                self.play("chords", root, strength, 5.0, 2.5, more=[root + step for step in steps])

    def phrase(self):
        """A little music, to hear the piano doing what it is for."""
        self.mark("phrase")
        start = self.now
        for when, name, strength, hold in PHRASE:
            self.notes.append(
                {
                    "section": "phrase",
                    "when": start + when,
                    "key": key_of(name),
                    "strength": strength,
                    "hold": hold,
                    "pedal": False,
                    "together": 1,
                }
            )
        self.now = start + max(when + hold for when, _, _, hold in PHRASE) + 3.0

    def midi(self):
        """A Standard MIDI File of one track, 960 ticks a second."""
        events = [(0, 0, b"\xff\x51\x03" + (500000).to_bytes(3, "big"))]
        title = ("Traceline piano test card: " + self.name).encode()
        events.append((0, 0, b"\xff\x03" + bytes([len(title)]) + title))
        for when, name in self.marks:
            text = name.encode()
            events.append((ticks(when), 1, b"\xff\x06" + bytes([len(text)]) + text))
        for down, up in self.pedals:
            events.append((ticks(down), 2, bytes([0xB0, 64, 127])))
            events.append((ticks(up), 4, bytes([0xB0, 64, 0])))
        for note in self.notes:
            events.append((ticks(note["when"]), 5, bytes([0x90, note["key"], note["strength"]])))
            events.append((ticks(note["when"] + note["hold"]), 3, bytes([0x80, note["key"], 64])))
        # At one instant: marks, the pedal down, notes let go, the pedal
        # up, then notes struck.
        events.sort(key=lambda event: (event[0], event[1]))
        track = b""
        last = 0
        for when, _, body in events:
            track += varied(when - last) + body
            last = when
        track += varied(ticks(self.now) - last) + b"\xff\x2f\x00"
        head = b"MThd" + struct.pack(">IHHH", 6, 0, 1, 480)
        return head + b"MTrk" + struct.pack(">I", len(track)) + track

    def write(self):
        os.makedirs(CARDS, exist_ok=True)
        path = os.path.join(CARDS, self.name + ".mid")
        with open(path, "wb") as out:
            out.write(self.midi())
        # A card is read back from its file: what was written must say
        # what was meant, to the millisecond.
        back = read(path)["notes"]
        meant = sorted(self.notes, key=lambda note: (note["when"], note["key"]))
        assert len(back) == len(meant), "%s: notes lost in writing" % path
        for a, b in zip(back, meant):
            same = all(a[name] == b[name] for name in ("section", "key", "strength", "pedal", "together"))
            close = abs(a["when"] - b["when"]) < 1e-3 and abs(a["hold"] - b["hold"]) < 2e-3
            assert same and close, "%s: %r was written as %r" % (path, b, a)
        return path


def ticks(seconds):
    return int(round(seconds * 960))


def varied(value):
    """A number as MIDI files write their waits."""
    out = [value & 0x7F]
    value >>= 7
    while value:
        out.append((value & 0x7F) | 0x80)
        value >>= 7
    return bytes(reversed(out))


def read(path):
    """A card from its MIDI file: its notes in order, each with the
    section it belongs to, when it is struck, how hard, for how long,
    whether the pedal is down, and how many are struck with it."""
    with open(path, "rb") as source:
        data = source.read()
    if data[:4] != b"MThd" or data[14:18] != b"MTrk":
        raise ValueError("%s: not a test card: a MIDI file of one track is expected" % path)
    beat = struct.unpack(">H", data[12:14])[0]
    track = data[22 : 22 + struct.unpack(">I", data[18:22])[0]]
    tempo = 500000
    at = tick = 0
    section = "clap"
    pedal = False
    sounding = {}
    notes = []
    while at < len(track):
        wait = 0
        while True:
            byte = track[at]
            at += 1
            wait = (wait << 7) | (byte & 0x7F)
            if not byte & 0x80:
                break
        tick += wait
        when = tick * tempo / beat / 1e6
        status = track[at]
        if status == 0xFF:
            kind, size = track[at + 1], track[at + 2]
            body = track[at + 3 : at + 3 + size]
            at += 3 + size
            if kind == 0x51:
                tempo = int.from_bytes(body, "big")
            elif kind == 0x06:
                section = body.decode()
        elif status & 0xF0 == 0x90:
            if track[at + 1] in sounding:
                raise ValueError(
                    "%s: key %d is struck again at %.2f s while it is still held,"
                    " which no piano can play: let it go first" % (path, track[at + 1], when)
                )
            sounding[track[at + 1]] = len(notes)
            notes.append(
                {
                    "section": section,
                    "when": when,
                    "key": track[at + 1],
                    "strength": track[at + 2],
                    "hold": 0.0,
                    "pedal": pedal,
                    "together": 1,
                }
            )
            at += 3
        elif status & 0xF0 == 0x80:
            note = notes[sounding.pop(track[at + 1])]
            note["hold"] = when - note["when"]
            at += 3
        elif status & 0xF0 == 0xB0:
            if track[at + 1] == 64:
                pedal = track[at + 2] >= 64
            at += 3
        else:
            raise ValueError("%s: not a test card: it holds more than notes and a pedal" % path)
    for note in notes:
        note["together"] = sum(1 for other in notes if other["when"] == note["when"])
    notes.sort(key=lambda note: (note["when"], note["key"]))
    name = os.path.splitext(os.path.basename(path))[0]
    return {"name": name, "seconds": tick * tempo / beat / 1e6, "notes": notes}


def extras(card):
    card.pedal(range(21, 109, 3))
    card.letting_go(range(24, 109, 6))
    card.again(range(27, 100, 9))
    card.chords()
    card.phrase()


def full():
    card = Card("full")
    card.alone(range(21, 109), STRENGTHS)
    extras(card)
    return card


def thirds():
    card = Card("thirds")
    card.alone(range(21, 109, 3), STRENGTHS)
    extras(card)
    return card


def short():
    """Ten keys the bank has as recorded, at three of its strengths, so
    that what comes back can be set beside the piano measured here."""
    card = Card("short")
    card.alone(range(33, 88, 6), (40, 60, 76), hold=4.0, gap=1.5)
    card.phrase()
    return card


def plain(note, seconds):
    """A note that says its pitch and its strength and nothing of a
    piano: six partials where a string without stiffness has them, all
    dying at one pace."""
    time = np.arange(int(seconds * RATE)) / RATE
    pitch = 440.0 * 2 ** ((note["key"] - 69) / 12)
    sound = sum(
        np.sin(2 * np.pi * pitch * n * time) / n**1.5 for n in range(1, 7) if pitch * n < 0.4 * RATE
    )
    sound = sound * np.exp(-time * (1.2 + 0.03 * (note["key"] - 33))) * np.minimum(time / 0.004, 1.0)
    return sound * 0.1 * 10 ** ((note["strength"] - 60) / 40)


def guide(card, by_the_bank):
    """A card as sound: plain, or as the piano of the bank plays it."""
    if by_the_bank:
        from piano import STRENGTH, note as recorded

        nearest = lambda strength: min(STRENGTH.values(), key=lambda has: abs(has - strength))
    out = np.zeros(int(card["seconds"] * RATE))
    for note in card["notes"]:
        seconds = note["hold"] + 2.0
        if by_the_bank:
            sound = recorded("reference", note["key"], nearest(note["strength"]), seconds)
        else:
            sound = plain(note, seconds)
        # Let go, a note is gone in a third of a second.
        time = np.arange(len(sound)) / RATE
        sound = sound * 10 ** (-3 * np.maximum(time - note["hold"], 0) / 0.3)
        at = int(note["when"] * RATE)
        out[at : at + len(sound)] += sound[: len(out) - at]
    return out * (0.8 / np.abs(out).max())


if __name__ == "__main__":
    for make in (full, thirds, short):
        card = make()
        path = card.write()
        count = {}
        for note in card.notes:
            count[note["section"]] = count.get(note["section"], 0) + 1
        print(
            "%-7s %5.1f min  %s"
            % (card.name, card.now / 60, "  ".join("%s %d" % pair for pair in count.items()))
        )
    os.makedirs(os.path.join(WORK, "card"), exist_ok=True)
    card = read(os.path.join(CARDS, "short.mid"))
    write_wav(os.path.join(WORK, "card", "short-guide.wav"), guide(card, False), RATE)
    print("wrote target/ambient/piano-model/card/short-guide.wav")
    if "--bank" in sys.argv:
        write_wav(os.path.join(WORK, "card", "short-bank.wav"), guide(card, True), RATE)
        print("wrote target/ambient/piano-model/card/short-bank.wav")
