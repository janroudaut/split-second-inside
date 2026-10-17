"""Render-state extraction from SplitSecond.exe (static, capstone over exact function ranges).

The engine does not call IDirect3DDevice9::SetRenderState directly (18 call sites, all but the cache flush are
unrelated). It writes a shadow table through the cache object at [0xd64b3c]:
  0x50a0e0(id, value)   set + undo-log (id, old value) + dirty list     0x50a7b0(id, value)  forced set (no undo)
  0x41fd80  push scope (marks the undo depth)     0x41fee0  pop scope (restores)     0x50a590(n)  undo n entries
  0x405750  flush: SetRenderState(id, shadow) for dirty ids whose shadow differs from the applied value
Typed setters (0x50a150 .. 0x50a480) wrap 0x50a0e0. This module reads the setters, the baseline (0x50a830) and
interprets the scene renderer linearly (direct calls inlined, branches only tagged) to give the state in effect
at each pass-key use.
"""
import bisect
import os
import re
import sqlite3
import struct
import sys

import capstone

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second"
BASE = 0x400000

# (va, virtual size, file offset): .text, .rdata, .data (only 0x70000 bytes on disk)
SECTIONS = [(0x401000, 0x799F91, 0x1000), (0xB9B000, 0x159837, 0x79B000), (0xCF5000, 0x70000, 0x8F5000)]

# D3DRENDERSTATETYPE ids used by the cache, D3D9 SDK enumeration [inf] (the cache loops over ids < 0xd2 = 210).
RS_NAMES = {
    7: "ZENABLE", 8: "FILLMODE", 14: "ZWRITEENABLE", 15: "ALPHATESTENABLE", 19: "SRCBLEND",
    20: "DESTBLEND", 22: "CULLMODE", 23: "ZFUNC", 24: "ALPHAREF", 25: "ALPHAFUNC", 27: "ALPHABLENDENABLE",
    52: "STENCILENABLE", 53: "STENCILFAIL", 54: "STENCILZFAIL", 55: "STENCILPASS", 56: "STENCILFUNC",
    57: "STENCILREF", 58: "STENCILMASK", 59: "STENCILWRITEMASK", 137: "LIGHTING", 154: "POINTSIZE",
    168: "COLORWRITEENABLE", 171: "BLENDOP", 174: "SCISSORTESTENABLE", 175: "SLOPESCALEDEPTHBIAS",
    185: "TWOSIDEDSTENCILMODE", 186: "CCW_STENCILFAIL", 187: "CCW_STENCILZFAIL", 188: "CCW_STENCILPASS",
    189: "CCW_STENCILFUNC", 190: "COLORWRITEENABLE1", 191: "COLORWRITEENABLE2", 192: "COLORWRITEENABLE3",
    193: "BLENDFACTOR", 194: "SRGBWRITEENABLE", 195: "DEPTHBIAS", 206: "SEPARATEALPHABLENDENABLE",
    207: "SRCBLENDALPHA", 208: "DESTBLENDALPHA", 209: "BLENDOPALPHA",
}

CACHE_SET = 0x50A0E0
CACHE_FORCE = 0x50A7B0
PUSH_SCOPE = 0x41FD80
POP_SCOPE = 0x41FEE0
UNDO_LAST = 0x41FE20  # via 0x50a310 (jmp)
UNDO_N = {0x50A590: None, 0x50A610: 2, 0x50A620: 3, 0x50A660: 4, 0x50A670: 1}
FLUSH = 0x405750
BASELINE_FN = 0x50A830

# Pass-key getters: function -> pass name (the string each one hashes with 0xa37720).
GETTERS = {
    0x7A0CE0: "lightprepass", 0x7A0D60: "pre_zed", 0x7A0DE0: "opaque", 0x7A0E60: "opaque_reflection",
    0x7A0EE0: "opaquebackdrop", 0x7A0F60: "alphatest", 0x7A0FE0: "alphatest_reflection", 0x7A1060: "alpha",
    0x7A10E0: "posh_alpha", 0x7A1160: "decal_add", 0x7A11E0: "decal_mul", 0x7A1260: "decal_alphatest",
    0x7A12E0: "decal_alphablend", 0x7A1360: "shadow_opaque", 0x7A1440: "shadow_alphatest", 0x7A1530: "ss_water",
    0x7A15B0: "corona", 0x7A1630: "unlit",
}

