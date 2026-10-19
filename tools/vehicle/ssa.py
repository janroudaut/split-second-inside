"""SSA lifter for straight-line (or path-chosen) x87/SSE code, built on the interpreter `emu.py`.

    ssa.py 0xFUNC  name=0xADDR[,size] ...  [--ecx=name] [--path=1,0,1] [--args=a,b,c]

Memory regions named on the command line hold symbolic floats: reading `region[off]` yields the leaf `region[0xOFF]`.
Every float operation builds an expression node; at the end the stores to symbolic regions are printed as SSA lines in
evaluation order, with shared sub-expressions named `tN`. Branches on symbolic values consume `--path` decisions
(1 = taken) and are reported. Output is binary32 arithmetic in the operand order of the code.
"""
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import emu as E  # noqa: E402


class Ex:
    __slots__ = ("op", "args", "name", "n")
    _ids = 0

    def __init__(self, op, *args, name=None):
        self.op, self.args, self.name = op, args, name
        self.n = Ex._ids
        Ex._ids += 1

    def __add__(s, o): return Ex("+", s, lift(o))
    def __radd__(s, o): return Ex("+", lift(o), s)
    def __sub__(s, o): return Ex("-", s, lift(o))
    def __rsub__(s, o): return Ex("-", lift(o), s)
    def __mul__(s, o): return Ex("*", s, lift(o))
    def __rmul__(s, o): return Ex("*", lift(o), s)
    def __truediv__(s, o): return Ex("/", s, lift(o))
    def __rtruediv__(s, o): return Ex("/", lift(o), s)
    def __neg__(s): return Ex("neg", s)
    def __abs__(s): return Ex("abs", s)
    def __float__(s): raise TypeError("symbolic value used as a number: " + show(s))
    def __lt__(s, o): raise TypeError("compare")
    __gt__ = __le__ = __ge__ = __lt__


def lift(x):
    return x if isinstance(x, Ex) else Ex("const", float(x))


def show(e):
    if e.op == "leaf":
        return e.name
    if e.op == "const":
        return repr(e.args[0])
    if e.op in ("+", "-", "*", "/"):
        return "(%s %s %s)" % (show(e.args[0]), e.op, show(e.args[1]))
    return "%s(%s)" % (e.op, ", ".join(show(a) for a in e.args))


_f32 = E.f32


def f32(x):
    return x if isinstance(x, Ex) else _f32(x)


E.f32 = f32
_orig_sqrt, _orig_sin, _orig_cos, _orig_atan2 = math.sqrt, math.sin, math.cos, math.atan2


class NeedDecision(RuntimeError):
    def __init__(self, a, b):
        super().__init__("branch needs a --path decision: compare %s ? %s" % (show(lift(a)), show(lift(b))))
        self.a, self.b = lift(a), lift(b)


