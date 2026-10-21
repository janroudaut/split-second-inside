"""Golden vectors for the wreck and respot chain (docs/51 section 6.16), produced by running the ORIGINAL bytes in tools/vehicle/emu.py.

    golden_e34.py write   -> specs/data/modes-golden-<name>.tsv
    golden_e34.py check   -> exit 1 when a file differs from what the interpreter produces now

Same line format as golden_n32.py. Calls that reach the world (logging, events, camera objects, visibility queries) are hooked and their results
are inputs of the rows. Nothing here runs the game.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT_DIR = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT_DIR, "tools/vehicle"))
from emu import Emu, f32  # noqa: E402
from golden import line, rnd_f  # noqa: E402

OUT = os.path.join(ROOT_DIR, "specs/data")

THIS, ROOT, GS, GS20, OUTR, IN2, VI, IN0, VSO, RKO, LVO, LVO2, WWO, PROG = (0x40000000 + 0x10000 * k for k in range(14))

# Slot numbers of the component graph. The inputs and outputs live in two arrays of the root ([root+0x80+4n] and [root+0xa4+4n]); the code only
# reads the slot through the global that its constructor sets, so any distinct numbers work: the real ones are used where the constructors show them.
G_IN0, G_IN2, G_VI = 0xD02CCC, 0xD02D78, 0xD02DD4
G_VS, G_RESPOT, G_LIVES, G_LIVES2, G_RANK, G_WW, G_PROG, G_PROG2 = 0xD02BB4, 0xD03AB8, 0xD03974, 0xD03978, 0xD0348C, 0xD03490, 0xD03DFC, 0xD02928
SLOT_IN = {G_IN0: 0, G_IN2: 2, G_VI: 5}
SLOT_OUT = {G_VS: 2, G_RESPOT: 0xA, G_LIVES: 8, G_LIVES2: 9, G_RANK: 0x1C, G_WW: 0x1D, G_PROG: 1, G_PROG2: 3}

# Tweaks of the wreck sequence (RaceSetup/WreckSequence, registrar 0xb79080) and of the respot component (0x43a8a0).
WRECK_HUMAN, WRECK_AI = 0xD36A98, 0xD36AA0
WRECK_SCALE = [0xD36AA8 + 8 * k for k in range(8)]
ROLLING = 0xD36AE8


def graph(e, root=ROOT):
    for g, n in SLOT_IN.items():
        e.w32(g, n)
    for g, n in SLOT_OUT.items():
        e.w32(g, n)
    e.w32(root + 4, GS)
    e.w32(GS + 0x20, GS20)


def comp_out(e, g, base, root=ROOT):
    """Output object at `base` for the output slot of global `g`; the component object stands at base + 0x1000."""
    e.w32(root + 0xA4 + 4 * SLOT_OUT[g], base + 0x1000)
    e.w32(base + 0x1000 + 0x2C, base)


def inp(e, g, base, root=ROOT):
    e.w32(root + 0x80 + 4 * SLOT_IN[g], base)


def wreck_time_rows(seed=3401, n=700):
    """0x791250(rank, ai): the wreck time by position (Wreck time in seconds / for AI, times the scale of the position)."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        human = r.choice([3.0, 1.5, rnd_f(r, 0, 10)])
        ai = r.choice([2.0, rnd_f(r, 0, 10)])
        scales = [r.choice([1.0, 1.0, rnd_f(r, 0, 1)]) for _ in range(8)]
        rank = r.choice([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 200])
        isai = r.choice([0, 1])
        e.wf(WRECK_HUMAN, human)
        e.wf(WRECK_AI, ai)
        for a, s in zip(WRECK_SCALE, scales):
            e.wf(a, s)
        e.call(0x791250, args=[rank, isai])
        i = [("fhuman", human), ("fai", ai)] + [("fs%d" % k, s) for k, s in enumerate(scales)] + [("irank", rank), ("iai", isai)]
        rows.append(line(i, [("ftime", e.st0)]))
    return rows


