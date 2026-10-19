"""Golden vectors for the self-firing check of the powerplay system (docs/46 section 5.11), produced by the interpreter `tools/vehicle/emu.py` run on the
executable bytes over the AI track graph of real `.lip` files (`tools/ai/lane_emu.py`).

    golden_selffire.py write   -> specs/data/powerplay-golden-selffire.tsv
    golden_selffire.py check   -> exit 1 when the file differs from what the interpreter produces now

Rows are `name track in k=v ... => k=v ...` (hex f32 bit patterns for `f` keys, hex integers otherwise):
  along  0x447930   fraction of a point along a link (planes of its end nodes)
  rd     0x447a10   route distance of a point on a link: origins[link] + clamp(along) x length + line offset, wrapped by the circuit
  lnk    0xa1d2d0   the link of a section nearest to a point (the replacement of a car whose quad test failed)
  chk    0x432a40   the self-firing check of one zone record: 0 not yet, 1 the car misses the box, 2 it meets it
The route-distance object `[0xd6c260]` holds the array of link origins at +8 (the `.linkorigins` values), `0xd6c25c` the offset of the start line and `0xd6c264` the
circuit length (`0x448160`, `RaceSetup` route follower). Zone record: +0 start, +4 end, +8 box object (centre, rows at +0x10 / +0x20 / +0x30, half extents +0x40),
+0xc distance - 100, +0x10 distance.
"""
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
sys.path.insert(0, HERE)
import emu as _emu  # noqa: E402
from emu import bits, f32  # noqa: E402

if hasattr(_emu, "ROUND_TRANSCENDENTALS"):
    _emu.ROUND_TRANSCENDENTALS = False
import golden_estimate as ge  # noqa: E402
from lane_emu import LINKS, LREC, build  # noqa: E402

OUT = os.path.join(ROOT, "specs/data/powerplay-golden-selffire.tsv")
RDO, ORG, REC, BOX = 0x4E000000, 0x4E100000, 0x4D100000, 0x4D200000
UNSET = 0xDEADBEEF
hx, line, p3, g3, keys, hook_acos = ge.hx, ge.line, ge.p3, ge.g3, ge.keys, ge.hook_acos


def setup_rd(e, g, line_off, circuit):
    origins, acc = [], 0.0
    for i in range(g.l):
        origins.append(f32(acc))
        acc = f32(acc + e.rf(LREC + 0x100 * i + 0xC8))
    for i, o in enumerate(origins):
        e.wf(ORG + 4 * i, o)
    e.w32(RDO + 8, ORG)
    e.w32(0xD6C260, RDO)
    e.wf(0xD6C25C, line_off)
    e.wf(0xD6C264, circuit)
    return origins


def rd_call(e, link_obj, pos):
    p3(e, ge.M + 0x300, pos)
    e.st = []
    e.call(0x447A10, args=[link_obj, ge.M + 0x300], limit=20000)
    return e.st0


def chain(lip, g, li, steps, r):
    for _ in range(steps):
        nx = ge.lip_nexts(lip, g.n, li)
        if not nx:
            break
        li = r.choice(nx)
    return li


