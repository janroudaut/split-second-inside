"""Straight-line symbolic trace of the original chase camera update, for reading the code.

    chase_ssa.py <scenario> <frame> [--entry=0xADDR] [--stop=0xADDR]

The scenario is replayed concretely on the interpreter up to `frame`; that frame's call is then repeated symbolically on a copy of
the memory, with the branch decisions of the concrete run (per instruction address and occurrence). The subject, the camera object,
the data and the output camera are symbolic leaves (named by field), pointers and integers stay concrete. Prints the temporaries
(three-address code in evaluation order), the decisions and the final stores.
"""
import copy
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(HERE)), "tools/vehicle"))
import chase_golden as G  # noqa: E402
import chase_lift as L  # noqa: E402
import chase_oracle as C  # noqa: E402
import ssa  # noqa: E402

SUBJ_NAMES = {}
for name, off, n, kind in G.FIELDS:
    for i in range(n):
        SUBJ_NAMES[off + 4 * i] = name if n == 1 else "%s.%s" % (name, "xyz"[i])
DATA_NAMES = {}
for ln in open(os.path.join(C.ROOT, "analysis/chase-camera-registry.tsv")).read().splitlines()[1:]:
    g, idx, leaf, off, kind = ln.split("\t")[:5]
    DATA_NAMES[int(off, 16)] = "%s.%s" % (g.replace("/", "."), leaf.replace(" ", "_").split("(")[0].rstrip("_"))


class Recorder(C.Chase):
    def __init__(self, *a, **k):
        super().__init__(*a, **k)
        self.log = []
        self._eip = 0

    def step(self, i, eip):
        self._eip = eip
        return super().step(i, eip)

    def fcmp(self, a, b):
        super().fcmp(a, b)
        o = 2 if self.zf else (1 if self.cf else 0)
        self.log.append((self._eip, o))


class Sym(L.LiftEmu):
    watch = None

    def wb(self, a, data):
        if self.watch is not None and self.watch <= a < self.watch + 4:
            print("write to ret slot %x by %x data=%s" % (a, self._eip, bytes(data).hex()), file=sys.stderr)
        super().wb(a, data)

    def __init__(self, regions, decisions):
        super().__init__(regions, [])
        self.seq = []
        self.by_eip = {}
        for eip, o in decisions:
            self.by_eip.setdefault(eip, []).append(o)
        self.seen = {}
        self._eip = 0

    def step(self, i, eip):
        self._eip = eip
        self.seq.append(eip)
        self.hist = (getattr(self, "hist", []) + [(eip, i.mnemonic, i.op_str)])[-25:]
        if i.mnemonic == 'call' and i.op_str == '0xaaceb0':
            self.watch = self.regs['esp'] - 4
        if i.mnemonic in ('call', 'ret'):
            self.calls = (getattr(self, 'calls', []) + [(eip, i.mnemonic, i.op_str, self.regs['esp'])])[-14:]
        if eip < 0x400000 and not getattr(self, 'dumped', False):
            self.dumped = True
            for h in self.calls: print('  call/ret %x %s %s esp=%x' % h, file=sys.stderr)
            raise SystemExit
        return super().step(i, eip)

    def fcmp(self, a, b):
        k = self.seen.get(self._eip, 0)
        self.seen[self._eip] = k + 1
        if isinstance(a, ssa.Ex) or isinstance(b, ssa.Ex):
            d = self.by_eip[self._eip][k]
            self.path = [d]
        super().fcmp(a, b)


