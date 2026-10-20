"""Golden vectors for the helicopter modes (docs/51 section 7), produced by running the ORIGINAL bytes in tools/vehicle/emu.py.

    golden_b33.py write   -> specs/data/modes-golden-<name>.tsv
    golden_b33.py check   -> exit 1 when a file differs from what the interpreter produces now

Same line format as golden_n32.py. Nothing here runs the game.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT_DIR = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT_DIR, "tools/vehicle"))
from emu import Emu, f32  # noqa: E402
from golden import line, rnd_f  # noqa: E402
from vmem import Env  # noqa: E402

OUT = os.path.join(ROOT_DIR, "specs/data")
THIS = 0x40000000


def ftol_(m):
    v = m.fpop()
    m.regs["eax"] = 0x80000000 if (v != v or abs(v) >= 2 ** 31) else int(v) & 0xFFFFFFFF


def destroyed_score_rows(seed=3301, n=1500):
    """cScoreNemesisDestroyed::Update 0x823580(dt, input, output)."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        ev = []
        en = r.choice([1, 1, 1, 0])
        high = r.choice([5000.0, 5000.0, rnd_f(r, 0, 9000)])
        low = r.choice([5000.0, high, rnd_f(r, 0, 9000)])
        timer = r.choice([20.0, 20.0, rnd_f(r, 0.5, 40), 0.0])
        per = r.choice([1.0, 1.0, rnd_f(r, 0, 3)])
        dmg = r.choice([1000.0, rnd_f(r, 0, 3000)])
        count = r.choice([0, 0, 1, 2, 6])
        active = r.choice([0, 0, 1, 1])
        flag35 = r.choice([0, 1])
        t0 = r.choice([0.0, 0.0, rnd_f(r, 0, 30), 19.99])
        total = r.choice([count, count, count, count + 1, count + 2, max(0, count - 1)])
        hit = r.choice([0, 0, 1])
        dt = r.choice([f32(1 / 60), f32(1 / 30), rnd_f(r, 0.001, 0.5)])
        e.wb(0xD7EAB0, bytes([en]))
        e.wf(0xD36D50, low)
        e.wf(0xD36D58, high)
        e.wf(0xD36D60, timer)
        e.wf(0xD36D68, per)
        e.wf(0xD36D70, dmg)
        vt, b, en_ = 0x43000000, 0x50000001, 0x50000002
        e.w32(vt + 0xC, b)
        e.w32(vt + 0x10, en_)
        e.w32(THIS, vt)
        e.hook(b, lambda m: ev.append("B"), pops=0)
        e.hook(en_, lambda m: ev.append("E"), pops=0)
        e.hook(0x84A100, lambda m: ev.append(("S", m.rf(m.regs["esp"]))), pops=8)
        e.w32(THIS + 0x2C, count)
        e.wf(THIS + 0x30, t0)
        e.wb(THIS + 0x34, bytes([active]))
        e.wb(THIS + 0x35, bytes([flag35]))
        INPUT, OUTR = 0x44000000, 0x45000000
        e.w32(INPUT + 0x3C, total)
        e.wb(INPUT + 0x40, bytes([hit]))
        e.w32(OUTR + 0x70, 0xAAAAAAAA)
        e.call(0x823580, ecx=THIS, args=[dt, INPUT, OUTR])
        sc = [x[1] for x in ev if isinstance(x, tuple)]
        evs = [x for x in ev if not isinstance(x, tuple)]
        inp = [("ien", en), ("fhigh", high), ("flow", low), ("ftimer", timer), ("fper", per), ("fdmg", dmg), ("icount", count), ("iactive", active),
               ("iflag35", flag35), ("ft0", t0), ("itotal", total), ("ihit", hit), ("fdt", dt)]
        out = [("oevents", int("".join("1" if x == "B" else "2" for x in evs) or "0", 4)), ("onscore", len(sc)), ("fs0", sc[0] if sc else 0.0),
               ("fs1", sc[1] if len(sc) > 1 else 0.0), ("oint", e.r32(OUTR + 0x70)), ("ocount", e.r32(THIS + 0x2C)), ("ot", e.rf(THIS + 0x30)),
               ("oactive", e.rb(THIS + 0x34, 1)[0]), ("oflag35", e.rb(THIS + 0x35, 1)[0])]
        rows.append(line(inp, out))
    return rows


