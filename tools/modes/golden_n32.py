"""Golden vectors for the Survival game-logic components (docs/51 section 7), produced by running the ORIGINAL bytes in tools/vehicle/emu.py.

    golden_n32.py write   -> specs/data/modes-golden-<name>.tsv
    golden_n32.py check   -> exit 1 when a file differs from what the interpreter produces now

Line format as tools/vehicle/golden.py: `in k=v ... => k=v ...`, hex bit patterns. Nothing here runs the game.
"""
import math
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT_DIR = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT_DIR, "tools/vehicle"))
from emu import Emu, bits, f32, unbits  # noqa: E402
from golden import hx, line, rnd_f  # noqa: E402

OUT = os.path.join(ROOT_DIR, "specs/data")

THIS, OUTP, ROOTP, STATE, RS, RECS, LC, LO, VC, VO = (0x40000000 + 0x10000 * k for k in range(10))
IDX_RS, IDX_LIVES, IDX_VICTIM = 0xD02ED4, 0xD03974, 0xD03218


def ftol_(m):
    v = m.fpop()
    m.regs["eax"] = 0x80000000 if (math.isnan(v) or math.isinf(v) or abs(v) >= 2 ** 31) else int(v) & 0xFFFFFFFF


def hook_crt(e):
    """pow (0x757bb0: st1 ** st0), ceilf (0x406430), _ftol (0x7567e0) as the C library computes them."""
    def pow_(m):
        y = m.fpop()
        x = m.fpop()
        m.fpush(math.pow(x, y))

    def ceilf(m):
        m.fpush(float(math.ceil(m.rf(m.regs["esp"]))))

    e.hook(0x757BB0, pow_, pops=0)
    e.hook(0x406430, ceilf, pops=0)
    e.hook(0x7567E0, ftol_, pops=0)