# Typed setters: address -> (name, nargs, [(state id, value expression)]). Expressions: ("a", i) argument i (1-based),
# ("eq1", i) argument i == 1 (as 0/1), ("and", i, j) both == 1, ("rgba", ...) packed colour. Read from the disassembly
# of each function (see docs/35 section 3); check_render_states.py verifies the id sequence of each against the exe.
SETTERS = {
    0x50A0E0: ("RS", 2, None),
    0x50A150: ("Depth", 3, [(7, ("eq1", 1)), (14, ("and", 1, 2)), (23, ("a", 3))]),
    0x50A1A0: ("DepthBias", 3, "bias"),
    0x50A200: ("AlphaTest", 3, [(15, ("eq1", 1)), (25, ("a", 2)), (24, ("a", 3))]),
    0x50A240: ("ColorWrite", 5, "colorwrite"),
    0x50A2B0: ("Blend", 4, [(27, ("eq1", 1)), (19, ("a", 2)), (20, ("a", 3)), (171, ("a", 4))]),
    0x50A300: ("Cull", 1, [(22, ("a", 1))]),
    0x50A320: ("BlendAlpha", 4, [(206, ("eq1", 1)), (207, ("a", 2)), (208, ("a", 3)), (209, ("a", 4))]),
    0x50A370: ("BlendFactor", 4, [(193, ("rgba", 1, 2, 3, 4))]),
    0x50A3A0: ("StencilEnable", 1, [(52, ("a", 1))]),
    0x50A3B0: ("TwoSidedStencil", 1, [(185, ("a", 1))]),
    0x50A3D0: ("StencilWriteMask", 1, [(59, ("a", 1))]),
    0x50A3E0: ("StencilFunc", 3, [(56, ("a", 1)), (57, ("a", 2)), (58, ("a", 3))]),
    0x50A410: ("StencilOp", 3, [(55, ("a", 1)), (53, ("a", 2)), (54, ("a", 3))]),
    0x50A440: ("StencilOpCcw", 3, [(188, ("a", 1)), (186, ("a", 2)), (187, ("a", 3))]),
    0x50A480: ("StencilFuncCcw", 3, [(189, ("a", 1))]),
    0x50A4A0: ("Wireframe", 0, [(8, ("c", 2))]),
    0x50A4B0: ("SrgbWrite", 1, "srgb"),
    0x50A4F0: ("ResetBasic", 0, [(22, ("c", 1)), (27, ("c", 0)), (7, ("c", 0)), (168, ("c", 15))]),
    0x50A630: ("ColorWriteRgbA", 3, "colorwrite3"),
}

CALL_RE = re.compile(r"^(?:0x)?([0-9a-f]+)$")


def _fo(va):
    for lo, size, fo in SECTIONS:
        if lo <= va < lo + size:
            return va - lo + fo
    raise ValueError(hex(va))


class Exe:
    def __init__(self, path=None):
        self.data = open(path or os.path.join(GAME, "SplitSecond.exe"), "rb").read()
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
        self.md.detail = False
        self._fn = {}
        self._starts = None
        self._sizes = None

    def u32(self, va):
        return struct.unpack_from("<I", self.data, _fo(va))[0]

    def cstr(self, va):
        o = _fo(va)
        return self.data[o:self.data.index(b"\0", o)].decode("latin-1")

    def load_functions(self, db_path=None):
        db = sqlite3.connect(db_path or os.path.join(ROOT, "analysis", "analysis.sqlite"))
        self._starts = [r[0] for r in db.execute("select addr from functions where addr between 0x401000 and 0xb9a000 order by addr")]

    def bounds(self, va):
        i = bisect.bisect_right(self._starts, va) - 1
        end = self._starts[i + 1] if i + 1 < len(self._starts) else va + 0x400
        return self._starts[i], min(end, self._starts[i] + 0x4000)

    def code(self, va):
        """Instructions of the function starting at va, decoded up to the next function start."""
        if va in self._fn:
            return self._fn[va]
        lo, hi = self.bounds(va)
        o = _fo(lo)
        ins = [(i.address, i.size, i.mnemonic, i.op_str) for i in self.md.disasm(self.data[o:o + hi - lo], lo)]
        self._fn[va] = ins
        return ins

    def disasm(self, va, n):
        o = _fo(va)
        return [(i.address, i.size, i.mnemonic, i.op_str) for i in self.md.disasm(self.data[o:o + n], va)]


def parse_int(s):
    s = s.strip()
    try:
        return int(s, 16) if s.startswith(("0x", "-0x")) else int(s)
    except ValueError:
        return None


REG32 = {"eax", "ebx", "ecx", "edx", "esi", "edi", "ebp", "esp"}


def resolve_operand(ins, k, op, limit=40):
    """Constant value of a push operand (int) or a short string for what it reads. ins[k] is the push."""
    v = parse_int(op)
    if v is not None:
        return v & 0xFFFFFFFF
    if op in REG32:
        scratch = op in ("eax", "ecx", "edx")
        low = {"eax": "al", "ecx": "cl", "edx": "dl"}.get(op, "")
        for j in range(k - 1, max(k - limit, 0) - 1, -1):
            a, sz, m, o = ins[j]
            if m == "call" and scratch:
                t = parse_int(o)
                return f"ret({t:#x})" if t is not None else "ret(virtual)"
            dst = o.split(",")[0].strip()
            if m in ("push", "cmp", "test") or dst not in (op, low):
                continue
            if m == "mov":
                src = o.split(",", 1)[1].strip()
                c = parse_int(src)
                return c & 0xFFFFFFFF if c is not None else src
            if m == "xor" and o == f"{op}, {op}":
                return 0
            if m in ("movzx", "movss", "lea", "add", "sub", "shl", "and", "or", "cvttss2si"):
                return o.split(",", 1)[1].strip()
            if m in ("sete", "setne", "setg", "setl", "seta", "setb"):
                return "flag"
            return f"{m} {o}"
        return op
    return op