def damage_rows(seed=3302, n=1200):
    """The tail of cNemesisPlayerTriggerableComponent::Update 0x4e7310 (0x4e7522..0x4e76f8): destroy test, health fraction, damage stage, destroyed byte."""
    r = random.Random(seed)
    rows = []
    CFG, MGR, OWN, FRAME = 0x41000000, 0x42000000, 0x43000000, 0x7EFF0000
    for _ in range(n):
        e = Emu()
        life = r.choice([16, 16, 16, 1, 4, 20, 9])
        dmg = r.choice([0, 1, 2, 4, 5, 8, 9, 12, 15, 16, 17, 20, 40])
        show = r.choice([0, 1, 1])
        done = r.choice([0, 0, 1])
        f35 = r.choice([0, 1])
        idx = r.choice([0, 1, 3])
        calls = []
        e.hook(0x4E6F30, lambda m: calls.append(1), pops=8)
        e.hook(0x4E6E20, lambda m: calls.append(2), pops=8)
        e.w32(CFG + 0x2930, life)
        e.wb(CFG + 0x293C, bytes([show]))
        e.w32(OWN + 0x90, idx)
        e.w32(THIS + 4, OWN)
        e.w32(THIS + 0x2C, dmg)
        e.w32(THIS + 0x28, 0)
        e.wb(THIS + 0x48, bytes([done]))
        e.wb(THIS + 0x35, bytes([f35]))
        e.wb(MGR + 0x855C, bytes([0xEE]))
        e.wf(MGR + idx * 0x570 + 0x828, 7.0)
        e.w32(MGR + idx * 0x570 + 0x590, 0x77777777)
        e.wb(FRAME, bytes(0x200))
        e.regs.update(esi=THIS, edi=CFG, ebp=MGR, esp=FRAME)
        e.stops = {0x4E7700}
        e.run(0x4E7522, 2000)
        inp = [("ilife", life), ("idmg", dmg), ("ishow", show), ("idone", done), ("if35", f35)]
        out = [("ocalls", int("".join(map(str, calls)) or "0")), ("odone", e.rb(THIS + 0x48, 1)[0]), ("fhealth", e.rf(MGR + idx * 0x570 + 0x828)),
               ("ostage", e.r32(MGR + idx * 0x570 + 0x590)), ("omgr", e.rb(MGR + 0x855C, 1)[0])]
        rows.append(line(inp, out))
    return rows


def air_revenge_rows(seed=3303, n=500):
    """0x78d3b0(player DCB, episode modifier, out): the eight times of an Air Revenge event; curve 0xd7e774, time to beat 0xd7e7f0, randomness 0xd7e7ec."""
    r = random.Random(seed)
    rows = []
    OUTB = 0x47000000
    for _ in range(n):
        e = Env()
        k = r.choice([4, 10, 5])
        samples = [rnd_f(r, 0, 150) for _ in range(k)]
        xmax = r.choice([1.0, 1.0, rnd_f(r, 0.5, 2)])
        sc = r.choice([1.0, 1.0, rnd_f(r, 0.5, 2)])
        e.curve(0xD7E774, samples, xmax, sc)
        ttb = r.choice([130.0, 105.0, rnd_f(r, 30, 180)])
        rand = r.choice([0.5, 0.5, rnd_f(r, 0, 5)])
        dcb, mod = rnd_f(r, 0, 1), r.choice([0.0, 0.55, 0.7, rnd_f(r, 0, 1)])
        e.wf(0xD7E7F0, ttb)
        e.wf(0xD7E7EC, rand)
        rs = [rnd_f(r, 0.0, 0.999, 1000) for _ in range(6)]
        it = iter(rs)
        e.hook(0x7D8120, lambda m: None, pops=0)
        e.hook(0x576540, lambda m: m.fpush(next(it)), pops=4)
        e.wb(OUTB, bytes(0x40))
        e.call(0x78D3B0, args=[dcb, mod, OUTB])
        inp = [("fdcb", dcb), ("fmod", mod), ("fttb", ttb), ("frand", rand), ("fxmax", xmax), ("fscale", sc), ("isamples", k)]
        inp += [("fc.%d" % i, samples[i]) for i in range(k)] + [("fr.%d" % i, rs[i]) for i in range(6)]
        rows.append(line(inp, [("fo.%d" % i, e.rf(OUTB + 4 * i)) for i in range(8)]))
    return rows


