"""Shared helpers for the name-recovery scripts: hash universe, path hash, candidate normalisation."""
import glob
import os
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.append(ROOT + "/specs/checks")
from common import out_glob, out_walk  # noqa: E402,F401
GAME = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second"
EXE = GAME + "/SplitSecond.exe"
M = 0xFFFFFFFF


def h(s):
    x = 0
    for c in s.encode("latin1"):
        x = (x * 31 + c) & M
    return x


def norm(s):
    return s.replace("\\", "/").lower().lstrip("/")


def group(ark):
    if ".static." in ark:
        return "static"
    if ".stream." in ark:
        return "stream"
    if ark.endswith("powerplays.ark"):
        return "powerplays"
    if ark in ("resident.ark", "seclusion.ark"):
        return ark[:-4]
    return "level"


def universe():
    """{hash: set(ark basename)} over every non-empty entry of every archive (read-only)."""
    u = {}
    for p in glob.glob(GAME + "/data/**/*.ark", recursive=True):
        d = open(p, "rb").read()
        n = struct.unpack_from("<I", d, 8)[0]
        for i in range(n):
            flag, off, st, de, hh = struct.unpack_from("<5I", d, 0x18 + 20 * i)
            if st:
                u.setdefault(hh, set()).add(os.path.basename(p))
    return u


def exts():
    """{hash: extension of the extracted _unnamed file} (sniffed type: txt, bin, rdhs, ...)."""
    r = {}
    for p in glob.glob(ROOT + "/out/*/_unnamed/*") + glob.glob(ROOT + "/out/levels/*/_unnamed/*"):
        b = os.path.basename(p)
        r.setdefault(int(b[:8], 16), set()).add(b.rsplit(".", 1)[-1])
    return r


import numpy as np

_P31 = [pow(31, i, 1 << 32) for i in range(4096)]


def harr(strs):
    """(hash, length) arrays for a list of str (latin1)."""
    hs = np.fromiter((h(s) for s in strs), dtype=np.uint32, count=len(strs))
    ls = np.fromiter((len(s.encode("latin1")) for s in strs), dtype=np.int64, count=len(strs))
    return hs, ls


class Finder:
    """Hash-match engine: cross products of string parts, a hit is a path whose hash is in the universe."""

    def __init__(self, uni):
        self.keys = np.array(sorted(uni), dtype=np.uint32)
        self.p31 = np.array(_P31, dtype=np.uint32)

    def isin(self, x):
        i = np.searchsorted(self.keys, x)
        i[i >= len(self.keys)] = 0
        return self.keys[i] == x

    def cross(self, *parts, chunk=8_000_000):
        """Yield index tuples (one index per part list) whose concatenation hashes into the universe."""
        arrs = [harr(p) for p in parts]
        head, hl = arrs[0]
        shape = [len(head)]
        for hj, lj in arrs[1:-1]:
            head = (head[:, None] * self.p31[lj] + hj).astype(np.uint32).reshape(-1)
            shape.append(len(hj))
        if len(arrs) == 1:
            for f in np.nonzero(self.isin(head))[0]:
                yield (int(f),)
            return
        hlast, llast = arrs[-1]
        step = max(1, chunk // max(len(hlast), 1))
        for s in range(0, len(head), step):
            cur = (head[s : s + step, None] * self.p31[llast] + hlast).astype(np.uint32)
            for f in np.nonzero(self.isin(cur.reshape(-1)))[0]:
                r, c = divmod(int(f), len(hlast))
                yield tuple(int(v) for v in np.unravel_index(s + r, shape)) + (c,)