def countdown_rows(seed=3201, n=900):
    r = random.Random(seed)
    rows = []
    state = None
    for k in range(n):
        e = Emu()
        hook_crt(e)
        en = r.choice([1, 1, 1, 0])
        init = r.choice([45.0, 600.0, rnd_f(r, 5, 200)])
        wr_en, wr_t = r.choice([0, 0, 1]), r.choice([10.0, rnd_f(r, 1, 30)])
        tr_en = r.choice([1, 1, 1, 0])
        tr_t, tr_red = r.choice([10.0, rnd_f(r, 2, 40)]), r.choice([0.8999999, 0.9, 1.0, rnd_f(r, 0.5, 1.0)])
        tr_round = r.choice([1, 1, 5, 3, 7])
        br_en, br_r = r.choice([0, 0, 1]), r.choice([33.4, rnd_f(r, 1, 60)])
        nd_en, nd_r = r.choice([0, 0, 1]), r.choice([15.0, rnd_f(r, 1, 60)])
        st6 = r.choice([1, 1, 1, 0])
        dt = r.choice([f32(1 / 60), f32(1 / 30), rnd_f(r, 0.001, 0.2)])
        rem0 = r.choice([init, rnd_f(r, 0, 100), 0.0, 3599.0, f32(1 / 60)])
        total0 = r.choice([0, 0, 1, 2, 5, 11, 30, 80])
        high0 = r.choice([total0, total0, max(0, total0 - 2), total0 + 1, 0])
        victims = r.choice([0, 0, 1, 3])
        delta = r.choice([0, 0, 1, 1, 2, 3, -1])
        sd = r.choice([0, 0, 0, 1])
        barrel = r.choice([0, 0, 1])
        nrac = r.choice([1, 2, 8, 3, 5])
        amask, bmask = r.randrange(256), r.randrange(256)
        pl = r.choice([0, 0, 1, 2])
        # image
        for a, v in ((0xD6BC44, en), (0xD6BC45, wr_en), (0xD6BC46, tr_en), (0xD6BC47, br_en), (0xD6BC48, nd_en)):
            e.wb(a, bytes([v]))
        e.wf(0xD0B7E0, init)
        e.wf(0xD0B7E4, wr_t)
        e.wf(0xD0B7E8, tr_t)
        e.wf(0xD0B7EC, tr_red)
        e.w32(0xD0B7F0, tr_round)
        e.wf(0xD0B7F4, br_r)
        e.wf(0xD0B7F8, nd_r)
        e.w32(IDX_RS, 3)
        e.w32(IDX_LIVES, 8)
        e.w32(IDX_VICTIM, 0x10)
        # objects
        e.w32(THIS + 0x2C, OUTP)
        e.w32(THIS + 0x30, ROOTP)
        e.w32(THIS + 0x34, total0)
        e.w32(THIS + 0x38, high0)
        e.wf(OUTP + 0xC, rem0)
        e.wf(OUTP + 0x10, 1234.5)
        e.w32(ROOTP + 4, STATE)
        e.w32(STATE + 0x10, 6 if st6 else 5)
        e.w32(ROOTP + 0x118, pl)
        e.w32(ROOTP + 0x80 + 3 * 4, RS)
        e.w32(ROOTP + 0xA4 + 8 * 4, LC)
        e.w32(LC + 0x2C, LO)
        e.wb(LO + 0x19, bytes([sd]))
        e.w32(ROOTP + 0xA4 + 0x10 * 4, VC)
        e.w32(VC + 0x2C, VO)
        e.w32(VO + 0x22C, victims)
        e.w32(RS + 8, RECS)
        rec = RECS + pl * 0x58
        e.w32(rec + 0x30, 100 + max(delta, 0) if delta >= 0 else 99)
        e.w32(rec + 0x34, 100 if delta >= 0 else 100)
        if delta > 0:
            e.w32(rec + 0x30, 100 + delta)
        e.wb(rec + 0x38, bytes([barrel]))
        e.w32(RECS + 0x8558, nrac)
        for q in range(nrac):
            b = RECS + 0x2C0 + q * 0x570
            e.wb(b + 0x238, bytes([(amask >> q) & 1]))
            e.wb(b + 0x29A, bytes([(bmask >> q) & 1]))
        e.call(0x4454F0, ecx=THIS, args=[dt])
        inp = [("ien", en), ("finit", init), ("iwr", wr_en), ("fwrt", wr_t), ("itr", tr_en), ("ftrt", tr_t), ("ftrr", tr_red), ("itrround", tr_round),
               ("ibr", br_en), ("fbrr", br_r), ("ind", nd_en), ("fndr", nd_r), ("ist6", st6), ("fdt", dt), ("frem", rem0), ("itotal", total0),
               ("ihigh", high0), ("ivict", victims), ("idelta", delta if delta >= 0 else 0), ("isd", sd), ("ibarrel", barrel), ("inrac", nrac),
               ("iamask", amask), ("ibmask", bmask)]
        out = [("oen", e.rb(OUTP + 4, 1)[0]), ("oinit", e.rf(OUTP + 8)), ("orem", e.rf(OUTP + 0xC)), ("oprev", e.rf(OUTP + 0x10)), ("owreck", e.rf(OUTP + 0x14)),
               ("ototal", e.r32(THIS + 0x34)), ("ohigh", e.r32(THIS + 0x38))]
        rows.append(line(inp, out))
    return rows


LIVES_ROOT = {"veh": 2, "victim": 0x10, "respot": 0xA, "endgame": 9, "countdown": 6}
IDX = {"veh": 0xD02BB4, "victim": 0xD03218, "respot": 0xD03AB8, "endgame": 0xD03700, "countdown": 0xD03C74}
COMPS = {k: 0x41000000 + 0x10000 * i for i, k in enumerate(IDX)}
OUTS = {k: 0x42000000 + 0x10000 * i for i, k in enumerate(IDX)}