def call_args(ins, k, n):
    """The n stack arguments of the call at ins[k] (first argument first), pushes read backwards."""
    out = []
    j = k - 1
    while j >= 0 and len(out) < n:
        a, sz, m, o = ins[j]
        if m == "push":
            out.append(resolve_operand(ins, j, o))
        elif m in ("call", "ret", "jmp") or (m.startswith("j")):
            break
        j -= 1
    return out


def forward_jumps(ins):
    out = []
    for a, sz, m, o in ins:
        if m.startswith("j") and m != "jmp":
            t = parse_int(o)
            if t is not None and t > a:
                out.append((a, t))
    return out


def baseline(exe):
    """State ids and values forced by 0x50a830 through 0x50a7b0(id, value)."""
    ins = exe.code(BASELINE_FN)
    out = {}
    for k, (a, sz, m, o) in enumerate(ins):
        if m == "call" and parse_int(o) == CACHE_FORCE:
            v, i = call_args(ins, k, 2)[::-1]
            out[i] = v
    return out


def _val(expr, args):
    t = expr[0]
    if t == "c":
        return expr[1]
    if t == "a":
        return args[expr[1] - 1]
    if t == "eq1":
        a = args[expr[1] - 1]
        return int(a == 1) if isinstance(a, int) else f"({a}==1)"
    if t == "and":
        a, b = args[expr[1] - 1], args[expr[2] - 1]
        if (isinstance(a, int) and a != 1) or (isinstance(b, int) and b != 1):
            return 0
        if isinstance(a, int) and isinstance(b, int):
            return 1
        return f"({a}==1&&{b}==1)"
    if t == "rgba":
        r, g, b, a = (args[i - 1] for i in expr[1:])
        if all(isinstance(x, int) for x in (r, g, b, a)):
            return (a << 24) | (r << 16) | (g << 8) | b
        return f"argb({a},{r},{g},{b})"
    raise ValueError(expr)


def setter_effects(addr, args):
    """[(state id, value)] written by one call to a typed setter; value is an int or a string when dynamic."""
    name, n, eff = SETTERS[addr]
    if addr == CACHE_SET:
        return [(args[0], args[1])] if isinstance(args[0], int) else [("?", args[1])]
    if isinstance(eff, list):
        return [(i, _val(e, args)) for i, e in eff]
    if eff == "bias":
        f, b, s = args
        if isinstance(f, int) and f == 0:
            return [(195, 0), (175, 0)]
        return [(195, b), (175, s)]
    if eff == "colorwrite":
        r, g, b, a, rt = args
        idx = rt if isinstance(rt, int) else "?"
        sid = {0: 168, 1: 190, 2: 191, 3: 192}.get(idx, "?")
        if all(isinstance(x, int) for x in (r, g, b, a)):
            return [(sid, int(r != 0) | int(g != 0) << 1 | int(b != 0) << 2 | int(a != 0) << 3)]
        return [(sid, f"mask({r},{g},{b},{a})")]
    if eff == "colorwrite3":
        rgb, a, rt = args
        return setter_effects(0x50A240, [int(rgb == 1) if isinstance(rgb, int) else rgb] * 3 + [int(a == 1) if isinstance(a, int) else a, rt])
    if eff == "srgb":
        return [(194, args[0] if not isinstance(args[0], int) else int(args[0] != 0))]
    raise ValueError(addr)


def regions(ins):
    """Forward conditional jumps of a function: (jump address, target, condition text, gate)."""
    out = []
    pos = {a: k for k, (a, sz, m, o) in enumerate(ins)}
    for k, (a, sz, m, o) in enumerate(ins):
        if m.startswith("j") and m != "jmp":
            t = parse_int(o)
            if t is None or t <= a:
                continue
            cmpt = ""
            for j in range(k - 1, max(k - 4, 0) - 1, -1):
                if ins[j][2] in ("cmp", "test", "ucomiss", "comiss", "fcomp", "fnstsw", "sahf"):
                    cmpt = f"{ins[j][2]} {ins[j][3]}"
                    break
            gate = False
            if t in pos:
                for b, _, mm, oo in ins[pos[t]:pos[t] + 8]:
                    if mm == "call":
                        break
                    if mm == "ret":
                        gate = True
                        break
            out.append((a, t, f"{cmpt} ; {m}", gate))
    return out