def human_due_rows(seed=3402, n=1500):
    """0x4399a0 (the wreck time ran out and the camera is not the crash camera) and 0x43a420 (that, or the WaitForRespot camera, or the takedown camera with its flag)."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        graph(e)
        human = r.choice([3.0, 1.5, rnd_f(r, 0, 10)])
        ai = r.choice([2.0, rnd_f(r, 0, 10)])
        scales = [r.choice([1.0, 1.0, rnd_f(r, 0, 1)]) for _ in range(8)]
        is_human = r.choice([0, 1, 1])
        rank = r.choice([0, 1, 2, 3, 4, 5, 6, 7, 8])
        t = r.choice([0.0, 1.4999, 1.5, 1.5001, 2.0, 2.9999, 3.0, 3.0001, rnd_f(r, 0, 12)])
        cam_crash, cam_wait, cam_take = r.choice([0, 0, 1]), r.choice([0, 0, 1]), r.choice([0, 0, 1])
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        e.wf(WRECK_HUMAN, human)
        e.wf(WRECK_AI, ai)
        for a, s in zip(WRECK_SCALE, scales):
            e.wf(a, s)
        e.w32(THIS + 0x30, ROOT)
        inp(e, G_IN2, IN2)
        inp(e, G_VI, VI)
        comp_out(e, G_VS, VSO)
        comp_out(e, G_RANK, RKO)
        e.wb(IN2 + 0xC, bytes([is_human]))
        e.wf(VSO + 0xC, t)
        e.w32(RKO + 0x10, rank)
        e.wb(VI + 0x40, bytes([cam_crash]))
        e.wb(VI + 0x3F, bytes([cam_wait]))
        e.wb(VI + 0x48, bytes([cam_take]))
        e.call(0x4399A0, ecx=THIS)
        due = e.regs["eax"] & 0xFF
        e2 = Emu()
        graph(e2)
        e2.wf(WRECK_HUMAN, human)
        e2.wf(WRECK_AI, ai)
        for a, s in zip(WRECK_SCALE, scales):
            e2.wf(a, s)
        e2.w32(THIS + 0x30, ROOT)
        inp(e2, G_IN2, IN2)
        inp(e2, G_VI, VI)
        comp_out(e2, G_VS, VSO)
        comp_out(e2, G_RANK, RKO)
        e2.wb(IN2 + 0xC, bytes([is_human]))
        e2.wf(VSO + 0xC, t)
        e2.w32(RKO + 0x10, rank)
        e2.wb(VI + 0x40, bytes([cam_crash]))
        e2.wb(VI + 0x3F, bytes([cam_wait]))
        e2.wb(VI + 0x48, bytes([cam_take]))
        e2.call(0x43A420, ecx=THIS, args=[dt])
        hum = e2.regs["eax"] & 0xFF
        i = [("fhuman", human), ("fai", ai)] + [("fs%d" % k, s) for k, s in enumerate(scales)]
        i += [("iishuman", is_human), ("irank", rank), ("ft", t), ("icrash", cam_crash), ("iwait", cam_wait), ("itake", cam_take)]
        rows.append(line(i, [("odue", due), ("ohuman", hum)]))
    return rows


def rider_rows(seed=3403, n=2500):
    """cVehicleState local update 0x431f70 (with the state change 0x431d90 and the hiding test 0x431df0): the rider state machine of docs/51 section 6.5."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        graph(e)
        ev = []
        state = r.choice([0, 0, 1, 1, 2, 3, 4, 5])
        timer = r.choice([0.0, 0.4999, 0.5, 0.5001, 2.0, rnd_f(r, 0, 5)])
        phase = r.choice([0, 1, 2, 2, 2, 3, 4, 5, 6, 6, 6, 7])
        p0 = r.choice([5, 6, 6, 7, 7, 0])
        crash = r.choice([0, 1])
        started = r.choice([0, 0, 1])
        d_dnf = r.choice([0, 1])
        lv4, lv6 = r.choice([0, 1]), r.choice([0, 1])
        c, d, ee, cam = r.choice([0, 1]), r.choice([0, 0, 1]), r.choice([0, 1]), r.choice([0, 1])
        mode = r.choice([0, 1, 2])
        flag51 = r.choice([0, 1])
        okh = r.choice([0, 1])
        pos = [rnd_f(r, -500, 500) for _ in range(3)]
        e.w32(THIS + 0x2C, VSO)
        e.w32(THIS + 0x30, ROOT)
        e.w32(THIS + 0x34, state)
        e.wf(THIS + 0x3C, timer)
        e.w32(ROOT + 0x118, r.choice([0, 1]))
        e.w32(GS + 0x10, phase)
        e.w32(GS20, p0)
        e.wb(GS + 0x51, bytes([flag51]))
        inp(e, G_IN0, IN0)
        inp(e, G_IN2, IN2)
        comp_out(e, G_RESPOT, OUTR)
        comp_out(e, G_LIVES, LVO)
        comp_out(e, G_LIVES2, LVO2)
        e.wb(IN0 + 0x7D, bytes([crash]))
        for k, v in enumerate(pos):
            e.wf(IN0 + 4 + 4 * k, v)
        e.wb(OUTR + 0xC, bytes([started]))
        e.wb(LVO2 + 5, bytes([d_dnf]))
        e.wb(LVO + 4, bytes([lv4]))
        e.wb(LVO + 6, bytes([lv6]))
        e.wb(IN2 + 0xC, bytes([c]))
        e.wb(IN2 + 0xD, bytes([d]))
        e.wb(IN2 + 0xE, bytes([ee]))
        e.w32(IN2 + 0x18, cam * 0x5000)
        e.hook(0x597D60, lambda m: None, pops=4)
        e.hook(0x42F4C0, lambda m: None, pops=4)
        e.hook(0x597B60, lambda m: None, pops=0)
        e.hook(0x42F4E0, lambda m: m.regs.__setitem__("eax", okh), pops=0)
        e.hook(0x42F900, lambda m: ev.append(("E", m.r32(m.regs["esp"] + 4), m.r32(m.regs["esp"] + 8))), pops=0)
        e.hook(0x877500, lambda m: None, pops=0x10)
        e.hook(0x8700F0, lambda m: m.regs.__setitem__("eax", 0x77), pops=0)
        e.hook(0x7D8120, lambda m: ev.append(("L", m.r32(m.regs["esp"] + 4))), pops=0)
        e.hook(0xAB7E90, lambda m: ev.append(("C",)), pops=0)
        e.hook(0x4467F0, lambda m: m.regs.__setitem__("eax", mode), pops=0)
        e.call(0x431F70, ecx=THIS)
        i = [("istate", state), ("ftimer", timer), ("iphase", phase), ("ip0", p0), ("icrash", crash), ("istarted", started), ("idnf", d_dnf), ("ilv4", lv4), ("ilv6", lv6),
             ("ic", c), ("id", d), ("ie", ee), ("icam", cam), ("imode", mode), ("iflag51", flag51), ("iokh", okh)] + [("fp%d" % k, v) for k, v in enumerate(pos)]
        logs = "".join(chr(ord("a") + (x[1] & 0xFF) % 26) for x in ev if x[0] == "L")
        o = [("ostate", e.r32(THIS + 0x34)), ("otimer", e.rf(THIS + 0x3C)), ("oflag", e.rb(VSO + 0x14, 1)[0]), ("ocamcalls", sum(1 for x in ev if x[0] == "C")),
             ("onlogs", sum(1 for x in ev if x[0] == "L")), ("onevents", sum(1 for x in ev if x[0] == "E"))]
        o += [("fc%d" % k, e.rf(VSO + 0x18 + 4 * k)) for k in range(3)]
        rows.append(line(i, o))
    return rows


