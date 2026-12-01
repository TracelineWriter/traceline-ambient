"""Reads the recorded notes out of a SoundFont, as they were recorded.

Only what the experiment needs: the sample headers, and for each zone of
each instrument the keys and strengths it answers to. Nothing is played
here: a note comes out as the samples of its recording, untouched.
"""

import struct
import numpy as np


class SoundFont:
    def __init__(self, path):
        self.data = np.memmap(path, dtype=np.uint8, mode="r")
        self.chunks = {}
        self._walk(12, len(self.data))
        self.samples = self._headers()
        self.zones = self._zones()

    def _walk(self, at, end):
        while at + 8 <= end:
            name = bytes(self.data[at : at + 4]).decode("latin-1")
            size = struct.unpack("<I", bytes(self.data[at + 4 : at + 8]))[0]
            body = at + 8
            if name == "LIST":
                self._walk(body + 4, body + size)
            else:
                self.chunks[name] = (body, size)
            at = body + size + (size & 1)

    def _bytes(self, name):
        body, size = self.chunks[name]
        return bytes(self.data[body : body + size])

    def _headers(self):
        raw = self._bytes("shdr")
        out = []
        for at in range(0, len(raw) - 46, 46):
            name, start, end, loop_start, loop_end, rate, pitch, cents, link, kind = (
                struct.unpack("<20sIIIIIBbHH", raw[at : at + 46])
            )
            out.append(
                {
                    "name": name.split(b"\0")[0].decode("latin-1"),
                    "start": start,
                    "end": end,
                    "rate": rate,
                    "pitch": pitch,
                    "cents": cents,
                    "link": link,
                    "kind": kind,
                }
            )
        return out

    def _zones(self):
        """Every zone of every instrument: keys, strengths, sample, tuning."""
        inst = self._bytes("inst")
        ibag = self._bytes("ibag")
        igen = self._bytes("igen")
        bags = [struct.unpack("<HH", ibag[at : at + 4]) for at in range(0, len(ibag), 4)]
        gens = [struct.unpack("<HH", igen[at : at + 4]) for at in range(0, len(igen), 4)]
        zones = []
        count = len(inst) // 22
        for index in range(count - 1):
            name, first = struct.unpack("<20sH", inst[index * 22 : index * 22 + 22])
            last = struct.unpack("<H", inst[index * 22 + 42 : index * 22 + 44])[0]
            name = name.split(b"\0")[0].decode("latin-1")
            for bag in range(first, last):
                zone = {"instrument": name, "keys": (0, 127), "strengths": (0, 127)}
                for kind, amount in gens[bags[bag][0] : bags[bag + 1][0]]:
                    low, high = amount & 0xFF, amount >> 8
                    signed = amount - 65536 if amount >= 32768 else amount
                    if kind == 43:
                        zone["keys"] = (low, high)
                    elif kind == 44:
                        zone["strengths"] = (low, high)
                    elif kind == 53:
                        zone["sample"] = amount
                    elif kind == 58:
                        zone["root"] = amount
                    elif kind == 51:
                        zone["coarse"] = signed
                    elif kind == 52:
                        zone["fine"] = signed
                    elif kind == 17:
                        zone["pan"] = signed
                    elif kind == 38:
                        zone["release"] = signed
                if "sample" in zone:
                    zones.append(zone)
        return zones

    def audio(self, sample):
        """The recording of one sample header, as floats in -1..1."""
        body, _ = self.chunks["smpl"]
        header = self.samples[sample]
        start = body + 2 * header["start"]
        end = body + 2 * header["end"]
        pcm = np.frombuffer(self.data[start:end].tobytes(), dtype="<i2")
        return pcm.astype(np.float64) / 32768.0


if __name__ == "__main__":
    import sys

    font = SoundFont(sys.argv[1])
    print(len(font.samples), "samples,", len(font.zones), "zones")
    for zone in font.zones:
        header = font.samples[zone["sample"]]
        print(
            zone["instrument"],
            zone["keys"],
            zone["strengths"],
            header["name"],
            header["rate"],
            "root",
            zone.get("root", header["pitch"]),
            "cents",
            header["cents"],
            "kind",
            header["kind"],
            "len %.1fs" % ((header["end"] - header["start"]) / header["rate"]),
            "pan",
            zone.get("pan"),
            "tune",
            zone.get("coarse"),
            zone.get("fine"),
        )
