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


REC, R24, R2C, STATE, OWNER, PBODY, PCFG = 0x4D000000, 0x4D100000, 0x4D200000, 0x4E000000, 0x4F000000, 0x4F100000, 0x4F200000
DEBUG_FLAG = 0xD97B5C


def response_case(r):
    """`0x8c6e10(contact, result)`: friction, restitution byte and mass-scale calls for a type of the layer table."""
    e = Env()
    inp, out = [], []
    ph, mc = [], []
    e.hook(0x665A10, lambda e_: ph.append((e_.regs["ecx"], e_.rf(e_.arg(0)))), pops=4)
    e.hook(0xB0A950, lambda e_: mc.append(("a950", e_.arg(0), e_.arg(1), e_.arg(2), e_.arg(3), e_.argf(4), e_.argf(5))), pops=0)
    e.hook(0xB0AA80, lambda e_: mc.append(("aa80", e_.arg(0), e_.arg(1), e_.arg(2), e_.arg(3), e_.argf(4), e_.argf(5))), pops=0)
    nodes = {TOKEN: NODE_A, 99: NODE_B}
    e.hook(0xA4D8E0, lambda e_: e_.regs.__setitem__("eax", nodes.get(e_.r32(e_.arg(0)), NODE_B)), pops=4)
    e.w32(CB + 8, TOKEN)
    e.w32(CB + 0xC, VEH)
    e.w32(VEH, CFG)
    ty = r.choice([1, 1, 1, 2, 2, 3, 4, 5, 5, 6, 7, 0])
    la, lb = r.randrange(32), r.randrange(32)
    e.w32(TABLE + 4 * ((la << 5) + lb), ty)
    fdir = unit(r) + [0.0]
    e.setf(CON, 0, fdir)
    e.w32(CON + 0x98, la)
    e.w32(CON + 0x9C, lb)
    e.wb(CON + 0xA4, bytes([1]))
    side = r.choice([0, 0, 1, 1, 2])
    a, b = (SELF, OTHER) if side == 0 else (OTHER, SELF) if side == 1 else (OTHER, OTHER + 0x10000)
    e.w32(CON + 0x20, a)
    e.w32(CON + 0x24, b)
    e.w32(SELF + 0xC0, TOKEN)
    e.w32(OTHER + 0xC0, 99)
    e.w32(OTHER + 0x10000 + 0xC0, 77)
    e.w32(RES + 0x18, REC)
    e.w32(RES + 0x24, 0x31)
    e.w32(RES + 0x2C, R2C)
    e.w32(R2C + 4, 0x77)
    e.wb(REC + 8 + 5, bytes([0xAA]))
    e.wb(DEBUG_FLAG, bytes([int(r.random() < 0.3)]))
    # vehicle
    state = 0x1D if r.random() < 0.6 else r.choice([1, 3, 8, 0x1A])
    gs = r.choice([0, 1, 2, 3, 4, 5, 5])
    cat = r.choice([0, 1, 2, 0, 1])
    f1758, f1759, b1868 = [int(r.random() < 0.4) for _ in range(3)]
    e.w32(VEH + 0x67C, state)
    e.w32(VEH + 0x186C, gs)
    e.w32(VEH + 4, cat)
    e.wb(VEH + 0x1758, bytes([f1758]))
    e.wb(VEH + 0x1759, bytes([f1759]))
    e.wb(VEH + 0x1868, bytes([b1868]))
    grip = rnd_f(r, 0, 1)
    e.wf(VEH + 0x6C8, grip)
    e.w32(VEH + 0x670, OWNER)  # the state object is embedded: its first dword is the crash-state owner
    crest = rnd_f(r, 0, 1)
    e.wf(OWNER + 0x630 + 0xB4 * state, crest)
    up = unit(r)
    e.setf(VEH, 0x178C, [up[0]])
    e.setf(VEH, 0x1790, [up[1]])
    e.setf(VEH, 0x1794, [up[2]])
    cfgf = [rnd_f(r, 0, 1) if r.random() < 0.7 else 0.0 for _ in range(10)]
    for k, v in enumerate(cfgf):
        e.wf(CFG + 0x1158 + 4 * k, v)
    scales = [rnd_f(r, 0.05, 12) for _ in range(9)]
    for k, v in enumerate(scales):
        e.wf(CFG + 0x1180 + 4 * k, v)
    invm = rnd_f(r, 0.0003, 0.003)
    e.wf(BODY_ + 0x19C, invm)
    # the other body's user object and the peer vehicle
    pcat = r.choice([0, 1, 2, 0, 1])
    pf1758, pf1759 = int(r.random() < 0.4), int(r.random() < 0.4)
    pgs = r.choice([0, 1, 2, 5, 5, 3])
    pinvm = rnd_f(r, 0.0003, 0.003)
    e.w32(PEERVEH, PCFG)
    e.w32(PEERVEH + 4, pcat)
    e.wb(PEERVEH + 0x1758, bytes([pf1758]))
    e.wb(PEERVEH + 0x1759, bytes([pf1759]))
    e.w32(PEERVEH + 0x186C, pgs)
    e.w32(PEERVEH + 0x584, PBODY)
    e.wf(PBODY + 0x19C, pinvm)
    pscales = [rnd_f(r, 0.05, 12) for _ in range(9)]
    for k, v in enumerate(pscales):
        e.wf(PCFG + 0x1180 + 4 * k, v)
    has_ud = int(r.random() < 0.85)
    ud_peer = int(r.random() < 0.85)
    if has_ud:
        e.w32(OTHER + 0xC, UO)
        e.w32(UO + 4, PEERVEH if ud_peer else 0)
    mapmode = r.choice([1, 1, 1, 0, 2])
    e.w32(PCB + 0xC, 0 if mapmode == 2 else PEERVEH)
    e.w32(NODE_A + 4, CB if mapmode else PCB)
    e.w32(NODE_B + 4, PCB)
    inp += [("itype", ty), ("iside", side), ("fdir", fdir), ("istate", state), ("ign", gs), ("icat", cat), ("iflags", [f1758, f1759, b1868]), ("fgrip", grip), ("fcrest", crest),
            ("fup", up), ("fcfg", cfgf), ("fscales", scales), ("finvm", invm), ("ipcat", pcat), ("ipflags", [pf1758, pf1759]), ("ipgs", pgs), ("fpinvm", pinvm), ("fpscales", pscales),
            ("ihasud", has_ud), ("iudpeer", ud_peer), ("imap", mapmode), ("idebug", e.rb(DEBUG_FLAG, 1)[0])]
    e.run_fn(0x8C6E10, ecx=CB, args=[CON, RES])
    out += [("orb", e.rb(REC + 8 + 5, 1)[0]), ("onf", len(ph)), ("ofr", ph[0][1] if ph else 0.0), ("ofr_this", ph[0][0] - REC if ph else 0),
            ("onm", len(mc)), ("omc", [x for c in mc[:3] for x in (1 if c[0] == "a950" else 2, c[5], c[6], c[1], c[2], c[3], c[4])] + [0] * (7 * (3 - len(mc[:3])))),
            ("ogate", e.rb(CON + 0xA4, 1)[0])]
    return inp, out


