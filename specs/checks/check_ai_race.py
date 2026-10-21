"""SPEC ai-race-1: the AI opponents of the sandbox (docs/44, docs/30 section 5b): `ss-ai` follow.rs and the golden vectors, `ss-sandbox` ai.rs.

Claims:
  1. The follower of the exe (cFollowCloseRacingLine) overrides the slots listed in docs/30 section 5b, and the code at those addresses has the
     shape the document describes (entries of 40 bytes, aim point = position + factor * delta, destination speed = entry speed * curve).
  2. The control chain (steering demand 0x5243e0, pedals 0x524710, PI steering 0x524870) equals the interpreter run on the exe bytes, bit for
     bit, on the 180 rows of specs/data/ai-golden-control.tsv (regenerated here and compared, then compared with the Rust outputs).
  3. Data facts the sandbox relies on: 18 AI tracks (lanes), 4,084 links whose two vec4 are a box around the end nodes, 8 start slots per grid
     (144 in all, as the 8 place multipliers and the 8 DCB place increments).
  4. AI cars alone (8 cars, one lap, skill 0.8, default difficulty file, rubber banding on) driven by the planner, follower and control chain:
     graveyard A and docks A pinned below (every racer finishes; with the obstacle code of docs/44 section 3b three respawns on graveyard, one on
     docks); the other levels are in docs/44 section 5.
  5. Default off: the replay TSVs of the player-only path are produced by tests that run unchanged (check_race_state.py), `Options::ai` is None
     by default, and the AI code is the only user of `Sim::ai`.
  6. Repository rules: forbid(unsafe), no I/O in ss-ai/ss-sandbox, wasm32 builds, docs/44 in README, sidebar and annex.
"""
import os
import re
import subprocess
import sys

from common import ROOT, check, done
import levelark as la

sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import disasm  # noqa: E402

rd = lambda p: open(os.path.join(ROOT, p)).read()

# ---------------------------------------------------------------- 1. the follower in the exe
if disasm.exe_present():
    d = disasm.load()
    vt = {i: disasm.u32(d, 0xBC17B4 + 4 * i) for i in range(19)}
    check("cFollowCloseRacingLine vtable: slot 3 0x522510, 10 0x527ee0, 11 0x51fe30, 12 0x5204c0, 16 0x51fee0, 17 0x5227e0, 18 0x520b50",
          (vt[3], vt[10], vt[11], vt[12], vt[16], vt[17], vt[18]) == (0x522510, 0x527EE0, 0x51FE30, 0x5204C0, 0x51FEE0, 0x5227E0, 0x520B50), [hex(vt[i]) for i in (3, 10, 11, 12, 16, 17, 18)])
    check("the RTTI locator of the vtable names the class (0xc7e898 -> type 0xd17294)", disasm.u32(d, 0xBC17B0) == 0xC7E898 and disasm.u32(d, 0xC7E898 + 12) == 0xD17294)

    def text(a, b):
        return "\n".join("%s %s" % (i.mnemonic, i.op_str) for i in disasm.disasm(d, a, b))
    aim = text(0x51FEE0, 0x51FFB4)
    check("aim point 0x51fee0: index global 0xd72808 (or 0xd7280c out of track), 40-byte entries from +0x20 (position) and +0x30 (delta), curve 0xd72718 of the skill +0x1618",
          all(x in aim for x in ("[0xd72808]", "[0xd7280c]", "eax + eax*4", "+ 0x20]", "+ 0x30]", "ecx, 0xd72718", "[eax + 0x1618]", "[eax + 0x169e], 0")))
    spd = text(0x5204C0, 0x5204F0)
    check("destination speed 0x5204c0: entry speed (+0x40) of the index 0xd72808 times the curve 0xd7278c of the skill", all(x in spd for x in ("[0xd72808]", "eax*8 + 0x40]", "ecx, 0xd7278c", "[ecx + 0x1618]", "fmul")))
    upd = text(0x522510, 0x5227E0)
    order = [m.start() for m in (re.search(re.escape(x), upd) for x in ("0x520f20", "0xa1df40", "0x5214d0", "0x521b10", "0x520590", "0x51ffc0", "0x520100"))]
    check("update 0x522510 rebuilds the table in the documented call order and reads the target and speed from slots 0x40 and 0x30",
          order == sorted(order) and "edx, dword ptr [eax + 0x40]" in upd and "edx, dword ptr [eax + 0x30]" in upd and "0xbc1bc0" in upd)
    look = text(0x5227E0, 0x522990)
    check("look-ahead 0x5227e0: vehicle bounds +0x14c and +0x148 interpolated by 1 - skill^2 (0x6ace90), result stored at +0x18", all(x in look for x in ("0x6ace90", "[eax + 0x14c]", "[eax + 0x148]", "[ebx + 0x18], xmm0", "mulss xmm0, xmm0")))
    ptime = text(0x51FFC0, 0x5200F9)
    check("predicted time 0x51ffc0: 25 entries (loop bound 0x18 = 24 segments, stride 0x28), divisor max(speed, 60)", "0x28" in ptime and "[0xba0d24]" in ptime and "0x18" in ptime and "0x15f8" in ptime)
    check("constants: 60.0 at 0xba0d24, 1.0 at 0xba0b20, 18.0 at 0xbc1bc0", (disasm.f32(d, 0xBA0D24), disasm.f32(d, 0xBA0B20), disasm.f32(d, 0xBC1BC0)) == (60.0, 1.0, 18.0))
