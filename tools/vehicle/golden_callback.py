"""Golden vectors for the chassis collision callback `0x8c7570` (event recording), types 2, 4, 5, 6, 9, 10 of the 32x32 type table.

    golden_callback.py write|check   -> specs/data/vehicle-golden-callback.tsv

The world-side lookups are replaced by scripted values: the event allocator `0x8d0330` (a fixed record), the material lookup `0x8c6550`
and the game-object registry calls `0x7a4970` / `0x7a4840`. Everything else runs on the executable bytes.
"""
import math
import os
import random
import sys
from collections import Counter

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from emu import f32  # noqa: E402
from golden import render, rnd_f  # noqa: E402
from vmem import CFG, VEH, Env  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
CB, EV, CON, RES, PROPS = 0x40000000, 0x41000000, 0x42000000, 0x43000000, 0x43100000
SELF, OTHER, UO, SHAPE, OLD = 0x44000000, 0x45000000, 0x46000000, 0x47000000, 0x48000000
TOKEN = 0x1234
TABLE = 0xD830C0
TW_BYTE, TW_F = 0xD48884, 0xD48874
HANDLED = [1, 2, 3, 4, 5, 6, 9, 10, 7, 8]
PEERVEH, PEERVEH2, PCB, NODE_A, NODE_B = 0x49000000, 0x49100000, 0x4A000000, 0x4C000000, 0x4C000100


def unit(r, n=3):
    v = [rnd_f(r, -1, 1) for _ in range(n)]
    s = math.sqrt(sum(x * x for x in v)) or 1.0
    return [f32(x / s) for x in v]


def rotation(r):
    yaw, pit, rol = rnd_f(r, -3, 3), rnd_f(r, -0.5, 0.5), rnd_f(r, -0.5, 0.5)
    cy, sy, cp, sp, cr, sr = math.cos(yaw), math.sin(yaw), math.cos(pit), math.sin(pit), math.cos(rol), math.sin(rol)
    return [[f32(x) for x in row] for row in ([cy * cr + sy * sp * sr, cp * sr, -sy * cr + cy * sp * sr], [-cy * sr + sy * sp * cr, cp * cr, sy * sr + cy * sp * cr], [sy * cp, -sp, cy * cp])]


