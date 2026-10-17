"""Symbolic transcription of straight-line x87/SSE code: symx.py 0xFUNC [alias=reg ...] [--from 0xA] [--to 0xB]

Every basic block is executed symbolically (registers, the x87 stack and stack locals hold expression
strings); the output lists stores to memory, calls with their arguments, and the branch condition.
State is reset at every jump target. Calls: a direct callee that ends in `ret N` pops N bytes; an
indirect call pops what was pushed since the previous call. Aliases (esi=veh ebx=body) only rename
the base register in printed addresses.
"""
import argparse
import re
import capstone
from capstone import x86_const as X
from disasm import function_size, load, read, f32, section_of, tweak_name

REGNAMES = {}


def rn(md, r):
    return md.reg_name(r)


class Sym:
    def __init__(self, md, data, alias):
        self.md, self.data, self.alias = md, data, alias
        self.names = {}
        self.reset()

    def name(self, expr, out):
        if len(expr) <= 60:
            return expr
        t = self.names.get(expr)
        if t is None:
            t = "t%d" % len(self.names)
            self.names[expr] = t
            out.append("  %s := %s" % (t, expr))
        return t

    def reset(self):
        self.reg = {}
        self.st = []
        self.mem = {}
        self.esp = getattr(self, "esp", 0)
        self.seq_esp = self.esp
        self.pend = {}

    def regval(self, r):
        n = rn(self.md, r)
        if n.startswith("xmm"):
            return self.reg.get(n, n)
        full = {"ax": "eax", "al": "eax", "ah": "eax", "cx": "ecx", "cl": "ecx", "dx": "edx", "dl": "edx"}.get(n, n)
        return self.reg.get(full, self.alias.get(full, full))

    def addr(self, op):
        m = op.mem
        s = ""
        if m.base:
            bn = rn(self.md, m.base)
            if bn == "esp":
                return "sp%+d" % (self.esp + m.disp)
            else:
                v = self.reg.get(bn)
                if isinstance(v, str) and v.startswith("&("):
                    s = v[2:-1]
                elif isinstance(v, str) and v.startswith("[") and v.endswith("]") and " " not in v:
                    s = v
                else:
                    s = self.alias.get(bn, bn)
        if m.index:
            s += "+%s*%d" % (rn(self.md, m.index), m.scale)
        if m.disp:
            if not s:
                return "G%x" % (m.disp & 0xFFFFFFFF)
            s += "%s0x%x" % ("+" if m.disp > 0 else "-", abs(m.disp))
        return s

    def load(self, op, size=4):
        a = self.addr(op)
        if a in self.mem:
            return self.mem[a]
        if a.startswith("G"):
            va = int(a[1:], 16)
            if section_of(va) in (".rdata", ".data"):
                try:
                    v = f32(self.data, va)
                    nm = tweak_name(self.data, va) if section_of(va) == ".data" else None
                    return "%.9g" % v if nm is None else "%.9g{%s}" % (v, nm.split("/")[-1][:24])
                except ValueError:
                    pass
        return "[%s]" % a

    def store(self, op, val, out):
        a = self.addr(op)
        self.mem[a] = val
        if a.startswith("sp") and int(a[2:]) + 0 in self.pend:
            self.pend[int(a[2:])] = val
        if not a.startswith("sp"):
            out.append("  store [%s] = %s" % (a, val))
        else:
            out.append("  local [%s] = %s" % (a, val))


def sti(md, r):
    return int(re.search(r"\d", md.reg_name(r)).group())


def num(x):
    return x


def b(op, x, y):
    return "(%s %s %s)" % (x, op, y)


