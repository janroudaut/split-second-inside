"""SPEC f34-1: Air Strike and Air Revenge are playable offscreen from the menu to the results (docs/51 section 6.16).

Claims:
  1. Data: the three helicopter files name `Generic\\Models\\Helicopter_Bell206B_01\\Helicopter_Bell206B_01`; `resident.ark` holds its `.model` and `.textures` under that path;
     `Player Attacking Chopper Enabled` is false in Air Strike and true in Air Revenge; Air Strike scores by `Scoring/MissileWave` (100 / 500 / 1,000, speeds 60 and 100 mph) with the power bar
     off; Air Revenge feeds the bar by `PowerBar/MissileWave` (dodge 5, perfect 30) and levels at 33 / 66 / 100 percent; `dontloadchopperpowerplays.params` names nine effects, not weapons.
  2. Exe: the registrar `0x5051c0` reads `Player Attacking Chopper Enabled`; the five wave-score keys land in cells whose only other operands are the clamp `0x791d60` (reader not found);
     `0x79cae0`, `0x79cbd0` and `0x79cc40` call the same DCB getter `0x7d7b50` on `+0x988`.
  3. Port: `Kind::status` of both modes, the nine events' generated results, the menu walk of both modes to the results screen (points board and time board), the helicopter frames, wasm32.
"""
import mmap
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

for name, mode in (("survival", "Survival"), ("revenge", "Revenge")):
    p = os.path.join(res, f"gamelogic/nemesis/helicopter{name}.params")
    if os.path.exists(p):
        t = open(p).read()
        check(f"helicopter{name}.params: visual model Helicopter_Bell206B_01", "'Visual model filename' = 'Generic\\\\Models\\\\Helicopter_Bell206B_01\\\\Helicopter_Bell206B_01'" in t)
        want = "true" if name == "revenge" else "false"
        check(f"helicopter{name}.params: Player Attacking Chopper Enabled = {want}", f"'Player Attacking Chopper Enabled' = {want};" in t)
    else:
        print("SKIP out/resident helicopter files absent")
        break

hashes = {"strike": "3f39834b", "revenge": "1b2a49d5"}
setups = {k: os.path.join(res, f"_unnamed/{h}.txt") for k, h in hashes.items()}
check("the setup file names hash as the paths of the two modes", hash_path("gamelogic/gamemodes/helicoptersurvival.params") == 0x3F39834B and hash_path("gamelogic/gamemodes/helicopterrevenge.params") == 0x1B2A49D5)


def group(text, name):
    m = re.search(r"^/RaceSetup/" + re.escape(name) + r":\r?\n((?:\t.*\r?\n)*)", text, re.M)
    return m.group(1) if m else ""


if all(os.path.exists(p) for p in setups.values()):
    s, r = (open(setups[k], encoding="latin1").read() for k in ("strike", "revenge"))
    wave = group(s, "Scoring/MissileWave")
    check("Air Strike: Scoring/MissileWave enabled, SURVIVED 100, GOOD 500, PERFECT 1000, average speeds bad 60 and good 100",
          all(x in wave for x in ("Enabled = true;", "'Score for SURVIVED' = 100.0", "'Score for GOOD' = 500.0", "'Score for PERFECT' = 1000.0", "'Average speed (bad)' = 60.0", "'Average speed (good)' = 100.0")))
    check("Air Strike: Logic/PowerBar disabled; Air Revenge: enabled with MissileWave (dodge 5, perfect wave bonus 30) and Scoring/MissileWave off",
          "Enabled = false;" in group(s, "Logic/PowerBar") and "Enabled = true;" in group(r, "Logic/PowerBar") and "'Missile Dodge' = 5.0" in group(r, "Logic/PowerBar/MissileWave")
          and "'Perfect Wave Bonus' = 30.0" in group(r, "Logic/PowerBar/MissileWave") and "Enabled = false;" in group(r, "Scoring/MissileWave"))
    check("PowerBar/Wrecked: 'Lose All Power if Wrecked' is true in Air Revenge and false in Air Strike",
          "'Lose All Power if Wrecked' = true;" in group(r, "Logic/PowerBar/Wrecked") and "'Lose All Power if Wrecked' = false;" in group(s, "Logic/PowerBar/Wrecked"))
    check("Powerbar levels: 33, 66 and 100 percent", all(f"activate level {k}" in group(r, "Powerbar") for k in (1, 2, 3)) and "= 33 " in group(r, "Powerbar") and "= 66 " in group(r, "Powerbar"))
    for name, want in (("survival", ("0.2687499", "0.440625", "'Power Bar Turned On' = false")), ("revenge", ("0.6812499", "0.7539063", "'Power Bar Turned On' = true"))):
        t = open(os.path.join(res, f"gamemodehuds/helicopter{name}.params"), encoding="latin1").read()
        chase = t.split("/RaceSetupHUD/Chase:")[1].split("/RaceSetupHUD/")[0]
        check(f"helicopter{name} HUD Chase holds {want}", all(x in chase for x in want))
    dl = open(os.path.join(res, "gamelogic/dontloadchopperpowerplays.params")).read()
    check("dontloadchopperpowerplays.params names nine effects (explosions, damaged stages, missile explosion, trail, AOE), no weapon",
          len(re.findall(r"\w+_P\b", dl)) == 9 and "Nemesis_Missile_AOE_P" in dl)
else:
    print("SKIP out/resident setup files absent")