class SymEmu(E.Emu):
    def __init__(self, regions, path=()):
        super().__init__()
        self.regions = regions        # name -> (base, size)
        self.sym = {}                 # addr -> Ex (4-byte float cells)
        self.path = list(path)
        self.decisions = []
        self.order = []               # stores in order

    def region_of(self, a):
        for n, (b, sz) in self.regions.items():
            if b <= a < b + sz:
                return n, a - b
        return None

    def rf(self, a):
        if a in self.sym:
            return self.sym[a]
        r = self.region_of(a)
        if r:
            return Ex("leaf", name="%s[0x%x]" % r)
        return super().rf(a)

    def wf(self, a, v):
        if isinstance(v, Ex):
            self.sym[a] = v
            self.order.append(a)
        else:
            self.sym.pop(a, None)
            super().wf(a, v)

    def xs(self, name):
        v = getattr(self, "_xsym", {}).get(name)
        return v if v is not None else super().xs(name)

    def xset(self, name, v):
        if not hasattr(self, "_xsym"):
            self._xsym = {}
        if isinstance(v, Ex):
            self._xsym[name] = v
        else:
            self._xsym.pop(name, None)
            super().xset(name, v)

    def xmm_copy(self, d, s):
        sy = getattr(self, "_xsym", {})
        if s in sy:
            self._xsym[d] = sy[s]
        else:
            sy.pop(d, None)

    def fcmp(self, a, b):
        if isinstance(a, Ex) or isinstance(b, Ex):
            if not self.path:
                raise NeedDecision(a, b)
            d = self.path.pop(0)
            self.decisions.append((show(lift(a)), show(lift(b)), d))
            self.__dict__.setdefault("dec_ex", []).append((lift(a), lift(b), d))
            # decision d=1 means the *fall-through-or-taken* is chosen by the caller of the jcc; encode as an ordering
            if d == 0:
                self.zf = self.pf = self.cf = 0     # a > b
            elif d == 1:
                self.zf = self.pf = 0               # a < b
                self.cf = 1
            elif d == 2:
                self.zf = 1
                self.pf = self.cf = 0
            else:                                   # unordered
                self.zf = self.pf = self.cf = 1
            return
        super().fcmp(a, b)

    def _int_mov(self, i):
        """32-bit `mov` between registers and symbolic float cells keeps the cell symbolic (register copies of a float: the solver copies accumulator words that way)."""
        rs = self.__dict__.setdefault("_rsym", {})
        o = i.operands
        if len(o) != 2 or o[0].size != 4:
            return False
        d, s = o
        if d.type == E.X.X86_OP_REG and s.type == E.X.X86_OP_MEM:
            a = self.ea(s)
            nm = self.md.reg_name(d.reg)
            if a in self.sym or self.region_of(a):
                rs[nm] = self.rf(a)
            else:
                rs.pop(nm, None)
            return False  # still execute the concrete load
        if d.type == E.X.X86_OP_MEM and s.type == E.X.X86_OP_REG:
            nm = self.md.reg_name(s.reg)
            a = self.ea(d)
            if nm in rs:
                self.wf(a, rs[nm])
            else:
                self.sym.pop(a, None)
            return False
        if d.type == E.X.X86_OP_REG and s.type == E.X.X86_OP_REG:
            nm, sn = self.md.reg_name(d.reg), self.md.reg_name(s.reg)
            if sn in rs:
                rs[nm] = rs[sn]
            else:
                rs.pop(nm, None)
        return False

    def step(self, i, eip):
        mn = i.mnemonic
        rs = self.__dict__.setdefault("_rsym", {})
        if mn == "mov":
            self._int_mov(i)
        elif rs and i.operands and i.operands[0].type == E.X.X86_OP_REG and mn not in ("cmp", "test", "push"):
            rs.pop(self.md.reg_name(i.operands[0].reg), None)
        # xmm register copies (movaps/movss reg,reg) keep symbolic lane 0
        if mn in ("movaps", "movss", "movups") and len(i.operands) == 2 and all(o.type == E.X.X86_OP_REG for o in i.operands):
            d, s = (self.md.reg_name(o.reg) for o in i.operands)
            if mn == "movss" or mn == "movaps" or mn == "movups":
                r = super().step(i, eip)
                self.xmm_copy(d, s)
                return r
        if mn in ("movss", "movaps", "movups") and i.operands[0].type == E.X.X86_OP_MEM and mn == "movss":
            # store of an xmm lane
            s = self.md.reg_name(i.operands[1].reg)
            v = self.xs(s)
            self.wf(self.ea(i.operands[0]), v)
            return i.address + i.size
        if mn == "movss" and i.operands[1].type == E.X.X86_OP_MEM:
            d = self.md.reg_name(i.operands[0].reg)
            v = self.rf(self.ea(i.operands[1]))
            if isinstance(v, Ex):
                self.xset(d, v)
                self.xmm[d][4:] = bytes(12)
            else:
                super().step(i, eip)
                getattr(self, "_xsym", {}).pop(d, None)
            return i.address + i.size
        if mn in ("addss", "subss", "mulss", "divss") and i.operands[0].type == E.X.X86_OP_REG:
            d = self.md.reg_name(i.operands[0].reg)
            a = self.xs(d)
            o = i.operands[1]
            b = self.xs(self.md.reg_name(o.reg)) if o.type == E.X.X86_OP_REG else self.rf(self.ea(o))
            if isinstance(a, Ex) or isinstance(b, Ex):
                f = {"addss": lambda x, y: lift(x) + y, "subss": lambda x, y: lift(x) - y, "mulss": lambda x, y: lift(x) * y, "divss": lambda x, y: lift(x) / y}[mn]
                self.xset(d, f(a, b))
                return i.address + i.size
        if mn in ("comiss", "ucomiss"):
            a = self.xs(self.md.reg_name(i.operands[0].reg))
            o = i.operands[1]
            b = self.xs(self.md.reg_name(o.reg)) if o.type == E.X.X86_OP_REG else self.rf(self.ea(o))
            self.fcmp(a, b)
            return i.address + i.size
        if mn == "xorps" and i.operands[0].type == E.X.X86_OP_REG and i.operands[1].type == E.X.X86_OP_REG and i.operands[0].reg == i.operands[1].reg:
            d = self.md.reg_name(i.operands[0].reg)
            getattr(self, "_xsym", {}).pop(d, None)
        return super().step(i, eip)

    def fpu(self, i, mn, ops):
        if mn == "fsqrt" and isinstance(self.st[0], Ex):
            self.st[0] = Ex("sqrt", self.st[0])
            return
        if mn in ("fsin", "fcos") and isinstance(self.st[0], Ex):
            self.st[0] = Ex(mn[1:], self.st[0])
            return
        if mn == "fchs" and isinstance(self.st[0], Ex):
            self.st[0] = Ex("neg", self.st[0])
            return
        if mn == "fabs" and isinstance(self.st[0], Ex):
            self.st[0] = Ex("abs", self.st[0])
            return
        if mn == "fpatan" and (isinstance(self.st[0], Ex) or isinstance(self.st[1], Ex)):
            r = Ex("atan2", lift(self.st[1]), lift(self.st[0]))
            self.fpop()
            self.st[0] = r
            return
        super().fpu(i, mn, ops)


