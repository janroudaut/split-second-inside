"""Extracts the schema of the crash-state object (0x23d0 bytes) from the registrar 0x8d9b50 of SplitSecond.exe.

usage: crash_registry.py > analysis/crash-state-registry.tsv   (the file on disk only, through the interpreter `emu.py`)

Each sub-registrar (thiscall, this = the object, one argument = the registration context) is run with the context
byte `[ctx] = 1` (registration mode) and the registration primitives replaced by recorders: group push `0x8d5f10` /
pop `0x52f4a0`, name `0x420fc0`, float `0x487ae0`, bool `0x487b40`, int `0x487a20`, ramp leaf `0x8d6000`, vector leaf
`0x8d65e0`. The two selection tables (`0x8d6060`, called by `0x8d9b50` with `this+0` = Human and `this+0x2a0` = AI) are
6 rows (enum `0xd54118`) x 28 columns (enum `0xd54158`) of floats in [0, 1], row stride 0x70.
Columns: kind (f float, b bool, i int), group, name, offset in the object, min, max.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import disasm as d  # noqa: E402
from emu import Emu  # noqa: E402

OWN = 0x26000000
CTX = 0x27000000
REGISTRARS = (0x8D6700, 0x8D7820, 0x8D7890, 0x8D79E0, 0x8D7CC0, 0x8D8280, 0x8D87E0, 0x8D8E80, 0x8D98A0, 0x8D6C90)
ENUM_KINDS, ENUM_STATES, ENUM_HIT, ENUM_RAY = 0xD54118, 0xD54158, 0xD48E54, 0xD48E6C


def enum_names(data, base, n):
    import struct
    return [d.cstr(data, struct.unpack("<II", d.read(data, base + 8 * i, 8))[1]) for i in range(n)]


def run(reg):
    e = Emu()
    e.wb(CTX, b"\x01")
    out, grp, cur = [], [], [None]

    def S(p):
        b = bytearray()
        for k in range(100):
            c = e.rb(p + k, 1)[0]
            if c == 0:
                break
            b.append(c)
        return b.decode("latin1")

    def a(k):
        return e.r32(e.regs["esp"] + 4 * k)

    def af(k):
        return e.rf(e.regs["esp"] + 4 * k)

    def path():
        return "/".join(g or "?" for g in grp)

    e.hook(0x8D5F10, lambda e: grp.append(S(a(0))), pops=4)
    e.hook(0x52F4A0, lambda e: grp.pop(), pops=4)
    e.hook(0x420FC0, lambda e: cur.__setitem__(0, S(a(0))), pops=4)
    e.hook(0x487AE0, lambda e: out.append(("f", path(), cur[0], a(1) - OWN, af(2), af(3))))
    e.hook(0x487B40, lambda e: out.append(("b", path(), cur[0], a(1) - OWN, 0, 1)))
    e.hook(0x487A20, lambda e: out.append(("i", path(), cur[0], a(1) - OWN, e.r32(e.regs["esp"] + 8), e.r32(e.regs["esp"] + 12))))
    e.hook(0x8D6000, lambda e: out.append(("f", path(), S(a(0)), a(1) - OWN, af(2), af(3))), pops=0x10)

    def vleaf(e):
        for k, s in enumerate("xyz"):
            out.append(("f", path(), S(a(0)) + "." + s, a(1) + 4 * k - OWN, af(2), af(3)))
    e.hook(0x8D65E0, vleaf, pops=0x10)
    e.hook(0x52F410, lambda e: None)
    e.hook(0x52F3D0, lambda e: None, pops=4)
    e.w32(0xD983FC, ENUM_STATES)
    e.w32(0xD983F0, ENUM_KINDS)

    def find(e):
        mp, key, arr = e.regs["ecx"], a(0), e.r32(e.regs["ecx"])
        n = 0x1D if mp == 0xD983FC else 8
        e.regs["eax"] = next((i for i in range(n) if e.r32(arr + 8 * i) == key), 0xFFFFFFFF)
    e.hook(0x531570, find, pops=4)
    e.call(reg, ecx=OWN, args=[CTX])
    return out


def rows():
    data = d.load_cached()
    kinds, states, hits = enum_names(data, ENUM_KINDS, 6), enum_names(data, ENUM_STATES, 28), enum_names(data, ENUM_HIT, 2)
    rays = enum_names(data, ENUM_RAY, 3)
    for who, base in (("Human", 0), ("AI", 0x2A0)):
        for r, kn in enumerate(kinds):
            for c, sn in enumerate(states):
                yield ("f", f"Selection - {who}/{kn}", sn, base + 0x70 * r + 4 * c, 0.0, 1.0)
    for reg in REGISTRARS:
        pending, ray_count = {}, {}
        for k, g, n, o, lo, hi in run(reg):
            if k == "b" and not n:
                n = "Triggering collision - " + pending.setdefault(g, list(hits)).pop(0)
            if n and n.endswith(" - ") and k == "f":
                i = ray_count[n] = ray_count.get(n, -1) + 1
                n += rays[i]
            yield (k, g, n, o, lo, hi)


def main():
    print("kind\tgroup\tname\toffset\tmin\tmax")
    for k, g, n, o, lo, hi in sorted(rows(), key=lambda r: r[3]):
        f = (lambda x: str(int(x))) if k == "i" else (lambda x: "%.9g" % x)
        print("\t".join([k, g, n, hex(o), f(lo), f(hi)]))


if __name__ == "__main__":
    main()