def rows_for(name, lip, r, n_chk):
    rows = []
    e, g = build(lip)
    hook_acos(e)
    for i in range(g.l):
        e.w32(g.link(i) + 8, i)  # the loader 0xae8520 stores the index at +8 of every link object (read by 0x8b89a0)
    line_off = f32(-r.uniform(0, 60))
    circuit = f32(r.uniform(3500, 5500))
    setup_rd(e, g, line_off, circuit)
    ins_head = [("loff", line_off), ("circ", circuit)]
    for _ in range(40):
        li = r.randrange(g.l)
        pos = ge.scenario_pos(e, g, r, li)
        e.st = []
        e.call(0x447930, args=[g.link(li), ge.M + 0x300], limit=20000) if False else None
        p3(e, ge.M + 0x300, pos)
        e.st = []
        e.call(0x447930, args=[g.link(li), ge.M + 0x300], limit=20000)
        rows.append(line("along", name, [("link", li)] + keys("fp", pos), [("fo", e.st0)]))
        rows.append(line("rd", name, [("link", li)] + keys("fp", pos) + ins_head, [("fo", rd_call(e, g.link(li), pos))]))
    for _ in range(60):
        li = r.randrange(g.l)
        pos = ge.scenario_pos(e, g, r, li)
        sec = struct.unpack_from("<I", lip, 0x24 + g.n * 0x50 + 0x100 * li + 0xCC)[0]
        p3(e, ge.M + 0x300, pos)
        e.regs["eax"] = 0
        e.st = []
        e.call(0xA1D2D0, ecx=g.section(sec), args=[ge.M + 0x300], limit=200000)
        a = e.regs["eax"] & 0xFFFFFFFF
        rows.append(line("lnk", name, [("sec", sec)] + keys("fp", pos), [("link", (a - LINKS) // 12 if a else 0xFFFFFFFF)]))
    for _ in range(n_chk):
        li = r.randrange(g.l)
        pos = ge.scenario_pos(e, g, r, li)
        speed = f32(r.choice([8.0, 25.0, 40.0, 60.0, 90.0]))
        a4 = f32(r.choice([0.0, 25.0, 60.0, 100.0]))
        ts = f32(r.choice([0.0, 1.0, 3.0, 6.0]))
        te = f32(ts + r.choice([1.0, 3.0, 8.0]))
        lk = ge.chain_link(lip, g, li, r.choice([0, 1, 2, 4, 8, 14]), r) if hasattr(ge, "chain_link") else chain(lip, g, li, r.choice([0, 1, 2, 4, 8, 14]), r)
        c = ge.world(e, g, lk, f32(r.uniform(0, 1)), f32(r.uniform(0, 1)))
        c = [f32(c[0] + r.uniform(-6, 6)), f32(c[1] + r.uniform(-1, 3)), f32(c[2] + r.uniform(-6, 6))]
        rot = ge.yaw_rot(r)
        ext = [f32(r.choice([2.0, 5.0, 12.0, 25.0])) for _ in range(3)]
        d_box = rd_call(e, g.link(lk), c)
        dist = f32(d_box + r.choice([0.0, 0.0, -30.0, 40.0, 250.0]))
        offset = f32(r.choice([0.0, 0.0, -20.0, 15.0, -40.0]))
        e.wf(REC, ts)
        e.wf(REC + 4, te)
        e.w32(REC + 8, BOX)
        e.wf(REC + 0xC, f32(dist - 100.0))
        e.wf(REC + 0x10, dist)
        p3(e, BOX, c)
        for k in range(3):
            p3(e, BOX + 0x10 * (k + 1), rot[k])
        p3(e, BOX + 0x40, ext)
        p3(e, ge.M, pos)
        shut = ge.closed_sections(lip, g, e, r, li)
        e.st = []
        e.call(0x432A40, args=[ge.M, g.link(li), speed, a4, REC, offset], limit=3000000)
        ret = e.regs["eax"] & 0xFF
        ge.reopen(e, shut)
        ins = [("ncl", len(shut))] + [("cl%d" % k, x) for k, x in enumerate(shut)] + [("link", li)] + keys("fp", pos) + [("fspeed", speed), ("fa4", a4), ("fts", ts), ("fte", te)]
        ins += keys("fc", c) + [("fr%d%d" % (a, b), rot[a][b]) for a in range(3) for b in range(3)] + keys("fe", ext) + [("fdist", dist), ("foff", offset)] + ins_head
        rows.append(line("chk", name, ins, [("ret", ret)]))
    return rows


def build_all():
    r = random.Random(1234)
    rows = []
    for name, lip in ge.lips().items():
        rows += rows_for(name, lip, r, 120)
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build_all()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