def forced_rows(seed=3404, n=2500):
    """0x439d80: the reasons that respot a car at once (fell out of the world, wrong way too long, the manual button, flags of the vehicle input)."""
    r = random.Random(seed)
    rows = []
    for _ in range(n):
        e = Emu()
        graph(e)
        wwt = r.choice([6.0, 25.0, rnd_f(r, 0, 25)])
        ww_time = r.choice([0.0, 0.5, 2.0, 5.9999, 6.0, 6.0001, rnd_f(r, 0, 5), rnd_f(r, 0, 30)])
        manual, disabled, dbg20 = r.choice([0, 1]), r.choice([0, 0, 1]), r.choice([0, 1])
        in2_12 = int(r.randrange(8) == 0)
        y = r.choice([0.0, 3.0, 10.0, -199.9, -200.0, -200.1, rnd_f(r, -150, 100), rnd_f(r, -400, 100)])
        vs_state = r.choice([0, 1, 2, 3, 4, 5])
        vi = {k: int(r.randrange(14) == 0) for k in (0x18, 0x39, 0x3A, 0x3B, 0x3C)}
        in2_d = r.choice([0, 1])
        ww5, ww14 = int(r.randrange(16) == 0), r.choice([0, 1])
        p0 = r.choice([5, 6, 7])
        over, v53c = int(r.randrange(8) == 0), r.choice([-1.0, 0.0, -0.0, 3.0, rnd_f(r, -5, 20)])
        e.w32(THIS + 0x2C, OUTR)
        e.w32(THIS + 0x30, ROOT)
        e.w32(GS20, p0)
        for g, base in ((G_IN0, IN0), (G_IN2, IN2), (G_VI, VI)):
            inp(e, g, base)
        for g, base in ((G_VS, VSO), (G_WW, WWO), (G_PROG2, PROG)):
            comp_out(e, g, base)
        e.wf(WWO + 0xC, ww_time)
        e.wf(0xD06700, wwt)
        e.wb(0xD066DD, bytes([manual]))
        e.wb(0xD6AFC8, bytes([disabled]))
        e.wb(0xD6B020, bytes([dbg20]))
        e.wf(IN0 + 8, y)
        e.w32(VSO + 4, vs_state)
        for k, v in vi.items():
            e.wb(VI + k, bytes([v]))
        e.wb(IN2 + 0xD, bytes([in2_d]))
        e.wb(IN2 + 0x12, bytes([in2_12]))
        e.wb(WWO + 5, bytes([ww5]))
        e.wb(VSO + 0x14, bytes([ww14]))
        e.wb(PROG + 4, bytes([over]))
        e.wf(PROG + 0x53C, v53c)
        e.call(0x439D80, ecx=THIS)
        i = [("fwwt", wwt), ("fwwtime", ww_time), ("imanual", manual), ("idisabled", disabled), ("idbg20", dbg20), ("fy", y), ("ivs", vs_state)]
        i += [("ivi%02x" % k, v) for k, v in vi.items()] + [("iind", in2_d), ("iin12", in2_12), ("iww5", ww5), ("iperf", ww14), ("ip0", p0), ("iover", over), ("f53c", v53c)]
        rows.append(line(i, [("oforced", e.regs["eax"] & 0xFF), ("owrongway", e.rb(OUTR + 0xE, 1)[0])]))
    return rows