class Walker:
    """Interpretation of the calls below one root: shadow-state writes in order, scopes, pass-key uses.

    Direct calls are inlined, virtual calls are recorded and not followed, branches are not followed:
    an event inside a forward conditional region carries the condition (`guards`), or `gates` when the region only
    skips to the function's return. `live` is the list of writes not yet undone by a scope pop.
    """

    def __init__(self, exe, max_depth=7):
        self.exe = exe
        self.max_depth = max_depth
        self.base = baseline(exe)
        self.live = []
        self.marks = []
        self.passes = []
        self.log = []
        self._rel = {}
        self._rel_stack = set()
        self._reg = {}

    def regions_of(self, va):
        if va not in self._reg:
            self._reg[va] = regions(self.exe.code(va))
        return self._reg[va]

    def relevant(self, va):
        if va in self._rel:
            return self._rel[va]
        if va in self._rel_stack:
            return False
        self._rel_stack.add(va)
        r = False
        for a, sz, m, o in self.exe.code(va):
            if m == "call":
                t = parse_int(o)
                if t is None:
                    continue
                if t in SETTERS or t in GETTERS or t in (PUSH_SCOPE, POP_SCOPE) or t in UNDO_N or t == 0x50A310:
                    r = True
                    break
                if 0x401000 <= t < 0xB9A000 and not (0x50A000 <= t < 0x50B400) and self.relevant(t):
                    r = True
                    break
            elif m == "mov" and re.fullmatch(r"dword ptr \[e.. \+ 0x794\], e(ax|cx|di)", o) and not (0x41FD00 <= a < 0x420100 or 0x50A000 <= a < 0x50B400):
                r = True
                break
        self._rel_stack.discard(va)
        self._rel[va] = r
        return r

    def _ctx(self, va, a, inherited):
        g, gt = list(inherited[0]), list(inherited[1])
        for j, t, text, gate in self.regions_of(va):
            if j < a < t:
                (gt if gate else g).append(f"{j:x}: {text}")
        return g, gt

    def walk(self, va, depth=0, chain=(), inherited=((), ())):
        ins = self.exe.code(va)
        for k, (a, sz, m, o) in enumerate(ins):
            site = chain + (va,)
            if m == "mov" and re.fullmatch(r"dword ptr \[e.. \+ 0x794\], e(ax|cx|di)", o) and not (0x41FD00 <= a < 0x420100 or 0x50A000 <= a < 0x50B400):
                g, gt = self._ctx(va, a, inherited)
                self.marks.append(len(self.live))
                self.log.append(dict(kind="push", addr=a, fn=va, depth=depth, guards=g, gates=gt))
                continue
            if m != "call":
                continue
            t = parse_int(o)
            g, gt = self._ctx(va, a, inherited)
            ev = dict(addr=a, fn=va, depth=depth, chain=chain, guards=g, gates=gt)
            if t is None:
                self.log.append(dict(kind="vcall", **ev))
                continue
            if t in GETTERS:
                self.passes.append(dict(name=GETTERS[t], live=list(self.live), scope=list(self.live[self.marks[-1]:]) if self.marks else [], **ev))
                self.log.append(dict(kind="pass", name=GETTERS[t], **ev))
            elif t == PUSH_SCOPE:
                self.marks.append(len(self.live))
                self.log.append(dict(kind="push", **ev))
            elif t == POP_SCOPE:
                if self.marks:
                    del self.live[self.marks.pop():]
                self.log.append(dict(kind="pop", **ev))
            elif t == 0x50A310 or t in UNDO_N:
                n = 1 if t == 0x50A310 else UNDO_N[t]
                if n is None:
                    r = call_args(ins, k, 1)
                    n = r[0] if r and isinstance(r[0], int) else 0
                if n:
                    del self.live[max(len(self.live) - n, 0):]
                self.log.append(dict(kind="undo", n=n, **ev))
            elif t in SETTERS:
                name, n, _ = SETTERS[t]
                args = call_args(ins, k, n)
                args += ["stack"] * (n - len(args))
                for sid, val in setter_effects(t, args):
                    w = dict(id=sid, value=val, setter=name, **ev)
                    self.live.append(w)
                    self.log.append(dict(kind="set", **w))
            elif t == FLUSH:
                self.log.append(dict(kind="flush", **ev))
            elif 0x401000 <= t < 0xB9A000 and not (0x50A000 <= t < 0x50B400) and self.relevant(t):
                self.log.append(dict(kind="call", target=t, **ev))
                if depth < self.max_depth:
                    entry = len(self.marks)
                    self.walk(t, depth + 1, chain + (va,), (tuple(g), tuple(gt)))
                    if len(self.marks) > entry:
                        del self.live[self.marks[entry]:]
                        del self.marks[entry:]
        return self.log


def fmt_val(v):
    if isinstance(v, tuple) and v and v[0] == "maybe":
        return f"maybe({fmt_val(v[1])}->{fmt_val(v[2])})"
    if isinstance(v, int):
        return hex(v) if v > 9 else str(v)
    return str(v)


def main():
    exe = Exe()
    exe.load_functions()
    for root in (int(x, 16) for x in sys.argv[1:]):
        w = Walker(exe)
        print(f"== root {root:x}")
        for ev in w.walk(root):
            ind = "  " * ev["depth"]
            gd = ("  if[" + " & ".join(ev["guards"]) + "]" if ev["guards"] else "") + ("  gate[" + " & ".join(ev["gates"]) + "]" if ev["gates"] else "")
            if ev["kind"] == "set":
                print(f"{ind}{ev['addr']:x} {ev['setter']} {RS_NAMES.get(ev['id'], ev['id'])}={fmt_val(ev['value'])}{gd}")
            elif ev["kind"] == "pass":
                print(f"{ind}{ev['addr']:x} PASS {ev['name']}{gd}")
            elif ev["kind"] in ("push", "pop", "undo", "flush"):
                print(f"{ind}{ev['addr']:x} {ev['kind'].upper()}{gd}")




