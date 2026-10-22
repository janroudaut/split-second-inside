"""Interpreter for the straight x86 / SSE scalar / x87 subset the vehicle code uses, run on the bytes of the executable on disk.

It is a verification oracle for the Rust ports (never the game: no process, no protection involved). Floats: SSE scalar
operations round to binary32; x87 operations round to binary32 after every operation (the process runs with the
precision control word at 24 bits, docs/review/06b section 4.1). Transcendentals (fsin, fcos, fptan, fpatan, f2xm1) leave their
binary64 libm value on the stack unrounded, as the hardware leaves a 64-bit mantissa: the next arithmetic op rounds to 24 bits.

Usage:  e = Emu(); e.write_f32(addr, v); r = e.call(0x8ce010, ecx=wheel, args=[...], ret_n=0x30); e.st0 / e.eax
Hooks:  e.hook(addr, fn, pops=N)  -> fn(emu) replaces the function; N bytes of arguments are popped (ret N).
"""
import math
import os
import struct
import sys

import capstone
from capstone import x86_const as X

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from disasm import BASE, EXE, load_cached  # noqa: E402

SENTINEL = 0xDEAD0000
STACK_TOP = 0x7F000000
TEB = 0x7E000000


# False (default): leave the binary64 value of a transcendental on the stack for the next operation, as the hardware leaves 64 bits; True:
# round it to binary32 at once (the camera oracles set it: their Rust ports round every libm call, docs/review/06b section 4.1).
ROUND_TRANSCENDENTALS = False


def tr(x):
    return f32(x) if ROUND_TRANSCENDENTALS else x


def f32(x):
    try:
        return struct.unpack("<f", struct.pack("<f", x))[0]
    except OverflowError:
        return math.copysign(math.inf, x)


def bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def unbits(u):
    return struct.unpack("<f", struct.pack("<I", u & 0xFFFFFFFF))[0]


INT_OPS = frozenset("add sub cmp adc sbb and or xor test neg not inc dec shl sal shr sar rol ror rcl rcr imul mul div idiv bt bts btr btc".split())


class Halt(Exception):
    pass


