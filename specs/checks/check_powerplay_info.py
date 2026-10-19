#!/usr/bin/env python3
"""A3 (docs/46 section 5.9): the placed pre / post models of `<level>_powerplayInfo.dat` and how the sandbox shows them.

  - the 12 pa01 collapsing building records of downtown: 10 sit at the translation and with the rotation of the definition's worldmtx, 2 (subtrack C) at another site
  - a record's archive entry is `<side>/<stem>.model` (35 records) or `<side>/<stem><k>.model` with k the light rig index (223 records); 82 of 340 resolve by neither
  - downtown has six rigs, and every pre model of the site exists for the six digits 0 to 5 (the data holds one copy per rig, as the sector models do)
  - the timelines name the same models (Pre / Post type-5 entries); the five `PA01_Collapsing_C<n>_I` models resolve under no suffix
  - the sandbox resolves a model by the rig digit, draws the pre models of the site until a timeline entry draws the same model, and the build is clean
"""
import os
import re
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402
import levelark as la  # noqa: E402

if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not la.present():
    print("SKIP game folder absent")
    sys.exit(0)
pp = la.powerplays()


def records(level):
    d = pp.get(f"environments/levels/{level}/{level}_powerplayinfo.dat")
    n, o, out = struct.unpack_from("<I", d, 0)[0], 4, []
    for _ in range(n):
        _id, ln = struct.unpack_from("<II", d, o)
        o += 8
        name = d[o:o + ln].decode()
        o += ln
        f = struct.unpack_from(">12f", d, o)
        o += 48
        pre, mask = struct.unpack_from("<II", d, o)
        o += 8
        out.append((name, f, pre, mask))
    return out


def path(level, name, pre):
    return f"powerplays/animations/{level}/{'pre' if pre else 'post'}/{name[:-4].lower()}"


tot = plain = rig = 0
for lv in la.LEVELS:
    if pp.get(f"environments/levels/{lv}/{lv}_powerplayinfo.dat") is None:
        continue
    for name, _, pre, _ in records(lv):
        p = path(lv, name, pre)
        tot += 1
        if pp.has(p + ".model"):
            plain += 1
        elif any(pp.has(f"{p}{k}.model") for k in range(10)):
            rig += 1
check("340 placed models: 35 resolve as <stem>.model, 223 as <stem><k>.model, 82 by neither", (tot, plain, rig) == (340, 35, 223), (tot, plain, rig))

defs = pp.get("environments/levels/downtown/subtracks/a/downtown.powerplays").decode("latin1")
w = re.search(r'PA01_Collapsing_Building_P".*?<worldmtx>(.*?)</worldmtx>', defs, re.S).group(1)
m = [float(v) for v in re.findall(r'[XYZ]="([^"]+)"', w)]
site = [r for r in records("downtown") if "pa01" in r[0] and abs(r[1][9] - m[9]) < 1 and abs(r[1][11] - m[11]) < 1]
check("12 pa01 records, 10 at the site of PA01_Collapsing_Building_P with the rotation and translation of its worldmtx",
      len([r for r in records("downtown") if "pa01" in r[0]]) == 12 and len(site) == 10 and all(max(abs(a - b) for a, b in zip(r[1], m)) < 1e-4 for r in site), len(site))
pre_site = [r for r in site if r[2] and r[3] & 1]
check("subtrack A has three pre sections (collapsing_building_1, 2, 4), each present for the six light rig digits",
      sorted(r[0] for r in pre_site) == [f"pa01_collapsing_building_{n}_mpr.cat" for n in (1, 2, 4)]
      and all(all(pp.has(f"{path('downtown', r[0], 1)}{k}.model") for k in range(6)) for r in pre_site))
rigs = la.Ark(la.DATA + "/resident.ark").get("environments/subtracklightrigs.txt").decode().split()
check("downtown has six light rig lines, the digit range of the models", sum(l.startswith("downtown:") for l in rigs) == 6)

names = set()
for n in "12345":
    t = pp.get(f"powerplays/timelines/downtown/pa01_c_b_anim_{n}_t.xml").decode("latin1")
    names.update(re.findall(r'Effect_Name="(Powerplays\\Animations\\Downtown\\(?:Pre|Post)\\[^"]*)"', t))
ok = []
for nm in sorted(names):
    p = nm.replace("\\", "/").lower()
    ok.append(pp.has(p + ".model") or any(pp.has(f"{p}{k}.model") for k in range(6)))
check("every Pre / Post model named by the anim timelines resolves by the same rule", len(ok) >= 8 and all(ok), (len(ok), sum(ok)))
check("the five PA01_Collapsing_C<n>_I models resolve under no suffix",
      not any(pp.has(f"powerplays/animations/downtown/pa01_collapsing_building/pa01_collapsing_c{n}_i{s}.model") for n in range(1, 6) for s in [""] + [str(k) for k in range(6)]))

src = open(ROOT + "/ss/ss-sandbox/src/powerplay.rs").read()
check("the sandbox picks the rig digit, keeps pre models of the site and latches the swap on the first piece of the same model",
      'format!("{stem}{rig}.model")' in src and "Rig::index_for" in src and "self.swapped.extend" in src and "!self.swapped.contains(&p.model)" in src and "!m.pre ||" in src)
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "check", "-j", "3", "-p", "ss-sandbox"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-sandbox builds", r.returncode == 0, r.stderr[-300:])
d46 = open(ROOT + "/docs/46-powerplays.md").read()
check("docs/46 describes the placed pre models", "### 5.9" in d46)
check("the annex of docs/review/17 lists this check", "check_powerplay_info.py" in open(ROOT + "/docs/review/17-annexes.md").read())
done()