def case(r):
    e = Env()
    inp, out = [], []
    e.hook(0x8D0330, lambda e_: e_.regs.__setitem__("eax", EV), pops=0)
    mat = r.choice([1, 5, 9, 14, 25])
    e.hook(0x8C6550, lambda e_, m=mat: e_.regs.__setitem__("eax", m), pops=8)
    kind4 = r.randrange(1, 1 << 20)
    e.hook(0x7A4970, lambda e_: None, pops=4)
    e.hook(0x7A4840, lambda e_, k=kind4: e_.w32(e_.arg(0) + 4, k), pops=12)
    calls = []
    nodes = {}
    e.hook(0xA4D8E0, lambda e_: e_.regs.__setitem__("eax", nodes.get(e_.r32(e_.arg(0)), NODE_B)), pops=4)
    dbg_ok, dbg_val = r.random() < 0.7, r.randrange(1 << 20)

    def dbg(e_):
        ud, loc = e_.arg(0), e_.arg(1)
        e_.wb(loc, bytes([int(dbg_ok)]))
        e_.w32(loc + 0x60, dbg_val)
    e.hook(0x7AD960, dbg, pops=8)
    e.hook(0x8D2600, lambda e_: calls.append((e_.arg(0), e_.vec4(e_.arg(1)), e_.vec4(e_.arg(2)))), pops=12)
    # callback object and vehicle
    enabled = int(r.random() < 0.95)
    e.w32(CB + 8, TOKEN)
    e.w32(CB + 0xC, VEH)
    e.wb(CB + 0x10, bytes([enabled]))
    e.w32(VEH, CFG)
    e.w32(VEH + 0x10, OLD)
    thr = [r.choice([0.7, 0.7, rnd_f(r, 0, 1)]), r.choice([0.7, 0.7, rnd_f(r, 0, 1)])]
    e.wf(CFG + 0x11BC, thr[0])
    e.wf(CFG + 0x11C0, thr[1])
    rows = rotation(r)
    for k in range(3):
        e.setf(VEH, 0x1824 + 0x10 * k, rows[k])
    state = 0x1D if r.random() < 0.75 else r.choice([1, 8, 0x1A])
    ground = r.choice([0, 1, 3, 3, 5, 2])
    w1854 = r.choice([0, 1, 2, 4, 4, 4])
    slot = r.randrange(8)
    e.w32(VEH + 0x67C, state)
    e.w32(VEH + 0x186C, ground)
    e.w32(VEH + 0x1854, w1854)
    e.w32(VEH + 0x1754, slot)
    ctr = [r.randrange(0, 5) for _ in range(4)]
    for k, a in enumerate((0x1C, 0x20, 0x24, 0x28)):
        e.w32(VEH + a, ctr[k])
    tm = [rnd_f(r, 0, 5) for _ in range(5)]
    for a, v in zip((0x84, 0x88, 0x8C, 0x90, 0x1934), tm):
        e.wf(VEH + a, v)
    # contact
    ty = r.choice(HANDLED + [2, 2, 5, 5, 10, 9])
    la, lb = r.randrange(32), r.randrange(32)
    if r.random() < 0.4:
        la = 9
    if r.random() < 0.4:
        lb = 9
    e.w32(TABLE + 4 * ((la << 5) + lb), ty)
    # the n.up window of the type-2 flatten: build the normal from the ground frame
    if r.random() < 0.8:
        a, b, c = rnd_f(r, -0.3, 0.8), rnd_f(r, -1, 1), rnd_f(r, -1, 1)
        n = [f32(a * rows[1][i] + b * rows[0][i] + c * rows[2][i]) for i in range(3)]
        s = math.sqrt(sum(x * x for x in n)) or 1.0
        n = [f32(x / s) for x in n]
    else:
        n = unit(r)
    fdir = n + [rnd_f(r, -1, 1)]
    fp0 = [rnd_f(r, -20, 20) for _ in range(3)] + [rnd_f(r, -1, 1)]
    fp1 = [rnd_f(r, -20, 20) for _ in range(3)] + [rnd_f(r, -1, 1)]
    fvel = [rnd_f(r, -20, 20) for _ in range(3)] + [rnd_f(r, -1, 1)]
    f80 = rnd_f(r, 0, 90)
    id_a, id_b = r.randrange(1 << 32) & (0xFFFFFFFF if r.random() < 0.5 else 0x7FFFFFFF), r.randrange(1 << 32)
    gate, a8 = r.randrange(2), r.randrange(1 << 31)
    e.setf(CON, 0, fdir)
    e.setf(CON, 0x50, fp0)
    e.setf(CON, 0x60, fp1)
    e.setf(CON, 0x70, fvel)
    e.wf(CON + 0x80, f80)
    e.w32(CON + 0x90, id_a)
    e.w32(CON + 0x94, id_b)
    e.w32(CON + 0x98, la)
    e.w32(CON + 0x9C, lb)
    e.wb(CON + 0xA4, bytes([gate]))
    e.w32(CON + 0xA8, a8)
    side = r.choice([0, 0, 0, 1, 1, 2]) if ty not in (7, 8) else r.choice([0, 1])
    if side == 0:
        e.w32(CON + 0x20, SELF)
        e.w32(CON + 0x24, OTHER)
    elif side == 1:
        e.w32(CON + 0x20, OTHER)
        e.w32(CON + 0x24, SELF)
    else:
        e.w32(CON + 0x20, OTHER)
        e.w32(CON + 0x24, OTHER + 0x10000)
        e.w32(OTHER + 0x10000 + 0xC0, 77)
    e.w32(SELF + 0xC0, TOKEN)
    e.w32(OTHER + 0xC0, 99)
    frame = [rnd_f(r, -2, 2) for _ in range(16)]
    fr = rotation(r)
    for k in range(3):
        for j in range(3):
            frame[4 * k + j] = fr[k][j]
    for k in range(16):
        e.wf(SELF + 0xE0 + 4 * k, frame[k])
    f134 = rnd_f(r, -1, 1)
    e.wf(SELF + 0x134, f134)
    e.w32(SELF + 0xC, 0)
    # other body: user object and shape
    ukind = r.choice([0, 4, 0x11, 0x12, 0x12, 1, 5, 0xF, 0x10])
    has_user = int(r.random() < 0.8)
    ub1, ue, uw4, uw10, uw14 = r.randrange(2), r.randrange(2), r.randrange(1 << 16), r.randrange(1 << 16), r.randrange(1 << 16)
    if ty == 9 and r.random() < 0.7:
        ukind, has_user, ue = 0x12, 1, int(r.random() < 0.8)
    if ty == 4 and r.random() < 0.5:
        ukind, has_user = 0x11, 1
    if ty == 5 and r.random() < 0.4:
        ukind, has_user = 4, 1
    if ty == 3 and r.random() < 0.7:
        ukind, has_user = r.choice([1, 0xF, 0x10]), 1
    if ty == 1 and r.random() < 0.85:
        has_user = 1
    # peers (type 1)
    def peer_veh(addr):
        w, st = r.choice([4, 4, 4, 2]), r.choice([0x1D, 0x1D, 8])
        e.w32(addr + 0x1854, w)
        e.w32(addr + 0x67C, st)
        return w, st
    pv = peer_veh(PEERVEH)
    pv2 = peer_veh(PEERVEH2)
    has_peer = int(r.random() < 0.85)
    mapmode = r.choice([1, 1, 1, 2, 0])  # 1 consistent, 2 consistent but another vehicle, 0 neither callback is ours
    e.w32(PCB + 0xC, PEERVEH2 if mapmode == 2 else PEERVEH)
    nodes[TOKEN] = NODE_A
    nodes[99] = NODE_B
    e.w32(NODE_A + 4, CB if mapmode else PCB)
    e.w32(NODE_B + 4, PCB)
    selfvel = [rnd_f(r, -30, 30) for _ in range(4)]
    e.setf(SELF, 0x1A0, selfvel)
    if has_user:
        e.w32(OTHER + 0xC, UO)
        e.wb(UO, bytes([ukind]))
        e.wb(UO + 1, bytes([ub1]))
        e.wb(UO + 0xE, bytes([ue]))
        e.w32(UO + 4, (PEERVEH if has_peer else 0) if ty == 1 else uw4)
        e.w32(UO + 0x10, uw10)
        e.w32(UO + 0x14, uw14)
    else:
        e.w32(OTHER + 0xC, 0)
    shape = r.randrange(2)
    e.w32(OTHER + 0x10, SHAPE)
    e.w32(SHAPE + 0x34, shape)
    # result record and the contact properties
    e.w32(RES + 0xC, PROPS)
    props = [rnd_f(r, -2, 2) for _ in range(8)]
    pd = unit(r)
    props[4:7] = pd
    if r.random() < 0.6:
        props[5] = rnd_f(r, -0.3, 0.3)
    for k, v in enumerate(props):
        e.wf(PROPS + 4 * k, v)
    twb = r.randrange(2)
    twf = r.choice([0.0, -1.0, 0.5])
    e.wb(TW_BYTE, bytes([twb]))
    e.wf(TW_F, twf)
    inp += [("ien", enabled), ("icb", 0), ("iside", side), ("itype", ty), ("fdir", fdir), ("fp0", fp0), ("fp1", fp1), ("fvel", fvel), ("ff80", f80),
            ("iida", id_a), ("iidb", id_b), ("ila", la), ("ilb", lb), ("igate", gate), ("ia8", a8), ("fself", frame), ("ff134", f134),
            ("ihasuser", has_user), ("iukind", ukind), ("iub1", ub1), ("iue", ue), ("iuw4", uw4), ("iuw10", uw10), ("iuw14", uw14), ("ik4", kind4),
            ("ishape", shape), ("imat", mat), ("fgr", rows[0] + rows[1] + rows[2]), ("istate", state), ("ign", ground), ("iw1854", w1854), ("islot", slot),
            ("ictr", ctr), ("ftm", tm), ("fthr", thr), ("fprops", props), ("itwb", twb), ("ftwf", twf),
            ("ipeer", has_peer), ("ipv", list(pv)), ("ipv2", list(pv2)), ("imap", mapmode), ("idbok", int(dbg_ok)), ("idbv", dbg_val), ("fsvel", selfvel)]
    e.run_fn(0x8C7570, ecx=CB, args=[CON, RES])
    out += [("oev", [e.r32(EV + 4 * k) for k in range(0x90 // 4)]), ("ohead", e.r32(VEH + 0x10)), ("oprev", e.r32(EV + 0x90)),
            ("octr", [e.r32(VEH + a) for a in (0x1C, 0x20, 0x24, 0x28)]), ("otm", [e.r32(VEH + a) for a in (0x84, 0x88, 0x8C, 0x90, 0x1934)]),
            ("oprops", [e.r32(PROPS + 4 * k) for k in range(8)]), ("ouser", [e.rb(UO + 1, 1)[0], e.r32(UO + 4)] if has_user else [0, 0]),
            ("opeer", [e.rb(PEERVEH + 0x1868, 1)[0], e.rb(PEERVEH2 + 0x1868, 1)[0], e.rb(VEH + 0x1868, 1)[0]]),
            ("oud", [e.r32(UO + 0x20 + 4 * k) for k in range(5)] if has_user else [0] * 5),
            ("ocall", [len(calls)] + ([calls[0][0]] + [x for v in calls[0][1:] for x in v] if calls else [0] * 9))]
    return inp, out


def callback(seed=91, n=900):
    r = random.Random(seed)
    return [case(r) for _ in range(n)]


def histogram(rows):
    h = Counter()
    for i, o in rows:
        d = dict(i)
        ev = dict(o)["oev"]
        h[(d["itype"], d["iside"], d["ien"], int(ev[1] != 0))] += 1
    return h


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    rows = callback()
    path = os.path.join(ROOT, "specs/data/vehicle-golden-callback.tsv")
    text = render(rows)
    if mode == "write":
        open(path, "w").write(text)
        print("wrote", path, len(rows))
    elif mode == "hist":
        for k, v in sorted(histogram(rows).items()):
            print(k, v)
    else:
        sys.exit(0 if open(path).read() == text else 1)