def trace(scen, frame, tag="real", entry=C.UPDATE, stop=None):
    frames = G.scenarios()[scen]
    txt = open(G.REAL).read() if tag == "real" else G.perturbed_params()
    e = Recorder(txt)
    S = C.SUBJ

    def put(f):
        for name, off, n, kind in G.FIELDS:
            v = f[name]
            v = (v,) if n == 1 else v
            for i in range(n):
                if kind == "f":
                    e.wf(S + off + 4 * i, v[i])
                elif kind == "i":
                    e.w32(S + off + 4 * i, v[i])
                else:
                    e.wb(S + off + i, bytes([v[i]]))
    put(frames[0][1])
    e.call(C.RESET, ecx=C.CAM, limit=2000000)
    for k in range(frame):
        put(frames[k][1])
        e.call(C.UPDATE, ecx=C.CAM, args=[G.f32(frames[k][0])], limit=2000000)
    put(frames[frame][1])
    e.log = []
    e.tracing = True
    cseq = []
    e.trace = lambda em, i: cseq.append(i.address)
    snap = copy.deepcopy(e.pages)
    esp = e.regs["esp"]
    dt = G.f32(frames[frame][0])
    e.call(entry, ecx=C.CAM, args=[dt], limit=2000000)
    concrete_out = [e.rf(C.OUT + o) for o in (4, 8, 0xC, 0x14, 0x18, 0x1C, 0x24, 0x28, 0x2C, 0x34, 0x38, 0x3C, 0x44, 0x48)]
    e.trace = None
    decisions = e.log
    regions = {"subj": (C.SUBJ, 0x200), "st": (C.CAM, 0x500), "d": (C.DATA, 0xB00), "out": (C.OUT, 0x80), "tmp": (L.TMP, 0x400)}
    s = Sym(regions, decisions)
    s.pages = snap
    s.regs["esp"] = esp
    s.hook(0x7D8120, lambda em: None, pops=0)
    s.hook(0x757E40, lambda em: em.fpush(ssa.Ex("acos", ssa.lift(em.fpop()))), pops=0)
    s.hook(0x758980, lambda em: em.fpush(ssa.Ex("asin", ssa.lift(em.fpop()))), pops=0)
    s.hook(0xA87B90, lambda em: None, pops=0x14)

    def curve(em):
        c, x = em.regs["ecx"], em.rf(em.regs["esp"])
        reg = "d[0x%x]" % (c - C.DATA) if C.DATA <= c < C.DATA + 0xB00 else "c0x%x" % c
        em.fpush(ssa.Ex("curve", ssa.Ex("leaf", name=reg), ssa.lift(x)))
    s.hook(0x579220, curve, pops=4)

    def fbm(em):
        sp = em.regs["esp"]
        em.fpush(ssa.Ex("fbm", ssa.lift(em.rf(sp)), ssa.lift(em.rf(sp + 4)), ssa.Ex("const", float(em.r32(sp + 8)))))
    s.hook(0x57A330, fbm, pops=0)
    s.push(0)
    s.sym[s.regs["esp"]] = ssa.Ex("leaf", name="dt")
    s.regs["ecx"] = C.CAM
    s.push(0xDEAD0000)
    if stop:
        s.stops.add(stop)
    try:
        s.run(entry, 5000000)
    except (StopIteration, SystemExit):
        hooked = [(0x579220, 0x5792a0), (0x57A140, 0x57A21F), (0x57A290, 0x57A4A0), (0x757E40, 0x757F40), (0x758980, 0x758A80), (0x764000, 0x766800), (0x7D8120, 0x7D8122), (0xA87B90, 0xA883C4)]
        cseq = [a for a in cseq if not any(lo <= a < hi for lo, hi in hooked)]
        n = next((k for k, (a, b) in enumerate(zip(cseq, s.seq)) if a != b), None)
        print("first divergence at step", n, "concrete %x symbolic %x" % (cseq[n], s.seq[n]) if n is not None else "none", file=sys.stderr)
        if n is not None:
            print("concrete context:", [hex(x) for x in cseq[max(0, n - 12):n + 3]], file=sys.stderr)
        raise SystemExit
    except Exception:
        print("decode failed; last eip %x esp %x" % (s._eip, s.regs["esp"]), file=sys.stderr)
        for h in s.hist:
            print("  %x %s %s" % h, file=sys.stderr)
        raise
    s.snap, s.dt, s.concrete_out = snap, dt, concrete_out
    return s, decisions


def name_leaf(n):
    import re
    m = re.fullmatch(r"(subj|st|d|out|tmp)\[0x([0-9a-f]+)\]", n)
    if not m:
        return n
    off = int(m.group(2), 16)
    if m.group(1) == "subj":
        return "S." + SUBJ_NAMES.get(off, "0x%x" % off)
    if m.group(1) == "d":
        return "D." + DATA_NAMES.get(off, "0x%x" % off)
    return "%s[0x%x]" % (m.group(1), off)