else:
    print("SKIP executable absent (follower claims)")

# ---------------------------------------------------------------- 2. golden vectors
g = subprocess.run([sys.executable, "-I", ROOT + "/tools/ai/golden_control.py", "check"], capture_output=True, text=True)
check("golden_control.py reproduces specs/data/ai-golden-control.tsv", g.returncode == 0, g.stderr[-200:])
rows = rd("specs/data/ai-golden-control.tsv").splitlines()
check("180 rows: 60 steering demand, 60 pedals, 60 PI steering (3 calls each)", [sum(r.startswith(k + " ") for r in rows) for k in ("demand", "pedals", "pi")] == [60, 60, 60], len(rows))

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
fig = {}


def run(args, extra=(), more_env=None):
    r = subprocess.run(["cargo", "test", "--release"] + args + ["--"] + list(extra) + ["--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=dict(env, **(more_env or {})), capture_output=True, text=True)
    check("cargo test " + " ".join(args + list(extra)) + " passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
    for line in r.stdout.splitlines():
        if "FIG " in line:
            for kv in line.split("FIG ", 1)[1].split():
                k, _, v = kv.partition("=")
                fig[k] = v


run(["-p", "ss-ai"])
src = rd("ss/ss-ai/tests/golden.rs")
check("the Rust golden test covers the three functions bit for bit", all(x in src for x in ("steering_demand", "pedals", "pi_steer", "to_bits()")))

if not la.present():
    print("SKIP game folder absent (Rust figures)")
    done()
    sys.exit(0)

# ---------------------------------------------------------------- 3. data facts, 4. the races
run(["-p", "ss-sandbox", "--test", "ai"])
check("18 lanes; 18 grids of 8 slots", fig["ai.lanes"] == "18" and fig["ai.grids"] == "18" and fig["ai.slots"] == "144", fig.get("ai.lanes"))
check("4,084 links, every one with its two vec4 around its two end nodes", fig["ai.links"] == "4084" and fig["ai.links_in_box"] == "4084")
PIN = {  # since F23 (AI engine speed factor, docs/44 section 6b); level, subtrack -> (first finisher s, last finisher s, best lap s, order, respawns)
    "graveyard.a": (110.1, 121.9, 110.1, "0,1,5,7,3,6,4,2", "3"), "docks.a": (116.7, 128.9, 116.7, "1,2,6,5,4,0,3,7", "1"),
}
for k, (a_, b_, c_, o_, r_) in PIN.items():
    lv, sb = k.split(".")
    run(["-p", "ss-sandbox", "--test", "ai", "probe"], ["--ignored"], dict(AI_LEVEL=lv, AI_SUB=sb, AI_SECS="300"))
    key = f"ai.probe.{k}"
    got = (float(fig[f"{key}.first_s"]), float(fig[f"{key}.last_s"]), float(fig[f"{key}.best_lap_s"]))
    check(f"race {k}: 8 finishers, {r_} respawns, first/last/best lap {a_} / {b_} / {c_} s, order {o_}",
          fig[f"{key}.finishers"] == "8" and fig[f"{key}.respawns"] == r_ and fig[f"{key}.order"] == o_ and got == (a_, b_, c_), got)

# ---------------------------------------------------------------- 5, 6. defaults and repository rules
sim = rd("ss/ss-sandbox/src/sim.rs")
check("Options::ai defaults to None and every AI step is behind `if let Some` on it", "race: false, laps: DEFAULT_LAPS, ai: None" in sim and "if let (Some(ai), Some(track)) = (&mut self.ai, &self.track)" in sim)
for f in ("ss/ss-ai/src/lib.rs", "ss/ss-sandbox/src/lib.rs"):
    check(f + " forbids unsafe", "#![forbid(unsafe_code)]" in rd(f))
sb = "".join(open(os.path.join(ROOT, "ss/ss-sandbox/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-sandbox/src")) if f.endswith(".rs") and f != "frontend3d.rs")
check("ss-sandbox reads no file or socket (only the opt-in SS_ENV_DUMP / SS_LIVERY_DUMP debug dumps write)", not re.search(r"std::(net|io::(Read|Write|Seek))|std::fs::(read|read_dir|read_to_string|metadata)\b|\bFile::", sb))
w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-ai -p ss-sandbox", shell=True, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-ai and ss-sandbox build for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
check("docs/44 is in docs/README.md and docs/_sidebar.md; the annex of docs/review/17 lists this check",
      "44-ai-drivers.md" in rd("docs/README.md") and "44-ai-drivers.md" in rd("docs/_sidebar.md") and "check_ai_race.py" in rd("docs/review/17-annexes.md"))
done()
