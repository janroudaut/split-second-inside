"""Golden vectors for the per-wheel tyre sound function `0x8ceba0` (docs/42 section 8.7): wheel fields in, record fields out.
Usage: golden_tyre.py OUT.tsv. Run with `ulimit -v` and `timeout`.

Rows: case | wheel off=val,... | args a3,a4,a5,dt,a7,a8 | rec_in off=val | rec_out off=val
"""
import random
import struct
import sys

import state_env as S
from emu import bits, f32

WHEEL, OBJ, REC, VEC = 0x41000000, 0x41100000, 0x41200000, 0x41300000
OUT_OFFS = (0x6C, 0x70, 0x74, 0x78, 0x7C, 0x80, 0x84, 0x88, 0x8C, 0x90)


def h(v):
    return "%08x" % (v & 0xFFFFFFFF)


def pick(r, vals):
    return r.choice(vals)


def main():
    r = random.Random(11)
    rows = []
    for n in range(600):
        e = S.SEmu()
        radius = pick(r, [1.0, 1.0, 1.0, 0.7, 1.4])
        w = {
            0x48: pick(r, [0.0, r.uniform(-90, 90), r.uniform(-0.3, 0.3), 25.0]),
            0x5C: pick(r, [0.0, r.random(), 1.0]),
            0x64: pick(r, [0.0, r.uniform(-20, 20), r.uniform(-1.5, 1.5), r.uniform(0, 5)]),
            0x68: pick(r, [0.0, r.uniform(-12, 12), r.uniform(-1, 1)]),
            0x84: pick(r, [0.0, r.uniform(-30, 30)]),
        }
        sat, grounded = r.random() < 0.4, r.random() < 0.8
        for off, v in w.items():
            e.w32(WHEEL + off, bits(f32(v)))
        e.wb(WHEEL + 0x88, bytes([sat]))
        e.wb(WHEEL + 0x89, bytes([grounded]))
        e.w32(WHEEL + 0x40, OBJ)
        e.w32(OBJ + 0xE0, bits(f32(radius)))
        for k in range(0x10, 0x3C, 4):
            e.w32(WHEEL + k, bits(f32(r.uniform(-1, 1))))
        for k in range(3):
            e.w32(VEC + 4 * k, bits(f32(r.uniform(-1, 1))))
        prev = pick(r, [0.0, r.random(), 1.0])
        e.w32(REC + 0x70, bits(f32(prev)))
        a3 = pick(r, [1.0, r.uniform(0.2, 3), 0.01, 130.0])
        a4 = pick(r, [0.0, r.uniform(0, 3), 0.5, 2.0, 100.0])
        a5 = pick(r, [0.0, r.uniform(-30, 30), 5.0])
        dt = pick(r, [1 / 60, r.uniform(0.001, 0.1)])
        a7 = pick(r, [0, 1])
        a8 = pick(r, [0.0, 10.0, 19.9, 20.0, 60.0, r.uniform(0, 150)])
        e.wb(0x41400000, b"\0")
        args = [REC, VEC, bits(f32(a3)), bits(f32(a4)), bits(f32(a5)), bits(f32(dt)), a7, bits(f32(a8))]
        e.call(0x8CEBA0, ecx=WHEEL, args=args)
        out = {o: struct.unpack("<I", bytes(e.rb(REC + o, 4)))[0] for o in OUT_OFFS}
        out[0x90] = e.rb(REC + 0x90, 1)[0]
        wd = ",".join("%x=%s" % (o, h(bits(f32(v)))) for o, v in sorted(w.items()))
        rows.append("case %d | wheel %s,r=%s,sat=%d,gr=%d | args %s | prev %s | out %s" % (
            n, wd, h(bits(f32(radius))), sat, grounded, ",".join(h(a) if k != 6 else str(a) for k, a in enumerate(args[2:], 0)), h(bits(f32(prev))),
            ",".join("%x=%s" % (o, h(v)) for o, v in sorted(out.items()))))
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