def emit(emu, names):
    """Print the symbolic stores as SSA, sharing sub-expressions that occur more than once."""
    uses = {}

    def count(e):
        if e.op in ("leaf", "const"):
            return
        uses[id(e)] = uses.get(id(e), 0) + 1
        if uses[id(e)] == 1:
            for a in e.args:
                count(a)
    stores = [(a, emu.sym[a]) for a in dict.fromkeys(emu.order) if a in emu.sym]
    for _, e in stores:
        count(e)
    named, lines = {}, []

    def render(e, top=False):
        if e.op in ("leaf", "const"):
            return show(e)
        if id(e) in named:
            return named[id(e)]
        args = [render(a) for a in e.args]
        if e.op in ("+", "-", "*", "/"):
            s = "(%s %s %s)" % (args[0], e.op, args[1])
        else:
            s = "%s(%s)" % (e.op, ", ".join(args))
        if uses.get(id(e), 0) > 1 and not top:
            t = "t%d" % len(named)
            named[id(e)] = t
            lines.append("  %s = %s" % (t, s))
            return t
        return s
    out = []
    for a, e in stores:
        r = emu.region_of(a)
        s = render(e, top=True)
        if r and s == "%s[0x%x]" % r:
            continue
        out.append("  %s[0x%x] = %s" % (r[0], r[1], s) if r else "  mem[0x%x] = %s" % (a, s))
    print("\n".join(lines + out))
    for d in emu.decisions:
        print("  branch:", d)


def main():
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("func")
    ap.add_argument("regions", nargs="*", help="name=0xBASE:size")
    ap.add_argument("--ecx", default=None)
    ap.add_argument("--args", default="")
    ap.add_argument("--path", default="")
    ns = ap.parse_args()
    regions = {}
    for r in ns.regions:
        n, rest = r.split("=")
        base, size = rest.split(":")
        regions[n] = (int(base, 16), int(size, 16))
    em = SymEmu(regions, [int(x) for x in ns.path.split(",") if x])
    args = []
    for a in [x for x in ns.args.split(",") if x]:
        args.append(regions[a][0] if a in regions else int(a, 16))
    ecx = regions[ns.ecx][0] if ns.ecx else None
    em.call(int(ns.func, 16), ecx=ecx, args=args)
    emit(em, regions)


if __name__ == "__main__":
    main()
