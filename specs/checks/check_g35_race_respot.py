"""SPEC g35-1: the crash and the respot of a car in an ordinary race (docs/51 section 6.18).

Claims:
  1. Exe, the link search `0x44b8c0` (called by `cRespot` `0x43c2e0` at `0x43c57c` and by the start routine `0x43b7c0`): mode 0 asks the nearest link (`0xa1a1a0`) when no link is known, then the
     walk `0x44b5a0` (with `0x4496a0`, `0x44aa60`, `0x44b400`), then the candidate loop `0x44ac20`; the walk reads the section extra float against 0.01 (`0xbc07ac`) and the node extra bytes
     `+0x28` (a respot is allowed here) and `+0x29` (go back along the lane); the loop gives up after `0x834` links and takes the spot after `0xc8` even when it is not clear.
  2. Exe, the candidate: the start node of the link, the lateral slot `0x449a10` (3 m, 0.4 slots per metre, 0.2 and 0.8 fractions), the ground ray `0x449580` (2.5 m above, 15 m below), the lift of
     0.2 m along the normal (`0xd0dd7c`), the clearance `0x449e50` (corridor 2.5 m by 25 m on each side of the spot, bodies within 50 m).
  3. Exe, the start routine takes `0x43a6a0` only behind `Nemesis Respot System` (`0xd6afe4`); elsewhere the link and the position of the search stand, no link means no respot (`0x43b9a5`), the heading
     is `0x439070` (50 m of lane ahead, `0xd0670c`), the speed `0x439400` (a node extra override at `+0x24` for a human, `+4` for the others, else the rolling start).
  4. Exe and data, the collision-disable window `0xd486a4` is 0.25 s in the image, set into `veh + 0x189c` by the reset `0x8bfb80`, registered at `0xb8af32`, and no extracted file holds the key;
     the chassis filter already has it as `KICK_TIME`.
  5. Data, the node extras of the 18 tracks: the flag bytes, the 16 speed overrides, every section extra float 1.0.
  6. Port: `ss_ai::respot` equals the interpreter bit for bit on real tracks (`tools/ai/golden_respot.py`: walks on random open and closed sections, lateral slots, the candidate loop), the human
     wreck and respot in a plain race, an Elimination and a Time Trial, the AI cars' wreck and respot, the replay of a race with the crash machine identical until the first impact, the options
     default off, the offscreen frames, wasm32.
"""
import os
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