def new_crash_next_rows(seed=3405, n=1500):
    """cNewCrashCameraMode::NextMode 0xab2ec0: the id of the next player camera mode (WaitForRespot 0xb, GameEventSequence 6, else itself)."""
    r = random.Random(seed)
    rows = []
    CTX, MODE = 0x4A000000, 0x4B000000
    for _ in range(n):
        e = Emu()
        done, first = r.choice([0, 1]), r.choice([0, 1])
        timer = r.choice([0.0, 1.0, 2.9999, 3.0, 3.0001, 5.0, rnd_f(r, 0, 6)])
        c100, c102, c1a0 = r.choice([0, 1]), r.choice([0, 1]), r.choice([0, 1])
        found = [r.choice([0, 1]), r.choice([0, 1])]
        e.wb(MODE + 0x18, bytes([done]))
        e.wb(MODE + 0x2C, bytes([first]))
        e.wf(MODE + 0x10, timer)
        e.wb(CTX + 0x100, bytes([c100]))
        e.wb(CTX + 0x102, bytes([c102]))
        e.wb(CTX + 0x1A0, bytes([c1a0]))
        calls = []

        def lookup(m):
            m.regs["eax"] = found[min(len(calls), 1)]
            calls.append(1)

        e.hook(0x52F3D0, lambda m: None, pops=4)
        e.hook(0x52F410, lambda m: None, pops=0)
        e.hook(0x401250, lookup, pops=0)
        e.call(0xAB2EC0, ecx=MODE, args=[CTX])
        i = [("idone", done), ("ifirst", first), ("ftimer", timer), ("ic100", c100), ("ic102", c102), ("ic1a0", c1a0), ("ioutro", found[0]), ("iintro", found[1])]
        rows.append(line(i, [("onext", e.regs["eax"])]))
    return rows