EXTRA_ROOTS = [0x4B9400, 0x4B94B0, 0x4B9560, 0x455E30, 0x483E40, 0x7AD820, 0x814D10, 0xAE60B0, 0xAE6190, 0x484000]
SCENE = 0x4B7BB0


def roots(exe):
    ins = exe.code(SCENE)
    w = Walker(exe)
    out = []
    for a, sz, m, o in ins:
        if m == "call":
            t = parse_int(o)
            if t and 0x401000 <= t < 0xB9A000 and not (0x50A000 <= t < 0x50B400) and w.relevant(t) and t not in out:
                out.append(t)
    return out + [r for r in EXTRA_ROOTS if r not in out]


def effective(live):
    """Per state id: (definite value or None, [(value, guards, gates)] for guarded writes after it)."""
    out = {}
    for w in live:
        e = out.setdefault(w["id"], dict(value=None, alt=[]))
        if not w["guards"]:
            e["value"] = w["value"]
            e["alt"] = []
        else:
            e["alt"].append((w["value"], tuple(w["guards"])))
    return out


def sites(exe):
    """Every pass-key use below the roots: dict(name, root, addr, fn, live)."""
    res = []
    for r in roots(exe):
        w = Walker(exe)
        w.walk(r)
        for p in w.passes:
            res.append(dict(root=r, **p))
    return res


CREATE_DECL = 0x5082A0
MEMSET = 0x756760
USAGE_MAP = {0: 0, 1: 1, 2: 2, 3: 3, 4: 4, 5: 5, 6: 6, 7: 7, 8: 8, 9: 0, 10: 10, 11: 11, 12: 12, 13: 13}


def type_map(exe):
    """File vertex-element type -> D3DDECLTYPE, from the jump table of 0x513ea0 (17 entries, others UNUSED = 0x11)."""
    out = {}
    for i in range(17):
        t = exe.u32(0x513F14 + 4 * i)
        ins = exe.disasm(t, 8)
        out[i] = 0 if ins[0][2] == "xor" else parse_int(ins[0][3].split(",")[1])
    return out


def usage_map(exe):
    """File vertex-element usage -> D3DDECLUSAGE, from the jump table of 0x513da0 (14 entries, others 0)."""
    out = {}
    for i in range(14):
        t = exe.u32(0x513DFC + 4 * i)
        ins = exe.disasm(t, 8)
        out[i] = 0 if ins[0][2] == "xor" else parse_int(ins[0][3].split(",")[1])
    return out


def builtin_declarations(exe):
    """Vertex declarations the exe builds itself: call sites of 0x5082a0 with a static or stack-built element array."""
    db = sqlite3.connect(os.path.join(ROOT, "analysis", "analysis.sqlite"))
    fns = sorted({r[0] for r in db.execute("select f.addr from xrefs x join functions f on f.addr=(select max(addr) from functions where addr<=x.src) where x.dst=? and x.kind='call'", (CREATE_DECL,))})
    out = []
    for f in fns:
        ins = exe.code(f)
        sp = 0
        reg = {}
        lea = {}
        mem = {}
        for k, (a, sz, m, o) in enumerate(ins):
            if m == "push":
                sp -= 4
            elif m == "pop":
                sp += 4
            elif m == "sub" and o.startswith("esp,"):
                sp -= parse_int(o.split(",")[1])
            elif m == "add" and o.startswith("esp,"):
                sp += parse_int(o.split(",")[1])
            elif m == "lea":
                d, s_ = (x.strip() for x in o.split(",", 1))
                mm = re.fullmatch(r"\[esp(?: \+ (0x[0-9a-f]+))?\]", s_)
                if mm:
                    lea[d] = sp + (parse_int(mm.group(1)) if mm.group(1) else 0)
                else:
                    lea.pop(d, None)
            elif m == "mov":
                d, s_ = (x.strip() for x in o.split(",", 1))
                mm = re.fullmatch(r"dword ptr \[esp(?: \+ (0x[0-9a-f]+))?\]", d)
                if mm:
                    v = parse_int(s_)
                    mem[sp + (parse_int(mm.group(1)) if mm.group(1) else 0)] = v if v is not None else reg.get(s_)
                elif d in REG32:
                    reg[d] = parse_int(s_)
                    lea.pop(d, None)
            elif m == "xor" and o.split(",")[0].strip() == o.split(",")[1].strip():
                reg[o.split(",")[0].strip()] = 0
            elif m == "call":
                t = parse_int(o)
                pushes = []
                for j in range(k - 1, max(k - 16, 0) - 1, -1):
                    if ins[j][2] == "push":
                        pushes.append(ins[j][3])
                    elif ins[j][2] in ("call", "ret") or ins[j][2].startswith("j"):
                        break
                if t == MEMSET and len(pushes) >= 3 and pushes[0] in lea:
                    n = parse_int(pushes[2]) if parse_int(pushes[2]) is not None else reg.get(pushes[2])
                    if isinstance(n, int):
                        for d in range(0, n, 4):
                            mem[lea[pushes[0]] + d] = 0
                if t == CREATE_DECL and len(pushes) >= 2:
                    args = call_args(ins, k, 3)
                    n = args[1]
                    els = None
                    static = args[0] if isinstance(args[0], int) else None
                    if static is not None and static >= 0xB00000 and isinstance(n, int):
                        els = [exe.u32(static + 4 * i) for i in range(5 * n)]
                    elif pushes[0] in lea and isinstance(n, int):
                        els = [mem.get(lea[pushes[0]] + 4 * i) for i in range(5 * n)]
                        if any(e is None for e in els):
                            els = None
                    out.append(dict(fn=f, addr=a, count=n if isinstance(n, int) else None, elements=els, static=static))
    return out