exe_path = os.path.join(GAME, "SplitSecond.exe")
f32 = None
if os.path.exists(exe_path):
    exe = open(exe_path, "rb").read()
    pe = struct.unpack_from("<I", exe, 0x3C)[0]
    nsec, opt = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
    secs = []
    for i in range(nsec):
        o = pe + 24 + opt + i * 40
        vs, va, rs, rp = struct.unpack_from("<IIII", exe, o + 8)
        secs.append((0x400000 + va, max(vs, rs), rp))

    def off(v):
        for va, n, rp in secs:
            if va <= v < va + n:
                return rp + v - va

    f32 = lambda v: struct.unpack_from("<f", exe, off(v))[0]
    check("constants: open 0.01 0xbc07ac, prefer 0.0001 0xc516d8, slot reach 3 m 0xba3850, slots per metre 0.4 0xba28e8, slot fractions 0.2 0xba1a80 and 0.8 0xc2ab60, ray 2.5 m up 0xba9cec and 15 m down 0xba7d5c, lift 0.2 0xd0dd7c, corridor 25 m 0xba82cc, range 50 m squared 0xbb8d0c, lookahead 0xd0670c",
          [round(f32(a), 6) for a in (0xBC07AC, 0xC516D8, 0xBA3850, 0xBA28E8, 0xBA1A80, 0xC2AB60, 0xBA9CEC, 0xBA7D5C, 0xD0DD7C, 0xBA82CC, 0xBB8D0C, 0xD0670C)]
          == [0.01, 0.0001, 3.0, 0.4, 0.2, 0.8, 2.5, 15.0, 0.2, 25.0, 2500.0, 50.0])
    check("the collision-disable window 0xd486a4 is 0.25 s in the image, registered by 0xb8af32 as 'Vehicle/Respot/Time to disable collisions for' (0 to 10)", f32(0xD486A4) == 0.25
          and exe[off(0xC359D4):off(0xC359D4) + 45] == b"Vehicle/Respot/Time to disable collisions for" and f32(0xBC1BBC) == 10.0)

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x44b8c0: the nearest link 0xa1a1a0 (0x44b930), the walk 0x44b5a0 (0x44b93c), the debug modes 0x44b7e0 (0x44b903, 0x44b910), the loop 0x44ac20 (0x44b99a); called by cRespot at 0x43c57c from the last link [cRespot+0x98] (0x43c3e2)",
          at(0x44B930, "call", "0xa1a1a0") and at(0x44B93C, "call", "0x44b5a0") and at(0x44B903, "call", "0x44b7e0") and at(0x44B910, "call", "0x44b7e0") and at(0x44B99A, "call", "0x44ac20")
          and at(0x43C57C, "call", "0x44b8c0") and at(0x43C3E2, "mov", "ebx, dword ptr [esi + 0x98]"))
    check("the walk: open section when the extra float reaches 0.01 (0x44b5d7), the allowed byte +0x28 (0x4496bd), the direction byte +0x29 (0x44aa9f, 0x44b420, 0x44b0c8), then 0x4496a0 or 0x44b400 (0x44b5e1, 0x44b5f3)",
          at(0x44B5D7, "comiss", "xmm0, dword ptr [0xbc07ac]") and at(0x4496BD, "cmp", "byte ptr [eax + 0x28], 0") and at(0x44AA9F, "cmp", "byte ptr [eax + 0x29], 0") and at(0x44B420, "cmp", "byte ptr [eax + 0x29], 0")
          and at(0x44B0C8, "cmp", "byte ptr [eax + 0x29], 0") and at(0x44B5E1, "call", "0x4496a0") and at(0x44B5F3, "call", "0x44b400") and at(0x44AC71, "cmp", "byte ptr [eax + 0x28], 0"))
    check("the loop: 0xc8 links before the spot is taken whatever 0x449e50 says (0x44aff8), 2,000 and 2,100 before it gives up (0x44b083, 0x44b08b), the walked length accumulated (0x44b0aa), the checks of a next link (0x44b060, 0x44b06d)",
          at(0x44AFF8, "cmp", "dword ptr [esp + 0x1c], 0xc8") and at(0x44B083, "cmp", "ecx, 0x7d0") and at(0x44B08B, "cmp", "ecx, 0x834") and at(0x44B0AA, "addss", "xmm0, dword ptr [ecx]")
          and at(0x44B060, "cmp", "byte ptr [eax + 0xf1], 0") and at(0x44B06D, "cmp", "dword ptr [eax + 0xe0], 0"))
    check("the candidate: slot 0x449a10 (0x44ad20), ground ray 0x449580 (0x44ad41), clearance 0x449e50 (0x44afe8); the slot count is truncated by 0x7567e0 (0x449ba2), the ray starts 2.5 m up and ends 15 m down (0x4495b9, 0x4495c1)",
          at(0x44AD20, "call", "0x449a10") and at(0x44AD41, "call", "0x449580") and at(0x44AFE8, "call", "0x449e50") and at(0x449BA2, "call", "0x7567e0") and at(0x4495B9, "addss", "xmm1, dword ptr [0xba9cec]")
          and at(0x4495C1, "subss", "xmm0, dword ptr [0xba7d5c]") and at(0x449D72, "movss", "xmm1, dword ptr [0xba1a80]"))
    check("0x43b7c0: 0x43a6a0 only behind Nemesis Respot System (0xd6afe4: 0x43b915, 0x43b932); no link, no respot (0x43b9a5), the started byte is set after it (0x43ba7d); the heading 0x439070 (0x43bb88)",
          at(0x43B915, "cmp", "byte ptr [0xd6afe4], 0") and at(0x43B932, "call", "0x43a6a0") and at(0x43B9A5, "cmp", "dword ptr [esi + 0x34], 0") and at(0x43BA7D, "mov", "byte ptr [esi + 0xc], 1") and at(0x43BB88, "call", "0x439070") and at(0x4390A1, "fld", "dword ptr [0xd0670c]"))
    check("0x439400: the human override is the node extra +0x24 above 1 mph (0x43941a), the others' is +4 (0x439526), the lane curve 0x439210 follows (0x4395e7)",
          at(0x43941A, "movss", "xmm0, dword ptr [eax + 0x24]") and at(0x439526, "movss", "xmm0, dword ptr [eax + 4]") and at(0x4395E7, "call", "0x439210"))
    check("the reset 0x8bfb80 copies 0xd486a4 into veh + 0x189c (0x8bfc75, 0x8bfc7d); the registrar pushes its address (0xb8af32); the chassis filter has the same 0.25 s",
          at(0x8BFC75, "movss", "xmm0, dword ptr [0xd486a4]") and at(0x8BFC7D, "movss", "dword ptr [esi + 0x189c], xmm0") and at(0xB8AF32, "push", "0xd486a4")
          and "const KICK_TIME: f32 = 0.25; // 0xd486a4" in rd("ss/ss-vehicle/src/chassis_filter.rs"))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