def human_speed_rows(seed=3406, n=1200):
    """0x439400, the human branch: the link's Respot Speed Overwrite above 1 mph, else the post-crash rolling start speed less the lead penalty."""
    r = random.Random(seed)
    rows = []
    THISC = 0x40000000
    for _ in range(n):
        e = Emu()
        LINK, L1, L2, DATA, VI, OUTB = 0x41000000, 0x41001000, 0x41002000, 0x41003000, 0x41004000, 0x41005000
        override = r.choice([0.0, 0.5, 1.0, 1.0001, 70.0, 100.0, rnd_f(r, 0, 150)])
        mph = r.choice([70.0, 70.0, 0.0, rnd_f(r, 0, 200)])
        flag, f44, tw = r.choice([0, 0, 1]), r.choice([0.0, 1.0, rnd_f(r, 0, 30)]), r.choice([0.0, 2.0, rnd_f(r, 0, 5)])
        e.w32(LINK + 4, L1)
        e.w32(L1, L2)
        e.w32(L2, 0x41006000)
        e.w32(0x41006000 + 4, 0x41007000)
        e.wf(DATA + 0x24, override)
        e.wf(ROLLING, mph)
        e.w32(0xD65FF8, 0x42000000)
        e.hook(0x41007000, lambda m: m.regs.__setitem__("eax", DATA), pops=0)
        e.w32(THISC + 0x30, 0x43000000)
        e.wb(VI + 0x41, bytes([flag]))
        e.wf(VI + 0x44, f44)
        e.wf(0xD06758, tw)
        e.call(0x439400, ecx=THISC, args=[LINK, 1.0, 2.0, 3.0, 0, VI, 1, OUTB])
        i = [("foverride", override), ("fmph", mph), ("iflag", flag), ("f44", f44), ("ftw", tw)]
        rows.append(line(i, [("fspeed", e.st0), ("oused", e.rb(OUTB, 1)[0])]))
    return rows


