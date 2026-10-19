"""Lifts one row handler of the Havok solver 0x6bf460 to Rust-like SSA, for one branch path.

    lift_rows.py TYPE_HEX SIZE_HEX [path decisions 1,0,...]

One element of the type is placed in a stream between a header (accumulators a1, a2) and the terminator; the solver is run with one step of one sweep on kind-1
accumulators, so the end pass is a plain blend. Output: the temporaries, then the stores of the row proper (velocity words `a1[0x10..]` / `a2[0x10..]` BEFORE the
blend, the result words `res[..]`), then the branch decisions taken (`a < b` etc.). Leaves: `a1[0xOFF]`, `a2[0xOFF]` accumulator words, `el[0xOFF]` element bytes,
`res[0xOFF]` result bytes, `si[0xOFF]` solver info.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ssa  # noqa: E402

SI, ACC, STREAM, RES = 0x27600000, 0x27400000, 0x27401000, 0x27800000


def lift(ty, size, path=()):
    regions = {"si": (SI, 0x200), "a1": (ACC + 0x80, 0x80), "a2": (ACC + 0x100, 0x80), "res": (RES, 0x40), "el": (STREAM + 0x10, size)}
    em = ssa.SymEmu(regions, list(path))
    em.hook(0x75BBE0, lambda e: None, pops=0)
    em.wb(RES, bytes([0xA5]) * 0x40)
    em.wb(0xD7BFF8, bytes([1]))
    em.w32(SI + 0x114, 1)
    em.w32(SI + 0x118, 1)
    hdr = bytearray(16)
    hdr[0] = 1
    hdr[4:6] = (1).to_bytes(2, "little")
    hdr[6:8] = (2).to_bytes(2, "little")
    em.wb(STREAM, bytes(hdr))
    em.wb(STREAM + 0x10, bytes([ty]))
    em.wb(STREAM + 0x10 + size, bytes(16))
    em.wb(ACC, bytes([1]))
    em.wb(ACC + 0x80, bytes([1]))
    em.wb(ACC + 0x100, bytes([1]))
    em.wb(ACC + 0x180, bytes([3]))
    em.call(0x6BF460, args=(SI, STREAM, ACC, RES))
    return em, regions


def strip_blend(e):
    """The last-step blend stores `d = v - s` (`x - a[0x40 + k]`): the row's own value is `x`."""
    if e.op == "-" and e.args[1].op == "leaf" and e.args[1].name[:2] in ("a1", "a2") and int(e.args[1].name[5:-1], 16) in range(0x40, 0x60):
        return e.args[0]
    return e


