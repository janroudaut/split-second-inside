"""Golden vectors for the ss-shader interpreter: tools/shaders/sm3sim.py (f64) run on random inputs.

Output lines: `case <path relative to out/> <offset> | c(224x4) | v(10x4) | oC0(4)`.
Texture units return an affine function of the coordinate (same formula in tests/golden.rs).
"""
import glob
import os
import random
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "tools/shaders"))
import d3d9dis as D  # noqa: E402
import sm3sim as S  # noqa: E402

SIM_OPS = {1, 2, 3, 4, 5, 6, 8, 10, 11, 14, 15, 19, 31, 32, 66, 81, 88}


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def tex_fn(s):
    def f(x):
        return [0.2 + 0.05 * s + 0.1 * k + (0.1 + 0.02 * k) * x[0] + (0.05 + 0.03 * k) * x[1] for k in range(4)]
    return f


def runnable(code):
    insts, _ = D.decode(code)
    if D.tokens(code)[0] != 0xFFFF0300:
        return False
    return all(i["op"] in SIM_OPS and not (i["op"] == 66 and i["ctl"]) and all(not s["rel"] and s["mod"] in (0, 1, 6, 11) for s in i["srcs"]) for i in insts)


def generate(path, cases_per_shader=2, seed=1234):
    rnd = random.Random(seed)
    out_dir = os.path.join(ROOT, "out")
    files = sorted(glob.glob(out_dir + "/resident/global_shader_combos/*.fxc"))
    n_shaders = n_cases = 0
    with open(path, "w") as fh:
        for f in files:
            data = open(f, "rb").read()
            for off, code in D.scan(data):
                if not runnable(code):
                    continue
                ok = False
                for _ in range(cases_per_shader):
                    c = [[f32(rnd.uniform(0.1, 2.0)) for _ in range(4)] for _ in range(224)]
                    v = [[f32(rnd.uniform(0.1, 1.0)) for _ in range(4)] for _ in range(10)]
                    try:
                        res = S.run(code, dict(enumerate(c)), {s: tex_fn(s) for s in range(16)}, dict(enumerate(v)))
                    except (KeyError, ZeroDivisionError, ValueError, OverflowError):
                        break
                    ok = True
                    fh.write("case %s %d | %s | %s | %s\n" % (
                        os.path.relpath(f, out_dir), off,
                        " ".join(repr(x) for r in c for x in r), " ".join(repr(x) for r in v for x in r),
                        " ".join(repr(float(x)) for x in res)))
                    n_cases += 1
                n_shaders += ok
    return n_shaders, n_cases


if __name__ == "__main__":
    print(generate(sys.argv[1]))
