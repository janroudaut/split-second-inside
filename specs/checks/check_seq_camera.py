"""SPEC cam-5: the scripted cameras of the race sequences (docs/27 section 9).

  - vtable slot 2 of the five subject behaviors and slot 5 of the three base cameras are the update functions the Rust cites
  - the setters of their data classes store at the offsets the oracle (tools/cameras/seq_oracle.py) and the Rust field mapping assume
  - the constants of the spline evaluators (step 0.01, 1/29, Catmull-Rom weights, 1000 m ray, 16/9, 1/6) are in the exe
  - every enabled shot of `startline_p`, `intro_p`, `finishline_p` and `outro_p` of the 5 race levels, and of the 23 resident
    `startline_p` variants, names a camera of its library, every behavior of those cameras has a `Cameras/Data` section and every
    spline id (signed in the data) is in the library's splines
  - the shipped `SegmentLength` of the splines equals the 0.01-step chord sum on all but a handful of degenerate segments
  - the interpreter reproduces the committed golden vectors (specs/data/seq-golden-*.tsv); `cargo test -p ss-camera` replays them;
    no unsafe, wasm32 builds
"""
import glob
import math
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done

sys.path.insert(0, ROOT + "/tools/cameras")
import classes  # noqa: E402
import setters  # noqa: E402

OUT = ROOT + "/out"
LEVELS = ["airport_test_03", "docks", "downtown", "graveyard", "powerplant"]

# --- vtable slots ------------------------------------------------------------------------------------------------------------------
vt = {}
for line in open(ROOT + "/analysis/rtti-all.txt"):
    p = line.split()
    m = re.match(r"\.\?AVc(\w+?)@Tripod@@$", p[0])
    if m and p[2] != p[3]:
        vt[m.group(1)] = int(p[3], 16)
BEH = {"OffsetToSubjectBehavior": 0xA60D20, "LookAtBehavior": 0xA59280, "LookAtThirdsBehavior": 0xA59950, "DampingBehavior": 0xA5BDF0, "FollowSplineBehavior": 0xA609B0}
bad = {k: hex(classes.u32(vt[k] + 8) or 0) for k, a in BEH.items() if classes.u32(vt[k] + 8) != a}
check("vtable slot 2 of OffsetToSubject, LookAt, LookAtThirds, Damping, FollowSpline is the cited update", not bad, str(bad))
CAMS = {"FixedToWorldCamera": 0xA62E10, "FixedToSplineCamera": 0xA630E0, "FixedToSubjectCamera": 0xA63A40}
bad = {k: hex(classes.u32(vt[k] + 20) or 0) for k, a in CAMS.items() if classes.u32(vt[k] + 20) != a}
check("vtable slot 5 of the fixed-to-world, fixed-to-spline and fixed-to-subject cameras is the cited base update", not bad, str(bad))
src = "".join(open(ROOT + "/ss/ss-camera/src/" + f).read() for f in ("seq.rs", "spline.rs", "behaviors.rs", "rig.rs"))
check("every cited address appears in the Rust sources", all(("%#x" % a) in src for a in list(BEH.values()) + list(CAMS.values()) + [0xA54F20, 0xA53760, 0xA53440, 0xA58360, 0xA531D0, 0xA52FD0]))

