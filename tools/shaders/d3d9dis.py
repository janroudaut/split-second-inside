"""Minimal D3D9 SM2/SM3 bytecode disassembler + .fxc/.cxf container scan (tokens only, no D3DX).

Bytecode layout (little-endian u32 tokens):
  version  0xFFFE0300 = vs_3_0, 0xFFFF0300 = ps_3_0
  instr    bits 0-15 opcode, 16-23 controls, 24-27 operand-token count, 31 = 0
  comment  opcode 0xFFFE, length in bits 16-30 (CTAB lives here)
  end      0x0000FFFF
  dst      bits 0-10 reg, 28-30 + 11-12 type, 16-19 write mask, 20-23 modifier, 31 = 1
  src      bits 0-10 reg, 16-23 swizzle, 24-27 modifier
"""
import re
import struct

OPS = {0: "nop", 1: "mov", 2: "add", 3: "sub", 4: "mad", 5: "mul", 6: "rcp", 7: "rsq", 8: "dp3", 9: "dp4", 10: "min",
       11: "max", 12: "slt", 13: "sge", 14: "exp", 15: "log", 16: "lit", 17: "dst", 18: "lrp", 19: "frc", 20: "m4x4",
       21: "m4x3", 22: "m3x4", 23: "m3x3", 24: "m3x2", 25: "call", 26: "callnz", 27: "loop", 28: "ret", 29: "endloop",
       30: "label", 31: "dcl", 32: "pow", 33: "crs", 34: "sgn", 35: "abs", 36: "nrm", 37: "sincos", 38: "rep",
       39: "endrep", 40: "if", 41: "ifc", 42: "else", 43: "endif", 44: "break", 45: "breakc", 46: "mova", 47: "defb",
       48: "defi", 66: "texld", 65: "texkill", 81: "def", 82: "defi", 83: "defb", 88: "cmp", 90: "dp2add", 91: "dsx",
       92: "dsy", 93: "texldd", 94: "setp", 95: "texldl", 96: "breakp"}
RT = {0: "r", 1: "v", 2: "c", 3: "a", 4: "oRast", 5: "oD", 6: "o", 7: "i", 8: "oC", 9: "oDepth", 10: "s", 14: "b",
      15: "aL", 17: "vFace/vPos", 19: "p"}
SRCMOD = {0: "{}", 1: "-{}", 2: "{}_bias", 3: "-{}_bias", 4: "{}_bx2", 5: "-{}_bx2", 6: "1-{}", 7: "{}_x2", 8: "-{}_x2",
          9: "{}_dz", 10: "{}_dw", 11: "abs({})", 12: "-abs({})", 13: "!{}"}


def regtype(t):
    return ((t >> 28) & 7) | ((t >> 8) & 0x18)


def reg(t, rel=None):
    n = t & 0x7FF
    rt = regtype(t)
    if rt == 2 and (t >> 13) & 1:
        return f"c[{rel or 'a0'}+{n}]"
    return f"{RT.get(rt, 't%d' % rt)}{n}"


def swz(t):
    s = (t >> 16) & 0xFF
    if s == 0xE4:
        return ""
    return "." + "".join("xyzw"[(s >> (2 * i)) & 3] for i in range(4))


def mask(t):
    m = (t >> 16) & 15
    return "" if m == 15 else "." + "".join(c for i, c in enumerate("xyzw") if m >> i & 1)


def f32(u):
    return struct.unpack("<f", struct.pack("<I", u))[0]


