"""SPEC cam-4: the in-race chase camera is data-driven (docs/27 section 8, docs/39 section 6).

  - the 9 chase-camera parameter files named by vehicledatabase.xml exist in resident.ark under
    vehicles/cameras/chasecameras/<name>.params (lowercase path hash; named in ark-names.tsv since P11), same groups, entries and ranges
  - the registry analysis/chase-camera-registry.tsv equals the extraction of the registrar 0xa824b0 and its sub-registrars, and every
    file entry has a registry row (263 settings) whose range equals the file's range
  - ss-camera/src/chase_params.rs equals the generator output; the crate parses the real files
  - the original update 0xa89240, run on the interpreter with the default subject, puts the camera at (0, BasicPosition.Height,
    BasicPosition.Distance) of the data and the vertical FoV at SpeedToFOVCurve[0] * FOVScale degrees
"""
import math
import os
import re
import subprocess
import sys

from common import ROOT, check, done, hash_path

sys.path.insert(0, ROOT + "/tools/cameras")
sys.path.insert(0, ROOT + "/tools/vehicle")
UN = ROOT + "/out/resident/_unnamed/%08x.txt"
db = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()
names = sorted(set(re.findall(r'ChaseCamFile="(\w+)"', db)))
check("vehicledatabase.xml names 9 chase camera files", len(names) == 9, str(names))
check("Musclecar_12 (the sandbox car) uses MuscleChaseLowEnd",
      re.search(r'ID="Musclecar_12"[^>]*ChaseCamFile="MuscleChaseLowEnd"', db) is not None)


def entries(text):
    out, g = {}, None
    for ln in text.splitlines():
        m = re.match(r"/ChaseCameras/\w+\.params/(.*):$", ln)
        if m:
            g = m.group(1)
            continue
        m = re.match(r"\t'(\d+;.*?)' = (.*?)(?: \((\S+), (\S+)\))?;$", ln)
        if m:
            out[(g, m.group(1))] = (m.group(3), m.group(4))
    return out


files = {}
for n in names:
    p = UN % hash_path("vehicles/cameras/chasecameras/%s.params" % n.lower())
    files[n] = entries(open(p).read()) if os.path.exists(p) else None
check("the 9 files exist as unnamed entries of resident.ark", all(v is not None for v in files.values()), str([k for k, v in files.items() if v is None]))
ref = files["MuscleChaseLowEnd"]
check("the 9 files have the same 305 entries", all(set(v) == set(ref) for v in files.values()), str(len(ref)))

r = subprocess.run([sys.executable, ROOT + "/tools/cameras/chase_registry.py", "--check"], capture_output=True, text=True)
check("analysis/chase-camera-registry.tsv equals the registrar extraction (0xa824b0 + 4 sub-registrars)", r.returncode == 0, (r.stdout + r.stderr).strip()[-200:])
reg = [ln.split("\t") for ln in open(ROOT + "/analysis/chase-camera-registry.tsv").read().splitlines()[1:]]
check("263 registry rows with distinct (group, leaf)", len(reg) == 263 and len({(a[0], a[2]) for a in reg}) == 263, str(len(reg)))
offs = [int(a[3], 16) for a in reg]
check("offsets lie in the 0xb00-byte data object", min(offs) == 0x4C and max(offs) < 0xB00, "%#x..%#x" % (min(offs), max(offs)))
def rng(a, f):
    lo, hi = f[(a[0], a[1] + ";" + a[2])]
    return lo is not None and (abs(float(lo) - float(a[5])) > 1e-5 or abs(float(hi) - float(a[6])) > 1e-5)


stale = {(a[0], a[2]) for a in reg for f in files.values() if rng(a, f)}
check("file ranges equal the code's ranges except 4 settings (stale metadata in the files)", len(stale) == 4, str(sorted(stale)))
check("... and the 4 settings are SpeedDependence Distance/HeightChangeMaximum, FocalPoint/ChangeWithSpeed MaximumChange, Drift UpScaleFactor",
      stale == {("SpeedDependence", "DistanceChangeMaximum"), ("SpeedDependence", "HeightChangeMaximum"),
                ("FocalPoint/ChangeWithSpeed", "MaximumChange"), ("SpeedToPositionSpring/Drift", "UpScaleFactor")})