def run(start, alias, lo=None, hi=None, subs=()):
    data = load()
    size = function_size(start)
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.detail = True
    insns = list(md.disasm(read(data, start, size), start))
    targets = set()
    for i in insns:
        if (i.mnemonic.startswith("j") and i.operands and i.operands[0].type == X.X86_OP_IMM):
            targets.add(i.operands[0].imm)
    S = Sym(md, data, alias)
    if 'ecx' in alias:
        S.reg['ecx'] = alias['ecx']
    ret_n = {}

    def callee_pop(t):
        if t in ret_n:
            return ret_n[t]
        n = 0
        try:
            for j in md.disasm(read(data, t, function_size(t)), t):
                if j.mnemonic == "ret":
                    n = j.operands[0].imm if j.operands else 0
                    break
        except Exception:
            pass
        ret_n[t] = n
        return n

    snaps = {}
    dead = True
    for i in insns:
        if lo and i.address < lo:
            continue
        if hi and i.address >= hi:
            break
        out = []
        if i.address in targets:
            if dead and i.address in snaps:
                S.reg, S.st, S.mem, S.esp, S.seq_esp, S.pend = snaps[i.address]
                out.append("%x: --- label (state of the jump) ---" % i.address)
            elif dead:
                S.reset()
                out.append("%x: --- label (reset) ---" % i.address)
            else:
                out.append("%x: --- label (fallthrough state kept) ---" % i.address)
        dead = False
        m, ops = i.mnemonic, i.operands
        o = lambda k: ops[k]
        if m.startswith("f") and m not in ("fld", "fld1", "fldz", "fild", "fstp", "fst", "fnstsw"):
            S.st += ["?"] * max(0, 4 - len(S.st))
        S.st = S.st + ['?'] * max(0, 2 - len(S.st)) if m.startswith('f') and m not in ('fld', 'fld1', 'fldz', 'fild') else S.st

        def val(op):
            if op.type == X.X86_OP_REG:
                return S.regval(op.reg)
            if op.type == X.X86_OP_IMM:
                return "0x%x" % (op.imm & 0xFFFFFFFF)
            return S.load(op)

        def setreg(op, v):
            S.reg[rn(md, op.reg)] = v

        if m in ("movss", "movaps", "movups", "mov", "movzx", "movsx", "movd"):
            if o(0).type == X.X86_OP_REG:
                setreg(o(0), val(o(1)))
            else:
                S.store(o(0), val(o(1)), out)
        elif m == "lea":
            setreg(o(0), S.addr(o(1)))
            S.reg[rn(md, o(0).reg)] = "&(" + S.addr(o(1)) + ")"
        elif m in ("addss", "subss", "mulss", "divss"):
            sym = {"addss": "+", "subss": "-", "mulss": "*", "divss": "/"}[m]
            setreg(o(0), S.name(b(sym, val(o(0)), val(o(1))), out))
        elif m == "xorps":
            if o(0).reg == o(1).reg:
                setreg(o(0), "0")
        elif m in ("comiss", "ucomiss"):
            out.append("  cmp %s ? %s" % (val(o(0)), val(o(1))))
        elif m == "cvttss2si":
            setreg(o(0), "int(%s)" % val(o(1)))
        elif m == "fld":
            if o(0).type == X.X86_OP_REG:
                S.st.insert(0, S.st[sti(md, o(0).reg)] if S.st else "?")
            else:
                S.st.insert(0, val(o(0)))
        elif m == "fld1":
            S.st.insert(0, "1")
        elif m == "fldz":
            S.st.insert(0, "0")
        elif m == "fild":
            S.st.insert(0, "float(%s)" % val(o(0)))
        elif m in ("fstp", "fst"):
            v = S.st[0] if S.st else "?"
            if o(0).type == X.X86_OP_REG:
                k = sti(md, o(0).reg)
                if S.st:
                    S.st[k] = v
            else:
                S.store(o(0), v, out)
            if m == "fstp" and S.st:
                S.st.pop(0)
        elif m in ("fadd", "fsub", "fmul", "fdiv", "fsubr", "fdivr", "faddp", "fsubp", "fmulp", "fdivp", "fsubrp", "fdivrp"):
            base = m.rstrip("p") if m not in ("fsubrp", "fdivrp") else m[:-1]
            pop = m.endswith("p")
            sym = {"fadd": "+", "fsub": "-", "fmul": "*", "fdiv": "/", "fsubr": "-", "fdivr": "/"}[base]
            rev = base in ("fsubr", "fdivr")
            if len(ops) == 2:
                d, sidx = sti(md, o(0).reg), sti(md, o(1).reg)
            elif len(ops) == 1 and o(0).type == X.X86_OP_REG:
                d, sidx = (sti(md, o(0).reg), 0) if pop else (0, sti(md, o(0).reg))
            elif len(ops) == 0:
                d, sidx = 1, 0
            else:
                d, sidx = 0, None
            x = S.st[d]
            y = S.st[sidx] if sidx is not None else val(o(0))
            S.st[d] = S.name(b(sym, y, x) if rev else b(sym, x, y), out)
            if pop:
                S.st.pop(0)
        elif m == "fxch":
            k = sti(md, o(0).reg) if ops else 1
            S.st[0], S.st[k] = S.st[k], S.st[0]
        elif m in ("fsqrt", "fchs", "fabs", "fsin", "fcos"):
            f = {"fsqrt": "sqrt", "fchs": "neg", "fabs": "abs", "fsin": "sin", "fcos": "cos"}[m]
            S.st[0] = S.name("%s(%s)" % (f, S.st[0]), out)
        elif m == "fpatan":
            S.st[1] = "atan2(%s, %s)" % (S.st[1], S.st[0])
            S.st.pop(0)
        elif m in ("fcompi", "fcomip", "fucomip", "fucompi"):
            out.append("  cmp %s ? %s" % (S.st[0], S.st[sti(md, o(0).reg)]))
            S.st.pop(0)
        elif m in ("fcomp", "fucomp", "fcom", "fucom"):
            out.append("  cmp %s ? %s" % (S.st[0], val(o(0)) if ops and ops[0].type != X.X86_OP_REG else S.st[sti(md, o(0).reg)] if ops else S.st[1]))
            if m.endswith("p"):
                S.st.pop(0)
        elif m == "push":
            S.esp -= 4
            if not (o(0).type == X.X86_OP_REG and rn(md, o(0).reg) in ("ebx", "esi", "edi", "ebp") and i.address < start + 0x50):
                S.pend[S.esp] = val(o(0))
        elif m == "pop":
            S.esp += 4
            if o(0).type == X.X86_OP_REG:
                setreg(o(0), "?")
        elif m == "call":
            if o(0).type == X.X86_OP_IMM:
                t = o(0).imm
                n = callee_pop(t)
                tgt = "0x%x" % t
            else:
                n = S.seq_esp - S.esp
                tgt = "*" + val(o(0))
            args = [S.pend[k] for k in sorted(S.pend)]
            out.append("  call %s(ecx=%s%s)%s" % (tgt, S.regval(X.X86_REG_ECX),
                                                  "".join(", " + a for a in args), "" if True else ""))
            S.esp += n
            S.seq_esp = S.esp
            S.pend = {}
            S.reg["eax"] = "ret@%x" % i.address
            S.reg["ecx"] = "ecx?"
            S.reg["edx"] = "edx?"
            S.st.insert(0, "ret@%x" % i.address)
        elif m in ("sub", "add") and o(0).type == X.X86_OP_REG and rn(md, o(0).reg) == "esp":
            S.esp += (-1 if m == "sub" else 1) * o(1).imm
            if m == "add":
                S.seq_esp = S.esp
                S.pend = {}
        elif m in ("add", "sub", "and", "or", "xor", "imul", "shl", "shr", "sar", "inc", "dec", "neg", "not"):
            if ops and ops[0].type == X.X86_OP_REG:
                if m == "xor" and len(ops) == 2 and ops[1].type == X.X86_OP_REG and ops[0].reg == ops[1].reg:
                    setreg(o(0), "0")
                else:
                    setreg(o(0), "(%s %s %s)" % (val(o(0)), m, val(o(1)) if len(ops) > 1 else ""))
            elif ops:
                S.store(o(0), "(%s %s %s)" % (val(o(0)), m, val(o(1)) if len(ops) > 1 else ""), out)
        elif m.startswith("j"):
            out.append("  %s %s" % (m, hex(o(0).imm) if o(0).type == X.X86_OP_IMM else "?"))
            if o(0).type == X.X86_OP_IMM and o(0).imm not in snaps:
                snaps[o(0).imm] = (dict(S.reg), list(S.st), dict(S.mem), S.esp, S.seq_esp, dict(S.pend))
            dead = m == "jmp"
        elif m in ("ret",):
            out.append("  ret")
            dead = True
        elif m in ("cmp", "test"):
            out.append("  %s %s, %s" % (m, val(o(0)), val(o(1))))
        elif m in ("sete", "setb", "seta", "setne", "setbe", "setae", "lahf", "fnstsw", "nop", "int3", "cdq"):
            if ops and ops[0].type == X.X86_OP_REG:
                setreg(o(0), "flag_" + m)
        else:
            out.append("  ?? %s %s" % (m, i.op_str))
        for ln in out:
            for k, v in subs:
                ln = ln.replace(k, v)
            print("%x %s" % (i.address, ln) if not ln.startswith("%x:" % i.address) else ln)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("func")
    ap.add_argument("alias", nargs="*")
    ap.add_argument("--from", dest="lo", type=lambda s: int(s, 16))
    ap.add_argument("--to", dest="hi", type=lambda s: int(s, 16))
    a = ap.parse_args()
    reg = dict(x.split("=", 1) for x in a.alias if not x.startswith("@"))
    subs = [x[1:].split("=", 1)[::-1] for x in a.alias if x.startswith("@")]
    run(int(a.func, 16), reg, a.lo, a.hi, [(k, v) for k, v in subs])