def time_trial_rows(seed=3305, n=500):
    """0x78d110(player DCB, episode modifier, out): the Time Trial generator; curve 0xd7e6a4, time to beat 0xd7e720. The randomness it multiplies is 0xd7e7ec, the
    cell of the Air Revenge key; the cell of its own key (0xd7e71c) is set to another value to show it is not read."""
    r = random.Random(seed)
    rows = []
    OUTB = 0x47000000
    for _ in range(n):
        e = Env()
        k = r.choice([10, 10, 4, 6])
        samples = [rnd_f(r, 0, 90) for _ in range(k)]
        xmax = r.choice([1.0, 1.0, rnd_f(r, 0.5, 2)])
        sc = r.choice([1.0, 1.0, rnd_f(r, 0.5, 2)])
        e.curve(0xD7E6A4, samples, xmax, sc)
        ttb = r.choice([69.0, 114.0, rnd_f(r, 30, 180)])
        rand = r.choice([0.5, 0.5, rnd_f(r, 0, 5)])
        own = rnd_f(r, 0, 5)
        dcb, mod = rnd_f(r, 0, 1), r.choice([0.0, 0.55, 0.7, rnd_f(r, 0, 1)])
        e.wf(0xD7E720, ttb)
        e.wf(0xD7E7EC, rand)
        e.wf(0xD7E71C, own)
        rs = [rnd_f(r, 0.0, 0.999, 1000) for _ in range(6)]
        it = iter(rs)
        e.hook(0x7D8120, lambda m: None, pops=0)
        e.hook(0x576540, lambda m: m.fpush(next(it)), pops=4)
        e.wb(OUTB, bytes(0x40))
        e.call(0x78D110, args=[dcb, mod, OUTB])
        inp = [("fdcb", dcb), ("fmod", mod), ("fttb", ttb), ("frand", rand), ("fown", own), ("fxmax", xmax), ("fscale", sc), ("isamples", k)]
        inp += [("fc.%d" % i, samples[i]) for i in range(k)] + [("fr.%d" % i, rs[i]) for i in range(6)]
        rows.append(line(inp, [("fo.%d" % i, e.rf(OUTB + 4 * i)) for i in range(8)]))
    return rows


def air_strike_rows(seed=3304, n=500):
    """0x78d530(player DCB, episode modifier, out): the seven generated scores of an Air Strike event; table 0xd7e7f4 (players 1..8, entry k reads player k + 1), randomness 0xd7e814, hundreds -> tens."""
    r = random.Random(seed)
    rows = []
    OUTB = 0x47000000
    for _ in range(n):
        e = Emu()
        t = [r.choice([35000.0, 25000.0, 18000.0, 12000.0, 8000.0, 5000.0, 2000.0, rnd_f(r, 0, 80000)]) for _ in range(8)]
        rand = r.choice([500.0, 500.0, rnd_f(r, 0, 10000)])
        for i in range(8):
            e.wf(0xD7E7F4 + 4 * i, t[i])
        e.wf(0xD7E814, rand)
        rs = [rnd_f(r, 0.0, 0.999, 1000) for _ in range(7)]
        it = iter(rs)
        e.hook(0x7D8120, lambda m: None, pops=0)
        e.hook(0x576540, lambda m: m.fpush(next(it)), pops=4)
        e.hook(0x7567E0, ftol_, pops=0)
        e.wb(OUTB, bytes(0x40))
        e.call(0x78D530, args=[0.5, 0.1, OUTB])
        inp = [("frand", rand)] + [("ft.%d" % i, t[i]) for i in range(8)] + [("fr.%d" % i, rs[i]) for i in range(7)]
        rows.append(line(inp, [("fo.%d" % i, e.rf(OUTB + 4 * i)) for i in range(8)]))
    return rows


FILES = {"heliscore": destroyed_score_rows, "helidamage": damage_rows, "airrevenge": air_revenge_rows, "timetrial": time_trial_rows, "airstrike": air_strike_rows}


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
