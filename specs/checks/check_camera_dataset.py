"""SPEC cam-1: the camera dataset is derived from the Cameras/Data sections and the CameraDirector plans.

  Independent recount: unique `!directory: /Cameras/Data/<id>` headers in the extracted level files must equal the
  dataset's section count; every section is labelled except a handful; the director has 108 scenarios (deduplicated by
  kind and name across levels) with 1310 plans, 333 enabled, and the median "time to cut" is 1.8 s.
"""
import glob
import json
import re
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
done()