def lives_rows(seed=3202, n=1200):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        en = r.choice([1, 1, 1, 0])
        sd_on = r.choice([0, 1, 1])
        dmg = r.choice([0, 1])
        dnf = r.choice([0, 1])
        maxsd = r.choice([-1.0, -1.0, 20.0, 0.5])
        lives0 = r.choice([0, 1, 1, 1, 2, 3])
        state = r.choice([0, 1, 2, 3, 4, 5])
        prev = r.choice([0, 0, 1, 2, 3, 4, 5])
        clock = r.choice([0.5, 1.0, 1.0001, 5.0, 100.0])
        resp = r.choice([0, 0, 1])
        done = r.choice([0, 0, 0, 1])
        rem = r.choice([0.0, 0.0, 1.5, -0.0, 30.0])
        cprev = r.choice([0.0, 2.0, 0.0])
        sdtimer = r.choice([0.0, 5.0, 0.001, -1.0])
        dt = r.choice([f32(1 / 60), f32(1 / 30), rnd_f(r, 0.001, 0.2)])
        o6, o19, o18 = r.choice([0, 1]), r.choice([0, 1]), r.choice([0, 1])
        for a, v in ((0xD6B5B4, en), (0xD6B5B5, 0), (0xD6B5B6, sd_on), (0xD6B5B7, dmg), (0xD6B5B8, dnf)):
            e.wb(a, bytes([v]))
        e.wf(0xD08F38, maxsd)
        e.w32(THIS + 0x2C, LO)
        e.w32(THIS + 0x30, ROOTP)
        e.w32(ROOTP + 4, STATE)
        e.wf(STATE + 8, clock)
        for k, ix in IDX.items():
            e.w32(ix, LIVES_ROOT[k])
            e.w32(ROOTP + 0xA4 + LIVES_ROOT[k] * 4, COMPS[k])
            e.w32(COMPS[k] + 0x2C, OUTS[k])
        e.w32(OUTS["veh"] + 4, state)
        e.w32(OUTS["veh"] + 8, prev)
        e.wb(OUTS["respot"] + 0xE, bytes([resp]))
        e.wb(OUTS["endgame"] + 8, bytes([done]))
        e.wf(OUTS["countdown"] + 0xC, rem)
        e.wf(OUTS["countdown"] + 0x10, cprev)
        e.w32(LO + 0x14, lives0)
        e.w32(LO + 0xC, lives0)
        e.wb(LO + 6, bytes([o6]))
        e.wb(LO + 0x19, bytes([o19]))
        e.wb(LO + 0x18, bytes([o18]))
        e.wf(LO + 0x1C, sdtimer)
        e.call(0x43F6A0, ecx=THIS, args=[dt])
        inp = [("ien", en), ("isd", sd_on), ("idmg", dmg), ("idnf", dnf), ("fmaxsd", maxsd), ("ilives", lives0), ("istate", state), ("iprev", prev),
               ("fclock", clock), ("iresp", resp), ("idone", done), ("frem", rem), ("fcprev", cprev), ("fsdtimer", sdtimer), ("fdt", dt),
               ("io6", o6), ("io19", o19), ("io18", o18)]
        out = [(k, e.rb(LO + o, 1)[0]) for k, o in (("o4", 4), ("o5", 5), ("o6", 6), ("o18", 0x18), ("o19", 0x19), ("o1a", 0x1A), ("o20", 0x20))]
        out += [("olives", e.r32(LO + 0x14)), ("osdtimer", e.rf(LO + 0x1C))]
        rows.append(line(inp, out))
    return rows


def score_env(e, enabled, base, inc, ev):
    e.wb(0xD7EA88, bytes([enabled]))
    e.wf(0xD36D28, base)
    e.wf(0xD36D30, inc)
    vt, b, en_ = 0x43000000, 0x50000001, 0x50000002
    e.w32(vt + 0xC, b)
    e.w32(vt + 0x10, en_)
    e.w32(THIS, vt)
    e.hook(b, lambda m: ev.append("B"), pops=0)
    e.hook(en_, lambda m: ev.append("E"), pops=0)
    e.hook(0x84A100, lambda m: ev.append(("S", m.rf(m.regs["esp"]), m.r32(m.regs["esp"] + 4))), pops=8)