SAMPLER_BLOCK = {  # D3DSAMP type written by 0x516a80 -> field offset of the block (docs/33 section 5.2)
    1: 0x00, 2: 0x04, 3: 0x08, 4: 0x2C, 6: 0x18, 7: 0x20, 8: 0x24, 9: 0x14, 10: 0x10, 11: 0x58, 12: 0x54, 13: 0x50,
}


def gfx_blend(exe):
    """Scaleform blend modes (GRenderer vtable at 0xbc93cc): (op, src, dst, src_alpha, dst_alpha) per mode, 15 modes."""
    return [tuple(exe.u32(0xD18478 + 20 * i + 4 * j) for j in range(5)) for i in range(15)]


def fmt_write(w):
    return w


def pass_variants(exe):
    """Per pass: variants = distinct write sets in the nearest scope at each pass-key use, with the uses that share them."""
    by = {}
    for st in sites(exe):
        e = effective(st["scope"])
        definite = tuple(sorted((i, v["value"]) for i, v in e.items() if v["value"] is not None))
        alt = tuple(sorted((i, a[0], " && ".join(g.split(": ", 1)[1] for g in a[1])) for i, v in e.items() for a in v["alt"]))
        alt = tuple(dict.fromkeys(alt))
        key = (definite, alt)
        vs = by.setdefault(st["name"], {})
        vs.setdefault(key, []).append((st["root"], st["fn"], st["addr"]))
    return {n: [dict(definite=k[0], guarded=k[1], sites=sorted(set(v))) for k, v in sorted(vs.items(), key=lambda kv: kv[1][0])] for n, vs in by.items()}


def setter_ids(exe, addr):
    """State ids a typed setter writes through 0x50a0e0, in call order ('c' for ids taken from a table)."""
    ins = exe.code(addr)
    out = []
    for k, (a, sz, m, o) in enumerate(ins):
        if m == "call" and parse_int(o) == CACHE_SET:
            r = call_args(ins, k, 2)
            out.append(r[0] if r and isinstance(r[0], int) else "?")
        elif m == "call" and parse_int(o) in SETTERS and parse_int(o) != CACHE_SET:
            out.append(("->", parse_int(o)))
    return out


def scene_program(exe):
    """Ordered state writes, scopes and relevant calls made directly by the scene renderer 0x4b7bb0."""
    w = Walker(exe, max_depth=0)
    out = []
    for ev in w.walk(SCENE):
        k = ev["kind"]
        if k == "set":
            out.append(dict(kind="set", addr=ev["addr"], setter=ev["setter"], id=ev["id"], value=ev["value"], guards=ev["guards"]))
        elif k in ("push", "pop", "undo", "flush"):
            out.append(dict(kind=k, addr=ev["addr"], guards=ev["guards"]))
        elif k == "call":
            out.append(dict(kind="call", addr=ev["addr"], target=ev["target"], guards=ev["guards"]))
    return out


def function_writes(exe):
    """Every state write made through the cache or a typed setter, per calling function (the whole .text)."""
    db = sqlite3.connect(os.path.join(ROOT, "analysis", "analysis.sqlite"))
    out = []
    for a, sz in db.execute("select addr, size from functions where addr between 0x401000 and 0xb9a000 order by addr"):
        if 0x50A000 <= a < 0x50B400 or a in (PUSH_SCOPE, POP_SCOPE):
            continue
        ins = exe.code(a)
        for k, (ad, s_, m, o) in enumerate(ins):
            if m != "call":
                continue
            t = parse_int(o)
            if t in SETTERS:
                n = SETTERS[t][1]
                args = call_args(ins, k, n)
                args += ["stack"] * (n - len(args))
                for sid, val in setter_effects(t, args):
                    out.append(dict(fn=a, addr=ad, setter=SETTERS[t][0], id=sid, value=val))
    return out


def vendor_writes(exe):
    """Direct SetRenderState calls through the device vtable slot +0xe4 with a constant state id, outside the GFx renderer."""
    db = sqlite3.connect(os.path.join(ROOT, "analysis", "analysis.sqlite"))
    out = []
    for a, sz in db.execute("select addr, size from functions where addr between 0x401000 and 0xb9a000 order by addr"):
        if 0x534000 <= a < 0x536300 or 0x50A000 <= a < 0x50B400 or a == FLUSH:
            continue
        ins = exe.code(a)
        for k, (ad, s_, m, o) in enumerate(ins):
            mm = re.fullmatch(r"(e..), dword ptr \[e.. \+ 0xe4\]", o) if m == "mov" else None
            if not mm:
                continue
            for j in range(k + 1, min(k + 20, len(ins))):
                if ins[j][2] == "call" and ins[j][3] == mm.group(1):
                    pu = []
                    for x in range(j - 1, max(k - 12, 0) - 1, -1):
                        if ins[x][2] == "push":
                            pu.append(resolve_operand(ins, x, ins[x][3]))
                        if len(pu) == 3:
                            break
                    if len(pu) == 3 and isinstance(pu[1], int) and pu[1] == 0x9A:
                        out.append(dict(fn=a, addr=ins[j][0], id=pu[1], value=pu[2]))
                    break
    return out