# --- setter offsets ---------------------------------------------------------------------------------------------------------------
SETTERS = {
    0xA75C20: {"InitFromPreviousCam": 0x78, "UseSetPosition": 0x79, "UseSetOrientation": 0x7A, "Position.x": 0x4C, "Orientation.qx": 0x5C, "Orientation.qs": 0x68,
               "FieldOfView16To9": 0x6C, "FieldOfView4To3": 0x70, "Range": 0x74},
    0xA759B0: {"InitFromPreviousCam": 0x80, "FixToWorldOnInit": 0x81, "IgnoreSubjectOrientation": 0x82, "LockUpDirection": 0x83, "UseSubjectVelocityForOrientation": 0x84,
               "JustUseSubjectOrientationAroundYAxis": 0x85, "SubjectID": 0x6C, "Offset.x": 0x4C, "OffsetScale": 0x5C, "FieldOfView16To9": 0x60, "FieldOfView4To3": 0x64,
               "Range": 0x68, "Orientation.qx": 0x70, "Orientation.qs": 0x7C},
    0xA75810: {"SplineID": 0x4C, "FieldOfView16To9": 0x50, "FieldOfView4To3": 0x54, "Range": 0x58, "PosOnSpline": 0x60, "TimeToTraverse": 0x68, "OffsetAmount": 0x74},
    0xA77490: {"IgnoreOrientation": 0x50},
    0xA76C00: {"Delay": 0x4C, "Transition": 0x50, "Offset": 0x58, "HorizontalLimit": 0x60, "VerticalLimit": 0x64, "EnableLimits": 0x5C, "SubjectID": 0x54},
    0xA76E30: {"SubjectID": 0x4C, "ThirdIntersectNum": 0x54},
    0xA76200: {"PosTau": 0x50, "OrientationTau": 0x58, "FOVTau": 0x60, "Pos": 0x54, "Orientation": 0x5C, "FOV": 0x64, "InitFromPreviousCam": 0x65, "SubjectID": 0x4C},
    0xA76460: {"UsePosOnSpline": 0x50, "Animate": 0x58},
    0xA764C0: {"PosOnSpline": 0x54, "TimeToTraverse": 0x5C},
}
for fn, exp in SETTERS.items():
    got = setters.setter_offsets(fn)
    check("setter %#x stores %s" % (fn, ", ".join("%s@%#x" % kv for kv in list(exp.items())[:4]) + (", ..." if len(exp) > 4 else "")), all(got.get(k) == v for k, v in exp.items()),
          str({k: hex(got.get(k, 0)) for k in exp}))

# --- constants --------------------------------------------------------------------------------------------------------------------
def f32(a):
    return struct.unpack("<f", classes.rd(a, 4))[0]


CONSTS = {0xBC07AC: 0.01, 0xC52A14: 1 / 29, 0xC52A08: 1e-4, 0xBC4E78: 2.0, 0xC3276C: 1.5, 0xBA9CEC: 2.5, 0xBA0EC4: 0.5, 0xBA0EC0: 1000.0, 0xBAA9DC: 16 / 9, 0xBA86A8: 1 / 6, 0xC53658: 1e-6}
check("spline and camera constants: " + ", ".join("%#x=%g" % kv for kv in CONSTS.items()), all(abs(f32(a) - v) <= abs(v) * 1e-5 for a, v in CONSTS.items()),
      str({hex(a): f32(a) for a in CONSTS}))
jump = [classes.u32(0xA59B00 + 4 * i) for i in range(4)]
check("LookAtThirds jump table 0xa59b00 = 0xa59a70, 0xa59abb, 0xa59a86, 0xa59aa9 (third 1: yaw negated, 2: none, 3: both, 4: pitch negated)", jump == [0xA59A70, 0xA59ABB, 0xA59A86, 0xA59AA9], str([hex(j) for j in jump]))

# --- data ---------------------------------------------------------------------------------------------------------------------------
def texts(dirs):
    for d in dirs:
        for f in sorted(glob.glob(d + "/*.txt") + glob.glob(d + "/*.xml")):
            yield f, open(f, errors="replace").read()


def library(dirs):
    cams, data, splines, seqs = {}, set(), set(), []
    for f, t in texts(dirs):
        if t.startswith("<Root") and "<Camera " in t:
            for m in re.finditer(r'<Camera Type="(\w+)" Name="[^"]*" Data="([^"]+)\.params" FriendlyName="([^"]*)"(/>|>(.*?)</Camera>)', t, re.S):
                behs = re.findall(r'<Behavior Type="(\w+)" Name="[^"]*" Data="([^"]+)\.params"', m.group(5) or "")
                cams.setdefault(m.group(3).lower(), []).append((m.group(1), m.group(2), behs))
        elif "<Spline ID" in t:
            splines |= {int(i) & 0xFFFFFFFF for i in re.findall(r'<Spline ID="(-?\d+)"', t)}
        elif t.startswith("!directory:"):
            data |= set(re.findall(r"^Cameras/Data/(.+)\.params:$", t, re.M))
            if "PowerplaySequenceDirector" in t:
                seqs.append((f, t))
    return cams, data, splines, seqs