def ai_gate_rows(seed=3407, n=2500):
    """0x43a450: the respot gate of a car without a human (other cars respotted just now, the wreck time, victim of wreckage, the pop-out and pop-in waits, the near-player delay)."""
    r = random.Random(seed)
    rows = []
    NPL = 0x50000000
    for _ in range(n):
        e = Emu()
        graph(e)
        cnt = r.choice([1, 2, 3, 4])
        me = r.randrange(cnt)
        e.w32(ROOT + 0x118, me)
        e.w32(GS + 0x58, cnt)
        e.w32(GS + 0x1C, NPL)
        others = []
        for k in range(cnt):
            rk = ROOT if k == me else NPL + 0x100 + k * 0x100000
            e.w32(NPL + 4 * k, rk)
            st, started, since = r.choice([0, 1, 1, 2, 3]), r.choice([0, 1]), r.choice([5.0, 5.0, 5.0, 4.0, 0.1, 0.2499, 0.25, 0.3, rnd_f(r, 0, 6)])
            if k != me:
                others.append((st, started, since))
                comp_out(e, G_VS, rk + 0x10000, root=rk)
                comp_out(e, G_RESPOT, rk + 0x20000, root=rk)
                e.w32(rk + 0x10000 + 4, st)
                e.wb(rk + 0x20000 + 0xC, bytes([started]))
                e.wf(rk + 0x20000 + 8, since)
        wai = r.choice([2.0, rnd_f(r, 0, 5)])
        e.wf(WRECK_HUMAN, 3.0)
        e.wf(WRECK_AI, wai)
        for a in WRECK_SCALE:
            e.wf(a, 1.0)
        pop_out, pop_in = r.choice([0, 1]), r.choice([0, 1])
        d0, d4, d8 = r.choice([5.0, rnd_f(r, 0, 8)]), r.choice([2.0, rnd_f(r, 0, 4)]), r.choice([3.0, rnd_f(r, 0, 5)])
        e.wb(0xD066DE, bytes([pop_out]))
        e.wb(0xD066DF, bytes([pop_in]))
        e.wf(0xD066E0, d0)
        e.wf(0xD066E4, d4)
        e.wf(0xD066F8, d8)
        vi3e, human = int(r.randrange(10) == 0), int(r.randrange(6) == 0)
        crashcam = r.choice([0, 0, 1])
        t = r.choice([0.0, f32(wai - 0.0001), wai, f32(wai + 0.0001), wai + 1.0, 9.0, 9.0, rnd_f(r, 0, 6)])
        rank = r.choice([0, 1, 2])
        victim = int(r.randrange(8) == 0)
        pc, ps = r.choice([0, 1]), r.choice([0.0, 1.0, d4, 2.0, 20.0, 30.0, f32(d4 * 2.0 + d0), f32(d4 * 2.0 + d0 + 0.0001), rnd_f(r, 0, 12)])
        view = r.choice([0.5, 1.0, 1.0001, 3.0, 3.0, 3.0])
        link = r.choice([0, 0x41234000, 0x41234000])
        near = r.choice([0, 1])
        acc = [r.choice([0.0, 1.0, 2.9999, 3.0, rnd_f(r, 0, 5)]) for _ in range(3)]
        dt = r.choice([f32(1 / 60), f32(1 / 30)])
        pos = [rnd_f(r, -100, 100) for _ in range(3)]
        e.w32(THIS + 0x2C, OUTR)
        e.w32(THIS + 0x30, ROOT)
        e.wf(THIS + 0x70, acc[0])
        e.wf(THIS + 0x74, acc[1])
        e.wf(THIS + 0x80, acc[2])
        inp(e, G_VI, VI)
        inp(e, G_IN2, IN2)
        comp_out(e, G_VS, VSO)
        comp_out(e, G_RANK, RKO)
        comp_out(e, G_PROG, PROG)
        e.wb(VI + 0x3E, bytes([vi3e]))
        e.wb(VI + 0x40, bytes([crashcam]))
        e.wb(IN2 + 0xC, bytes([human]))
        e.wf(VSO + 0xC, t)
        e.w32(RKO + 0x10, rank)
        e.wb(PROG + 0xC, bytes([pc]))
        e.wf(PROG + 0x10, ps)
        for k, v in enumerate(pos):
            e.wf(OUTR + 0x10 + 4 * k, v)
        e.w32(OUTR + 0x34, link)
        e.hook(0x439680, lambda m: m.regs.__setitem__("eax", victim), pops=4)
        e.hook(0x430E50, lambda m: m.fpush(view), pops=0x10)
        e.hook(0x439400, lambda m: m.fpush(12.5), pops=0x20)
        e.hook(0x439800, lambda m: m.regs.__setitem__("eax", near), pops=0x24)
        e.call(0x43A450, ecx=THIS, args=[dt])
        i = [("icnt", cnt), ("ime", me), ("fwai", wai), ("ipopout", pop_out), ("ipopin", pop_in), ("fd0", d0), ("fd4", d4), ("fd8", d8), ("ivi3e", vi3e), ("ihuman", human),
             ("icrashcam", crashcam), ("ft", t), ("irank", rank), ("ivictim", victim), ("ipc", pc), ("fps", ps), ("fview", view), ("ilink", int(link != 0)), ("inear", near),
             ("facc0", acc[0]), ("facc1", acc[1]), ("facc2", acc[2]), ("fdt", dt)]
        for k, (st, started, since) in enumerate(others):
            i += [("ost%d" % k, st), ("ostarted%d" % k, started), ("fsince%d" % k, since)]
        o = [("ogo", e.regs["eax"] & 0xFF), ("facc0", e.rf(THIS + 0x70)), ("facc1", e.rf(THIS + 0x74)), ("facc2", e.rf(THIS + 0x80))]
        rows.append(line(i, o))
    return rows


FILES = {
    "wrecktime": wreck_time_rows,
    "humandue": human_due_rows,
    "rider": rider_rows,
    "forced": forced_rows,
    "newcrash": new_crash_next_rows,
    "humanspeed": human_speed_rows,
    "aigate": ai_gate_rows,
}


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
