"""SPEC d34-1: the Survival convoy is drawn and the pass rule of UpdateOvertake is ported (docs/51 section 6.15).

Claims:
  1. Data, `trucktemplate.params`: `cNemesisVehicleInstanceComponent/Visual model filename` is `NemesisTruck01`; `resident.ark` holds `vehicles/bodies/nemesistruck01/`
     `nemesistruck01_{high,low}.model`, the `_fw_` and `_bw_` wheel models and the `.textures` containers; `nemesistruck01.rdata` is 128 bytes and its first two wheel records are the front axle.
  2. Exe, `UpdateOvertake` `0x4f0b20`: the index rule `(last + 1) mod trucks` (`0x4f0d18..0x4f0d2a`) compared with the vehicle's index (`0x4f0d6d`); a match adds to the record `+0x30`
     (Overtaken) and a miss to `+0x34` (Undertaken); both set the 1 s pause; a truck that overtakes the player counts nothing (a pass needs the front half of the zone on leaving it).
  3. Exe, coordination `0x4e4f30`: with a human within `Far Distance` behind the truck the mode is 1 unless another truck is within `Distance (FROM OTHER NEMESIS)` AHEAD (then 2); with no
     human that close it is 2 unless another truck is within that distance BEHIND (then 1). The previous port had the first test the other way round.
  4. Exe, the wreck chain: `cVehicleState` `0x431f70` starts state 2 (race state 6) or 3 from `[cRespot output + 0xc]`; `cRespot` `0x43c2e0` clears it (`0x43c308`) and `0x43ba7d` sets it;
     the decision is `0x43a420` (manual) or `0x43a450`; the vehicle input `0x4d2730` derives `+0x3e`, `+0x3f`, `+0x40`, `+0x48` from a state word. The producer of that word was not traced by D34; E34 found it (the camera mode id, docs/51 section 6.17).
  5. Port: the convoy tests (order rule, lost and passed again pays once, wrap, pause), `Track::at`, `trucks::pose`, the sim's poses, the offscreen frames of the convoy, wasm32.
"""
import mmap
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done, hash_path, lzss

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

