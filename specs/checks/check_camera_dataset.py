"""SPEC cam-1: the camera dataset is derived from the Cameras/Data sections and the CameraDirector plans.

  Independent recount: unique `!directory: /Cameras/Data/<id>` headers in the extracted level files must equal the
  dataset's section count; every section is labelled except a handful; the director has 108 scenarios (deduplicated by
  kind and name across levels) with 1310 plans, 333 enabled, and the median "time to cut" is 1.8 s.
  CrashMode (resident params, not in the level files): 28 scenarios of 4 shots, same shot grammar one level deeper, 64 enabled
  shots, median "time to cut" 0.5 s; two scenario-level groups (Emergency Overide, Instant_Crush) carry settings without shots;
  crashmodenotimecontrol.params is byte-identical to crashmode.params and counted once.
"""
import glob
import json
import re
import statistics
from common import ROOT, check, done

ids = set()
for f in glob.glob(ROOT + "/out/**/*.txt", recursive=True):
    with open(f, errors="replace") as fh:
        ids.update(re.findall(r"^!directory: /Cameras/Data/(\S+)$", fh.read(), re.M))
d = json.load(open(ROOT + "/analysis/camera-knowledge.json"))
check("unique Cameras/Data sections recount", len(ids) == d["sections"], f"{len(ids)}")
other = d["labels"].get("other", 0)
check("fewer than 10 sections unlabelled", other < 10, f"{other}")
check("49 distinct parameter signatures", len(d["signatures"]) == 49)
dr = d["director"]
check("director scenarios/plans/enabled", (dr["scenarios"], dr["plans"], dr["active_plans"]) == (108, 1310, 333), str((dr["scenarios"], dr["plans"], dr["active_plans"])))
check("median time to cut is 1.8 s", abs(dr["cut_time_s"]["median"] - 1.8) < 0.01, str(dr["cut_time_s"]))

cm = ROOT + "/out/resident/cameras/params/"
text = open(cm + "crashmode.params", errors="replace").read()
check("crashmodenotimecontrol.params is identical to crashmode.params", open(cm + "crashmodenotimecontrol.params", "rb").read() == open(cm + "crashmode.params", "rb").read())
shots = re.findall(r"^/CameraDirector/CameraModes/CrashMode/([^/:]+)/Shot(\d+):$", text, re.M)
cr = d["crashmode"]
check("CrashMode: 28 scenarios x 4 shots = 112", (len({n for n, _ in shots}), len(shots)) == (28, 112) and (cr["scenarios"], cr["plans"]) == (28, 112), f"{len(shots)}")
enabled = text.count("'4a; Enabled' = true;")
check("CrashMode: 64 enabled shots", enabled == 64 == cr["active_plans"], f"{enabled}")
on, cut = {}, {}
for blk in re.split(r"\n(?=/CameraDirector)", text):
    head = blk.split("\n")[0]
    m = re.match(r"/CameraDirector/CameraModes/CrashMode/([^/:]+/Shot\d+)(/Cut_Criteria)?:$", head)
    if m and m.group(2) and "'1a; Cut After Specified Time' = true;" in blk:
        cut[m.group(1)] = float(re.search(r"'1b; Time To Cut' = (\S+)", blk).group(1))
    elif m:
        on[m.group(1)] = "'4a; Enabled' = true;" in blk
cuts = [v for k, v in cut.items() if on[k]]
check("CrashMode: median time to cut of enabled shots is 0.5 s", len(cuts) == cr["cut_time_s"]["n"] == 64 and abs(statistics.median(cuts) - 0.5) < 0.01 and abs(cr["cut_time_s"]["median"] - 0.5) < 0.01, f"{len(cuts)} cuts")
check("CrashMode: the two shot-less scenario groups are kept as settings", sorted(cr["scenario_settings"]) == ["Emergency Overide", "Instant_Crush"])
done()
