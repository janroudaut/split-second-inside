"""Emulator environment for the vehicle code: a vehicle object, a Havok-like body whose motion slots are hooked, settings.

Addresses are arbitrary heap-like values; every field the update touches is a plain offset, as in the executable.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from disasm import u32  # noqa: E402
from emu import Emu, bits, f32, unbits  # noqa: E402

VEH = 0x20000000
BODY = 0x21000000
CFG = 0x22000000          # configuration object (0x14e0 bytes), sub-blocks at their cfg offsets
VTAB = 0x23000000         # motion vtable
HOLD = 0x24000000         # scratch holders
FAKE = 0x30000000         # fake function addresses for the motion slots
MGR = 0x25000000


class Env(Emu):
    def __init__(self):
        super().__init__()
        self.cmds = []
        self.w32(VEH + 0x584, BODY)
        self.w32(BODY + 0xd0, VTAB)
        for slot in range(0, 0x80, 4):
            self.w32(VTAB + slot, u32(self.exe, 0xBF077C + slot))
        self.hook(0x6345F0, lambda e: e.cmds.append(("wake",)), pops=0)
        self.hook(0x8284B0, self._aoe, pops=0x30)
        self.set_body_defaults()

    def arg(self, k):
        return self.r32(self.regs["esp"] + 4 * k)

    def argf(self, k):
        return self.rf(self.regs["esp"] + 4 * k)

    def vec4(self, p):
        return [self.rf(p + 4 * k) for k in range(4)]

    def _aoe(self, e):
        a = [e.arg(k) for k in range(12)]
        e.cmds.append(("aoe", e.regs["ecx"], tuple(a), tuple(e.rf(a[11] + 4 * k) for k in range(3))))

    # ---- field helpers
    def setf(self, base, off, vals):
        if not isinstance(vals, (list, tuple)):
            vals = [vals]
        for k, v in enumerate(vals):
            self.wf(base + off + 4 * k, v)

    def getf(self, base, off, n=1):
        v = [self.rf(base + off + 4 * k) for k in range(n)]
        return v[0] if n == 1 else v

    def set_body_defaults(self):
        self.setf(BODY, 0xe0, [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0])
        self.setf(BODY, 0x110, [0, 0, 0, 0])
        self.setf(BODY, 0x130, [0, 0, 0, 0])
        self.setf(BODY, 0x19c, 0.001)

    def curve(self, addr, samples, xmax, scale):
        """Curve object with inline samples at +0x20 (the layout of the settings blocks)."""
        n = len(samples)
        self.w32(addr + 8, n)
        self.w32(addr + 0xc, addr + 0x20)
        for k, v in enumerate(samples):
            self.wf(addr + 0x20 + 4 * k, v)
        step = f32(xmax / (n - 1))
        self.wf(addr + 0x10, xmax)
        self.wf(addr + 0x14, step)
        self.wf(addr + 0x18, f32(1.0 / step))
        self.wf(addr + 0x1c, scale)

    def run_fn(self, addr, ecx=None, args=(), st=None):
        self.cmds = []
        self.st = [] if st is None else list(st)
        self.call(addr, ecx=ecx, args=args)
        return self


def fb(x):
    return "%08x" % bits(x)


def hf(h):
    return unbits(int(h, 16))