def tokens(code):
    return struct.unpack(f"<{len(code) // 4}I", code[:len(code) // 4 * 4])


def decode(code):
    """Return (insts, ctab_blobs). inst = dict(op, name, ctl, dst, srcs, imm) ; dst/src = dict(t, n, swz|mask, mod)."""
    t = tokens(code)
    insts, ctab = [], []
    i = 1
    while i < len(t):
        tok = t[i]
        op = tok & 0xFFFF
        if op == 0xFFFF:
            break
        if op == 0xFFFE:
            n = (tok >> 16) & 0x7FFF
            raw = struct.pack(f"<{n}I", *t[i + 1:i + 1 + n])
            if raw[:4] == b"CTAB":
                ctab.append(raw)
            i += 1 + n
            continue
        n = (tok >> 24) & 15
        a = t[i + 1:i + 1 + n]
        ins = dict(op=op, name=OPS.get(op, f"op{op}"), ctl=(tok >> 16) & 0xFF, dst=None, srcs=[], imm=None)
        if op in (81, 82, 83):
            ins["dst"] = dict(t=regtype(a[0]), n=a[0] & 0x7FF, mask=15, mod=0, rel=0)
            ins["imm"] = [f32(x) if op == 81 else x for x in a[1:5]] if op != 83 else [a[1]]
        elif op == 31:
            ins["dst"] = dict(t=regtype(a[1]), n=a[1] & 0x7FF, mask=(a[1] >> 16) & 15, mod=0, rel=0)
            ins["imm"] = [a[0]]
        else:
            has_dst = op not in (25, 26, 27, 28, 29, 30, 38, 39, 40, 41, 42, 43, 44, 45, 96, 65)
            for k, x in enumerate(a):
                d = dict(t=regtype(x), n=x & 0x7FF, rel=(x >> 13) & 1)
                if k == 0 and has_dst:
                    d.update(mask=(x >> 16) & 15, mod=(x >> 20) & 15)
                    ins["dst"] = d
                else:
                    d.update(swz=(x >> 16) & 0xFF, mod=(x >> 24) & 15)
                    ins["srcs"].append(d)
        insts.append(ins)
        i += 1 + n
    return insts, ctab


def fmt(d):
    r = f"{RT.get(d['t'], 't%d' % d['t'])}{d['n']}"
    if d["t"] == 2 and d["rel"]:
        r = f"c[a0+{d['n']}]"
    if "swz" in d:
        s = d["swz"]
        if s != 0xE4:
            r += "." + "".join("xyzw"[(s >> (2 * i)) & 3] for i in range(4))
        return SRCMOD.get(d["mod"], "{}").format(r)
    m = d["mask"]
    return r + ("" if m == 15 else "." + "".join(c for i, c in enumerate("xyzw") if m >> i & 1))


def disasm(code):
    """Return (text lines, ctab blobs); code starts at the version token."""
    insts, ctab = decode(code)
    out = [{0xFFFE0300: "vs_3_0", 0xFFFF0300: "ps_3_0"}.get(tokens(code)[0], "?")]
    for ins in insts:
        name, op = ins["name"], ins["op"]
        if op in (81, 82, 83):
            out.append(f"{name} {fmt(ins['dst'])}, " + ", ".join(f"{v:.6g}" for v in ins["imm"]))
            continue
        if op == 31:
            out.append(f"dcl {fmt(ins['dst'])}")
            continue
        if op in (40, 41, 45):
            name += "_" + ["", "gt", "eq", "ge", "lt", "ne", "le"][ins["ctl"] & 7]
        if ins["dst"]:
            name += {1: "_sat", 2: "_pp", 4: "_centroid", 3: "_sat_pp"}.get(ins["dst"]["mod"], "")
        out.append(f"{name} " + ", ".join(([fmt(ins["dst"])] if ins["dst"] else []) + [fmt(x) for x in ins["srcs"]]))
    return out, ctab


def ctab_consts(raw):
    """Parse CTAB blob (starts with 'CTAB'): list of (name, regset, reg, count)."""
    b = raw[4:]
    size, creator, ver, ncons, cinfo, flags, target = struct.unpack_from("<7I", b, 0)
    res = []
    for k in range(ncons):
        nameoff, rset, rindex, rcount, _, tinfo, defv = struct.unpack_from("<IHHHHII", b, cinfo + 20 * k)
        nm = b[nameoff:b.index(b"\0", nameoff)].decode("latin1")
        res.append((nm, {0: "b", 1: "i", 2: "f", 3: "s"}.get(rset, rset), rindex, rcount))
    return res


def scan(data):
    """Yield (offset, bytecode) for every shader in a .cxf/.fxc (found by version token ... END)."""
    for m in re.finditer(rb"\x00\x03[\xfe\xff]\xff", data):
        s = m.start()
        if s % 1 == 0 and s >= 4:
            ln = struct.unpack_from("<I", data, s - 4)[0]
            if 8 <= ln < 0x20000 and s + ln <= len(data) and data[s + ln - 4:s + ln] == b"\xff\xff\x00\x00":
                yield s, data[s:s + ln]
