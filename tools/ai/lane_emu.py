"""The AI track object graph (`SSAITrack::cTrack`) rebuilt in the interpreter's memory from a `.lip` file, so that the executable's own
accessors and navigator code run on real tracks (never the game).

What the loader `0xae8520` does is repeated here: the six blocks of the file are copied to fixed addresses, the objects of 12 / 12 / 8 bytes
(vtable, pointer to the record, spare) are laid out, the six base globals are set and the executable's fixup slots turn the indices into
pointers (`0xae8ea0` node, `0x49d000` link, `0xae9010` section).

    e, g = build(lip_bytes)           # g.node(i), g.link(i), g.section(i) = object addresses
    p = g.position(link, lateral, along, route=[section indices])   # a `cTrackPosition`
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(HERE)), "tools/vehicle"))
from emu import Emu, bits, f32  # noqa: E402

NODES, NREC, LINKS, LREC, SECS, SREC = 0x40000000, 0x41000000, 0x42000000, 0x43000000, 0x44000000, 0x45000000
NEX, LEX, SEX, POS, ROUTE = 0x46000000, 0x47000000, 0x48000000, 0x4A000000, 0x4B000000
VT_LINK, VT_NODE, VT_SECTION = 0xC64E14, 0xC64E3C, 0xC64E58


class LaneEmu(Emu):
    def arg(self, k):
        """Argument k of a hooked stdcall / cdecl function (the return address is already popped)."""
        return self.r32(self.regs["esp"] + 4 * k)


class Graph:
    def __init__(self, lip):
        self.n, self.l, self.c = struct.unpack_from("<3I", lip, 24)
        self.lip = lip

    def node(self, i):
        return NODES + 12 * i

    def link(self, i):
        return LINKS + 12 * i

    def section(self, i):
        return SECS + 8 * i

    def position(self, e, k, link, lateral, along, route=()):
        """A position record at POS + 0x20 * k (valid, link object, lateral, along, route)."""
        p = POS + 0x20 * k
        e.wb(p, bytes([1, 0, 0, 0]))
        e.w32(p + 4, self.link(link))
        e.wf(p + 8, lateral)
        e.wf(p + 0xC, along)
        if route:
            r = ROUTE + 0x100 * k
            e.w32(r, len(route))
            for j, s in enumerate(route):
                e.w32(r + 0x10 + 4 * j, self.section(s))
            e.w32(p + 0x10, r)
        else:
            e.w32(p + 0x10, 0)
        return p


def build(lip):
    e = LaneEmu()
    g = Graph(lip)
    n, l, c = g.n, g.l, g.c
    o = 0x24
    blocks = []
    for size, cnt in ((0x50, n), (0x100, l), (0x34, c), (0x30, n), (8, l), (0x10, c)):
        blocks.append(lip[o:o + size * cnt])
        o += size * cnt
    assert o == len(lip)
    for base, data in zip((NREC, LREC, SREC, NEX, LEX, SEX), blocks):
        e.wb(base, data)
    for i in range(n):
        e.w32(g.node(i), VT_NODE)
        e.w32(g.node(i) + 4, NREC + 0x50 * i)
    for i in range(l):
        e.w32(g.link(i), VT_LINK)
        e.w32(g.link(i) + 4, LREC + 0x100 * i)
    for i in range(c):
        e.w32(g.section(i), VT_SECTION)
        e.w32(g.section(i) + 4, SREC + 0x34 * i)
    for addr, base in ((0xD7083C, LINKS), (0xD70840, NODES), (0xD70844, SECS), (0xD9AFEC, NEX), (0xD70848, LEX), (0xD9AFF0, SEX)):
        e.w32(addr, base)
    for i in range(n):
        e.call(0xAE8EA0, ecx=g.node(i), limit=2000)
    for i in range(l):
        e.call(0x49D000, ecx=g.link(i), limit=2000)
    for i in range(c):
        e.call(0xAE9010, ecx=g.section(i), limit=2000)
    return e, g


def call_float(e, addr, ecx, args=(), limit=20000):
    """Call a thiscall function that returns a float in st0 (x87) and give the value."""
    e.st = []
    e.call(addr, ecx=ecx, args=list(args), limit=limit)
    return e.st0