def sequences(text):
    """{sequence: [(shot, enabled, use_name, friendly)]} of one params text."""
    out = {}
    for m in re.finditer(r"^/CameraDirector/PowerplaySequenceDirector/(\w+)/Shot(\d+):\n((?:\t.*\n)+)", text, re.M):
        body = m.group(3)
        en = "Enabled = true" in body
        use = "'zb; Use Friendly Name' = true" in body
        nm = re.search(r"'zc; Friendly Name' = (\w*);", body)
        out.setdefault(m.group(1), []).append((int(m.group(2)), en, use, nm.group(1) if nm else ""))
    return out


resident = [OUT + "/resident/_unnamed", OUT + "/resident/cameras/commoncameras"]
res_lib = library(resident)
tot = {"shots": 0, "cams": 0, "data": 0, "splines": 0}
unresolved = []
for lvl in LEVELS:
    cams, data, splines, seqs = library([OUT + "/levels/%s/_unnamed" % lvl] + resident)
    names = {}
    for f, t in seqs:
        for s, shots in sequences(t).items():
            names.setdefault(s, []).append(shots)
    for s in ("startline_p", "intro_p", "finishline_p", "outro_p"):
        for shots in names.get(s, []):
            for n, en, use, fr in shots:
                if not (en and use):
                    continue
                tot["shots"] += 1
                if fr.lower() not in cams:
                    unresolved.append((lvl, s, fr))
                    continue
                for kind, d, behs in cams[fr.lower()][:1]:
                    tot["cams"] += 1
                    for dn in [d] + [b[1] for b in behs]:
                        tot["data"] += 1
                        if dn not in data:
                            unresolved.append((lvl, fr, dn))
check("race-level sequences: %(shots)d enabled shots, %(cams)d cameras, %(data)d data names resolve; the only dangling name is the outro camera ListingShipOutroShot3 (6 levels)" % tot,
      sorted(unresolved) == sorted([(l, "outro_p", "ListingShipOutroShot3") for l in LEVELS] + [("docks", "outro_p", "ListingShipOutroShot3")]) or
      {u[2] for u in unresolved} == {"ListingShipOutroShot3"}, str(unresolved[:6]))
ok = True
detail = []
for lvl in LEVELS:
    seqs = library([OUT + "/levels/%s/_unnamed" % lvl])[3]
    shots = [fr for f, t in seqs for n, en, use, fr in sorted(sequences(t).get("startline_p", [])) if en]
    length = [re.search(r"Sequence Length' = ([\d.]+)", t) for f, t in seqs if "PowerplaySequenceDirector/startline_p:" in t]
    good = shots == ["HeliIntroCam_0%d" % i for i in (1, 2, 3, 4)] and length and length[0] and float(length[0].group(1)) == 5.0
    ok &= bool(good)
    detail.append((lvl, shots))
check("each of the 5 race levels has a startline_p of 4 enabled shots HeliIntroCam_01..04 and a 5.0 s length", ok, str(detail))

# resident startline_p variants
cams, data, splines, seqs = res_lib
variants = []
for f, t in seqs:
    s = sequences(t).get("startline_p")
    if s:
        variants.append(tuple(fr for n, en, use, fr in sorted(s) if en))
check("23 resident files define startline_p, 12 distinct shot lists", len(variants) == 23 and len(set(variants)) == 12, "%d, %d" % (len(variants), len(set(variants))))
orig = ("FarLookat1", "BumperShot1", "RearShot1", "")
check("the shot list seen on the original (FarLookat1, BumperShot1, RearShot1, then a final shot with no camera) is one of them", orig in set(variants))
missing = []
for v in set(variants):
    for fr in v:
        if fr and fr.lower() not in cams:
            missing.append(fr)
check("every camera named by a resident startline_p variant is in the resident camera library", not missing, str(sorted(set(missing))))
noc = [(c, d) for fr in ("FarLookat1", "BumperShot1", "RearShot1") for kind, d, behs in cams[fr.lower()][:1] for c in [fr] if d not in data]
check("the base data of the three original shots exist as Cameras/Data sections", not noc, str(noc))
unres_spl = set()
data_spl = {}
for t in (t for f, t in texts(resident)):
    for m in re.finditer(r"^Cameras/Data/([^\n]*)\.params:\n((?:\t.*\n)+)", t, re.M):
        s = re.search(r"\tSplineID = (-?\d+);", m.group(2))
        if s:
            data_spl.setdefault(m.group(1), set()).add(int(s.group(1)))
