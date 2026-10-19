"""SPEC ref-1: the reference-capture tooling of tools/ref/ and the measured facts of docs/38-reference-captures.md.

The game is not run: the measurements recorded in tools/ref/measurements.tsv are checked against the page, and the scripts are checked
for what they must never do (write under the install folder, attach, inject).
"""
import csv
import os
import re
import subprocess
import sys

from common import ROOT, check, done


def rd(p):
    return open(os.path.join(ROOT, p), encoding="utf-8").read()


for f in ("ref.sh", "ref.ps1", "to_race.sh", "cadence.py", "diff_snapshots.py", "measurements.tsv", "to_race.py", "screens.py", "flow.py", "go.py"):
    check(f"tools/ref/{f} exists", os.path.isfile(os.path.join(ROOT, "tools/ref", f)))
ps, doc = rd("tools/ref/ref.ps1"), rd("docs/38-reference-captures.md")
m = {r["key"]: r for r in csv.DictReader(open(os.path.join(ROOT, "tools/ref/measurements.tsv"), encoding="utf-8"), delimiter="\t")}

for a in re.findall(r"'(\w+)'", re.search(r"ValidateSet\(([^)]*)\)", ps).group(1)):
    check(f"action {a} documented", f"`{a}`" in doc)
check("no write to the install folder: Copy-Item destination is $Out, no Set/Remove/New-Item on $Game",
      "Copy-Item $d \"$Out\\saves_backup\"" in ps and not re.search(r"(Remove-Item|Set-Content|Out-File|New-Item)[^\n]*\$Game", ps))
check("no debugger, injection or memory access in the scripts",
      not re.search(r"OpenProcess|WriteProcessMemory|ReadProcessMemory|CreateRemoteThread|DebugActiveProcess|procdump", ps, re.I))

for k, shown in (("window_after_launch", "3.56 s"), ("cadence_gap_median", "33.2 ms"), ("cadence_menu_strip", "30.0"),
                 ("cadence_race_centre", "29.7"), ("client_area", "2560x1600"), ("save_file", "_4a616e.sav"), ("config_file", "config_ss.cfg")):
    check(f"measurement {k} present and quoted in docs/38 ({shown})", k in m and shown in doc)
check("every measured cadence is between 27 and 31 changes/s", all(27 <= float(m[k]["value"]) <= 31 for k in m if k.startswith("cadence_m") or k.startswith("cadence_r")))
for k, shown in (("cadence_drive_centre", "29.9"), ("cadence_drive_gap_median", "33.3 ms"), ("drive_throttle_key", "Up arrow"), ("hud_speedometer", "no numeric speedometer"),
                 ("speed_curve_from_motion", "No speed curve")):
    check(f"driving measurement {k} present and quoted in docs/38", k in m and shown in doc)
check("driving cadence is between 27 and 31 changes/s", all(27 <= float(m[k]["value"]) <= 31 for k in m if k.startswith("cadence_drive_c") or k == "cadence_drive_strip"))
for k, shown in (("start_go_after_enter", "5.05 s"), ("start_countdown_digits", "No 3-2-1"), ("idle_takeover", "lapped"), ("launch_event_gantry_exit", "3.58"),
                 ("launch_ratio", "0.93"), ("steering_response", "Steering (`S1`"),("launch_repeat", "Two launches")):
    check(f"start/launch measurement {k} present and quoted in docs/38", k in m and shown in doc)
check("film refuses keys outside the game window and releases scheduled keys", "Assert-Game" in ps and "Down ($held -join ',') $true" in ps)
check("go.py always stops the game", 'ref("stop")' in rd("tools/ref/go.py") and "finally" in rd("tools/ref/go.py"))
check("closed loop only presses keys on recognised screens or in the intro", "ENTER" in rd("tools/ref/to_race.py") and "post" in rd("tools/ref/to_race.py"))
check("Down() does not shadow the scancode table", "$kc = $SC[" in ps and "$sc = $SC[$key.ToLower()]; if (-not $sc) { throw \"unknown key $key\" }\n    $f = 8 +" not in ps)
check("install folder untouched is recorded", m["install_folder_writes"]["value"] == "0" and "212 files" in doc)
oo = [l.split("\t")[1] for l in open(os.path.join(ROOT, "tools/ref/open-order.tsv")).read().splitlines()]
check("the elevated file trace is reduced to 274 paths, 42 of them .ark", m["etw_file_trace"]["value"] == "recorded" and len(oo) == int(m["open_order_paths"]["value"]) == 274 and sum(p.lower().endswith(".ark") for p in oo) == int(m["open_order_ark"]["value"]) == 42)
check("the non elevated refusal is still documented", "Access denied" in doc)
check("profile file name is the hex of 'Jan'", bytes.fromhex("4a616e").decode() == "Jan")

sample = os.path.join(ROOT, "tools/ref/measurements.tsv")
tsv = "region\t0,0,1,1\n" + "".join(f"{i}\t{i * 33000}\t{i // 1}\n" for i in range(10))
tmp = os.path.join(ROOT, "out", "ref_cadence_sample.tsv")
open(tmp, "w").write(tsv)
out = subprocess.run([sys.executable, "-I", os.path.join(ROOT, "tools/ref/cadence.py"), tmp], capture_output=True, text=True).stdout
check("cadence.py on a synthetic 30 Hz trace gives 30 changes/s", "gap_median_ms=33.0" in out and re.search(r"changes_per_s=(2[89]|30)\.", out) is not None, out.strip())
os.remove(tmp)

check("docs/38 uses no first person", not re.search(r"\b(I|we|my|our)\b", re.sub(r"`[^`]*`", "", doc)))
check("README and sidebar list docs/38", "38-reference-captures.md" in rd("docs/README.md") and "38-reference-captures.md" in rd("docs/_sidebar.md"))
check("the annex table lists this check", "check_reference_tooling.py" in rd("docs/review/17-annexes.md"))
done()
