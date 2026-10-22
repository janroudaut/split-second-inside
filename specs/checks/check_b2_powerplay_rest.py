#!/usr/bin/env python3
"""SPEC b2-powerplay-rest-1: the systems of a powerplay before it starts, the airport deck and the skin around the ModelOffset (docs/46 section 6.1, task B2).

Claims:
  1. Exe: the factory of a type-5 entry (0x57d350) calls the pose-instance creator 0x7a8e50 on the singleton at 0xd7530c when the timeline is loaded; the
     update 0x589270 only calls 0x7a7560 (instance +0x68 = 1, +0x6c = offset) and sets its own byte +0x20; the reset / finish request 0x7a7610 writes +0x64 and +0x65.
  2. Rust, on the real data: the skin `pose x inverse(reference) x (p + offset)` keeps the stored size of the models at the first pose (107 of 123, against 13
     for the model space reading); the 8 MOPP storage meshes of the airport A powerplay file are read; `roadanim2` spans z 221 to 303 and the four slabs (93.7 m)
     end at z 226 or below; the standing systems carry the 15 samples of the main link (8 of 15 had no deck) and a car drive stays on the road (y -0.8 without).
  3. Rust: vertical rays against a thin hull all hit (119 of 361 missed before the step of the ray cast was shortened).
  4. The sandbox keeps the rule opt-in (default the airport's terminal), docs/46 section 6.1, docs/44 section 5b and docs/40 section 22.5 carry the findings,
     wasm32 build, forbid(unsafe_code), no leftover debug hook, annex row.
"""
import os
import re
import sqlite3
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done  # noqa: E402

rd = lambda p: open(os.path.join(ROOT, p)).read()
have_game = os.path.exists(os.path.join(GAME, "SplitSecond.exe"))

if have_game and os.path.exists(os.path.join(ROOT, "analysis/analysis.sqlite")):
    db = sqlite3.connect(os.path.join(ROOT, "analysis/analysis.sqlite"))

    def ops(va):
        size = db.execute("select size from functions where addr=?", (va,)).fetchone()[0]
        return [f"{m} {o}".strip() for m, o in db.execute("select mnem,ops from insns where addr>=? and addr<? order by addr", (va, va + size))]

    o = ops(0x57D350)
    check("0x57d350 (type-5 entry factory) loads the singleton 0xd7530c, calls the instance creator 0x7a8e50, then the entry constructor 0x589190",
          "mov ecx, dword ptr [0xd7530c]" in o and o.index("call 0x7a8e50") < o.index("call 0x589190") and o.index("mov ecx, dword ptr [0xd7530c]") < o.index("call 0x7a8e50"))
    o = ops(0x589270)
    check("0x589270 (entry update) only calls 0x7a7560 on the singleton and sets its own byte +0x20; it draws nothing and hides nothing",
          o.count("call 0x7a7560") == 1 and "mov byte ptr [esi + 0x20], 1" in o and not any(t.startswith("call") and t != "call 0x7a7560" for t in o))
    check("0x7a7560 sets the instance's play byte +0x68 and the offset +0x6c; 0x7a7610 sets the request bytes +0x64 and +0x65",
          "mov byte ptr [eax + 0x68], 1" in ops(0x7A7560) and "movss dword ptr [eax + 0x6c], xmm0" in ops(0x7A7560)
          and "mov byte ptr [eax + 0x64], 1" in ops(0x7A7610) and "mov byte ptr [eax + 0x65], cl" in ops(0x7A7610))
else:
    print("SKIP exe claims: game folder or analysis/analysis.sqlite absent")