r = subprocess.run([sys.executable, ROOT + "/tools/cameras/gen_chase.py", "--check"], capture_output=True, text=True)
check("chase_params.rs equals the generator output", r.returncode == 0, r.stdout.strip())

import chase_oracle as C  # noqa: E402

e = C.Chase(open(UN % hash_path("vehicles/cameras/chasecameras/musclechaselowend.params")).read())
S = C.SUBJ
for base in (0x14, 0x64):
    for i, row in enumerate(((1, 0, 0), (0, 1, 0), (0, 0, 1))):
        for j, v in enumerate(row):
            e.wf(S + base + 0x10 * i + 4 * j, v)
e.call(C.RESET, ecx=C.CAM, limit=600000)
e.call(C.UPDATE, ecx=C.CAM, args=[1 / 60], limit=600000)
pos = [e.rf(C.OUT + 4 + 4 * i) for i in range(3)]
check("original update, default subject: camera at (0, Height, Distance) of BasicPosition", pos == [0.0, 0.9921875, -7.625], str(pos))
fov = e.rf(C.OUT + 0x44)
check("vertical FoV = SpeedToFOVCurve[0] * FOVScale degrees (40.2 deg, not 55)", abs(fov - 0.402018 * 100 * math.pi / 180) < 1e-4, "%.5f rad" % fov)

import chase_golden as G  # noqa: E402
import disasm as D  # noqa: E402

_exe = D.load()
check("cChaseCamera vtable 0xc5ae50 slot 5 is the update 0xa89240; cChaseCameraData vtable 0xc5ae04 slot 5 is the registrar 0xa824b0",
      D.u32(_exe, 0xC5AE50 + 20) == 0xA89240 and D.u32(_exe, 0xC5AE04 + 20) == 0xA824B0)
check("cVehicleSubject vtable 0xc5a15c: slot 8 -> 0xa81710 (orientation), 0xc -> 0xa80ce0 (velocity), 0x44 -> 0xa81a60 (drifting byte)",
      [D.u32(_exe, 0xC5A15C + k) for k in (8, 0xC, 0x44)] == [0xA81710, 0xA80CE0, 0xA81A60])
consts = {0xBB7CC4: 2.2374146, 0xBB8DA0: 57.29578, 0xBA4C8C: 0.017453292, 0xC5AE30: 1e-6, 0xBF2408: -3.1415927, 0xC5AE2C: 3.1415927,
          0xBA0C10: 6.2831855, 0xD5A960: 0.9, 0xD5A968: 1.2, 0xBC4A50: 90.0, 0xBAD4E0: 0.7, 0xBA0F50: 0.3, 0xBA2954: 0.95, 0xD5A994: 2.0}
bad = {hex(a): D.f32(_exe, a) for a, v in consts.items() if abs(D.f32(_exe, a) - v) > 1e-6 * max(1.0, abs(v))}
check("the constants of the port (mph factor, degree factors, pi, 0.9 and 1.2 split-screen scales, 90 degree FoV cap, shake mix, landing 0.95, 2 s) are in the executable", not bad, str(bad))
rows = G.run(open(G.REAL).read(), G.scenarios()["sweep"][:30])[0]
gold = open(ROOT + "/specs/data/chase-golden-sweep-real.tsv").read().splitlines()[:30]
same = all(G.line(dt, f, out, w) == g for (dt, f, out, w), g in zip(rows, gold))
check("the first 30 frames of the committed golden vectors equal a fresh run of the original update on the interpreter", same)

r = subprocess.run(["cargo", "test", "--manifest-path", ROOT + "/ss/Cargo.toml", "-p", "ss-camera", "--test", "chase"], capture_output=True, text=True)
check("ss-camera chase tests pass (6 scenarios x 2 parameter sets, state words and camera against the original)", r.returncode == 0, r.stdout[-300:] + r.stderr[-300:] if r.returncode else "")
done()