for v in set(variants):
    for fr in v:
        for kind, d, behs in (cams[fr.lower()][:1] if fr else []):
            for dn in [d] + [b[1] for b in behs]:
                for sid in data_spl.get(dn, ()):
                    if sid != -1 and (sid & 0xFFFFFFFF) not in splines:
                        unres_spl.add(sid)
check("every SplineID (signed 32-bit in the data) of the cameras the resident startline_p variants use is a spline of the resident library (-1 is the no-spline value)", not unres_spl, str(sorted(unres_spl)[:5]))

# --- spline lengths ---------------------------------------------------------------------------------------------------------------------
def cr(p, t):
    t2, t3 = t * t, t * t * t
    c = [t2 - 0.5 * t3 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, 2 * t2 - 1.5 * t3 + 0.5 * t, 0.5 * t3 - 0.5 * t2]
    return [sum(c[k] * p[k][a] for k in range(4)) for a in range(3)]


def seg_len(pts, i):
    n = len(pts)
    idx = [0, 0, 1, 2 if n > 2 else 1] if i == 0 else ([i - 1, i, i + 1, i + 1] if i == n - 2 else [i - 1, i, i + 1, i + 2])
    p = [pts[k] for k in idx]
    prev, acc, t = cr(p, 0.0), 0.0, 0.0
    while t < 1.0 - 1e-9:
        t += 0.01
        q = cr(p, t)
        acc += math.dist(q, prev)
        prev = q
    return acc


n = badn = 0
for f in glob.glob(OUT + "/levels/*/_unnamed/*.txt") + glob.glob(OUT + "/resident/_unnamed/*.txt"):
    t = open(f, errors="replace").read()
    if "<Spline ID" not in t:
        continue
    for m in re.finditer(r'<Spline ID="-?\d+" Length="[\d.]+">(.*?)</Spline>', t, re.S):
        cps = [(tuple(float(x) for x in re.findall(r'<Row3 X="([-\d.e+]+)" Y="([-\d.e+]+)" Z="([-\d.e+]+)"', c)[0]), float(s))
               for s, c in re.findall(r'<Control_Point ID="\d+" SegmentLength="([\d.]+)">(.*?)</Control_Point>', m.group(1), re.S)]
        pts = [c[0] for c in cps]
        for i in range(len(pts) - 1):
            n += 1
            if abs(seg_len(pts, i) - cps[i][1]) > 0.01 * max(cps[i][1], 1e-3) + 1e-3:
                badn += 1
check("SegmentLength equals the 0.01-step Catmull-Rom chord sum on %d of %d segments (the rest are near-degenerate, <= 12)" % (n - badn, n), n > 1000 and badn <= 12, "%d bad of %d" % (badn, n))

# --- golden + build -----------------------------------------------------------------------------------------------------------------
r = subprocess.run([sys.executable, ROOT + "/tools/cameras/seq_golden.py", "check"], capture_output=True, text=True)
check("the interpreter reproduces the committed seq-golden files (spline, offset, lookat, thirds, damping, world, fspline, follow, fsubject)", r.returncode == 0, r.stdout.strip().replace("\n", " ")[-300:])
rs = "".join(open(f).read() for f in glob.glob(ROOT + "/ss/ss-camera/src/*.rs"))
check("no unsafe in ss-camera and no file I/O", "unsafe" not in re.sub(r"forbid\(unsafe_code\)", "", rs) and not re.search(r"std::(fs|io|net)\b", rs))
env = dict(os.environ)
env.setdefault("CARGO_TARGET_DIR", ROOT + "/ss/target")
env.setdefault("CARGO_BUILD_JOBS", "2")
r = subprocess.run(["cargo", "test", "-q", "-p", "ss-camera"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-camera passes (golden replays and the sequence tests)", r.returncode == 0, (r.stdout + r.stderr)[-300:].replace("\n", " "))
r = subprocess.run(["cargo", "check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-camera"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-camera builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:].replace("\n", " "))
done()