def rust(e):
    """Rust expression of a node (leaves read the accumulators `ca`, `cb`, the element `e(word)`, the results `res[r + word]` and the solver info `si`)."""
    import struct
    if e.op == "leaf":
        n, off = e.name[:-1].split("[")
        off = int(off, 16)
        return {"a1": "ca.f(0x%x)", "a2": "cb.f(0x%x)", "si": "si.f(0x%x)"}[n] % off if n in ("a1", "a2", "si") else ("e(%d)" % (off // 4) if n == "el" else "rs[%d]" % (off // 4))
    if e.op == "const":
        return "f32::from_bits(0x%08x)" % struct.unpack("<I", struct.pack("<f", e.args[0]))[0]
    a = [rust(x) for x in e.args]
    if e.op in ("+", "-", "*", "/"):
        return "(%s %s %s)" % (a[0], e.op, a[1])
    return {"neg": "(-%s)", "abs": "%s.abs()", "sqrt": "%s.sqrt()"}[e.op] % a[0]


def main():
    ty, size = int(sys.argv[1], 16), int(sys.argv[2], 16)
    if "--tree" in sys.argv:
        print("\n".join(tree(ty, size)))
        return
    args = [a for a in sys.argv[3:] if a not in ("--rust", "--tree")]
    path = [int(x) for x in args[0].split(",") if x] if args else []
    as_rust = "--rust" in sys.argv
    em, regions = lift(ty, size, path)
    rows = {}
    for a in dict.fromkeys(em.order):
        r = em.region_of(a)
        if not r or a not in em.sym:
            continue
        name, off = r
        if name in ("a1", "a2") and 0x10 <= off < 0x30 and off % 16 < 0xc:
            rows[a] = strip_blend(em.sym[a])
        elif name == "res":
            rows[a] = em.sym[a]
    if as_rust:
        names = {}
        for a, e in rows.items():
            r = em.region_of(a)
            if e.op == "leaf" and e.name == "%s[0x%x]" % r:
                continue
            names[a] = ("%s_%x" % (r[0], r[1])) if r[0] != "res" else "res_%x" % r[1]
        # temporaries: every shared sub-expression, in evaluation order
        uses = {}

        def cnt(e):
            if e.op in ("leaf", "const"):
                return
            uses[id(e)] = uses.get(id(e), 0) + 1
            if uses[id(e)] == 1:
                for x in e.args:
                    cnt(x)
        for a in names:
            cnt(rows[a])
        done = {}
        out = []

        def emit(e):
            if e.op in ("leaf", "const"):
                return rust(e)
            if id(e) in done:
                return done[id(e)]
            args = [emit(x) for x in e.args]
            if e.op in ("+", "-", "*", "/"):
                s = "(%s %s %s)" % (args[0], e.op, args[1])
            else:
                s = {"neg": "(-%s)", "abs": "%s.abs()", "sqrt": "%s.sqrt()"}[e.op] % args[0]
            if uses.get(id(e), 0) > 1:
                t = "t%d" % len(done)
                done[id(e)] = t
                out.append("let %s: f32 = %s;" % (t, s))
                return t
            return s
        fin = [(names[a], emit(rows[a])) for a in names]
        print("\n".join(out))
        for n, x in fin:
            print("let n_%s: f32 = %s;" % (n, x))
        for d in em.decisions:
            print("// branch:", d)
        return
    concrete = [(RES + o, em.r32(RES + o)) for o in range(0, 0x40, 4) if (RES + o) not in em.sym and em.r32(RES + o) != 0xA5A5A5A5]
    if as_rust:
        for a, v in concrete:
            print("let n_res_%x: f32 = f32::from_bits(0x%08x);" % (a - RES, v))
    else:
        for a, v in concrete:
            print("  res[0x%x] = bits 0x%08x" % (a - RES, v))
    uses = {}

    def count(e):
        if e.op in ("leaf", "const"):
            return
        uses[id(e)] = uses.get(id(e), 0) + 1
        if uses[id(e)] == 1:
            for x in e.args:
                count(x)
    for e in rows.values():
        count(e)
    named, lines = {}, []

    def render(e, top=False):
        if e.op in ("leaf", "const"):
            return ssa.show(e)
        if id(e) in named:
            return named[id(e)]
        args = [render(x) for x in e.args]
        s = "(%s %s %s)" % (args[0], e.op, args[1]) if e.op in ("+", "-", "*", "/") else "%s(%s)" % (e.op, ", ".join(args))
        if uses.get(id(e), 0) > 1 and not top:
            t = "t%d" % len(named)
            named[id(e)] = t
            lines.append("  %s = %s" % (t, s))
            return t
        return s
    out = []
    for a, e in rows.items():
        r = em.region_of(a)
        out.append("  %s[0x%x] = %s" % (r[0], r[1], render(e, top=True)))
    print("\n".join(lines + out))
    for d in em.decisions:
        print("  branch:", d)




def explore(ty, size, limit=64):
    """Enumerates the decision paths (0: a > b, 1: a < b, 2: equal) of a handler; yields (path, decisions) for every complete run."""
    stack = [[]]
    seen = 0
    while stack and seen < limit:
        path = stack.pop()
        try:
            em, _ = lift(ty, size, path)
        except RuntimeError as err:
            if "needs a --path" not in str(err):
                raise
            for d in (2, 1, 0):
                stack.append(path + [d])
            continue
        seen += 1
        yield path, em.decisions


def leaf_block(ty, size, path):
    """Straight-line Rust of one complete path: temporaries, then `na.set(..)` / `nb.set(..)` / `res[..] = ..` from the entry state `ca`, `cb`."""
    import struct
    em, _ = lift(ty, size, path)
    rows = {}
    for a in dict.fromkeys(em.order):
        r = em.region_of(a)
        if not r or a not in em.sym:
            continue
        name, off = r
        e = em.sym[a]
        if name in ("a1", "a2") and 0x10 <= off < 0x30 and off % 16 < 0xc:
            e = strip_blend(e)
            if e.op == "leaf" and e.name == "%s[0x%x]" % r:
                continue
            rows[a] = e
        elif name == "res":
            rows[a] = e
    uses = {}

    def cnt(e):
        if e.op in ("leaf", "const"):
            return
        uses[id(e)] = uses.get(id(e), 0) + 1
        if uses[id(e)] == 1:
            for x in e.args:
                cnt(x)
    for e in rows.values():
        cnt(e)
    done, out = {}, []

    def emit(e):
        if e.op in ("leaf", "const"):
            return rust(e)
        if id(e) in done:
            return done[id(e)]
        args = [emit(x) for x in e.args]
        if e.op in ("+", "-", "*", "/"):
            s = "(%s %s %s)" % (args[0], e.op, args[1])
        else:
            s = {"neg": "(-%s)", "abs": "%s.abs()", "sqrt": "%s.sqrt()"}[e.op] % args[0]
        if uses.get(id(e), 0) > 1:
            t = "t%d" % len(done)
            done[id(e)] = t
            out.append("let %s: f32 = %s;" % (t, s))
            return t
        return s
    sets = []
    for a, e in rows.items():
        name, off = em.region_of(a)
        x = emit(e)
        if name == "res":
            sets.append("res[r + %d] = %s;" % (off // 4, x))
        else:
            sets.append("%s.set(0x%x, %s);" % ("na" if name == "a1" else "nb", off, x))
    for o in range(0, 0x40, 4):
        a = RES + o
        if a not in em.sym and em.r32(a) != 0xA5A5A5A5:
            sets.append("res[r + %d] = f32::from_bits(0x%08x);" % (o // 4, em.r32(a)))
    return out + sets


def tree(ty, size, path=(), indent=1):
    """Nested match over the compare outcomes (0 greater, 1 less, 2 equal, 3 unordered); outcomes with the same code are merged."""
    pad = "    " * indent
    try:
        return ["%s%s" % (pad, l) for l in leaf_block(ty, size, list(path))]
    except ssa.NeedDecision as nd:
        branches = {}
        for d in (0, 1, 2, 3):
            body = tree(ty, size, list(path) + [d], indent + 1)
            branches.setdefault("\n".join(body), []).append(d)
        lines = ["%smatch cmp4(%s, %s) {" % (pad, rust(nd.a), rust(nd.b))]
        groups = list(branches.items())
        for i, (body, ds) in enumerate(groups):
            pat = "_" if i == len(groups) - 1 else " | ".join(str(x) for x in ds)
            lines.append("%s    %s => {" % (pad, pat))
            lines.append(body)
            lines.append("%s    }" % pad)
        lines.append("%s}" % pad)
        return lines


if __name__ == "__main__":
    main()
