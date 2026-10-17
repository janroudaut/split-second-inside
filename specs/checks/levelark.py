"""Read-only access to the game archives from the game folder (no dependency on out/): used by check_level_crate.py."""
import os
import struct

from common import GAME, hash_path, lzss

DATA = GAME + "/data"
LEVELS = ["airport_test_03", "docks", "downtown", "end_sequence", "graveyard", "nem_downtown", "nem_graveyard",
          "nem_storm", "nem_training", "nem_warehouse", "powerplant"]
SUBS = "abcdefgh"


class Ark:
    def __init__(self, path):
        self.path = path
        with open(path, "rb") as f:
            hd = f.read(12)
            n = struct.unpack_from("<I", hd, 8)[0]
            f.seek(0)
            tab = f.read(0x18 + 20 * n)
        self.entries = {}
        for i in range(n):
            flag, off, st, sz, h = struct.unpack_from("<5I", tab, 0x18 + 20 * i)
            if st:
                self.entries[h] = (flag, off, st, sz)
        self.fh = open(path, "rb")

    def read(self, h):
        flag, off, st, sz = self.entries[h]
        self.fh.seek(off)
        raw = self.fh.read(st)
        if flag:
            size = struct.unpack_from("<I", raw, 0)[0]
            return lzss(raw[4:], size)
        return raw

    def has(self, path):
        return hash_path(path) in self.entries

    def get(self, path):
        h = hash_path(path)
        return self.read(h) if h in self.entries else None


class Multi:
    """The `powerplays|` mount: every <name>powerplays.ark searched in turn (an entry is in at most one archive of a name)."""

    def __init__(self, arks):
        self.arks = arks

    def has(self, path):
        return any(a.has(path) for a in self.arks)

    def get(self, path):
        for a in self.arks:
            r = a.get(path)
            if r is not None:
                return r
        return None


_PP = []


def powerplays():
    if not _PP:
        import glob
        _PP.append(Multi([Ark(p) for p in sorted(glob.glob(DATA + "/*powerplays.ark"))]))
    return _PP[0]


def present():
    return os.path.isdir(DATA)


def level_arks(level):
    d = DATA + "/environments/levels"
    return {
        "main": Ark(f"{d}/{level}.ark"),
        "static": Ark(f"{d}/{level}/sectors/{level}.static.ark"),
        "stream": Ark(f"{d}/{level}/sectors/{level}.stream.ark"),
        "pp": powerplays(),
    }