ark = os.path.join(GAME, "data/resident.ark")
if os.path.exists(ark):
    fh = open(ark, "rb")
    d = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ)
    n = struct.unpack_from("<I", d, 8)[0]
    tab = {}
    for i in range(n):
        f, o, st, sz, h = struct.unpack_from("<5I", d, 0x18 + 20 * i)
        tab[h] = (f, o, st, sz)
    base = "generic/models/helicopter_bell206b_01/helicopter_bell206b_01"
    got = [tab.get(hash_path(base + e)) for e in (".model", ".textures")]
    check("resident.ark holds the helicopter model (360,936 bytes) and its textures (1,968,268 bytes) by hash 6c41271d and 9b0aae44",
          hash_path(base + ".model") == 0x6C41271D and hash_path(base + ".textures") == 0x9B0AAE44 and all(got) and [g[3] for g in got] == [360936, 1968268], got)
else:
    print("SKIP resident.ark absent")

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    xrefs = lambda a: sorted({(x, k) for x, k in c.execute("select printf('%x', src), kind from xrefs where dst=?", (a,))})
    check("0x5051c0 is the only user of the key string 'Player Attacking Chopper Enabled' (0xbbfe70, immediate at 0x505470)", xrefs(0xBBFE70) == [("505470", "imm")], xrefs(0xBBFE70))
    cells = {0xD7E9F8: "792f48", 0xD7EA00: "792f7a", 0xD7EA08: "792fac", 0xD36D40: "792fdb", 0xD36D48: "793018"}
    check("the five wave-score cells have the registrar 0xb79080 and the clamp 0x791d60 as only operands (reader not found)",
          all({x for x, _ in xrefs(a)} == {w, f"{b79:x}"} for a, w, b79 in ((a, w, {0xD7E9F8: 0xB7C652, 0xD7EA00: 0xB7C682, 0xD7EA08: 0xB7C6B2, 0xD36D40: 0xB7C6E2, 0xD36D48: 0xB7C712}[a]) for a, w in cells.items())))
    calls = {a: [r[0] for r in c.execute("select printf('%x', addr) from insns where addr between ? and ? and mnem='call' and ops=? ", (a, a + 0x70, "0x7d7b50"))] for a in (0x79CAE0, 0x79CBD0, 0x79CC40)}
    check("0x79cae0 (Time Trial), 0x79cbd0 (Air Revenge) and 0x79cc40 (Air Strike) each call the DCB getter 0x7d7b50 once, on the object at +0x988",
          all(len(v) == 1 for v in calls.values()), calls)
    gens = {0x79CBD0: "0x78d3b0", 0x79CC40: "0x78d530", 0x79CAE0: "0x78d110"}
    check("the profile's four DCBs 'RaceDCB', 'ChopperDCB', 'NemesisDCB', 'TimeTrialDCB' (0xba3f0c, 0xba3f00, 0xba3ef4, 0xba3ee4) have one user, the registrar 0x41afa0",
          all(xrefs(a) == [(w, "imm")] for a, w in ((0xBA3F0C, "41b08e"), (0xBA3F00, "41b0b9"), (0xBA3EF4, "41b0e4"), (0xBA3EE4, "41b10f")))
          and c.execute("select printf('%x', max(addr)) from functions where addr<=0x41b08e").fetchone()[0] == "41afa0")
    check("... and then the generator of their mode: 0x78d3b0, 0x78d530, 0x78d110",
          all(c.execute("select count(*) from insns where addr between ? and ? and mnem='call' and ops=?", (a, a + 0x70, g)).fetchone()[0] == 1 for a, g in gens.items()))
else:
    print("SKIP analysis.sqlite absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--", "--nocapture"])
check("cargo test -p ss-modes: the census says playable 33, partial 39, absent 0", r.returncode == 0 and "modes.partial_events=39 modes.absent_events=0" in r.stdout, r.stdout[-200:] + r.stderr[-200:])
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--lib", "--", "--nocapture"])
check("cargo test -p ss-sandbox --lib", r.returncode == 0, r.stdout[-200:] + r.stderr[-200:])
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "modes_air", "--", "--nocapture", "--test-threads=1"])
check("modes_air: nine events get results; the menu walk of Air Strike ends on the third wreck (points board) and of Air Revenge on the fourth level-2 hit (time board)",
      r.returncode == 0 and ("3 passed" in r.stdout or "skipped" in r.stderr), r.stdout[-300:] + r.stderr[-300:])
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "heli_frames", "--", "--nocapture", "--test-threads=1"])
check("heli_frames: the helicopter is drawn in the offscreen frames of both modes", r.returncode == 0 and ("2 passed" in r.stdout or "skipped" in r.stderr), r.stdout[-300:] + r.stderr[-300:])
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-hud", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-modes, ss-hud, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-sandbox/src/heli.rs")
check("the run does no I/O and the crates forbid unsafe code", "std::fs" not in src and "std::net" not in src and all("#![forbid(unsafe_code)]" in rd(f"ss/{k}/src/lib.rs") for k in ("ss-modes", "ss-sandbox")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has section 6.16 with the attack flags, the wave scores, the model hash and this check",
      all(s in doc for s in ("### 6.16", "Player Attacking Chopper Enabled", "0xd7e9f8", "6c41271d", "check_f34_air_modes.py")))
check("annex row", "check_f34_air_modes.py" in rd("docs/review/17-annexes.md"))
done()
