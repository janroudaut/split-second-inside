"""Builds analysis/{bonnet,bumper}-camera-defaults.tsv: the non-zero words of a freshly constructed cBonnetCameraData / cBumperCameraData.

usage: bb_defaults.py [--check]

The constructors (bonnet 0xa90d40, bumper 0xa8c860) store the default of every setting, then call the registrar with 1 (hooked off here);
a setting a `.params` file lacks keeps that default. Runs the ORIGINAL constructor on tools/vehicle/emu.py (name base ctor 0xa75720 and the
CRT memcpy 0x7577c0 hooked). Words are `offset<TAB>hex` over the data block (offset 0x4c up), without the vtable / capacity / self-pointer words of the curve objects.
"""
import csv
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import emu as _emu  # noqa: E402
from emu import Emu  # noqa: E402

_emu.ROUND_TRANSCENDENTALS = True  # the camera crates round every libm call to f32 (docs/review/06b section 4.1)

CLASSES = {"bonnet": (0xA90D40, 0x580 + 0x10), "bumper": (0xA8C860, 0x2B0 + 0x10)}
D = 0x42000000


def memcpy(e):
    sp = e.regs["esp"]
    d, s, n = e.r32(sp), e.r32(sp + 4), e.r32(sp + 8)
    e.wb(d, e.rb(s, n))
    e.regs["eax"] = d


def curve_words(k):
    """Offsets of the vtable, capacity and self-pointer words of the curve objects (not settings)."""
    rows = csv.DictReader(open(os.path.join(ROOT, "analysis/%s-camera-registry.tsv" % k)), delimiter="\t")
    return {int(r["offset"], 16) + d for r in rows if r["kind"] == "curve" for d in (0, 4, 0xC)}


def defaults(k):
    ctor, size = CLASSES[k]
    e = Emu()
    e.hook(0xA75720, lambda e: None, pops=4)
    e.hook(0x7577C0, memcpy)
    e.hook(0xA8E220, lambda e: None, pops=4)
    e.hook(0xA8AAC0, lambda e: None, pops=4)
    e.wb(0xD9A1A0, b"\x01")
    e.call(ctor, ecx=D, args=[D + 0x100000], limit=5_000_000)
    skip = curve_words(k)
    return [(o, e.r32(D + o)) for o in range(0x4C, size, 4) if e.r32(D + o) and o not in skip]


def path(k):
    return os.path.join(ROOT, "analysis/%s-camera-defaults.tsv" % k)


if __name__ == "__main__":
    bad = False
    for k in CLASSES:
        t = "offset\tword\n" + "".join("0x%x\t%08x\n" % w for w in defaults(k))
        if "--check" in sys.argv:
            if open(path(k)).read() != t:
                print(path(k), "differs")
                bad = True
        else:
            open(path(k), "w").write(t)
    sys.exit(1 if bad else 0)
