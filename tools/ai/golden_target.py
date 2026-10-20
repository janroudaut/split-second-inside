"""Golden vectors for the path from the follower's destination speed to the pedals, run on the bytes of the executable with tools/vehicle/emu.py (never the game).

    golden_target.py write   -> specs/data/ai-golden-target.tsv
    golden_target.py check   -> exit 1 when the file differs from what the interpreter produces now

`chain` rows: `0x5204c0` (destination speed = entry 4 of the predicted path x IdealSpeedMultiplierVsSkill) then the whole control step `0x524ac0`
on the record it fills, so nothing between the two scales the speed. `select` rows: the action arbitration `0xabdd50` over actions whose slot 6
(priority) is the real function of their class: FollowClose `0x52be00`, HoldFormation `0x52a3b0`, Drift `0x51f2c0` (disabled or blocked cases).
Row format as tools/ai/golden_control.py.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import emu as _emu  # noqa: E402
from emu import Emu, f32  # noqa: E402
from golden_control import line, q  # noqa: E402

_emu.ROUND_TRANSCENDENTALS = False
OUT = os.path.join(ROOT, "specs/data/ai-golden-target.tsv")
FOL, INP, TGT, CTL, IW, IC, OW, OC = 0x20000000, 0x21000000, 0x22000000, 0x23000000, 0x24000000, 0x24000100, 0x25000000, 0x25000100
MGR, CTX, ARR, VT, ACT = 0x26000000, 0x27000000, 0x28000000, 0x29000000, 0x2A000000
FOLLOW_PRIO, HOLD_PRIO, DRIFT_PRIO = 0x52BE00, 0x52A3B0, 0x51F2C0
DRIFT_FLAG, HOLD_FLAG = 0xD72640, 0xD728A0


def new():
    e = Emu()
    e.hook(0x757E40, lambda m: m.fpush(math.acos(min(1.0, max(-1.0, m.fpop())))), pops=0)

    def memcpy(m):
        sp = m.regs["esp"]
        d, s_, n = m.r32(sp), m.r32(sp + 4), m.r32(sp + 8)
        m.wb(d, m.rb(s_, n))
        m.regs["eax"] = d
    e.hook(0x7577C0, memcpy, pops=0)
    return e


def chain(r, n):
    rows = []
    for _ in range(n):
        e = new()
        e.call(0x51F4E0, ecx=0xD726A0, limit=200000)
        e.fstack = []
        e.st = []
        skill = f32(r.choice([0.0, 0.3, 0.55, 0.8, 1.0, r.random()]))
        pspeed = f32(r.choice([60.0, 100.0, r.uniform(60, 100), r.uniform(0, 150)]))
        e.wb(FOL, bytes(0x100))
        e.wf(FOL + 0x40 + 40 * 4, pspeed)
        e.wf(INP + 0x1618, skill)
        e.call(0x5204C0, ecx=FOL, args=[0, 0, INP])
        dest = e.st0
        e.st = []
        pos = [q(r, -500, 500), q(r, -500, 500)]
        head = [q(r, -1, 1), q(r, -1, 1)]
        tgt = [f32(pos[0] + q(r, -60, 60)), f32(pos[1] + q(r, -60, 60))]
        speed = q(r, 0, 150) if r.random() < 0.95 else q(r, 0, 0.02)
        fwd, limit = q(r, -2, 2), r.choice([100.0, 100.0, q(r, 20, 160)])
        limit = f32(limit)
        yaw, dt = q(r, -3, 3), q(r, 0.005, 0.05)
        human, c169c = int(r.random() < 0.15), int(r.random() < 0.3)
        over = r.random() < 0.08
        ot, ob = q(r, 0, 1), q(r, 0, 1)
        prev = q(r, -1, 1)
        hist = [q(r, -1, 1) if r.random() < 0.7 else 0.0 for _ in range(10)]
        for off, v in ((4, dt), (0x8, pos[0]), (0x10, pos[1]), (0x38, head[0]), (0x40, head[1]), (0x1634, yaw), (0x15F8, speed), (0x1648, fwd), (0x160C, limit)):
            e.wf(INP + off, v)
        e.wb(INP + 0x169E, bytes([human]))
        e.wb(INP + 0x169C, bytes([c169c]))
        e.wf(TGT + 4, tgt[0])
        e.wf(TGT + 0xC, tgt[1])
        e.wf(TGT + 0x14, dest)
        e.wf(TGT + 0xBC, ot)
        e.wf(TGT + 0xC0, ob)
        e.wb(TGT + 0xBA, bytes([int(over)]))
        e.w32(IW + 0xC, IC)
        e.w32(IC, INP)
        e.w32(OW + 0xC, OC)
        e.w32(OC, TGT)
        e.wf(OW + 0x1C, prev)
        e.wb(CTL + 0x98, bytes([1]))
        e.w32(CTL + 0x10, 10)
        for k, v in enumerate(hist):
            e.wf(CTL + 0x20 + 4 * k, v)
        e.wf(CTL, 10.0)
        e.w32(CTL + 0x50, 10)
        e.call(0x524AC0, ecx=CTL, args=[IW, OW], limit=400000)
        ins = [("fskill", skill), ("fpspeed", pspeed), ("fdt", dt), ("fposx", pos[0]), ("fposz", pos[1]), ("fhx", head[0]), ("fhz", head[1]), ("fyaw", yaw), ("fspeed", speed), ("ffwd", fwd), ("flimit", limit), ("ihuman", human), ("ic169c", c169c), ("ftx", tgt[0]), ("ftz", tgt[1]), ("iover", int(over)), ("fot", ot), ("fob", ob), ("fprev", prev)]
        ins += [("fh%d" % k, v) for k, v in enumerate(hist)]
        rows.append(line(ins, [("fdest", dest), ("fbrake", e.rf(OW + 0x10)), ("fthrottle", e.rf(OW + 0x18)), ("fsteer", e.rf(OW + 0x1C)), ("ocd", e.rb(OW + 0xCD, 1)[0])]))
    return "chain", rows


def select(r, n):
    rows = []
    kinds = {"follow": FOLLOW_PRIO, "hold": HOLD_PRIO, "drift": DRIFT_PRIO}
    for _ in range(n):
        e = new()
        names = [r.choice(list(kinds)) for _ in range(r.randrange(1, 6))]
        hold_dbg, hold_flag = int(r.random() < 0.3), int(r.random() < 0.3)
        drift_on = int(r.random() < 0.4)
        blocked = 1 if drift_on else int(r.random() < 0.5)  # drift enabled and not blocked needs the drift-line code, not replayed
        e.wb(HOLD_FLAG, bytes([hold_dbg]))
        e.wb(DRIFT_FLAG, bytes([drift_on]))
        e.wb(INP + 0x1684, bytes([hold_flag]))
        e.wb(INP + 0x16A2, bytes([blocked]))
        e.w32(CTX, 0xBC37D4)
        e.w32(CTX + 0x1C, INP)
        e.w32(MGR, CTX)
        e.w32(MGR + 0xC, len(names))
        e.w32(MGR + 0x10, ARR)
        for k, nm in enumerate(names):
            e.w32(VT + 0x100 * k + 0x18, kinds[nm])
            e.w32(ACT + 0x100 * k, VT + 0x100 * k)
            e.w32(ARR + 4 * k, ACT + 0x100 * k)
        e.call(0xABDD50, ecx=MGR, limit=100000)
        got = e.eax
        pick = -1 if got == 0 else (got - ACT) // 0x100
        ins = [("icount", len(names)), ("idbg", hold_dbg), ("ihold", hold_flag), ("idrift", drift_on), ("iblocked", blocked)] + [("ik%d" % k, list(kinds).index(nm)) for k, nm in enumerate(names)]
        rows.append(line(ins, [("ipick", pick & 0xFFFFFFFF)]))
    return "select", rows


def build():
    r = random.Random(28)
    rows = []
    for fn, n in ((chain, 120), (select, 120)):
        name, rs = fn(r, n)
        rows += ["%s %s" % (name, x) for x in rs]
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