_NO_DST = {0x00, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F,
           0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x51, 0x52, 0x53}


def colour_outputs(code):
    """Indices of the colour output registers (oC#) a D3D9 SM3 pixel shader writes."""
    n = len(code) // 4
    t = struct.unpack_from(f"<{n}I", code)
    i, outs = 1, set()
    while i < n:
        w = t[i]
        op = w & 0xFFFF
        if op == 0xFFFE:
            i += 1 + ((w >> 16) & 0x7FFF)
            continue
        if op == 0xFFFF:
            break
        ln = (w >> 24) & 0xF
        d = t[i + 2] if op == 0x1F else (None if op in _NO_DST or ln < 1 else t[i + 1])
        if d is not None and ((d >> 28) & 7) | ((d >> 8) & 0x18) == 8:
            outs.add(d & 0x7FF)
        i += 1 + ln
    return tuple(sorted(outs))


def extract(exe=None):
    exe = exe or Exe()
    if exe._starts is None:
        exe.load_functions()
    return dict(
        baseline=sorted(baseline(exe).items()),
        passes=pass_variants(exe),
        scene=scene_program(exe),
        writes=function_writes(exe),
        vendor=vendor_writes(exe),
        type_map=type_map(exe),
        usage_map=usage_map(exe),
        builtin=builtin_declarations(exe),
        gfx_blend=gfx_blend(exe),
        colorwrite_ids=[exe.u32(0xD16BC4 + 4 * i) for i in range(4)],
    )


def _rv(v):
    if isinstance(v, int):
        return f"Value::Const({v:#x})" if v > 9 else f"Value::Const({v})"
    return 'Value::Dyn("' + str(v).replace("\\", "\\\\").replace('"', '\\"') + '")'


def _sid(i):
    return "0xffff" if not isinstance(i, int) else str(i)