BODY_ = 0x21000000


def response(seed=93, n=1500):
    r = random.Random(seed)
    return [response_case(r) for _ in range(n)]


TW_ADDR = {"dir_y": 0xD4886C, "t14": 0xD48914, "f80": 0xBA0F50, "ymin": 0xBA1058, "side": 0xD488F4, "spd": 0xBC17A8, "ylo": 0xD488D4, "yhi": 0xD488DC,
           "p0": (0xD97B38, 0xD48894, 0xD4889C), "p1": (0xD488A4, 0xD488AC, 0xD488B4), "p2": (0xD488BC, 0xD488C4, 0xD488CC), "dbg": 0xD97B74, "mode": 0xD36EE8, "kick": 0xD486A4}
GOBJ = 0x2D000000


def filter_case(r):
    """`0x8c67f0(contact, &reject, &second)`: accepts or rejects a new contact point."""
    e = Env()
    inp, out = [], []
    mat = r.choice([1, 5, 9, 14, 20, 23, 24, 25])
    e.hook(0x8C6550, lambda e_, m=mat: e_.regs.__setitem__("eax", m), pops=8)
    e.hook(0x575140, lambda e_: None, pops=4)
    e.hook(0x8DA980, lambda e_: None, pops=8)
    e.w32(CB + 8, TOKEN)
    e.w32(CB + 0xC, VEH)
    e.w32(CB + 0x14, 0x5000 if r.random() < 0.3 else 0)
    e.w32(VEH, CFG)
    ty = r.choice([1, 1, 2, 2, 2, 2, 3, 4, 5, 6, 8, 8, 9, 10, 0])
    la, lb = r.randrange(32), r.randrange(32)
    e.w32(TABLE + 4 * ((la << 5) + lb), ty)
    dirv = unit(r) + [0.0]
    if r.random() < 0.5:
        dirv[1] = r.choice([rnd_f(r, -1, 1), rnd_f(r, 0.0, 0.05), rnd_f(r, 0.9, 1.0), -0.99, 0.8])
        n = math.sqrt(sum(x * x for x in dirv[:3])) or 1.0
        dirv[:3] = [f32(x / n) for x in dirv[:3]]
    f80 = rnd_f(r, 0, 1)
    pos = [rnd_f(r, -3, 3), rnd_f(r, 0, 2), rnd_f(r, -4, 4)]
    e.setf(CON, 0, dirv)
    e.wf(CON + 0x80, f80)
    e.setf(CON, 0x70, pos + [0.0])
    e.w32(CON + 0x98, la)
    e.w32(CON + 0x9C, lb)
    e.w32(CON + 0x90, r.randrange(1 << 31))
    e.w32(CON + 0x94, r.randrange(1 << 31))
    e.wb(CON + 0xA4, bytes([1]))
    side = r.choice([0, 0, 1, 1])
    a, b = (SELF, OTHER) if side == 0 else (OTHER, SELF)
    e.w32(CON + 0x20, a)
    e.w32(CON + 0x24, b)
    e.w32(SELF + 0xC0, TOKEN)
    e.w32(OTHER + 0xC0, 99)
    e.wf(OTHER + 0x19C, rnd_f(r, 0.0001, 0.003))
    fr = rotation(r)
    frame = [rnd_f(r, -2, 2) for _ in range(16)]
    for k in range(3):
        for j in range(3):
            frame[4 * k + j] = fr[k][j]
    for k in range(16):
        e.wf(SELF + 0xE0 + 4 * k, frame[k])
    for k in range(3):
        frame[4 * k + 3] = 0.0
    e.w32(OTHER + 0x10000 + 0xC0, 77)
    # the mounted vehicle
    state = 0x1D if r.random() < 0.5 else r.choice([1, 8, 0x1A])
    gs = r.choice([0, 1, 2, 3, 4, 5, 3, 3])
    e.w32(VEH + 0x67C, state)
    e.w32(VEH + 0x186C, gs)
    b1867 = int(r.random() < 0.3)
    e.wb(VEH + 0x1867, bytes([b1867]))
    t189c = r.choice([0.0, 0.0, rnd_f(r, 0, 1)])
    e.wf(VEH + 0x189C, t189c)
    push = int(r.random() < 0.5)
    e.wb(VEH + 8, bytes([push]))
    speed = rnd_f(r, 0, 60)
    e.wf(VEH + 0x17FC, speed)
    gobj = int(r.random() < 0.5)
    slot = r.randrange(4)
    tb = int(r.random() < 0.4)
    e.w32(VEH + 0x188C, GOBJ if gobj else 0)
    e.w32(VEH + 0x1754, slot)
    if gobj:
        e.wb(GOBJ + slot * 0x1A00 + 0x12430, bytes([tb]))
    mode = r.choice([3, 3, 0, 1])
    e.w32(TW_ADDR["mode"], mode)
    # tweaks: the data-section values, sometimes replaced
    tw = {"dir_y": 0.7071, "t14": 1, "f80": 0.3, "ymin": 0.75, "side": 1, "spd": 5.0, "ylo": 0.03, "yhi": 0.97,
          "p0": [0.0, 0.36, 2.35], "p1": [1.59, 0.36, 0.23], "p2": [-1.59, 0.36, 0.23], "dbg": 0}
    from disasm import f32 as dataf32, load_cached as load
    data = load()
    for k in ("dir_y", "f80", "ymin", "spd", "ylo", "yhi"):
        tw[k] = dataf32(data, TW_ADDR[k])
    for k in ("p0", "p1", "p2"):
        tw[k] = [0.0 if a == 0xD97B38 else dataf32(data, a) for a in TW_ADDR[k]]
    if r.random() < 0.5:
        tw["dir_y"] = rnd_f(r, 0.2, 0.95)
        tw["f80"] = rnd_f(r, 0, 0.8)
        tw["ymin"] = rnd_f(r, 0.3, 0.95)
        tw["spd"] = rnd_f(r, 0, 20)
        tw["ylo"] = rnd_f(r, 0, 0.3)
        tw["yhi"] = rnd_f(r, 0.5, 1.0)
        tw["t14"] = r.randrange(2)
        tw["side"] = int(r.random() < 0.8)
        tw["dbg"] = int(r.random() < 0.1)
        for k in ("p0", "p1", "p2"):
            tw[k] = [rnd_f(r, -3, 3) for _ in range(3)] if r.random() < 0.7 else tw[k]
    e.wf(TW_ADDR["dir_y"], tw["dir_y"])
    e.wb(TW_ADDR["t14"], bytes([tw["t14"]]))
    e.wf(TW_ADDR["f80"], tw["f80"])
    e.wf(TW_ADDR["ymin"], tw["ymin"])
    e.wb(TW_ADDR["side"], bytes([tw["side"]]))
    e.wf(TW_ADDR["spd"], tw["spd"])
    e.wf(TW_ADDR["ylo"], tw["ylo"])
    e.wf(TW_ADDR["yhi"], tw["yhi"])
    e.wb(TW_ADDR["dbg"], bytes([tw["dbg"]]))
    for k in ("p0", "p1", "p2"):
        for a, v in zip(TW_ADDR[k], tw[k]):
            e.wf(a, v)
    A2, A3 = 0x4D300000, 0x4D300010
    e.wb(A2, bytes([0xAA]))
    e.wb(A3, bytes([0xAA]))
    e.wf(TW_ADDR["kick"], 0.25)
    inp += [("itype", ty), ("iside", side), ("fdir", dirv), ("ff80", f80), ("fpos", pos), ("fself", frame), ("istate", state), ("ign", gs), ("ib1867", b1867),
            ("ft189c", t189c), ("ipush", push), ("fspeed", speed), ("igobj", gobj), ("islot", slot), ("itb", tb), ("imode", mode), ("imat", mat),
            ("ftw", [tw["dir_y"], tw["f80"], tw["ymin"], tw["spd"], tw["ylo"], tw["yhi"]]), ("itw", [tw["t14"], tw["side"], tw["dbg"]]),
            ("fp0", tw["p0"]), ("fp1", tw["p1"]), ("fp2", tw["p2"])]
    e.run_fn(0x8C67F0, ecx=CB, args=[CON, A2, A3])
    out += [("oa2", e.rb(A2, 1)[0]), ("oa3", e.rb(A3, 1)[0]), ("ogate", e.rb(CON + 0xA4, 1)[0]), ("o189c", e.rf(VEH + 0x189C))]
    return inp, out


def filter_(seed=95, n=2500):
    r = random.Random(seed)
    return [filter_case(r) for _ in range(n)]


def histogram(rows):
    h = Counter()
    for i, o in rows:
        d = dict(i)
        ev = dict(o)["oev"]
        h[(d["itype"], d["iside"], d["ien"], int(ev[1] != 0))] += 1
    return h


FILES = {"callback": callback, "callbackresp": response, "callbackfilter": filter_}

if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    for name, gen in FILES.items():
        if sys.argv[2:] and name not in sys.argv[2:]:
            continue
        rows = gen()
        path = os.path.join(ROOT, "specs/data/vehicle-golden-%s.tsv" % name)
        if mode == "hist":
            if name == "callback":
                for k, v in sorted(histogram(rows).items()):
                    print(name, k, v)
            continue
        text = render(rows)
        if mode == "write":
            open(path, "w").write(text)
            print("wrote", path, len(rows))
        elif open(path).read() != text:
            print("DIFFERS", name)
            bad = 1
    sys.exit(bad)
