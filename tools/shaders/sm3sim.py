"""Scalar interpreter for the straight-line ps_3_0 subset used by the post-process shaders (float64, one pixel)."""
import math

import d3d9dis as D


def _src(r, s):
    v = r[(s["t"], s["n"])]
    v = [v[(s["swz"] >> (2 * i)) & 3] for i in range(4)]
    m = s["mod"]
    return [-x for x in v] if m == 1 else [1 - x for x in v] if m == 6 else [abs(x) for x in v] if m == 11 else v


def _log2(x):
    return -math.inf if x == 0 else math.log2(x) if x > 0 else math.nan


def run(code, consts, tex, inputs):
    """consts {c-index: 4-list}, tex {s-index: fn(coord4)->4-list}, inputs {v-index: 4-list}; returns oC0."""
    insts, _ = D.decode(code)
    r = {}
    for k, v in consts.items():
        r[(2, k)] = list(v)
    for k, v in inputs.items():
        r[(1, k)] = list(v)
    z = lambda: [0.0] * 4
    for ins in insts:
        op = ins["op"]
        if op == 81:
            r[(2, ins["dst"]["n"])] = list(ins["imm"])
            continue
        if op == 31:
            continue
        s = [_src(r, x) for x in ins["srcs"] if x["t"] != 10]
        e = lambda f: [f(*[x[i] for x in s]) for i in range(4)]
        if op == 66:
            res = tex[ins["srcs"][1]["n"]](s[0])
        else:
            res = {1: lambda: s[0], 2: lambda: e(lambda a, b: a + b), 3: lambda: e(lambda a, b: a - b),
                   4: lambda: e(lambda a, b, c: a * b + c), 5: lambda: e(lambda a, b: a * b),
                   6: lambda: e(lambda a: 1 / a if a else math.inf), 8: lambda: [sum(a * b for a, b in zip(s[0][:3], s[1][:3]))] * 4,
                   10: lambda: e(min), 11: lambda: e(max), 15: lambda: e(_log2), 14: lambda: e(lambda a: 2.0 ** a),
                   32: lambda: e(lambda a, b: a ** b if a > 0 else 0.0), 88: lambda: e(lambda a, b, c: b if a >= 0 else c),
                   19: lambda: e(lambda a: a - math.floor(a))}[op]()
        d = ins["dst"]
        if d["mod"] & 1:
            res = [min(1.0, max(0.0, x)) for x in res]
        cur = r.setdefault((d["t"], d["n"]), z())
        for i in range(4):
            if d["mask"] >> i & 1:
                cur[i] = res[i]
    return r[(8, 0)]