def to_rust(d):
    """Text of ss-materials/src/render_state/table.rs."""
    o = []
    w = o.append
    w("//! Generated by tools/render_states.py from SplitSecond.exe (docs/35). Do not edit; check_render_states.py compares it with a fresh extraction.\n")
    w("use super::*;\n")
    w("/// State values forced by `0x50a830` at device start (D3D9 raw values).")
    w("pub const BASELINE: &[(u16, u32)] = &[" + ", ".join(f"({i}, {v:#x})" if v > 9 else f"({i}, {v})" for i, v in d["baseline"]) + "];\n")
    w("/// State ids of colour-write targets 0..3 (table at `0xd16bc4`).")
    w("pub const COLOR_WRITE_IDS: [u16; 4] = [" + ", ".join(str(x) for x in d["colorwrite_ids"]) + "];\n")
    w("/// Typed setters of the cache object `[0xd64b3c]`: address, name, argument count, states written (0xffff = chosen by an argument).")
    w("pub const SETTERS: &[Setter] = &[")
    for a, (n, na, eff) in SETTERS.items():
        ids = []
        if isinstance(eff, list):
            ids = [i for i, _ in eff]
        elif eff == "bias":
            ids = [195, 175]
        elif eff in ("colorwrite", "colorwrite3"):
            ids = [0xFFFF]
        elif eff == "srgb":
            ids = [194]
        elif n == "RS":
            ids = [0xFFFF]
        w(f'    Setter {{ address: {a:#x}, name: "{n}", args: {na}, states: &[{", ".join(str(i) for i in ids)}] }},')
    w("];\n")
    w("/// Pass-key uses below the scene renderer's callees: per pass, the distinct write sets of the nearest scope and the uses that share them.")
    w("pub const PASSES: &[PassStates] = &[")
    for n, vs in d["passes"].items():
        w(f'    PassStates {{ pass: "{n}", variants: &[')
        for v in vs:
            de = ", ".join(f"Write {{ state: {_sid(i)}, value: {_rv(x)}, guard: \"\" }}" for i, x in v["definite"])
            gu = ", ".join(f"Write {{ state: {_sid(i)}, value: {_rv(x)}, guard: {_rs(g)} }}" for i, x, g in v["guarded"])
            si = ", ".join(f"Site {{ root: {r:#x}, function: {f:#x}, address: {a:#x} }}" for r, f, a in v["sites"])
            w(f"        Variant {{ definite: &[{de}], guarded: &[{gu}], sites: &[{si}] }},")
        w("    ] },")
    w("];\n")
    w("/// Operations of the scene renderer `0x4b7bb0` itself, in code order (`guards`: the conditions of the forward jumps that enclose the operation, loop bounds included).")
    w("pub const SCENE: &[SceneOp] = &[")
    for e in d["scene"]:
        g = "&[" + ", ".join(_rs(x.split(": ", 1)[1]) for x in e["guards"]) + "]"
        if e["kind"] == "set":
            op = f'Op::Set {{ setter: "{e["setter"]}", state: {_sid(e["id"])}, value: {_rv(e["value"])} }}'
        elif e["kind"] == "call":
            op = f'Op::Call({e["target"]:#x})'
        else:
            op = "Op::" + e["kind"].capitalize()
        w(f"    SceneOp {{ address: {e['addr']:#x}, guards: {g}, op: {op} }},")
    w("];\n")
    w("/// Every state write made through the cache by a function of the exe (typed setters expanded), 0xffff = state chosen at run time.")
    w("pub const CODE_WRITES: &[CodeWrite] = &[")
    for e in d["writes"]:
        w(f'    CodeWrite {{ function: {e["fn"]:#x}, address: {e["addr"]:#x}, setter: "{e["setter"]}", state: {_sid(e["id"])}, value: {_rv(e["value"])} }},')
    w("];\n")
    w("/// Direct `SetRenderState(D3DRS_POINTSIZE, value)` calls through the device vtable (vendor command channel, docs/35 section 6).")
    w("pub const VENDOR_WRITES: &[VendorWrite] = &[")
    for e in d["vendor"]:
        w(f'    VendorWrite {{ function: {e["fn"]:#x}, address: {e["addr"]:#x}, state: {e["id"]}, value: {_rv(e["value"])} }},')
    w("];\n")
    w("/// Scaleform blend modes of the GFx renderer (tables `0xd183c0` / `0xd18478`): blend op, src, dst, src alpha, dst alpha.")
    w("pub const GFX_BLEND: [[u32; 5]; 15] = [" + ", ".join("[" + ", ".join(str(x) for x in r) + "]" for r in d["gfx_blend"]) + "];\n")
    w("/// File vertex-element type -> D3DDECLTYPE (`0x513ea0`, jump table at `0x513f14`); anything above 16 is UNUSED (17).")
    w("pub const FILE_TYPE: [u8; 17] = [" + ", ".join(str(d["type_map"][i]) for i in range(17)) + "];\n")
    w("/// File vertex-element usage -> D3DDECLUSAGE (`0x513da0`, jump table at `0x513dfc`); anything above 13 is 0.")
    w("pub const FILE_USAGE: [u8; 14] = [" + ", ".join(str(d["usage_map"][i]) for i in range(14)) + "];\n")
    w("/// Vertex declarations the exe builds itself through `0x5082a0` (elements as in the file: stream, offset, type, usage, index).")
    w("pub const BUILTIN_DECLS: &[BuiltinDecl] = &[")
    for e in d["builtin"]:
        if e["elements"] is None:
            els = ""
            note = "None"
        else:
            n = e["count"]
            els = ", ".join("[" + ", ".join(str(x) for x in e["elements"][5 * i:5 * i + 5]) + "]" for i in range(n))
            note = "Some(&[" + els + "])"
        w(f"    BuiltinDecl {{ function: {e['fn']:#x}, address: {e['addr']:#x}, elements: {note} }},")
    w("];\n")
    w("/// Sampler block field offset behind each `SetSamplerState` type written by `0x516a80` (D3DSAMP type, offset).")
    w("pub const SAMPLER_BLOCK: &[(u32, u32)] = &[" + ", ".join(f"({t}, {off:#x})" for t, off in sorted(SAMPLER_BLOCK.items())) + "];")
    return "\n".join(o) + "\n"


def _rs(g):
    return '"' + g.replace("\\", "\\\\").replace('"', '\\"') + '"'


RUST_PATH = os.path.join(ROOT, "ss", "ss-materials", "src", "render_state", "table.rs")


def main(argv=None):
    argv = argv if argv is not None else sys.argv[1:]
    if argv and argv[0] == "--rust":
        text = to_rust(extract())
        os.makedirs(os.path.dirname(RUST_PATH), exist_ok=True)
        open(RUST_PATH, "w").write(text)
        print("wrote", RUST_PATH, len(text))
        return
    exe = Exe()
    exe.load_functions()
    for root in (int(x, 16) for x in argv):
        w = Walker(exe)
        print(f"== root {root:x}")
        for ev in w.walk(root):
            ind = "  " * ev["depth"]
            gd = ("  if[" + " & ".join(ev["guards"]) + "]" if ev["guards"] else "") + ("  gate[" + " & ".join(ev["gates"]) + "]" if ev["gates"] else "")
            if ev["kind"] == "set":
                print(f"{ind}{ev['addr']:x} {ev['setter']} {RS_NAMES.get(ev['id'], ev['id'])}={fmt_val(ev['value'])}{gd}")
            elif ev["kind"] == "pass":
                print(f"{ind}{ev['addr']:x} PASS {ev['name']}{gd}")
            elif ev["kind"] in ("push", "pop", "undo", "flush", "call"):
                print(f"{ind}{ev['addr']:x} {ev['kind'].upper()}{gd}")


if __name__ == "__main__":
    main()