if have_game:
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=GAME)
    fig = {}

    def run(args):
        r = subprocess.run(["cargo", "test", "--release"] + args + ["--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
        check("cargo test " + " ".join(args) + " passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
        for line in r.stdout.splitlines():
            if "FIG " in line:
                for kv in line.split("FIG ", 1)[1].split():
                    k, _, v = kv.partition("=")
                    fig[k] = v

    run(["-p", "ss-powerplay", "--test", "rest"])
    run(["-p", "ss-physics", "--test", "ray_hull"])
    run(["-p", "ss-sandbox", "--test", "airport_route"])
    n, kept, ms = (int(fig[k]) for k in ("skin.models", "skin.size_kept", "skin.size_kept_model_space"))
    check("the skin keeps the stored size of 107 of 123 systems at the first pose, the model-space reading of 13", (n, kept, ms) == (123, 107, 13), (n, kept, ms))
    check("MOPP storage meshes of the airport A powerplay file: 8 skipped before, 0 after, 8 meshes", (fig["mopp.skipped_before"], fig["mopp.skipped_after"], fig["mopp.meshes"]) == ("8", "0", "8"))
    check("thin slab: 361 of 361 vertical rays hit the top face", (fig["ray_hull.slab_rays_hit"], fig["ray_hull.slab_rays_missed"]) == ("361", "0"))
    check("airport: the level world alone leaves 8 of 15 samples of the 79.0 m link without a deck, the standing systems 0 (18 pieces, 14 bodies)",
          fig["airport.route_samples_without_deck"] == "8/15" and fig["airport.route_samples_without_deck_with_rest"] == "0/15" and fig["airport.route_link_m"] == "79.0"
          and fig["airport.rest_pieces"] == "18" and fig["airport.rest_bodies"] == "14",
          {k: v for k, v in fig.items() if k.startswith("airport")})
    check("airport: roadanim2 spans z 221 to 303, the four slabs total 93.7 m", fig["airport.roadanim2_z"] == "221..303" and fig["airport.slab_total_m"] == "93.7", (fig.get("airport.roadanim2_z"), fig.get("airport.slab_total_m")))
    check("airport: a car at full throttle drops below the road (y -0.7) without the deck and stays at 8.3 with it, at z 224 after 620 ticks (free-drive contacts on since H36; the claim is the deck, the exact z moves with the drive model)",
          fig["airport.drive_low_y_bare"] == "-0.7" and fig["airport.drive_low_y_with_rest"] == "8.3" and fig["airport.drive_z_with_rest"] == "224",
          {k: v for k, v in fig.items() if k.startswith("airport.drive")})


rest = rd("ss/ss-powerplay/src/rest.rs")
sb = rd("ss/ss-native/src/sandbox.rs")
check("rest.rs: a type-5 entry that is neither pre nor post and is not named by a Show event stands; its bodies are fixed on the environment layer",
      'contains("/pre/")' in rest and 'contains("/post/")' in rest and "ShowStandardTimelineModels" in rest and "ShowPostTimelineModels" in rest and "BodyDesc::fixed" in rest and "LAYER_ENVIRONMENT" in rest)
check("ss-native: SS_REST (0 none, 1 the carriers, a name part), default the airport's terminal (rca00) on airport_test_03 and, since B40, the powerplant's carriers",
      '"airport_test_03" => Some(Some("rca00"' in sb and '"powerplant" => Some(None)' in sb and 'v != "0"' in sb)
check("no leftover debug hook (REST_SKIP, REST_NO_ROUTE, SS_REST_MODEL, TMPDEBUG)", not any(h in rest + rd("ss/ss-sandbox/src/powerplay.rs") for h in ("REST_SKIP", "REST_NO_ROUTE", "SS_REST_MODEL", "TMPDEBUG")))
check("ray_convex advances by 98 percent of the GJK distance", "t += d * 0.98 / len;" in rd("ss/ss-physics/src/query.rs"))

w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-powerplay -p ss-sandbox -p ss-driving -p ss-physics", shell=True, cwd=ROOT + "/ss",
                   env=dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3"), capture_output=True, text=True)
check("ss-powerplay, ss-sandbox, ss-driving and ss-physics build for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
check("the four crates forbid unsafe", all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-powerplay", "ss-sandbox", "ss-driving", "ss-physics")))

d46, d44, d40 = rd("docs/46-powerplays.md"), rd("docs/44-ai-drivers.md"), rd("docs/40-lighting.md")
check("docs/46 section 6.1, docs/44 section 5b and docs/40 section 22.5 carry the findings",
      re.search(r"^### 6\.1 .*\(task B2\)$", d46, re.M) and re.search(r"^### 5b\. .*\(task B2\)$", d44, re.M) and "corrected in task B2" in d40)
sec = d46.split("### 6.1 ")[1].split("## 7. Rewind")[0]
check("docs/46 section 6.1 uses no first person", not re.search(r"\b(I|we|my|our)\b", sec))
annex = rd("docs/review/17-annexes.md")
n_files = len([f for f in os.listdir(os.path.join(ROOT, "specs/checks")) if f.startswith("check_") and f.endswith(".py")])
m = re.search(r"lists the (\d+) files that existed", annex)
check("the annex lists this check and announces the number of check files", "| `check_b2_powerplay_rest.py` |" in annex and m and int(m.group(1)) == n_files, (m and m.group(1), n_files))
done()