class Emu:
    def __init__(self):
        self.exe = load_cached()
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
        self.md.detail = True
        self.pages = {}
        self.regs = {r: 0 for r in ("eax", "ebx", "ecx", "edx", "esi", "edi", "ebp", "esp")}
        self.regs["esp"] = STACK_TOP
        self.xmm = {"xmm%d" % i: bytearray(16) for i in range(8)}
        self.st = []
        self.zf = self.cf = self.pf = self.sf = self.of = self.af = 0
        self.fsw = 0
        self.hooks = {}
        self.cache = {}
        self.trace = None
        self.steps = 0
        self.log = []
        self.stops = set()

    # ---------------------------------------------------------------- memory
    def _page(self, a):
        p = a >> 12
        pg = self.pages.get(p)
        if pg is None:
            pg = bytearray(4096)
            va = p << 12
            if BASE <= va < 0x8F5000 + 0x70000 + BASE - 0x400000 + 0x400000 and va - BASE + 4096 <= len(self.exe):
                pg[:] = self.exe[va - BASE:va - BASE + 4096]
            self.pages[p] = pg
        return pg

    def rb(self, a, n):
        out = bytearray()
        for k in range(n):
            ad = (a + k) & 0xFFFFFFFF
            out.append(self._page(ad)[ad & 4095])
        return bytes(out)

    def wb(self, a, data):
        for k, b in enumerate(data):
            ad = (a + k) & 0xFFFFFFFF
            self._page(ad)[ad & 4095] = b

    def r32(self, a):
        return struct.unpack("<I", self.rb(a, 4))[0]

    def w32(self, a, v):
        self.wb(a, struct.pack("<I", v & 0xFFFFFFFF))

    def rf(self, a):
        return struct.unpack("<f", self.rb(a, 4))[0]

    def wf(self, a, v):
        self.wb(a, struct.pack("<f", f32(v)))

    def push(self, v):
        self.regs["esp"] = (self.regs["esp"] - 4) & 0xFFFFFFFF
        self.w32(self.regs["esp"], v)

    def pop(self):
        v = self.r32(self.regs["esp"])
        self.regs["esp"] = (self.regs["esp"] + 4) & 0xFFFFFFFF
        return v

    # ---------------------------------------------------------------- registers
    SUB = {"al": ("eax", 0, 8), "ah": ("eax", 8, 8), "bl": ("ebx", 0, 8), "bh": ("ebx", 8, 8), "cl": ("ecx", 0, 8), "ch": ("ecx", 8, 8),
           "dl": ("edx", 0, 8), "dh": ("edx", 8, 8), "ax": ("eax", 0, 16), "bx": ("ebx", 0, 16), "cx": ("ecx", 0, 16), "dx": ("edx", 0, 16),
           "si": ("esi", 0, 16), "di": ("edi", 0, 16), "bp": ("ebp", 0, 16), "sp": ("esp", 0, 16)}

    def getreg(self, n):
        if n in self.regs:
            return self.regs[n]
        r, sh, w = self.SUB[n]
        return (self.regs[r] >> sh) & ((1 << w) - 1)

    def setreg(self, n, v):
        if n in self.regs:
            self.regs[n] = v & 0xFFFFFFFF
            return
        r, sh, w = self.SUB[n]
        m = ((1 << w) - 1) << sh
        self.regs[r] = (self.regs[r] & ~m & 0xFFFFFFFF) | ((v << sh) & m)

    def ea(self, op):
        m = op.mem
        a = m.disp
        if m.base:
            a += self.getreg(self.md.reg_name(m.base))
        if m.index:
            a += self.getreg(self.md.reg_name(m.index)) * m.scale
        if m.segment:
            a += TEB
        return a & 0xFFFFFFFF

    # ---------------------------------------------------------------- operand access (integers)
    def get(self, op, size=None):
        if op.type == X.X86_OP_REG:
            return self.getreg(self.md.reg_name(op.reg))
        if op.type == X.X86_OP_IMM:
            return op.imm & 0xFFFFFFFF
        n = size or op.size
        return int.from_bytes(self.rb(self.ea(op), n), "little")

    def put(self, op, v, size=None):
        if op.type == X.X86_OP_REG:
            self.setreg(self.md.reg_name(op.reg), v)
        else:
            n = size or op.size
            self.wb(self.ea(op), (v & ((1 << (8 * n)) - 1)).to_bytes(n, "little"))

    # ---------------------------------------------------------------- xmm
    def xs(self, name):  # scalar low lane
        return struct.unpack("<f", bytes(self.xmm[name][:4]))[0]

    def xset(self, name, v):
        self.xmm[name][:4] = struct.pack("<f", f32(v))

    def xread(self, op):
        if op.type == X.X86_OP_REG:
            return self.xs(self.md.reg_name(op.reg))
        return self.rf(self.ea(op))

    # ---------------------------------------------------------------- x87
    def fpush(self, v):
        self.st.insert(0, f32(v))
        if len(self.st) > 8:
            raise Halt("x87 stack overflow")

    def fpop(self):
        return self.st.pop(0)

    def fi(self, s):  # "st(2)" -> 2
        return int(s[3:-1]) if s.startswith("st(") else 0

    def fcmp(self, a, b):
        if a != a or b != b:
            self.zf = self.pf = self.cf = 1
        elif a > b:
            self.zf = self.pf = self.cf = 0
        elif a < b:
            self.zf = self.pf = 0
            self.cf = 1
        else:
            self.zf = 1
            self.pf = self.cf = 0

    def flags_szp(self, r, w):
        self.zf = int((r & ((1 << w) - 1)) == 0)
        self.sf = (r >> (w - 1)) & 1
        self.pf = int(bin(r & 0xFF).count("1") % 2 == 0)

    def alu(self, add, a, b, c, w):
        """Hardware flags of a + b + c (add) or a - b - c (sub) on w bits; returns the w-bit result."""
        m = (1 << w) - 1
        full = a + b + c if add else a - b - c
        r = full & m
        self.flags_szp(r, w)
        self.af = ((a ^ b ^ r) >> 4) & 1
        if add:
            self.cf = int(full > m)
            self.of = ((a ^ r) & (b ^ r)) >> (w - 1) & 1
        else:
            self.cf = int(full < 0)
            self.of = ((a ^ b) & (a ^ r)) >> (w - 1) & 1
        return r

    def flags_sub(self, a, b, r, w=32):
        self.alu(False, a & ((1 << w) - 1), b & ((1 << w) - 1), 0, w)

    def flags_logic(self, r, w=32):
        self.flags_szp(r, w)
        self.cf = self.of = self.af = 0

    def eflags(self):
        return self.cf | 2 | self.pf << 2 | self.af << 4 | self.zf << 6 | self.sf << 7 | self.of << 11

    def cond(self, m):
        z, c, s, o, p = self.zf, self.cf, self.sf, self.of, self.pf
        return {"e": z, "ne": not z, "b": c, "nb": not c, "ae": not c, "be": c or z, "a": not (c or z), "l": s != o, "ge": s == o,
                "le": z or s != o, "g": not z and s == o, "s": s, "ns": not s, "p": p, "np": not p, "o": o, "no": not o}[m]

    # ---------------------------------------------------------------- execution
    def hook(self, addr, fn, pops=0):
        self.hooks[addr] = (fn, pops)

    def decode(self, a):
        i = self.cache.get(a)
        if i is None:
            code = self.rb(a, 15)
            i = next(self.md.disasm(code, a))
            self.cache[a] = i
        return i

    def call(self, addr, ecx=None, args=(), ret_n=None, limit=2_000_000):
        """Run `addr` with stdcall-style stack arguments (args[0] at [esp+4] at entry); returns when it returns."""
        if ecx is not None:
            self.regs["ecx"] = ecx & 0xFFFFFFFF
        for a in reversed(args):
            self.push(a & 0xFFFFFFFF if isinstance(a, int) else bits(a))
        self.push(SENTINEL)
        self.run(addr, limit)
        return self

    def run(self, eip, limit):
        n = 0
        while eip != SENTINEL:
            if eip in self.stops:
                return n
            if eip in self.hooks:
                fn, pops = self.hooks[eip]
                ret = self.pop()
                fn(self)
                self.regs["esp"] = (self.regs["esp"] + pops) & 0xFFFFFFFF
                eip = ret
                continue
            n += 1
            self.steps += 1
            if n > limit:
                raise Halt("instruction limit")
            i = self.decode(eip)
            if self.trace:
                self.trace(self, i)
            eip = self.step(i, eip)
        return n

    def step(self, i, eip):
        mn, ops = i.mnemonic, i.operands
        nxt = i.address + i.size
        st = self
        if mn in ("mov", "movzx", "movsx"):
            v = self.get(ops[1])
            if mn == "movsx":
                w = ops[1].size * 8
                if v >> (w - 1):
                    v -= 1 << w
            self.put(ops[0], v)
        elif mn == "lea":
            self.put(ops[0], self.ea(ops[1]))
        elif mn == "push":
            self.push(self.get(ops[0]) if ops[0].type != X.X86_OP_IMM else ops[0].imm)
        elif mn == "pop":
            self.put(ops[0], self.pop())
        elif mn in INT_OPS:
            self.intop(mn, ops)
        elif mn.startswith("cmov"):
            if self.cond(mn[4:]):
                self.put(ops[0], self.get(ops[1]))
        elif mn == "cdq":
            self.regs["edx"] = 0xFFFFFFFF if self.regs["eax"] >> 31 else 0
        elif mn.startswith("set"):
            self.put(ops[0], int(bool(self.cond(mn[3:]))))
        elif mn == "sahf":
            ah = self.getreg("ah")
            self.cf, self.pf, self.af, self.zf, self.sf = ah & 1, ah >> 2 & 1, ah >> 4 & 1, ah >> 6 & 1, ah >> 7 & 1
        elif mn == "jmp":
            if ops[0].type == X.X86_OP_IMM:
                return ops[0].imm
            return self.get(ops[0])
        elif mn[0] == "j" and mn[1:] in ("e", "ne", "b", "nb", "ae", "be", "a", "l", "ge", "le", "g", "s", "ns", "p", "np", "o", "no"):
            return ops[0].imm if self.cond(mn[1:]) else nxt
        elif mn == "call":
            tgt = ops[0].imm if ops[0].type == X.X86_OP_IMM else self.get(ops[0])
            self.push(nxt)
            return tgt
        elif mn == "ret":
            r = self.pop()
            if ops:
                self.regs["esp"] = (self.regs["esp"] + ops[0].imm) & 0xFFFFFFFF
            return r
        elif mn == "lahf":
            self.setreg("ah", self.eflags() & 0xFF)
        elif mn in ("nop", "int3"):
            pass
        # ---- SSE scalar
        elif mn == "movss":
            d, s = ops
            if d.type == X.X86_OP_MEM:
                self.wf(self.ea(d), self.xs(self.md.reg_name(s.reg)))
            elif s.type == X.X86_OP_MEM:
                reg = self.xmm[self.md.reg_name(d.reg)]
                reg[:] = struct.pack("<f", self.rf(self.ea(s))) + b"\0" * 12
            else:
                self.xmm[self.md.reg_name(d.reg)][:4] = self.xmm[self.md.reg_name(s.reg)][:4]
        elif mn in ("movaps", "movups", "movdqa", "movdqu"):
            d, s = ops
            if s.type == X.X86_OP_MEM:
                data = self.rb(self.ea(s), 16)
            else:
                data = bytes(self.xmm[self.md.reg_name(s.reg)])
            if d.type == X.X86_OP_MEM:
                self.wb(self.ea(d), data)
            else:
                self.xmm[self.md.reg_name(d.reg)][:] = data
        elif mn in ("xorps", "andps", "orps", "andnps", "pxor"):
            d, s = ops
            a = bytes(self.xmm[self.md.reg_name(d.reg)])
            b = self.rb(self.ea(s), 16) if s.type == X.X86_OP_MEM else bytes(self.xmm[self.md.reg_name(s.reg)])
            f = {"xorps": lambda x, y: x ^ y, "pxor": lambda x, y: x ^ y, "andps": lambda x, y: x & y, "orps": lambda x, y: x | y, "andnps": lambda x, y: ~x & y}[mn]
            self.xmm[self.md.reg_name(d.reg)][:] = bytes(f(x, y) & 255 for x, y in zip(a, b))
        elif mn in ("addss", "subss", "mulss", "divss", "maxss", "minss", "sqrtss"):
            d, s = ops
            dn = self.md.reg_name(d.reg)
            a, b = self.xs(dn), self.xread(s)
            if mn == "addss":
                r = a + b
            elif mn == "subss":
                r = a - b
            elif mn == "mulss":
                r = a * b
            elif mn == "divss":
                r = (a / b) if b != 0 else (math.copysign(math.inf, a) * math.copysign(1, b) if a != 0 and a == a else math.nan)
            elif mn == "maxss":
                r = a if a > b else b
            elif mn == "minss":
                r = a if a < b else b
            else:
                r = math.sqrt(b) if b >= 0 else math.nan
            self.xset(dn, r)
        elif mn in ("comiss", "ucomiss"):
            self.fcmp(self.xs(self.md.reg_name(ops[0].reg)), self.xread(ops[1]))
            self.of = self.sf = 0
        elif mn == "cvtsi2ss":
            v = self.get(ops[1])
            v = v - (1 << 32) if v >> 31 else v
            self.xset(self.md.reg_name(ops[0].reg), float(v))
        elif mn in ("cvttss2si", "cvtss2si"):
            v = self.xread(ops[1])
            self.put(ops[0], int(v) & 0xFFFFFFFF if v == v and abs(v) < 2 ** 31 else 0x80000000)
        elif mn in ("rep stosd", "rep movsd"):
            n = self.regs["ecx"]
            for _ in range(n):
                if mn == "rep stosd":
                    self.w32(self.regs["edi"], self.regs["eax"])
                else:
                    self.w32(self.regs["edi"], self.r32(self.regs["esi"]))
                    self.regs["esi"] = (self.regs["esi"] + 4) & 0xFFFFFFFF
                self.regs["edi"] = (self.regs["edi"] + 4) & 0xFFFFFFFF
            self.regs["ecx"] = 0
        # ---- x87
        elif mn[0] == "f":
            self.fpu(i, mn, ops)
        else:
            raise Halt("unsupported %s %s at %x" % (mn, i.op_str, i.address))
        return nxt

    def intop(self, mn, ops):
        """Integer ALU, shift, rotate, multiply, divide and bit-test instructions with the hardware flags; flags the manual calls
        undefined are left unchanged."""
        w = ops[0].size * 8
        m = (1 << w) - 1
        top = 1 << (w - 1)
        a = self.get(ops[0]) & m
        sx = lambda v, n=w: v - (1 << n) if v >> (n - 1) else v
        imm = lambda o: o.imm & m if o.type == X.X86_OP_IMM else self.get(o) & m
        if mn in ("add", "sub", "cmp", "adc", "sbb"):
            b = imm(ops[1])
            c = self.cf if mn in ("adc", "sbb") else 0
            r = self.alu(mn in ("add", "adc"), a, b, c, w)
        elif mn in ("and", "or", "xor", "test"):
            b = imm(ops[1])
            r = a & b if mn in ("and", "test") else a | b if mn == "or" else a ^ b
            self.flags_logic(r, w)
        elif mn == "neg":
            r = self.alu(False, 0, a, 0, w)
        elif mn == "not":
            r = ~a & m
        elif mn in ("inc", "dec"):
            cf = self.cf
            r = self.alu(mn == "inc", a, 1, 0, w)
            self.cf = cf
        elif mn in ("shl", "sal", "shr", "sar"):
            c = (self.get(ops[1]) if len(ops) > 1 else 1) & 31
            if c == 0:
                return
            if mn in ("shl", "sal"):
                r = (a << c) & m
                self.cf = (a >> (w - c)) & 1 if c <= w else 0
                self.of = (r >> (w - 1) & 1) ^ self.cf
            elif mn == "shr":
                r = a >> c
                self.cf = (a >> (c - 1)) & 1 if c <= w else 0
                self.of = a >> (w - 1)
            else:
                r = (sx(a) >> c) & m
                self.cf = (sx(a) >> min(c - 1, w - 1)) & 1
                self.of = 0
            self.flags_szp(r, w)
        elif mn in ("rol", "ror", "rcl", "rcr"):
            c = (self.get(ops[1]) if len(ops) > 1 else 1) & 31
            if c == 0:
                return
            r = a
            if mn in ("rol", "ror"):
                k = c % w
                r = ((a << k) | (a >> (w - k))) & m if mn == "rol" else ((a >> k) | (a << (w - k))) & m
                self.cf = r & 1 if mn == "rol" else r >> (w - 1)
            else:
                cf = self.cf
                for _ in range(c % (w + 1)):
                    if mn == "rcl":
                        cf, r = r >> (w - 1), ((r << 1) | cf) & m
                    else:
                        cf, r = r & 1, (r >> 1) | (cf << (w - 1))
                self.cf = cf
            self.of = (r >> (w - 1) ^ r >> (w - 2)) & 1 if mn in ("ror", "rcr") else (r >> (w - 1) ^ self.cf) & 1
        elif mn in ("imul", "mul"):
            signed = mn == "imul"
            ext = sx if signed else (lambda v, n=w: v)
            if len(ops) == 1:
                reg = {8: "al", 16: "ax", 32: "eax"}[w]
                p = ext(self.getreg(reg)) * ext(a)
                if w == 8:
                    self.setreg("ax", p & 0xFFFF)
                else:
                    self.setreg(reg, p & m)
                    self.setreg("dx" if w == 16 else "edx", (p >> w) & m)
                r = None
                self.cf = self.of = int(p != (sx(p & m) if signed else p & m))
            else:
                x, y = (a, imm(ops[2])) if len(ops) == 3 else (a, imm(ops[1]))
                if len(ops) == 3:
                    x = self.get(ops[1]) & m
                p = sx(x) * sx(y)
                r = p & m
                self.cf = self.of = int(p != sx(r))
        elif mn in ("div", "idiv"):
            reg = {8: "ax", 16: "ax", 32: "eax"}[w]
            hi = 0 if w == 8 else self.getreg("dx" if w == 16 else "edx")
            num = self.getreg("ax") if w == 8 else (hi << w) | self.getreg(reg)
            d = a
            if mn == "idiv":
                num, d = sx(num, 2 * w), sx(d)
            if d == 0:
                raise Halt("#DE divide by zero")
            q = abs(num) // abs(d) * (1 if (num < 0) == (d < 0) else -1)
            rem = num - q * d
            if (mn == "div" and q > m) or (mn == "idiv" and not -top <= q < top):
                raise Halt("#DE quotient overflow")
            if w == 8:
                self.setreg("ax", (rem & 0xFF) << 8 | q & 0xFF)
            else:
                self.setreg(reg, q & m)
                self.setreg("dx" if w == 16 else "edx", rem & m)
            return
        elif mn in ("bt", "bts", "btr", "btc"):
            if ops[1].type == X.X86_OP_IMM:
                off = ops[1].imm & (w - 1)
                addr = None
            else:
                off = sx(self.get(ops[1]) & m)
                if ops[0].type == X.X86_OP_MEM:
                    addr = (self.ea(ops[0]) + (off // w) * (w // 8)) & 0xFFFFFFFF
                    off %= w
                else:
                    off %= w
                    addr = None
            if addr is not None:
                a = int.from_bytes(self.rb(addr, w // 8), "little")
            self.cf = (a >> off) & 1
            if mn == "bt":
                return
            r = a | 1 << off if mn == "bts" else a & ~(1 << off) if mn == "btr" else a ^ 1 << off
            if addr is not None:
                self.wb(addr, (r & m).to_bytes(w // 8, "little"))
                return
        else:
            raise Halt("unsupported " + mn)
        if mn not in ("cmp", "test") and r is not None:
            self.put(ops[0], r & m)

    def rfm(self, op):
        """Float memory operand of an x87 instruction: binary64 for `qword ptr`, binary32 otherwise."""
        a = self.ea(op)
        return struct.unpack("<d", self.rb(a, 8))[0] if op.size == 8 else self.rf(a)

    def fpu(self, i, mn, ops):
        txt = [s.strip() for s in i.op_str.split(",")] if i.op_str else []
        mem = bool(ops) and ops[0].type == X.X86_OP_MEM
        if mn == "fld":
            if mem:
                if ops[0].size == 8:
                    self.fpush(struct.unpack("<d", self.rb(self.ea(ops[0]), 8))[0])     # binary64 kept as loaded: the precision control only rounds results
                elif ops[0].size != 4:
                    raise Halt("fld m%d" % (ops[0].size * 8))
                else:
                    self.fpush(self.rf(self.ea(ops[0])))
            else:
                self.fpush(self.st[self.fi(txt[0])])
        elif mn == "fld1":
            self.fpush(1.0)
        elif mn == "fldz":
            self.fpush(0.0)
        elif mn == "fldl2e":
            self.fpush(tr(1.4426950408889634))
        elif mn == "frndint":
            self.st[0] = float(round(self.st[0]))
        elif mn == "f2xm1":
            self.st[0] = tr(math.expm1(self.st[0] * math.log(2.0)))
        elif mn == "fscale":
            self.st[0] = f32(self.st[0] * 2.0 ** math.trunc(self.st[1]))
        elif mn == "fild":
            v = self.get(ops[0])
            self.st.insert(0, float(v - (1 << 32) if v >> 31 else v))
        elif mn in ("fst", "fstp"):
            if mem:
                self.wf(self.ea(ops[0]), self.st[0])
            else:
                self.st[self.fi(txt[0])] = self.st[0]
            if mn == "fstp":
                self.fpop()
        elif mn in ("fist", "fistp") and mem and ops[0].size == 4:
            v = self.st[0]
            r = 0x80000000 if v != v or abs(v) >= 2.0 ** 31 else round(v) & 0xFFFFFFFF  # round-to-nearest-even, the "integer indefinite" on overflow
            self.w32(self.ea(ops[0]), r)
            if mn == "fistp":
                self.fpop()
        elif mn == "fxch":
            k = self.fi(txt[0]) if txt else 1
            self.st[0], self.st[k] = self.st[k], self.st[0]
        elif mn == "fchs":
            self.st[0] = -self.st[0]
        elif mn == "fabs":
            self.st[0] = abs(self.st[0])
        elif mn == "fsqrt":
            self.st[0] = f32(math.sqrt(self.st[0])) if self.st[0] >= 0 else math.nan
        elif mn == "fsin":
            self.st[0] = tr(math.sin(self.st[0]))
        elif mn == "fcos":
            self.st[0] = tr(math.cos(self.st[0]))
        elif mn == "fptan":
            self.st[0] = tr(math.tan(self.st[0]))
            self.fpush(1.0)
        elif mn == "fpatan":
            r = tr(math.atan2(self.st[1], self.st[0]))
            self.fpop()
            self.st[0] = r
        elif mn in ("fcom", "fcomp", "fucom", "fucomp", "fcompp", "fucompp"):
            flags = (self.zf, self.pf, self.cf)
            self.fcmp(self.st[0], self.rfm(ops[0]) if mem else self.st[self.fi(txt[0]) if txt else 1])
            self.fsw = self.cf << 8 | self.pf << 10 | self.zf << 14      # C0, C2, C3: the x87 status word is not EFLAGS
            self.zf, self.pf, self.cf = flags
            if mn.endswith("p"):
                self.fpop()
            if mn.endswith("pp"):
                self.fpop()
        elif mn == "fnstsw":
            self.setreg("ax", self.fsw)
        elif mn in ("fcompi", "fucompi", "fcomi", "fucomi"):
            self.fcmp(self.st[0], self.st[self.fi(txt[-1]) if txt else 1])
            if mn.endswith("pi"):
                self.fpop()
        elif mn == "fimul" and mem and ops[0].size == 4:
            v = self.r32(self.ea(ops[0]))
            self.st[0] = f32(self.st[0] * float(v - (1 << 32) if v >> 31 else v))
        elif mn[:4] in ("fadd", "fsub", "fmul", "fdiv") and mn not in ("fdecstp",):
            base = mn[:4]
            rev = mn[4:5] == "r"
            pop = mn.endswith("p")
            if mem:
                a, b, dest = self.st[0], self.rfm(ops[0]), 0
            elif len(txt) == 2:
                dest = self.fi(txt[0])
                a, b = self.st[dest], self.st[self.fi(txt[1])]
            elif len(txt) == 1:
                k = self.fi(txt[0])
                if pop:
                    dest, a, b = k, self.st[k], self.st[0]
                else:
                    dest, a, b = 0, self.st[0], self.st[k]
            else:
                raise Halt("fpu form " + i.op_str)
            if rev:
                a, b = b, a
            if base == "fadd":
                r = a + b
            elif base == "fsub":
                r = a - b
            elif base == "fmul":
                r = a * b
            else:
                r = (a / b) if b != 0 else (math.copysign(math.inf, a) * math.copysign(1, b) if a != 0 and a == a else math.nan)
            self.st[dest] = f32(r)
            if pop:
                self.fpop()
        else:
            raise Halt("unsupported x87 %s %s at %x" % (mn, i.op_str, i.address))

    # ---------------------------------------------------------------- results
    @property
    def eax(self):
        return self.regs["eax"]

    @property
    def st0(self):
        return self.st[0]
