"""Emulator environment for the Tonic grain scheduler (docs/42 section 6.4): the executable's `0x8a2d70` and `0x8a1740` run on
fabricated sweep objects. Never the game: the interpreter executes bytes of the file on disk.

Memory (arbitrary addresses): E = engine state (`this` of 0x8a1740), O = output object, players of 100 bytes at E+0x274's
array, per sweep a header (grain count, channels, kind) and a sweep object whose grain table has 0x18-byte records
(+0x10 length, +0x14 smoothed length).
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from emu import Emu, bits, f32  # noqa: E402

E = 0x20000000
O = 0x21000000
PL = 0x22000000
HDR = 0x23000000
SW = 0x24000000
GR = 0x25000000
TMPL = 0x26000000
RNG = 0xD47AE4


class GEmu(Emu):
    """Adds the few instructions the audio code uses that the vehicle interpreter lacks."""

    cw_trunc = False

    def step(self, i, eip):
        mn = i.mnemonic
        if mn == "fnstcw":
            self.wb(self.ea(i.operands[0]), struct.pack("<H", 0x7F))
            return eip + i.size
        if mn == "fldcw":
            self.cw_trunc = bool(struct.unpack("<H", self.rb(self.ea(i.operands[0]), 2))[0] & 0xC00 == 0xC00)
            return eip + i.size
        if mn == "fld" and i.operands[0].size == 8:
            self.fpush(struct.unpack("<d", self.rb(self.ea(i.operands[0]), 8))[0])
            return eip + i.size
        if mn in ("fist", "fistp") and i.operands[0].size == 8:
            v = self.st[0]
            r = int(v) if self.cw_trunc else int(round(v))
            self.wb(self.ea(i.operands[0]), struct.pack("<q", r))
            if mn == "fistp":
                self.fpop()
            return eip + i.size
        return super().step(i, eip)

    def arg(self, k):
        return self.r32(self.regs["esp"] + 4 * k)


def new(grain_lens, smooth, kinds, channels=2):
    """A fresh emulator with `len(kinds)` sweeps; `grain_lens[s]` and `smooth[s]` describe the grains of sweep s."""
    e = GEmu()
    e.w32(RNG, 123456789)
    e.w32(RNG + 4, 31415821)
    e.w32(E + 0x26C, len(kinds))
    e.w32(E + 0x274, PL)
    for s, kind in enumerate(kinds):
        hdr, sw, gr, pl = HDR + s * 0x100, SW + s * 0x100, GR + s * 0x10000, PL + s * 100
        n = len(grain_lens[s])
        e.w32(hdr, n)
        e.w32(hdr + 4, channels)
        e.w32(hdr + 8, kind)
        e.w32(sw + 0xC, n)
        e.w32(sw + 0x10, gr)
        for g in range(n):
            e.w32(gr + 0x18 * g + 0x10, grain_lens[s][g])
            e.wf(gr + 0x18 * g + 0x14, smooth[s][g])
        e.w32(pl + 0x10, hdr)
        e.w32(pl + 0x14, sw)
        e.w32(pl + 0x20, channels)
        e.w32(pl + 0x28, 0xFFFFFFFF)
        e.w32(pl + 0x2C, 0xFFFFFFFF)
    return e


def install_hooks(e, jobs, ramps):
    """Replaces the helpers that only build job objects and DSP state; records what 0x8a2d70 asks of them."""
    def ctor(x):
        x.w32(x.regs["ecx"] + 4, 0)
        x.wb(x.regs["ecx"] + 0x108, b"\0")
        x.regs["eax"] = x.regs["ecx"]
    e.hook(0x8B4500, ctor)
    e.hook(0x89FFF0, lambda x: None)
    e.hook(0x7D8120, lambda x: None)
    e.hook(0x756694, lambda x: None, pops=16)

    def push_jobs(x):
        o, tm, jp, grain = x.arg(0), x.arg(1), x.arg(2), x.arg(3)
        p = x.regs["ecx"]
        start, end = x.rf(tm + 0x10C), x.rf(tm + 0x110)
        if start == 0.0 and end == 0.0:
            return
        if x.r32(o + 4) == 0x20:
            return
        for c in range(x.r32(p + 0x20)):
            pg, jg = x.rf(p + 4 * c), x.rf(jp + 0x14 + 4 * c)
            if pg > 0.0 or jg > 0.0:
                x.w32(o + 4, x.r32(o + 4) + 1)
                jobs.append(((p - PL) // 100, grain, c, f32(pg * start), f32(jg * end)))
    e.hook(0x8A2B50, push_jobs, pops=20)

    def ramp(x):
        sp = x.regs["esp"]
        ramps.append((x.regs["ecx"], x.rf(sp), x.rf(sp + 4), x.r32(sp + 8)))
    e.hook(0x8B2B00, ramp, pops=12)
    e.hook(0x8B2810, lambda x: None, pops=8)
    return e
