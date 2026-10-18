"""Symbolic path explorer for the chase camera code: prints, per feasible path, the branch decisions and the stores as formulas.

    python3 chase_lift.py 0xFUNC [options]      (library use: lift(...))
Memory regions hold symbolic floats: subj[0x..] (the subject snapshot), st[0x..] (the camera object, offsets from `this`),
d[0x..] (cChaseCameraData), out[0x..] (the Tripod camera), arg<k> (float stack arguments). Integers and pointers stay concrete.
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import ssa  # noqa: E402
import chase_oracle as C  # noqa: E402
E_rf = ssa.E.Emu.rf


TMP = 0x44000000


class LiftEmu(ssa.SymEmu):
    def __init__(self, regions, path=()):
        super().__init__(regions, path)
        self.dec_ex = []
        self.cw = set()

    def wf(self, a, v):
        if isinstance(v, ssa.Ex):
            self.cw.discard(a)
        else:
            self.cw.add(a)
        super().wf(a, v)

    def rf(self, a):
        if a in self.cw and a not in self.sym:
            return E_rf(self, a)
        return super().rf(a)

    def step(self, i, eip):
        self._eip = eip
        ops = i.operands
        mn = i.mnemonic
        if not hasattr(self, "rsym"):
            self.rsym = {}
        X = ssa.E.X
        if mn == "mov" and len(ops) == 2 and ops[0].type == X.X86_OP_REG and ops[1].type == X.X86_OP_MEM and ops[1].size == 4:
            a = self.ea(ops[1])
            if a in self.sym and isinstance(self.sym[a], ssa.Ex):
                r = self.md.reg_name(ops[0].reg)
                bits = int.from_bytes(self.rb(a, 4), "little")
                self.setreg(r, bits)
                self.rsym[r] = self.sym[a]
                return i.address + i.size
        if mn == "mov" and len(ops) == 2 and ops[0].type == X.X86_OP_MEM and ops[1].type == X.X86_OP_REG and ops[0].size == 4:
            r = self.md.reg_name(ops[1].reg)
            if r in self.rsym:
                a = self.ea(ops[0])
                self.sym[a] = self.rsym[r]
                self.order.append(a)
                return i.address + i.size
        if ops and ops[0].type == X.X86_OP_REG and mn not in ("cmp", "test", "push"):
            self.rsym.pop(self.md.reg_name(ops[0].reg), None)
        if mn in ("and", "xor") and len(ops) == 2 and ops[0].type == ssa.E.X.X86_OP_MEM and ops[1].type in (ssa.E.X.X86_OP_IMM, ssa.E.X.X86_OP_REG):
            a = self.ea(ops[0])
            imm = (ops[1].imm if ops[1].type == ssa.E.X.X86_OP_IMM else self.getreg(self.md.reg_name(ops[1].reg))) & 0xFFFFFFFF
            if a in self.sym and isinstance(self.sym[a], ssa.Ex):
                if mn == "and" and imm == 0x7FFFFFFF:
                    self.sym[a] = ssa.Ex("abs", self.sym[a])
                    self.order.append(a)
                    return i.address + i.size
                if mn == "xor" and imm == 0x80000000:
                    self.sym[a] = ssa.Ex("neg", self.sym[a])
                    self.order.append(a)
                    return i.address + i.size
                raise RuntimeError("integer op on a symbolic float at %x: %s %s" % (eip, mn, i.op_str))
        return super().step(i, eip)

    def get(self, op, size=None):
        if op.type == ssa.E.X.X86_OP_MEM and (size or op.size) == 4:
            a = self.ea(op)
            if a in self.sym and isinstance(self.sym[a], ssa.Ex):
                raise RuntimeError("integer read of a symbolic float at %x (eip %x)" % (a, getattr(self, "_eip", 0)))
        return super().get(op, size)

    def fpu(self, i, mn, ops):
        if mn == "fptan" and isinstance(self.st[0], ssa.Ex):
            self.st[0] = ssa.Ex("tan", self.st[0])
            self.fpush(1.0)
            return
        super().fpu(i, mn, ops)

    def fcmp(self, a, b):
        if not (isinstance(a, ssa.Ex) or isinstance(b, ssa.Ex)):
            return super(ssa.SymEmu, self).fcmp(a, b)
        if not self.path:
            raise RuntimeError("branch needs a decision")
        d = self.path.pop(0)
        self.dec_ex.append((a, b, d, ssa.Ex._ids))
        self.decisions.append((None, None, d))
        if d == 0:
            self.zf = self.pf = self.cf = 0
        elif d == 1:
            self.zf = self.pf = 0
            self.cf = 1
        else:
            self.zf = 1
            self.pf = self.cf = 0


def make(path, concrete=None):
    regions = {"subj": (C.SUBJ, 0x200), "st": (C.CAM, 0x500), "d": (C.DATA, 0xB00), "out": (C.OUT, 0x80), "tmp": (TMP, 0x400)}
    em = LiftEmu(regions, path)
    em.w32(C.CAM, 0xC5AE50)
    em.w32(C.CAM + 4, C.OUT)
    em.w32(C.CAM + 0x12C, C.DATA)
    em.w32(C.CAM + 0x130, C.SUBJ)
    em.w32(C.CAM + 0xAC, C.SUBJ)
    em.w32(C.SUBJ, C.SUBJ_VT)
    em.hook(0x7D8120, lambda e: None, pops=0)
    em.hook(0x757E40, lambda e: e.fpush(ssa.Ex("acos", ssa.lift(e.fpop()))), pops=0)
    em.hook(0x758980, lambda e: e.fpush(ssa.Ex("asin", ssa.lift(e.fpop()))), pops=0)
    def curve(e):
        c, x = e.regs["ecx"], e.rf(e.regs["esp"])
        reg = "d[0x%x]" % (c - C.DATA) if C.DATA <= c < C.DATA + 0xB00 else "c0x%x" % c
        e.fpush(ssa.Ex("curve", ssa.Ex("leaf", name=reg), ssa.lift(x)))
    em.hook(0x579220, curve, pops=4)
    for a, v in (concrete or {}).items():
        if isinstance(v, bytes):
            em.wb(a, v)
        else:
            em.w32(a, v)
    return em


def invoke(em, addr, ecx=None, args=()):
    """args: ('f', name) symbolic float | ('p', value) pointer or int."""
    syms = []
    for kind, v in reversed(args):
        em.push(0 if kind == "f" else v)
        if kind == "f":
            syms.append((em.regs["esp"], v))
    for a, n in syms:
        em.sym[a] = ssa.Ex("leaf", name=n)
    if ecx is not None:
        em.regs["ecx"] = ecx
    em.push(0xDEAD0000)
    em.run(addr, 20000)


class Need(Exception):
    pass


def explore(addr, ecx=None, args=(), concrete=None, maxdec=14, ret=False, limit=64, progress=False):
    """Depth-first over the branch decisions; returns [(decisions, lines)]."""
    leaves, stack = [], [[]]
    while stack and len(leaves) < limit:
        path = stack.pop()
        em = make(path, concrete)
        try:
            invoke(em, addr, ecx, args)
        except RuntimeError as ex:
            if len(path) < maxdec:
                stack.append(path + [1])
                stack.append(path + [0])
            continue
        except Exception as ex:  # noqa: BLE001
            leaves.append((path, ["!! %s" % ex]))
            continue
        import io
        import contextlib
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            ssa.emit(em, em.regions)
        lines = buf.getvalue().splitlines()
        if ret and em.st:
            lines.append("  return st0 = %s" % ssa.show(ssa.lift(em.st[0])))
        leaves.append((em.decisions, lines))
        if progress:
            show([leaves[-1]])
            sys.stdout.flush()
    return leaves


def show(leaves):
    for dec, lines in leaves:
        print("--- path (%d decisions)" % len(dec))
        for d in dec:
            if isinstance(d, tuple):
                print("   if %s %s %s" % (d[0], {0: ">", 1: "<", 2: "=="}[d[2]], d[1]))
        print("\n".join(lines))


if __name__ == "__main__":
    pass


def follow(addr, path, ecx=None, args=(), concrete=None, ret=False):
    """Runs one path; prints the next undecided compare, or the result when the function returns."""
    em = make(list(path), concrete)
    try:
        invoke(em, addr, ecx, args)
    except RuntimeError as ex:
        print("NEXT:", str(ex).split("compare", 1)[-1].strip())
        return None
    import io
    import contextlib
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        ssa.emit(em, em.regions)
    for d in em.decisions:
        print("   if %s %s %s" % (d[0], {0: ">", 1: "<", 2: "=="}[d[2]], d[1]))
    print("\n".join(l for l in buf.getvalue().splitlines() if not l.strip().startswith("branch:")))
    if ret and em.st:
        print("  return st0 =", ssa.show(ssa.lift(em.st[0])))
    return em


def auto(addr, path=(), default=1, ecx=None, args=(), concrete=None, ret=False, maxdec=40):
    """Runs one path (undecided compares take `default`: 0 greater, 1 less, 2 equal); prints decisions, temporaries and stores."""
    path = list(path)
    while True:
        em = make(list(path), concrete)
        try:
            invoke(em, addr, ecx, args)
            break
        except RuntimeError:
            if len(path) >= maxdec:
                print("too many decisions")
                return None
            path.append(default)
    r = ssa.lift(em.st[0]) if ret and em.st else None
    print("\n".join(lines(em, em.dec_ex, r)))
    return em


def report(em, ret=False):
    """CSE-aware dump: temporaries t<N>, the decisions in order, the stores."""
    roots = []
    stores = [(a, em.sym[a]) for a in dict.fromkeys(em.order) if a in em.sym]
    for _, e in stores:
        roots.append(e)
    dec = []
    for a, b, d in em.decisions:
        dec.append((a, b, d))
    exprs = {}
    # decisions hold printed strings; recompute expressions from the recorded Ex pairs
    return stores


def lines(em, decisions_ex, ret_expr=None):
    uses = {}

    def count(e):
        if e.op in ("leaf", "const"):
            return
        uses[id(e)] = uses.get(id(e), 0) + 1
        if uses[id(e)] == 1:
            for a in e.args:
                count(a)
    stores = [(a, em.sym[a]) for a in dict.fromkeys(em.order) if a in em.sym]
    allroots = [e for _, e in stores] + [x for pair in decisions_ex for x in pair[:2]] + ([ret_expr] if ret_expr is not None else [])
    for e in allroots:
        if isinstance(e, ssa.Ex):
            count(e)
    named, out = {}, []

    def render(e, top=False):
        if not isinstance(e, ssa.Ex):
            return repr(e)
        if e.op in ("leaf", "const"):
            return ssa.show(e)
        if id(e) in named:
            return named[id(e)]
        args = [render(a) for a in e.args]
        s = "(%s %s %s)" % (args[0], e.op, args[1]) if e.op in ("+", "-", "*", "/") else "%s(%s)" % (e.op, ", ".join(args))
        if uses.get(id(e), 0) > 1 and not top:
            t = "t%d" % len(named)
            named[id(e)] = t
            out.append("  %s = %s" % (t, s))
            return t
        return s
    body = []
    for i, (a, b, d, *_) in enumerate(decisions_ex):
        body.append("  [%d] %s %s %s" % (i, render(ssa.lift(a), True), {0: ">", 1: "<", 2: "=="}[d], render(ssa.lift(b), True)))
    for a, e in stores:
        r = em.region_of(a)
        sv = render(e, True)
        if r and sv == "%s[0x%x]" % r:
            continue
        body.append("  %s = %s" % (("%s[0x%x]" % r) if r else "mem[0x%x]" % a, sv))
    if ret_expr is not None:
        body.append("  return %s" % render(ssa.lift(ret_expr), True))
    return out + body