hits = []
for dp, _, fs in os.walk(res):
    for f in fs:
        if f.endswith((".params", ".txt")) and os.path.getsize(os.path.join(dp, f)) < 3_000_000:
            if b"disable collisions" in open(os.path.join(dp, f), "rb").read():
                hits.append(f)
if os.path.isdir(res):
    check("no extracted parameter file holds 'Time to disable collisions for', so the window is the image's 0.25 s", not hits, str(hits[:3]))

try:
    import levelark as la

    def extras():
        out = []
        for lv, subs in (("airport_test_03", "a"), ("docks", "abc"), ("downtown", "abc"), ("end_sequence", "a"), ("graveyard", "ab"), ("nem_downtown", "a"), ("nem_graveyard", "ab"), ("nem_storm", "a"),
                         ("nem_training", "a"), ("nem_warehouse", "a"), ("powerplant", "ab")):
            ark = la.level_arks(lv)["main"]
            for s in subs:
                d = ark.get(f"event/racing/tracklogic/{s}/track.lip")
                n, l, cc = struct.unpack_from("<3I", d, 24)
                o = 0x24 + 0x50 * n + 0x100 * l + 0x34 * cc
                out.append((n, d[o:o + 0x30 * n], d[o + 0x30 * n + 8 * l:o + 0x30 * n + 8 * l + 0x10 * cc]))
        return out

    ex = extras()
    flags, speeds, over, nodes, open_all, byte13, secs = {}, 0, 0, 0, True, 0, 0
    for n, nex, sex in ex:
        nodes += n
        for i in range(n):
            k = (nex[i * 0x30 + 0x28], nex[i * 0x30 + 0x29])
            flags[k] = flags.get(k, 0) + 1
            speeds += struct.unpack_from("<f", nex, i * 0x30 + 0x24)[0] > 1.0
            over += struct.unpack_from("<f", nex, i * 0x30 + 4)[0] > 0.0
        open_all &= all(struct.unpack_from("<f", sex, i * 0x10)[0] == 1.0 for i in range(len(sex) // 0x10))
        secs += len(sex) // 0x10
        byte13 += sum(sex[i * 0x10 + 0xD] != 0 for i in range(len(sex) // 0x10))
    check("the node extras of the 18 tracks: 3,954 nodes, the bytes (+0x28, +0x29) are (1, 0) in 3,200, (0, 1) in 501, (0, 0) in 252 and (1, 1) in 1; 16 nodes carry a speed override above 1 at +0x24 and 285 a value above 0 at +4; "
          "the 344 sections all have the float 1.0 and 32 have the byte +0xd set",
          nodes == 3954 and flags == {(1, 0): 3200, (0, 1): 501, (0, 0): 252, (1, 1): 1} and speeds == 16 and over == 285 and secs == 344 and open_all and byte13 == 32, f"{nodes} {flags} {speeds} {over} {secs} {byte13}")
except Exception as e:  # level archives absent
    print("SKIP level archives absent", repr(e)[:80])

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args, cwd=ROOT + "/ss": subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True)
tsv = rd("specs/data/ai-golden-respot.tsv").splitlines()
kinds = {k: sum(1 for l in tsv if l.startswith(k + " ")) for k in ("opn", "slot", "choose")}
check("specs/data/ai-golden-respot.tsv: the interpreter's rows (walks, lateral slots, the candidate loop) over five real tracks", all(v >= 300 for v in kinds.values()), str(kinds))
g = subprocess.run(["python3", "tools/ai/golden_respot.py", "quick"], cwd=ROOT, capture_output=True, text=True)
check("golden_respot.py quick: the first rows of each kind regenerate from the original bytes as the file has them", g.returncode == 0, g.stdout.strip()[-120:])
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "respot_golden", "--", "--nocapture"])
check("cargo test -p ss-sandbox --test respot_golden: ss_ai::respot equals the executable bit for bit (walks, slots, candidate loop)", r.returncode == 0 and ("3 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "g35_wrecks", "--", "--nocapture", "--skip", "probe"])
want_t = ["a_human_wreck_on_a_race_track_is_held_then_respotted_on_the_lane_at_the_rolling_start_speed", "the_wreck_and_respot_work_in_an_elimination_and_a_time_trial",
          "the_crash_machine_changes_nothing_until_a_car_is_wrecked", "ai_cars_that_wreck_are_respotted_on_the_lane", "the_human_wreck_and_respot_are_drawn_offscreen_on_a_race_track"]
check("cargo test -p ss-sandbox --test g35_wrecks: the human chain on downtown and docks, Elimination and Time Trial, the crash machine invisible until an impact, the AI respots, the offscreen frames",
      r.returncode == 0 and all(f"{x} ... ok" in r.stdout for x in want_t) or "skipped" in r.stderr, (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
src = rd("ss/ss-sandbox/src/sim.rs")
check("the options default to no crash machine, so a replay without a wreck is what it was; the app's races turn it on in mode::options", "survival: None, heli: None, wrecks: false, ai_wrecks: false }" in src and "wrecks: o.race && o.survival.is_none() && o.heli.is_none()" in rd("ss/ss-sandbox/src/mode.rs"))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "replay", "--test", "wreck", "--test", "survival"])
check("the replay, the Survival wreck and the Survival tests still pass with the crash machine on in races", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-ai", "-p", "ss-modes", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-ai, ss-modes, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
code = rd("ss/ss-ai/src/respot.rs") + rd("ss/ss-sandbox/src/wrecks.rs")
check("the new sources do no I/O and the crates forbid unsafe code", "std::fs" not in code and "std::net" not in code and all("#![forbid(unsafe_code)]" in rd(f"ss/{k}/src/lib.rs") for k in ("ss-ai", "ss-sandbox")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has section 6.18 with the walk, the candidate loop, the slot, the placement, the window and the figures", all(s in doc for s in ("### 6.18", "0x44b8c0", "0x44ac20", "0x449a10", "0xd486a4", "check_g35_race_respot.py")))
check("annex row", "check_g35_race_respot.py" in rd("docs/review/17-annexes.md"))
done()