def truck_score_rows(seed=3203, n=1000):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        ev = []
        en = r.choice([1, 1, 1, 0])
        base = r.choice([5000.0, 5000.0, rnd_f(r, 0, 5000)])
        inc = r.choice([0.1, 0.1, f32(0.1), rnd_f(r, 0, 2.0), 0.5])
        last = r.choice([0, 0, 1, 5, 20])
        active = r.choice([0, 1])
        total = r.choice([last, last, last + 1, last + 3, max(0, last - 1), last + 25])
        score_env(e, en, base, inc, ev)
        e.w32(THIS + 0x2C, last)
        e.wb(THIS + 0x30, bytes([active]))
        INPUT = 0x44000000
        e.w32(INPUT + 0x38, total)
        OUTR = 0x45000000
        e.w32(OUTR + 0x6C, 0xAAAAAAAA)
        e.call(0x823760, ecx=THIS, args=[0, INPUT, OUTR])
        sc = [x for x in ev if isinstance(x, tuple)]
        inp = [("ien", en), ("fbase", base), ("finc", inc), ("ilast", last), ("iactive", active), ("itotal", total)]
        out = [("oevents", int("".join("1" if x == "B" else "2" if x == "E" else "3" for x in ev) or "0", 4)), ("onscore", len(sc)),
               ("fscore", sc[0][1] if sc else 0.0), ("oint", e.r32(OUTR + 0x6C)), ("olast", e.r32(THIS + 0x2C)), ("oactive", e.rb(THIS + 0x30, 1)[0])]
        rows.append(line(inp, out))
    return rows


def distance_score_rows(seed=3204, n=800):
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        ev = []
        en = r.choice([1, 1, 1, 0])
        earn = r.choice([5.0, rnd_f(r, 0, 100)])
        every = r.choice([50.0, 20.0, rnd_f(r, 0, 100)])
        last = r.choice([0.0, 100.0, rnd_f(r, 0, 5000)])
        dist = r.choice([f32(last + rnd_f(r, 0, 400)), last, rnd_f(r, 0, 9000)])
        dis = r.choice([0, 0, 0, 1])
        e.wb(0xD7EAC0, bytes([en]))
        e.wf(0xD36D90, earn)
        e.wf(0xD36D98, every)
        e.wb(0xD7EAC0 + 0, bytes([en]))
        vt = 0x43000000
        e.w32(THIS, vt)
        e.wf(THIS + 0x2C, last)
        INPUT = 0x44000000
        e.wf(INPUT + 0x44, dist)
        e.wb(INPUT + 0xE0, bytes([dis]))
        e.hook(0x84A100, lambda m: ev.append((m.rf(m.regs["esp"]), m.r32(m.regs["esp"] + 4))), pops=8)
        e.hook(0x7567E0, ftol_, pops=0)
        e.call(0x823460, ecx=THIS, args=[0, INPUT, 0])
        inp = [("ien", en), ("fearn", earn), ("fevery", every), ("flast", last), ("fdist", dist), ("idis", dis)]
        out = [("onscore", len(ev)), ("fscore", ev[0][0] if ev else 0.0), ("flastout", e.rf(THIS + 0x2C))]
        rows.append(line(inp, out))
    return rows


FILES = {"countdown": countdown_rows, "lives": lives_rows, "truckscore": truck_score_rows, "distscore": distance_score_rows}


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    for name, fn in FILES.items():
        path = os.path.join(OUT, "modes-golden-%s.tsv" % name)
        text = "\n".join(fn()) + "\n"
        if mode == "write":
            open(path, "w").write(text)
            print("wrote", path, text.count("\n"))
        else:
            same = os.path.exists(path) and open(path).read() == text
            print(name, "ok" if same else "DIFFERS")
            bad += not same
    sys.exit(1 if bad else 0)


main()
