"""Emulator environment for the Tonic post-sum DSP (docs/42 section 8.2): the biquad and saturator units of the player's effect list, run on
the bytes of the executable on disk. Never the game: no process. Adds the packed SSE forms the mixing routine `0x8ad520` uses.

Memory (arbitrary addresses): N = effect node (`+0` type, `+4` next, `+8` the unit), B = mono buffer.
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from grain_env import GEmu  # noqa: E402
from emu import Halt, bits, f32  # noqa: E402
from capstone import x86_const as X  # noqa: E402

N = 0x30000000
B = 0x31000000
G = 0x32000000

PACKED = {"addps": lambda a, b: a + b, "subps": lambda a, b: a - b, "mulps": lambda a, b: a * b}


class DEmu(GEmu):
    def xvec(self, name):
        return list(struct.unpack("<4f", bytes(self.xmm[name])))

    def xput(self, name, v):
        self.xmm[name][:] = struct.pack("<4f", *[f32(x) for x in v])

    def src16(self, s):
        if s.type == X.X86_OP_MEM:
            return list(struct.unpack("<4f", self.rb(self.ea(s), 16)))
        return self.xvec(self.md.reg_name(s.reg))

    def step(self, i, eip):
        mn = i.mnemonic
        ops = i.operands
        if mn in PACKED:
            d, s = ops
            dn = self.md.reg_name(d.reg)
            self.xput(dn, [PACKED[mn](a, b) for a, b in zip(self.xvec(dn), self.src16(s))])
            return eip + i.size
        if mn in ("divps", "maxps", "minps"):
            d, s = ops
            dn = self.md.reg_name(d.reg)
            f = {"divps": lambda a, b: a / b if b else float("inf"), "maxps": lambda a, b: a if a > b else b, "minps": lambda a, b: a if a < b else b}[mn]
            self.xput(dn, [f(a, b) for a, b in zip(self.xvec(dn), self.src16(s))])
            return eip + i.size
        if mn == "shufps":
            d, s, imm = ops
            dn = self.md.reg_name(d.reg)
            a, b = self.xvec(dn), self.src16(s)
            k = imm.imm
            self.xput(dn, [a[k & 3], a[(k >> 2) & 3], b[(k >> 4) & 3], b[(k >> 6) & 3]])
            return eip + i.size
        if mn in ("unpcklps", "unpckhps"):
            d, s = ops
            dn = self.md.reg_name(d.reg)
            a, b = self.xvec(dn), self.src16(s)
            self.xput(dn, [a[0], b[0], a[1], b[1]] if mn == "unpcklps" else [a[2], b[2], a[3], b[3]])
            return eip + i.size
        if mn in ("movlhps", "movhlps"):
            d, s = ops
            dn = self.md.reg_name(d.reg)
            a, b = self.xvec(dn), self.xvec(self.md.reg_name(s.reg))
            self.xput(dn, [a[0], a[1], b[0], b[1]] if mn == "movlhps" else [b[2], b[3], a[2], a[3]])
            return eip + i.size
        if mn == "movlps" or mn == "movhps":
            d, s = ops
            if d.type == X.X86_OP_MEM:
                v = self.xvec(self.md.reg_name(s.reg))
                self.wb(self.ea(d), struct.pack("<2f", *(v[:2] if mn == "movlps" else v[2:])))
            else:
                dn = self.md.reg_name(d.reg)
                a = self.xvec(dn)
                lo = list(struct.unpack("<2f", self.rb(self.ea(s), 8)))
                self.xput(dn, lo + a[2:] if mn == "movlps" else a[:2] + lo)
            return eip + i.size
        if mn == "cvtdq2ps" or mn == "cvtps2dq":
            raise Halt("unsupported packed convert at %x" % i.address)
        return super().step(i, eip)


def unit_setup(e, kind, freq=None, q=None, rate=44100):
    """Fabricates a node of type 0 (biquad) with the exe's constructor 0x8b0700, then runs a setter."""
    e.w32(N, 0)
    e.w32(N + 4, 0xFFFFFFFF)
    e.call(0x8B0700, ecx=N + 8)
    if kind == "lp":
        e.call(0x8B22D0, ecx=N + 8, args=[bits(freq), bits(q), rate], ret_n=12)
    elif kind == "bp":
        e.call(0x8B2500, ecx=N + 8, args=[bits(freq), bits(q), rate], ret_n=12)
    return N


if __name__ == "__main__":
    e = DEmu()
    unit_setup(e, "lp", 1000.0, 0.7)
    print([e.rf(N + 8 + o) for o in range(0x10, 0x24, 4)], e.r32(N + 8 + 0x3c))
