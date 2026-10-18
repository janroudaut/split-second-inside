"""Golden vectors for the sequence-camera crate code, produced by running the ORIGINAL functions on `seq_oracle.py`.

    seq_golden.py write   -> specs/data/seq-golden-<name>.tsv
    seq_golden.py check   -> exit 1 when a committed file differs from what the interpreter produces now

Inputs are synthetic (seeded random), no game data is stored. A line lists f32 values as hex bit patterns.
"""
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import seq_oracle as S  # noqa: E402
from emu import bits, f32  # noqa: E402

OUT = os.path.join(ROOT, "specs/data")


def hx(*vals):
    return " ".join("%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF) for v in vals)


def flat(rows):
    return [x for r in rows for x in r]


def rand_rot(rnd):
    """Random rotation matrix rows (right, up, forward), orthonormal."""
    ax = [rnd.gauss(0, 1) for _ in range(3)]
    n = math.sqrt(sum(a * a for a in ax))
    ax = [a / n for a in ax]
    th = rnd.uniform(0, math.pi)
    c, s = math.cos(th), math.sin(th)
    x, y, z = ax
    m = [[c + x * x * (1 - c), x * y * (1 - c) - z * s, x * z * (1 - c) + y * s],
         [y * x * (1 - c) + z * s, c + y * y * (1 - c), y * z * (1 - c) - x * s],
         [z * x * (1 - c) - y * s, z * y * (1 - c) + x * s, c + z * z * (1 - c)]]
    return [[f32(v) for v in r] for r in m]


def small_turn(rows, rnd, mag=0.5):
    """`rows` turned by a random rotation of up to `mag` radians (consecutive control points are similar)."""
    ax = [rnd.gauss(0, 1) for _ in range(3)]
    n = math.sqrt(sum(a * a for a in ax))
    x, y, z = [a / n for a in ax]
    th = rnd.uniform(-mag, mag)
    c, s = math.cos(th), math.sin(th)
    m = [[c + x * x * (1 - c), x * y * (1 - c) - z * s, x * z * (1 - c) + y * s],
         [y * x * (1 - c) + z * s, c + y * y * (1 - c), y * z * (1 - c) - x * s],
         [z * x * (1 - c) - y * s, z * y * (1 - c) + x * s, c + z * z * (1 - c)]]
    out = [[sum(rows[i][k] * m[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
    return [[f32(v) for v in r] for r in out]


def chord_len(pts, i):
    n = len(pts)
    idx = [0, 0, 1, 2 if n > 2 else 1] if i == 0 else ([i - 1, i, i + 1, i + 1] if i == n - 2 else [i - 1, i, i + 1, i + 2])
    p = [pts[k] for k in idx]
    def cr(t):
        t2, t3 = t * t, t * t * t
        c = [t2 - 0.5 * t3 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1, 2 * t2 - 1.5 * t3 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
        return [sum(c[k] * p[k][a] for k in range(4)) for a in range(3)]
    prev, acc, t = cr(0.0), 0.0, 0.0
    while t < 1.0 - 1e-9:
        t += 0.01
        q = cr(t)
        acc += math.dist(q, prev)
        prev = q
    return acc


def spline_cases():
    rnd = random.Random(5)
    lines = []
    for ci, n in enumerate((2, 2, 3, 4, 6)):
        pts, rows = [], []
        p = [rnd.uniform(-20, 20) for _ in range(3)]
        r = rand_rot(rnd)
        for _ in range(n):
            pts.append([f32(v) for v in p])
            rows.append(r)
            p = [v + rnd.uniform(-6, 6) for v in p]
            r = small_turn(r, rnd)
        segs = [chord_len(pts, i) for i in range(n - 1)] + [0.0]
        total = sum(segs)
        cps = [(pts[i], rows[i], f32(segs[i])) for i in range(n)]
        xform = None if ci % 2 == 0 else (rand_rot(rnd), rnd_pos(rnd, 50))
        lines.append("spline %d %s %s" % (n, hx(f32(total)), hx(*flat(xform[0]), *xform[1]) if xform else hx(*flat(IDENT), 0.0, 0.0, 0.0)))
        for pos, rw, sg in cps:
            lines.append("cp " + hx(*pos, *flat(rw), sg))
        rig = S.Rig()
        for k in range(14):
            d = f32(total * (k / 12.0) if k < 13 else total * 1.2)
            if k == 0:
                d = 0.0
            r = S.spline_eval(rig, cps, f32(total), d, xform=xform)
            lines.append("eval " + hx(d) + " => " + hx(*r["pos"], *flat(r["rows"])))
        for k in range(15):
            fr = f32(k / 13.0) if k < 14 else f32(1.0)
            r = S.spline_eval(rig, cps, f32(total), fr, fn=0xA53760, xform=xform)
            lines.append("evalf " + hx(fr) + " => " + hx(*r["pos"], *flat(r["rows"])))
    return lines


IDENT = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]


def pose12(pos, rows):
    return list(pos) + flat(rows)


def rnd_pos(rnd, k=30.0):
    return [f32(rnd.uniform(-k, k)) for _ in range(3)]


def rig_camera(pos, rows, fov=0.7):
    return {"pos": pos, "basis": rows, "fov": f32(fov)}


def read12(c):
    return pose12(c["pos"], c["basis"])


def offset_cases():
    rnd = random.Random(7)
    lines = []
    rig = S.Rig()
    for i in range(80):
        cam = rig_camera(rnd_pos(rnd, 10), rand_rot(rnd))
        s0 = (rnd_pos(rnd), rand_rot(rnd))
        sk = (rnd_pos(rnd), rand_rot(rnd))
        k = rnd.choice([0, 3, 15, 7])
        has_k = int(k != 0 and rnd.random() < 0.6)
        ignore = int(rnd.random() < 0.25)
        subs = {0: s0}
        if has_k:
            subs[k] = sk
        out = S.offset_to_subject(rig, {"subject_id": k, "ignore_orientation": ignore}, cam, subs)
        lines.append("offset %d %d %d | %s %s %s => %s" % (k, ignore, has_k, hx(*read12(cam)), hx(*pose12(*s0)), hx(*pose12(*sk)), hx(*read12(out))))
    return lines


def lookat_cases():
    rnd = random.Random(9)
    lines = []
    rig = S.Rig()
    for delay, trans in ((0.0, 0.0), (0.0, 0.5), (0.7, 0.5), (0.25, 0.0), (0.1, 1.0), (0.3, 0.2)):
        cam = rig_camera(rnd_pos(rnd, 5), rand_rot(rnd))
        sp = rnd_pos(rnd, 20)
        lines.append("lookat %s %s | %s" % (hx(f32(delay)), hx(f32(trans)), hx(*read12(cam))))
        timer = 0.0
        dt = f32(1.0 / 60.0)
        for fr in range(90):
            sp = [f32(v + rnd.uniform(-0.3, 0.3)) for v in sp]
            out, timer = S.look_at(rig, {"delay": f32(delay), "transition": f32(trans), "subject_id": 0, "offset": f32(0.5 if fr % 2 else 0.0)}, cam, {0: (sp, rand_rot(rnd) if False else IDENT)}, timer, dt)
            lines.append("frame %s %s %s => %s %s" % (hx(dt), hx(*sp), hx(f32(0.5 if fr % 2 else 0.0)), hx(*read12(out)), hx(timer)))
    return lines


def thirds_cases():
    rnd = random.Random(11)
    lines = []
    rig = S.Rig()
    for i in range(60):
        fov = f32(rnd.uniform(0.15, 1.3))
        cam = rig_camera(rnd_pos(rnd, 5), rand_rot(rnd), fov)
        sp = rnd_pos(rnd, 20)
        third = 1 + i % 5
        out = S.look_at_thirds(rig, {"subject_id": 0, "third": third}, cam, {0: (sp, IDENT)})
        lines.append("thirds %d %s | %s %s => %s" % (third, hx(fov), hx(*read12(cam)), hx(*sp), hx(*read12(out))))
    return lines


def damping_cases():
    rnd = random.Random(13)
    lines = []
    for pos_tau, pos, ori_tau, ori, fov_tau, fov in ((0.2154, 1, 0.26, 1, 0.5, 0), (0.5, 1, 0.1, 1, 0.5, 1), (0.3, 0, 0.4, 1, 0.5, 0), (0.3, 1, 0.4, 0, 0.5, 1), (1.0, 1, 0.9, 1, 0.5, 1)):
        rig = S.Rig()
        data = {"subject_id": 0, "pos_tau": f32(pos_tau), "pos": pos, "orientation_tau": f32(ori_tau), "orientation": ori, "fov_tau": f32(fov_tau), "fov": fov}
        lines.append("damping %s %d %s %d %s %d" % (hx(f32(pos_tau)), pos, hx(f32(ori_tau)), ori, hx(f32(fov_tau)), fov))
        base = rand_rot(rnd)
        p = rnd_pos(rnd, 5)
        frames = []
        ins = []
        for fr in range(80):
            p = [f32(v + rnd.uniform(-0.4, 0.4)) for v in p]
            base = small_turn(base, rnd, 0.1)
            f = f32(rnd.uniform(0.4, 1.0))
            dt = f32(1.0 / 60.0)
            frames.append((dt, rig_camera(p, base, f)))
            ins.append((dt, p, base, f))
        outs = S.damping_sequence(rig, data, frames, {0: ([0.0, 0.0, 0.0], IDENT)})
        for (dt, p_, b_, f_), o in zip(ins, outs):
            lines.append("frame %s %s %s => %s %s" % (hx(dt), hx(*pose12(p_, b_)), hx(f_), hx(*read12(o)), hx(o["fov"])))
    return lines


def world_cases():
    rnd = random.Random(15)
    lines = []
    rig = S.Rig()
    for i in range(64):
        init, use_pos, use_ori = (i >> 0) & 1, (i >> 1) & 1, (i >> 2) & 1
        q = [rnd.gauss(0, 1) for _ in range(4)]
        n = math.sqrt(sum(v * v for v in q))
        q = [f32(v / n) for v in q]
        data = {"pos": rnd_pos(rnd), "quat": q, "fov169": f32(rnd.uniform(10, 80)), "fov43": f32(37.5), "range": f32(rnd.uniform(0, 100)), "init": init, "use_pos": use_pos, "use_ori": use_ori}
        set_pos, set_basis, set_fov = rnd_pos(rnd), rand_rot(rnd), f32(rnd.uniform(0.2, 1.2))
        cam_in = rig_camera(rnd_pos(rnd), rand_rot(rnd))
        o = S.fixed_to_world(rig, data, set_pos, set_basis, set_fov, cam_in)
        lines.append("world %d %d %d | %s %s %s %s %s %s %s => %s %s %s %s" % (init, use_pos, use_ori, hx(*data["pos"]), hx(*q), hx(data["fov169"]), hx(data["fov43"]), hx(data["range"]),
                     hx(*set_pos), hx(*flat(set_basis), set_fov), hx(*read12(o)), hx(o["fov"]), hx(o["fov43"]), hx(o["range"])))
    return lines


def fixedspline_cases():
    rnd = random.Random(17)
    lines = []
    for ci, (n, loop, pos_on, ttt) in enumerate(((2, 0, 0.0, 1.0), (3, 0, 0.0, 0.4), (4, 1, 0.0, 0.5), (2, 0, 0.3, 1.2), (3, 1, 0.6, 0.5))):
        pts, rows = [], []
        p = [rnd.uniform(-20, 20) for _ in range(3)]
        r = rand_rot(rnd)
        for _ in range(n):
            pts.append([f32(v) for v in p])
            rows.append(r)
            p = [v + rnd.uniform(-6, 6) for v in p]
            r = small_turn(r, rnd)
        segs = [chord_len(pts, i) for i in range(n - 1)] + [0.0]
        total = f32(sum(segs))
        cps = [(pts[i], rows[i], f32(segs[i])) for i in range(n)]
        data = {"spline_id": 7, "fov169": f32(rnd.uniform(10, 80)), "fov43": f32(37.5), "range": f32(5.0), "use_pos": 1, "pos_on": f32(pos_on), "animate": 1, "ttt": f32(ttt), "loop": loop}
        dts = [f32(1.0 / 60.0)] * int(ttt * 60 * 2.5)
        outs = S.fixed_to_spline_sequence(S.Rig(), data, cps, total, dts)
        lines.append("fspline %d %s %s %s %s | %s" % (loop, hx(f32(pos_on)), hx(f32(ttt)), hx(data["fov169"]), hx(total), " ".join(("cp " + hx(*pos, *flat(rw), sg)).replace(" ", "_") for pos, rw, sg in cps)))
        for dt, o in zip(dts, outs):
            lines.append("frame %s => %s %s %s %s" % (hx(dt), hx(*read12(o)), hx(o["fov"]), hx(o["range"]), hx(o["progress"])))
    return lines


def follow_cases():
    rnd = random.Random(19)
    lines = []
    for ci, (n, use_pos, pos_on, ttt) in enumerate(((2, 0, 0.0, 1.0), (3, 0, 0.0, 0.5), (5, 0, 0.0, 0.8), (3, 1, 0.37, 1.0), (2, 0, 0.0, 0.3))):
        pts, rows = [], []
        p = [rnd.uniform(-20, 20) for _ in range(3)]
        r = rand_rot(rnd)
        for _ in range(n):
            pts.append([f32(v) for v in p])
            rows.append(r)
            p = [v + rnd.uniform(-6, 6) for v in p]
            r = small_turn(r, rnd)
        segs = [chord_len(pts, i) for i in range(n - 1)] + [0.0]
        total = f32(sum(segs))
        cps = [(pts[i], rows[i], f32(segs[i])) for i in range(n)]
        curve = [f32(k / 9.0) for k in range(10)]
        if ci == 2:
            curve = [f32(v) for v in (0.0, 0.05, 0.2, 0.4, 0.5, 0.55, 0.7, 0.9, 0.95, 1.0)]
        data = {"use_pos": use_pos, "pos_on": f32(pos_on), "animate": 1, "ttt": f32(ttt), "curve": curve, "curve_max": f32(1.0), "curve_scale": f32(1.0)}
        dts = [f32(1.0 / 60.0)] * int(ttt * 60 * 1.5)
        outs = S.follow_spline_sequence(S.Rig(), data, cps, total, dts)
        lines.append("follow %d %s %s %s | %s | %s" % (use_pos, hx(f32(pos_on)), hx(f32(ttt)), hx(total), hx(*curve), " ".join(("cp " + hx(*pos, *flat(rw), sg)).replace(" ", "_") for pos, rw, sg in cps)))
        for dt, o in zip(dts, outs):
            lines.append("frame %s => %s %s" % (hx(dt), hx(*read12(o)), hx(o["progress"])))
    return lines


def fixedsubject_cases():
    rnd = random.Random(23)
    lines = []
    modes = ["none", "ignore", "lock_up", "use_vel", "just_y"]
    for i in range(40):
        mode = modes[i % 5]
        init, fix_world = (i // 5) & 1, (i // 10) & 1
        q = [rnd.gauss(0, 1) for _ in range(4)]
        n = math.sqrt(sum(v * v for v in q))
        q = [f32(v / n) for v in q]
        data = {"offset": rnd_pos(rnd, 5), "scale": f32(rnd.uniform(0.5, 3)), "fov169": f32(rnd.uniform(20, 70)), "fov43": f32(37.5), "range": f32(7.0), "subject_id": rnd.choice([0, 0, 5]),
                "quat": q, "init": init, "fix_world": fix_world, "ignore": int(mode == "ignore"), "lock_up": int(mode == "lock_up"), "use_vel": int(mode == "use_vel"), "just_y": int(mode == "just_y")}
        set_pos, set_basis, set_fov = rnd_pos(rnd), rand_rot(rnd), f32(rnd.uniform(0.2, 1.2))
        frames, ins = [], []
        for fr in range(4):
            s0 = (rnd_pos(rnd), rand_rot(rnd))
            sk = (rnd_pos(rnd), rand_rot(rnd))
            v0 = rnd_pos(rnd, 10) if fr != 2 else [0.0, 0.0, 0.0]
            subs = {0: s0}
            if data["subject_id"]:
                subs[data["subject_id"]] = sk
            frames.append((f32(1.0 / 60.0), subs, {0: v0, data["subject_id"]: v0}))
            ins.append((subs, v0))
        outs = S.fixed_to_subject_sequence(S.Rig(), data, None, None, frames, set_pos=set_pos, set_basis=set_basis, set_fov=set_fov, set_fov43=f32(0.6))
        lines.append("fsubject %s %d %d %d %d %d %d | %s %s %s %s %s %s %s %s %s" % (mode, init, fix_world, data["subject_id"], 0, 0, 0, hx(*data["offset"]), hx(data["scale"]), hx(data["fov169"]), hx(data["fov43"]), hx(data["range"]),
                     hx(*q), hx(*set_pos), hx(*flat(set_basis), set_fov), hx(f32(0.6))))
        for (subs, v0), o in zip(ins, outs):
            sk = subs.get(data["subject_id"], subs[0])
            lines.append("frame %s %s %s %s => %s %s %s %s %s %s" % (hx(f32(1.0 / 60.0)), hx(*pose12(*subs[0])), hx(*pose12(*sk)), hx(*v0), hx(*read12(o)), hx(o["fov"]), hx(o["fov43"]), hx(o["range"]), hx(o["aux0"]), hx(*o["set_pos"])))
    return lines


FILES = {"fsubject": fixedsubject_cases, "follow": follow_cases, "world": world_cases, "fspline": fixedspline_cases, "spline": spline_cases, "offset": offset_cases, "lookat": lookat_cases, "thirds": thirds_cases, "damping": damping_cases}


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    bad = 0
    for name, fn in FILES.items():
        text = "\n".join(fn()) + "\n"
        path = os.path.join(OUT, "seq-golden-%s.tsv" % name)
        if mode == "write":
            open(path, "w").write(text)
            print("wrote", path, len(text.splitlines()), "lines")
        else:
            same = os.path.exists(path) and open(path).read() == text
            print(("same " if same else "DIFF ") + path)
            bad += not same
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
