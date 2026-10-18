"""Rust straight-line code for one path of the chase camera update, generated from the symbolic trace (reading aid, not shipped).

    chase_codegen.py <scenario> <frame>   -> prints `let tN = ...;` lines in evaluation order with the branch decisions as comments,
                                              then the stores. Intended to be copied into ss-camera/src/chase.rs and then restructured.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(HERE)), "tools/vehicle"))
import chase_oracle as C  # noqa: E402
import chase_ssa as SS  # noqa: E402
import gen_chase as GC  # noqa: E402
import ssa  # noqa: E402

REG = {}
for ln in open(os.path.join(C.ROOT, "analysis/chase-camera-registry.tsv")).read().splitlines()[1:]:
    g, idx, leaf, off, kind = ln.split("\t")[:5]
    REG[int(off, 16)] = ("p.%s.%s" % (GC.snake(g.replace("/", "_")), GC.snake(leaf)), kind)


def subj_expr(off):
    name = SS.SUBJ_NAMES.get(off)
    if name is None:
        raise KeyError("subject 0x%x" % off)
    m = re.fullmatch(r"(\w+)\.([xyz])", name)
    if m:
        base, c = m.group(1), "xyz".index(m.group(2))
        mm = re.fullmatch(r"(rot|frame)(\d)", base)
        if mm:
            return "subj.%s[%s][%d]" % (mm.group(1), mm.group(2), c)
        return "subj.%s[%d]" % (base, c)
    return "subj." + name


def leaf(name):
    m = re.fullmatch(r"(subj|st|d|out|tmp)\[0x([0-9a-f]+)\]", name)
    if not m:
        return name
    off = int(m.group(2), 16)
    if m.group(1) == "subj":
        return subj_expr(off)
    if m.group(1) == "st":
        return "st.f(0x%x)" % off
    if m.group(1) == "out":
        return {0x44: "cam.fov", 0x48: "cam.fov_4_3"}.get(off, "cam_%x" % off)
    if m.group(1) == "d":
        if off not in REG:
            raise KeyError("data 0x%x" % off)
        return REG[off][0]
    raise KeyError(name)


def lit(v):
    return "%.9e_f32" % v if v != int(v) or abs(v) > 1e6 else "%.1f_f32" % v


def expr(e, names):
    if not isinstance(e, ssa.Ex):
        return lit(float(e))
    if e.op == "leaf":
        n = e.name
        m = re.fullmatch(r"d\[0x([0-9a-f]+)\]", n)
        return leaf(n)
    if e.op == "const":
        return lit(e.args[0])
    return names[id(e)]


def body(e, names):
    a = [expr(x, names) for x in e.args]
    if e.op in ("+", "-", "*", "/"):
        return "%s %s %s" % (a[0], e.op, a[1])
    if e.op == "neg":
        return "-%s" % a[0]
    if e.op == "abs":
        return "%s.abs()" % a[0]
    if e.op == "sqrt":
        return "%s.sqrt()" % a[0]
    if e.op in ("sin", "cos", "tan", "acos", "asin"):
        return "%s.%s()" % (a[0], e.op)
    if e.op == "atan2":
        return "%s.atan2(%s)" % (a[0], a[1])
    if e.op == "curve":
        # args[0] is the leaf "d[...]" naming the curve
        return "%s.eval(%s)" % (leaf(e.args[0].name), a[1])
    if e.op == "fbm":
        return "noise::fbm_plain(%s, %s, %d)" % (a[0], a[1], int(e.args[2].args[0]))
    raise KeyError(e.op)


def main():
    scen, frame = sys.argv[1], int(sys.argv[2])
    s, dec = SS.trace(scen, frame)
    stores = [(a, s.sym[a]) for a in dict.fromkeys(s.order) if a in s.sym]
    stores = [(a, e) for a, e in stores if (s.region_of(a) or ("",))[0] in ("st", "out")]
    seen, nodes = set(), []

    def walk(e):
        if not isinstance(e, ssa.Ex) or id(e) in seen:
            return
        seen.add(id(e))
        for x in e.args:
            walk(x)
        if e.op not in ("leaf", "const"):
            nodes.append(e)
    for _, e in stores:
        walk(e)
    for a, b, d, *_ in s.dec_ex:
        walk(a)
        walk(b)
    nodes.sort(key=lambda e: e.n)
    names = {id(e): "t%d" % i for i, e in enumerate(nodes)}
    decs = sorted(((x[3], i, x) for i, x in enumerate(s.dec_ex)), key=lambda t: t[0])
    di = 0
    out = []
    for e in nodes:
        while di < len(decs) and decs[di][0] <= e.n:
            _, i, (a, b, d, _n) = decs[di]
            out.append("    // [%d] %s %s %s" % (i, expr(a, names), {0: ">", 1: "<", 2: "=="}[d], expr(b, names)))
            di += 1
        try:
            out.append("    let %s = %s;" % (names[id(e)], body(e, names)))
        except KeyError as ex:
            out.append("    // !! %s" % ex)
    for _, i, (a, b, d, _n) in decs[di:]:
        out.append("    // [%d] %s %s %s" % (i, expr(a, names), {0: ">", 1: "<", 2: "=="}[d], expr(b, names)))
    out.append("    // stores")
    for a, e in stores:
        r = s.region_of(a)
        out.append("    // %s[0x%x] = %s" % (r[0], r[1], expr(e, names)))
    print("\n".join(out))


if __name__ == "__main__" and "--rust" not in sys.argv:
    main()


def render_rust(s):
    """CSE-folded Rust: temporaries used more than once get a name, single-use sub-expressions are inlined."""
    uses = {}

    def count(e):
        if not isinstance(e, ssa.Ex) or e.op in ("leaf", "const"):
            return
        uses[id(e)] = uses.get(id(e), 0) + 1
        if uses[id(e)] == 1:
            for a in e.args:
                count(a)
    stores = [(a, s.sym[a]) for a in dict.fromkeys(s.order) if a in s.sym]
    stores = [(a, e) for a, e in stores if (s.region_of(a) or ("",))[0] in ("st", "out")]
    for _, e in stores:
        count(e)
    for a, b, d, *_ in s.dec_ex:
        count(a)
        count(b)
    named, out = {}, []

    def r(e):
        if not isinstance(e, ssa.Ex):
            return lit(float(e))
        if e.op == "leaf":
            return leaf(e.name)
        if e.op == "const":
            return lit(e.args[0])
        if id(e) in named:
            return named[id(e)]
        a = [r(x) for x in e.args]
        if e.op in ("+", "-", "*", "/"):
            txt = "(%s %s %s)" % (a[0], e.op, a[1])
        elif e.op == "neg":
            txt = "(-%s)" % a[0]
        elif e.op == "abs":
            txt = "%s.abs()" % a[0]
        elif e.op == "sqrt":
            txt = "%s.sqrt()" % a[0]
        elif e.op in ("sin", "cos", "tan", "acos", "asin"):
            txt = "%s.%s()" % (a[0], e.op)
        elif e.op == "atan2":
            txt = "%s.atan2(%s)" % (a[0], a[1])
        elif e.op == "curve":
            txt = "%s.eval(%s)" % (leaf(e.args[0].name), a[1])
        elif e.op == "fbm":
            txt = "noise::fbm_plain(%s, %s, %d)" % (a[0], a[1], int(e.args[2].args[0]))
        else:
            raise KeyError(e.op)
        if uses.get(id(e), 0) > 1:
            t = "t%d" % len(named)
            named[id(e)] = t
            out.append("    let %s = %s;" % (t, txt))
            return t
        return txt
    body = []
    for i, (a, b, d, *_) in enumerate(s.dec_ex):
        body.append("    // [%d] %s %s %s" % (i, r(a), {0: ">", 1: "<", 2: "=="}[d], r(b)))
    for a, e in stores:
        reg = s.region_of(a)
        body.append("    %s[0x%x] = %s;" % (reg[0], reg[1], r(e)))
    return out, body


def main_rust():
    scen, frame = sys.argv[1], int(sys.argv[2])
    s, dec = SS.trace(scen, frame)
    out, body = render_rust(s)
    print("\n".join(out))
    print("\n".join(body))


if __name__ == "__main__" and len(sys.argv) > 3 and sys.argv[3] == "--rust":
    main_rust()