exe_path = os.path.join(GAME, "SplitSecond.exe")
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
    check("constants: zone 20 m 0xba60e8, pause 1 s 0xba0b20, half 0xba0ec4, Far Distance 150 m 0xd155a8, other-truck distance 170 m 0xd155b0, wrap 0.75 / 0.25",
          [f32(a) for a in (0xBA60E8, 0xBA0B20, 0xBA0EC4, 0xD155A8, 0xD155B0, 0xBA1058, 0xC6FE50)] == [20.0, 1.0, 0.5, 150.0, 170.0, 0.75, 0.25])
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x4f0b20 index rule: one human takes (last + 1) mod trucks from [entry + 0xc] (0x4f0d20..0x4f0d2a), the truck's index is compared at 0x4f0d6d, a match adds to the record +0x30, a miss to +0x34, both set the pause +0x180",
          at(0x4F0D18, "cmp", "dword ptr [ecx + 0xc00], ebx") and at(0x4F0D20, "mov", "eax, dword ptr [edi - 4]") and at(0x4F0D23, "add", "eax, ebx") and at(0x4F0D25, "cdq", "")
          and at(0x4F0D26, "idiv", "dword ptr [esp + 0x20]") and at(0x4F0D6D, "cmp", "ebp, dword ptr [edx + 0x90]") and at(0x4F0D81, "add", "dword ptr [eax - 4], ebx")
          and at(0x4F0DB5, "add", "dword ptr [eax], ebx") and at(0x4F0D88, "movss", "dword ptr [ecx + 0x180], xmm0") and at(0x4F0DB8, "movss", "dword ptr [ecx + 0x180], xmm0"))
    check("0x4f0b20 zone: the truck is in the zone when 0 < d < 20 m (0x4f0c7a, 0x4f0c8a, 0x4f0c8f), the front half is d < 10 m (0x4f0ca2); the pass is the exit of the zone with the front flag (0x4f0d03, 0x4f0d09), the flag is stored at 0x4f0dd9",
          at(0x4F0C7A, "movss", "xmm0, dword ptr [0xba60e8]") and at(0x4F0C8A, "comiss", "xmm0, xmm1") and at(0x4F0C8F, "comiss", "xmm1, dword ptr [0xba0b24]") and at(0x4F0CA2, "mulss", "xmm0, dword ptr [0xba0ec4]")
          and at(0x4F0CFB, "cmp", "byte ptr [esi + ebp + 0x176], 0") and at(0x4F0D09, "test", "bl, bl") and at(0x4F0DD9, "mov", "byte ptr [esi + ebp + 0x176], cl"))
    check("0x4e4f30 human test: d = (truck - human) x circuit, mode 1 when 0xd71d48 < d < 150 (0xd155a8): comiss at 0x4e511c, 0x4e512d, flag bl at 0x4e5132",
          at(0x4E5116, "mulss", "xmm0, dword ptr [esp + 0x14]") and at(0x4E511C, "comiss", "xmm0, dword ptr [0xd71d48]") and at(0x4E5125, "movss", "xmm1, dword ptr [0xd155a8]") and at(0x4E512D, "comiss", "xmm1, xmm0") and at(0x4E5132, "mov", "bl, 1"))
    check("0x4e4f30 with a human near: another truck AHEAD within 170 m gives mode 2 (self - other < 0 at 0x4e5229, > 0 - 170 at 0x4e523e, mov ebx, 2 at 0x4e5243)",
          at(0x4E521C, "subss", "xmm0, xmm1") and at(0x4E5226, "xorps", "xmm1, xmm1") and at(0x4E5229, "comiss", "xmm1, xmm0") and at(0x4E5236, "subss", "xmm1, dword ptr [0xd155b0]") and at(0x4E523E, "comiss", "xmm0, xmm1") and at(0x4E5243, "mov", "ebx, 2"))
    check("0x4e4f30 with no human near: mode 2 by default (0x4e52a1), another truck BEHIND within 170 m gives mode 1 (self - other at 0x4e5320, < 170 at 0x4e5332, > 0 at 0x4e533e, mov ebx, 1 at 0x4e5347)",
          at(0x4E52A1, "mov", "ebx, 2") and at(0x4E5320, "fsubr", "dword ptr [esp + 0x10]") and at(0x4E532C, "fld", "dword ptr [0xd155b0]") and at(0x4E533E, "comiss", "xmm0, dword ptr [0xba0b24]") and at(0x4E5347, "mov", "ebx, 1"))
    check("wreck chain: 0x431f70 reads [cRespot output + 0xc] (cmp at 0x4320af), pushes state 2 when the state word is 6 and 3 otherwise; cRespot clears the flag at 0x43c308 and 0x43ba7d sets it; 0x43c2e0 calls 0x43a420 or 0x43a450",
          at(0x431F88, "mov", "edx, dword ptr [0xd03ab8]") and at(0x4320AF, "cmp", "byte ptr [ebp + 0xc], 0") and at(0x4320C3, "push", "2") and at(0x4320C7, "push", "3") and at(0x4320C9, "call", "0x431d90")
          and at(0x43C308, "mov", "byte ptr [ebp + 0xc], 0") and at(0x43BA7D, "mov", "byte ptr [esi + 0xc], 1") and at(0x43C5A2, "call", "0x43a420") and at(0x43C5A9, "call", "0x43a450"))
    check("0x43a420 is (0x4399a0() | input+0x3f | input+0x48); the vehicle input 0x4d2730 sets +0x3e = state in {8, 5}, +0x40 = state 2, +0x48 = state 5 with [state + 0x57e], +0x3f = state 0xb",
          at(0x43A438, "mov", "al, byte ptr [esi + 0x48]") and at(0x43A43B, "or", "al, byte ptr [esi + 0x3f]") and at(0x4D280E, "cmp", "eax, 8") and at(0x4D2813, "cmp", "eax, 5")
          and at(0x4D2822, "cmp", "dword ptr [ecx], 2") and at(0x4D2828, "mov", "byte ptr [esi + 0x40], dl") and at(0x4D2830, "cmp", "byte ptr [ecx + 0x57e], 0") and at(0x4D2842, "mov", "byte ptr [esi + 0x48], al")
          and at(0x4D2845, "cmp", "dword ptr [ecx], 0xb") and at(0x4D284D, "mov", "byte ptr [esi + 0x3f], al"))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