def render(s, only_regions=("st", "out")):
    uses = {}

    def count(e):
        if not isinstance(e, ssa.Ex) or e.op in ("leaf", "const"):
            return
        uses[id(e)] = uses.get(id(e), 0) + 1
        if uses[id(e)] == 1:
            for a in e.args:
                count(a)
    stores = [(a, s.sym[a]) for a in dict.fromkeys(s.order) if a in s.sym]
    stores = [(a, e) for a, e in stores if (s.region_of(a) or ("",))[0] in only_regions]
    for _, e in stores:
        count(e)
    for a, b, d, *_ in s.dec_ex:
        count(a)
        count(b)
    named, out = {}, []

    def r(e):
        if not isinstance(e, ssa.Ex):
            return repr(e)
        if e.op == "leaf":
            return name_leaf(e.name)
        if e.op == "const":
            return "%g" % e.args[0]
        if id(e) in named:
            return named[id(e)]
        args = [r(a) for a in e.args]
        txt = "(%s %s %s)" % (args[0], e.op, args[1]) if e.op in ("+", "-", "*", "/") else "%s(%s)" % (e.op, ", ".join(args))
        if uses.get(id(e), 0) > 1:
            t = "t%d" % len(named)
            named[id(e)] = t
            out.append("%s = %s" % (t, txt))
            return t
        return txt
    body = []
    for i, (a, b, d, *_) in enumerate(s.dec_ex):
        body.append("# [%d] %s %s %s" % (i, r(ssa.lift(a)), {0: ">", 1: "<", 2: "=="}[d], r(ssa.lift(b))))
    for a, e in stores:
        reg = s.region_of(a)
        body.append("%s[0x%x] = %s" % (reg[0], reg[1], r(e)))
    return out, body


if __name__ == "__main__":
    scen, frame = sys.argv[1], int(sys.argv[2])
    entry = C.UPDATE
    stop = None
    for a in sys.argv[3:]:
        if a.startswith("--entry="):
            entry = int(a[8:], 16)
        if a.startswith("--stop="):
            stop = int(a[7:], 16)
    s, dec = trace(scen, frame, entry=entry, stop=stop)
    tmp, body = render(s)
    print("\n".join(tmp))
    print("\n".join(body))


def evaluator(pages, dt):
    """Numeric value of an Ex node with the memory snapshot `pages` (curves and fbm approximated: fbm = 0)."""
    import math
    import struct
    cache = {}

    def mem(a):
        pg = pages.get(a >> 12)
        if pg is None:
            return 0.0
        return struct.unpack_from("<f", pg, a & 4095)[0]

    def curve(addr, x):
        def r32(a):
            pg = pages[a >> 12]
            return struct.unpack_from("<I", pg, a & 4095)[0]
        n = r32(addr + 8)
        xmax = mem(addr + 0x10)
        step = mem(addr + 0x14)
        inv = mem(addr + 0x18)
        sc = mem(addr + 0x1C)
        vals = [mem(addr + 0x20 + 4 * i) for i in range(n)]
        if x <= 0:
            return vals[0] * sc
        if x >= xmax:
            return vals[-1] * sc
        i = int(inv * x)
        if i >= n - 1:
            return vals[-1] * sc
        return ((vals[i + 1] - vals[i]) * (x - i * step) * inv + vals[i]) * sc

    def ev(e):
        if not isinstance(e, ssa.Ex):
            return float(e)
        k = id(e)
        if k in cache:
            return cache[k]
        op = e.op
        if op == "const":
            v = e.args[0]
        elif op == "leaf":
            if e.name == "dt":
                v = dt
            else:
                m = __import__("re").fullmatch(r"(subj|st|d|out|tmp)\[0x([0-9a-f]+)\]", e.name)
                base = {"subj": C.SUBJ, "st": C.CAM, "d": C.DATA, "out": C.OUT, "tmp": L.TMP}[m.group(1)]
                v = mem(base + int(m.group(2), 16))
        else:
            a = [ev(x) for x in e.args]
            if op == "+": v = a[0] + a[1]
            elif op == "-": v = a[0] - a[1]
            elif op == "*": v = a[0] * a[1]
            elif op == "/": v = a[0] / a[1] if a[1] != 0 else float("inf")
            elif op == "neg": v = -a[0]
            elif op == "abs": v = abs(a[0])
            elif op == "sqrt": v = math.sqrt(a[0]) if a[0] >= 0 else float("nan")
            elif op in ("sin", "cos", "tan"): v = getattr(math, op)(a[0])
            elif op == "acos": v = math.acos(max(-1, min(1, a[0])))
            elif op == "asin": v = math.asin(max(-1, min(1, a[0])))
            elif op == "atan2": v = math.atan2(a[0], a[1])
            elif op == "curve":
                nm = e.args[0].name
                m = __import__("re").fullmatch(r"d\[0x([0-9a-f]+)\]", nm)
                v = curve(C.DATA + int(m.group(1), 16), a[1])
            elif op == "fbm": v = 0.0
            else:
                raise KeyError(op)
        v = struct.unpack("<f", struct.pack("<f", v))[0] if v == v and abs(v) < 3e38 else v
        cache[k] = v
        return v
    return ev