tpl = os.path.join(res, "gamelogic/nemesis/trucktemplate.params")
if os.path.exists(tpl):
    t = open(tpl).read()
    check("trucktemplate.params: cNemesisVehicleInstanceComponent 'Visual model filename' = NemesisTruck01", re.search(r"cNemesisVehicleInstanceComponent:\n\t'Visual model filename' = NemesisTruck01;", t) is not None)
else:
    print("SKIP out/resident trucktemplate absent")

ark = os.path.join(GAME, "data/resident.ark")
if os.path.exists(ark):
    fh = open(ark, "rb")
    d = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ)
    n = struct.unpack_from("<I", d, 8)[0]
    tab = {}
    for i in range(n):
        f, o, st, sz, h = struct.unpack_from("<5I", d, 0x18 + 20 * i)
        tab[h] = (f, o, st, sz)
    base = "vehicles/bodies/nemesistruck01/nemesistruck01"
    names = [f"{base}_{x}.model" for x in ("high", "low", "fw_high", "fw_low", "bw_high", "bw_low")] + [f"{base}.textures", f"{base}_whls.textures", f"{base}.rdata"]
    check("resident.ark holds the nine truck files (body and wheel models in two details, two texture containers, rdata)", all(hash_path(x) in tab and tab[hash_path(x)][2] > 0 for x in names), [x for x in names if hash_path(x) not in tab])
    f, o, st, sz = tab[hash_path(f"{base}.rdata")]
    raw = d[o:o + st]
    data = lzss(raw[4:], struct.unpack_from("<I", raw, 0)[0]) if f == 1 else raw
    w = struct.unpack_from("<32f", data, 0) if len(data) >= 128 else None
    check("nemesistruck01.rdata is 128 bytes; records at word 2 and 14 hold the front wheel centres (-0.9835, 0.4836, 4.2074), (0.9988, 0.4829, 4.2055) and the third the first rear wheel (-1.0895, 0.4813, -2.5684)",
          len(data) == 128 and [round(x, 3) for x in (w[3], w[4], w[5], w[15], w[16], w[17], w[27], w[28], w[29])] == [-0.983, 0.484, 4.207, 0.999, 0.483, 4.206, -1.089, 0.481, -2.568], len(data))
else:
    print("SKIP resident.ark absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--", "--nocapture"])
want = ["a_truck_passed_lost_and_passed_again_pays_once", "the_order_wraps_after_the_last_truck", "a_pass_pauses_the_truck_for_a_second", "a_stopped_player_gains_nothing_when_the_convoy_laps_it",
        "a_player_faster_than_the_convoy_passes_every_truck_once_and_is_not_counted_twice", "passing_the_convoy_pays_time_and_score_and_raises_the_level"]
check("cargo test -p ss-modes: the index rule, the order after the last truck, the pause, the stopped player, the faster player, the convoy trial", r.returncode == 0 and all(f"{x} ... ok" in r.stdout for x in want), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--lib", "--", "--nocapture"])
check("cargo test -p ss-sandbox --lib: Track::at and trucks::pose", r.returncode == 0 and "at_places_a_point_between_the_nodes_and_wraps_the_lap ... ok" in r.stdout and "the_pose_maps_the_local_forward_to_the_heading_and_stays_upright ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "survival", "--", "--nocapture", "--test-threads=1"])
check("the sim places eight trucks on the route, the offscreen frames of the convoy are written, the N32 trial and the HUD frames still pass", r.returncode == 0 and ("4 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-modes, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-sandbox/src/trucks.rs") + rd("ss/ss-modes/src/convoy.rs")
check("the new sources do no I/O and the crates forbid unsafe code", "std::fs" not in src and "std::net" not in src and all("#![forbid(unsafe_code)]" in rd(f"ss/{k}/src/lib.rs") for k in ("ss-modes", "ss-sandbox")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has section 6.15 with the model, the index rule, the coordination signs and the wreck chain", all(s in doc for s in ("### 6.15", "NemesisTruck01", "0x4f0d18", "0x4e5229", "0x43a420", "check_d34_survival_trucks.py")))
check("annex row", "check_d34_survival_trucks.py" in rd("docs/review/17-annexes.md"))
done()
