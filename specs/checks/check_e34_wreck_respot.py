"""SPEC e34-1: what wrecks a car and puts it back is decoded and ported (docs/51 section 6.17).

Claims:
  1. Exe, the state word of the 0x590-byte per-player block is the id of the current camera mode: `0xa9a274` stores `[mode + 8]`; the mode constructors push the ids
     (Player 0, Crash 1, NewCrash 2, SplitScreenCrash 3, TakeDown 5, GameEventSequence 6, PostRace 7, RubberNeck 8, Paused 9, OnlineIntro 0xa, WaitForRespot 0xb); the block of `0x4d2730`
     is `[world + 0x30]` (the tenth stack argument of `0x4cffb0`'s call), and the respot flags `+0x3e/+0x40/+0x3f/+0x48` read modes 8 or 5, 2, 0xb, and 5 with `+0x57e`.
  2. Exe, the wreck is the vehicle's crash machine out of state `0x1d`: `0x4d2a14` (rider input `+0x7d`), `0x4c0750` (camera input `+0x12`).
  3. Exe, the rider machine `0x431f70`, the `cRespot` update `0x43c2e0`, the triggers `0x43a420` / `0x4399a0` / `0x43a450`, the forced reasons `0x439d80` and the wreck time `0x791250`.
  4. Exe, the Nemesis respot `0x43a6a0` puts the car 80 m behind the truck `(passes + 1) mod trucks`; the writer of that count is `cNemesis` `0x42d280` (`+0x420`, running maximum `+0x434`, copied to `[block + 0xc]`).
  5. Exe, the speed `0x439400` and the vehicle reset `0x8bfb80` (collision-disable window `0xd486a4` into `veh + 0x189c`), the applier `0x4cd320`.
  6. Data, `WreckSequence` of the mode files and the respot group of `RaceSetupStatic`.
  7. Port: the golden rows (`tools/modes/golden_e34.py`), the ss-modes and ss-sandbox tests, the offscreen frames of a wreck, wasm32.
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

exe_path = os.path.join(GAME, "SplitSecond.exe")
exe = None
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
    cstr = lambda v: exe[off(v):exe.index(b"\0", off(v))].decode("latin1")
    check("constants: wreck camera cap 3 s 0xba3850, tail 0.75 s 0xd5bc3c, state 2 hold 0.5 s 0xba7338, mph 0.44694445 0xba7b7c, 80 m 0xba7e94, fall height -200 0xba7e88, respot spacing 0.25 s 0xc6fe50",
          [f32(a) for a in (0xBA3850, 0xD5BC3C, 0xBA7338, 0xBA7B7C, 0xBA7E94, 0xBA7E88, 0xC6FE50)] == [3.0, 0.75, 0.5, struct.unpack("<f", struct.pack("<f", 0.44694445))[0], 80.0, -200.0, 0.25])
    check("the wreck sequence tweaks are registered under RaceSetup/WreckSequence (human, AI, eight position scales, rolling start speed)",
          [cstr(a) for a in (0xC0F2D8, 0xC0F308, 0xC0F340, 0xC0F4C8, 0xC0F500)]
          == ["RaceSetup/WreckSequence/Wreck time in seconds", "RaceSetup/WreckSequence/Wreck time for AI in seconds", "RaceSetup/WreckSequence/Wreck time scale for Position 1",
              "RaceSetup/WreckSequence/Wreck time scale for Position 8", "RaceSetup/WreckSequence/Post-crash rolling start speed"])

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("the writer of the state word: 0xa9a26e..0xa9a274 store [current mode + 8] at [block]; the next mode comes from vtable slot 4 (0xa99dfa) and is switched to at 0xa99e3a..0xa99e4c",
          at(0xA9A26E, "mov", "ecx, dword ptr [esi + 0x54]") and at(0xA9A271, "mov", "edx, dword ptr [ecx + 8]") and at(0xA9A274, "mov", "dword ptr [edi], edx")
          and at(0xA99E3A, "mov", "ecx, dword ptr [esi + ebp*4 + 0x24]") and at(0xA99E4C, "mov", "dword ptr [esi + 0x54], ebp"))
    ids = {0xAB3B35: "0", 0xAB37C5: "1", 0xAB30A5: "2", 0xAB0795: "3", 0xAB26C5: "5", 0xAB1F8C: "6", 0xAB1C05: "7", 0xAB1585: "8", 0xAA8E06: "9", 0xAB0E2C: "0xa", 0xAB0B65: "0xb"}
    check("camera mode ids by constructor: Player 0, Crash 1, NewCrash 2, SplitScreenCrash 3, TakeDown 5, GameEventSequence 6, PostRace 7, RubberNeck 8, Paused 9, OnlineIntro 0xa, WaitForRespot 0xb",
          all(at(a, "push", v) for a, v in ids.items()))
    check("the respot flags of 0x4d2730: +0x3e for modes 8 and 5, +0x40 for 2, +0x48 for 5 with [block + 0x57e], +0x3f for 0xb",
          at(0x4D280E, "cmp", "eax, 8") and at(0x4D2813, "cmp", "eax, 5") and at(0x4D2822, "cmp", "dword ptr [ecx], 2") and at(0x4D2830, "cmp", "byte ptr [ecx + 0x57e], 0")
          and at(0x4D2845, "cmp", "dword ptr [ecx], 0xb") and at(0x4D284D, "mov", "byte ptr [esi + 0x3f], al") and at(0x4D2802, "mov", "ecx, dword ptr [esp + 0x34]"))

    def stack_args(start, end, target):
        """The symbolic value of every stack argument of the call to `target` in [start, end): pushes, stores to [esp + n], `add esp`, and the callee-clean `ret 4` of 0x5199b0."""
        import capstone
        md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
        esp, slot, reg = 0, {}, {}
        code = exe[off(start):off(start) + (end - start)]
        for i in md.disasm(code, start):
            m, o = i.mnemonic, i.op_str
            if m == "push":
                esp -= 4
                slot[esp] = reg.get(o, o)
            elif m == "add" and o.startswith("esp, "):
                esp += int(o.split(", ")[1], 16)
            elif m == "sub" and o.startswith("esp, "):
                esp -= int(o.split(", ")[1], 16)
            elif m == "call":
                if int(o, 16) == target:
                    return [slot.get(esp + 4 * k) for k in range(14)]
                esp += 4 if int(o, 16) == 0x5199B0 else 0
                reg = {}
            elif m == "fstp" and o.startswith("dword ptr [esp"):
                mo = re.match(r"dword ptr \[esp(?: \+ (0x[0-9a-f]+|\d+))?\]", o)
                slot[esp + (int(mo.group(1), 0) if mo.group(1) else 0)] = "float"
            elif m == "mov" and ", " in o:
                dst, src = o.split(", ", 1)
                mo = re.match(r"dword ptr \[esp(?: \+ (0x[0-9a-f]+|\d+))?\]$", dst)
                ms = re.match(r"dword ptr \[esp(?: \+ (0x[0-9a-f]+|\d+))?\]$", src)
                if mo:
                    slot[esp + (int(mo.group(1), 0) if mo.group(1) else 0)] = reg.get(src, src)
                elif re.match(r"e[a-z]{2}$", dst):
                    reg[dst] = slot.get(esp + (int(ms.group(1), 0) if ms.group(1) else 0), "?") if ms else (f"[{src}]" if src.startswith("dword ptr [e") else src)
        return None

    if exe:
        a = stack_args(0x4CFFE3, 0x4D00B0, 0x4D2730)
        check("the block of 0x4d2730 (stack argument 9, read at 0x4d2802) is [world + 0x30], the masks (argument 8) are [world + 0x194]; the call is cdecl (add esp, 0x38 at 0x4d00bf)",
              a is not None and a[9] == "[dword ptr [esi + 0x30]]" and a[8] == "[dword ptr [esi + 0x194]]" and at(0x4D00BF, "add", "esp, 0x38"), a and a[8:10])
    check("the wreck: the rider input +0x7d is [veh + 0x67c] != 0x1d (0x4d2a14, 0x4d2a1e) and the camera input +0x12 is the same test (0x4c0750, 0x4c077d)",
          at(0x4D2A14, "cmp", "dword ptr [esi + 0x67c], 0x1d") and at(0x4D2A1E, "mov", "byte ptr [edi + 0x7d], al") and at(0x4C0750, "cmp", "dword ptr [eax + 0x67c], 0x1d") and at(0x4C077D, "mov", "byte ptr [ebx + 0x12], al"))
    check("0x431f70: the race word 6 or 7, the phase table (0x432053 for 0, 1, 3, 4), the state table of 0x43209c, the respot byte of cRespot at 0x4320af, the 0.5 s of state 2 (0x43219a)",
          at(0x4320AF, "cmp", "byte ptr [ebp + 0xc], 0") and at(0x4320C3, "push", "2") and at(0x4320C7, "push", "3") and at(0x43209C, "mov", "eax, dword ptr [esi + 0x34]") and at(0x43219A, "comiss", "xmm0, dword ptr [0xba7338]")
          and at(0x432053, "mov", "edx, dword ptr [esp + 0x10]") and at(0x4321CC, "push", "0"))
    check("0x43c2e0 cRespot: Enabled 0xd066dc first, the byte +0xc cleared at 0x43c308, 0x439d80 for the forced reasons, the crash state test of the rider (0x43c3f3), the link search 0x44b8c0, the trigger 0x43a420 or 0x43a450, the start 0x43b7c0",
          at(0x43C2E0, "mov", "al, byte ptr [0xd066dc]") and at(0x43C308, "mov", "byte ptr [ebp + 0xc], 0") and at(0x43C3EA, "call", "0x439d80") and at(0x43C3F3, "cmp", "dword ptr [edx + 4], 1")
          and at(0x43C57C, "call", "0x44b8c0") and at(0x43C5A2, "call", "0x43a420") and at(0x43C5A9, "call", "0x43a450") and at(0x43C5BC, "call", "0x43b7c0") and at(0x43BA7D, "mov", "byte ptr [esi + 0xc], 1"))
    check("0x4399a0 asks 0x791250 for the wreck time of the position and answers when the time in the state is above it and the vehicle input +0x40 (the crash camera) is clear; 0x43a420 adds +0x3f and +0x48",
          at(0x4399F1, "call", "0x791250") and at(0x4399FF, "cmp", "byte ptr [edi + 0x40], 0") and at(0x43A438, "mov", "al, byte ptr [esi + 0x48]") and at(0x43A43B, "or", "al, byte ptr [esi + 0x3f]")
          and at(0x791261, "movss", "xmm0, dword ptr [0xd36a98]") and at(0x791257, "movss", "xmm0, dword ptr [0xd36aa0]") and at(0x791283, "movss", "xmm1, dword ptr [0xd36aa8]"))
    check("0x439d80 stores the wrong-way flag at the respot output +0xe (0x439e88), the byte cLives reads as the respot being busy; 0xd06700 is Wrong Way Time Before Respot",
          at(0x439E88, "mov", "byte ptr [edx + 0xe], al") and at(0x439E69, "comiss", "xmm0, dword ptr [0xd06700]"))
    check("0x43a450: the other racers' spacing (0x43a4e1), the pop-out (0x43a51f, accumulator +0x70 at 0x43a58c), the pop-in (0x43a5a2, +0x74 at 0x43a5da), the near-player delay (+0x80, 0x43a5f0, 0x43a672)",
          at(0x43A4E1, "comiss", "xmm0, dword ptr [edx + 8]") and at(0x43A51F, "cmp", "byte ptr [0xd066de], 0") and at(0x43A58C, "addss", "xmm0, dword ptr [edi + 0x70]") and at(0x43A5A2, "cmp", "byte ptr [0xd066df], 0")
          and at(0x43A5DA, "addss", "xmm0, dword ptr [edi + 0x74]") and at(0x43A5F0, "cmp", "dword ptr [esi + 0x34], 0") and at(0x43A672, "movss", "xmm0, dword ptr [esp + 0x24]"))
    check("0xab2ec0 NewCrash.NextMode: 0xb when the shots are over after the first frame (+0x18, +0x2c at 0xab2edf..0xab2ee7) or above 3 s on the first frame (0xab2ef3); the first-frame flag is set on entry (0xab3110) and cleared after the first update (0xab340e)",
          at(0xAB2EDF, "cmp", "byte ptr [ecx + 0x18], bl") and at(0xAB2EE4, "cmp", "byte ptr [ecx + 0x2c], bl") and at(0xAB2EF3, "comiss", "xmm0, dword ptr [0xba3850]") and at(0xAB2EFC, "mov", "eax, 0xb")
          and at(0xAB3110, "mov", "byte ptr [esi + 0x2c], 1") and at(0xAB340E, "mov", "byte ptr [esi + 0x2c], 0"))
    check("0x43a6a0 (single player): the truck is (cNemesis +0x434 + 1) mod trucks (0x43a6ed..0x43a6f7), the index goes to the respot output +0x38 (0x43a7f1); the car is put 80 m back along the link (0xba7e94)",
          at(0x43A6ED, "mov", "eax, dword ptr [esi + 0x434]") and at(0x43A6F3, "add", "eax, 1") and at(0x43A6F7, "idiv", "ebp") and at(0x43A7F1, "mov", "dword ptr [edx + 0x38], esi") and at(0x43A6A3, "movss", "xmm0, dword ptr [0xba7e94]"))
    check("cNemesis 0x42d280: +0x420 takes the net passes (0x42d5a7..0x42d5c7), +0x434 is its running maximum (0x42d5d6, 0x42d5de) and +0x420 is written to [block + 0xc] (0x42d609), the field 0x4f0b20 reads as the last truck counted",
          at(0x42D5A7, "sub", "ecx, dword ptr [eax + 0x34]") and at(0x42D5D6, "cmp", "eax, dword ptr [edi + 0x434]") and at(0x42D5DE, "mov", "dword ptr [edi + 0x434], eax") and at(0x42D609, "mov", "dword ptr [edx + 0xc], eax"))
    check("0x439400, human branch: a link override above 1 mph (0x439426) or the rolling start speed from 0x791370 (0xd36ae8, 0x439473) times 0.44694445; the lead penalty is (+0x44 + 0.5) x 0xd06758 x mph (0x439573..0x439588)",
          at(0x43941A, "movss", "xmm0, dword ptr [eax + 0x24]") and at(0x43941F, "comiss", "xmm0, dword ptr [0xba0b20]") and at(0x791370, "fld", "dword ptr [0xd36ae8]") and at(0x439473, "fmul", "dword ptr [0xba7b7c]") and at(0x439580, "mulss", "xmm0, dword ptr [0xd06758]"))
    check("the vehicle reset 0x8bfb80 (called by the applier 0x4cd320 at 0x4cd50a when the rider state is 3, 0x4cd3d3) sets the collision-disable window veh+0x189c to Vehicle/Respot/Time to disable collisions for (0xd486a4); the respot speed is passed from +0x30 (0x4cd450); the output +0xf sets veh+0x1864 (0x4cd3ad..0x4cd3c7)",
          at(0x8BFC75, "movss", "xmm0, dword ptr [0xd486a4]") and at(0x8BFC7D, "movss", "dword ptr [esi + 0x189c], xmm0") and at(0x4CD50A, "call", "0x8bfb80") and at(0x4CD3D3, "cmp", "eax, 3")
          and at(0x4CD450, "fld", "dword ptr [ebp + 0x30]") and at(0x4CD3AD, "cmp", "byte ptr [ebp + 0xf], 0") and at(0x4CD3C7, "mov", "byte ptr [eax + 0x1864], 1"))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

def setup_text(mode):
    p = os.path.join(res, "_unnamed/%08x.txt" % hash_path(f"gamelogic/gamemodes/{mode}.params"))
    return open(p, encoding="latin1").read() if os.path.exists(p) else None

def group(text, name):
    out, on = {}, False
    for l in text.splitlines():
        if l.startswith("/"):
            on = l.rstrip(":") == name
        elif on and " = " in l:
            k, v = l.strip().split(" = ", 1)
            v = v.split(" (")[0].rstrip(";")
            try:
                out[k.strip("'")] = float(v)
            except ValueError:
                out[k.strip("'")] = v
    return out

want = {"quickrace": (3.0, 2.0), "elimination": (3.0, 2.0), "timetrial": (3.0, 2.0), "nemesis": (1.5, 2.0), "helicoptersurvival": (1.5, 2.0), "helicopterrevenge": (1.5, 2.0)}
texts = {m: setup_text(m) for m in want}
if all(texts.values()):
    ok = True
    for m, (h, a) in want.items():
        g = group(texts[m], "/RaceSetup/WreckSequence")
        ok &= g["Wreck time in seconds"] == h and g["Wreck time for AI in seconds"] == a and g["Post-crash rolling start speed"] == 70.0 and all(g[f"Wreck time scale for Position {k}"] == 1.0 for k in range(1, 9))
    check("WreckSequence of the six mode files: wreck time 3 s (races, Elimination, Time Trial) or 1.5 s (Nemesis, helicopters), 2 s for AI, every position scale 1, rolling start 70 mph", ok)
    nem = texts["nemesis"]
    check("Nemesis Respot System is enabled in nemesis.params and in no other mode file; no mode file sets a wreck penalty or a power gain above 0",
          "'Enabled (THIS BYPASSES THE NORMAL SYSTEM - ONLY USE THIS IN NEMESIS)' = true" in nem and all("'Enabled (THIS BYPASSES THE NORMAL SYSTEM - ONLY USE THIS IN NEMESIS)' = false" in texts[m] for m in want if m != "nemesis")
          and all("'Wreck penalty' = 0.0" in t and "'Power gained on auto-respot' = 0.0" in t for t in texts.values()))
else:
    print("SKIP out/resident mode files absent")
stat = os.path.join(res, "_unnamed/5b757e09.txt")
if os.path.exists(stat):
    t = open(stat, encoding="latin1").read()
    d = group(t, "/RaceSetupStatic/Logic/Respot/Delay")
    w = group(t, "/RaceSetupStatic/Logic/Respot/Wrong way respot")
    n = group(t, "/RaceSetupStatic/Logic/Respot/NearPlayerDelay")
    check("RaceSetupStatic respot tweaks: wrong way 6 s before the respot and 2 s before the warning, pop-out and pop-in enabled, 2 s of visibility wait, 5 s of non-human delay, near-player delay 3 s, manual respot off",
          w["Wrong Way Time Before Respot"] == 6.0 and w["Wrong Way Time Before Warning"] == 2.0 and "'AI Pop In Prevention System Enabled' = true" in t and "'AI Pop Out Prevention System Enabled' = true" in t
          and d["Additional Seconds Allowed to Wait for Visibility Delays"] == 2.0 and d["Maximum Respot Delay Time for Non Human Players (Used for VehicleVisibility delays)"] == 5.0 and n["Maximum Delay Duration"] == 3.0
          and "'Manual Respot' = false" in t)
else:
    print("SKIP out/resident RaceSetupStatic absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args, cwd=ROOT + "/ss": subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True)
g = subprocess.run(["python3", "tools/modes/golden_e34.py", "check"], cwd=ROOT, capture_output=True, text=True)
check("golden_e34.py check: the seven files of rows equal what the original bytes give now (wrecktime 700, humandue 1500, rider 2500, forced 2500, newcrash 1500, humanspeed 1200, aigate 2500)",
      g.returncode == 0 and g.stdout.count(" ok") == 7, g.stdout.replace("\n", " ")[-200:])
r = run(["cargo", "test", "--release", "-p", "ss-modes", "--test", "wreck", "--", "--nocapture"])
want_t = ["wreck_time_matches_the_original", "human_trigger_matches_the_original", "rider_machine_matches_the_original", "forced_respot_matches_the_original", "new_crash_next_matches_the_original",
          "human_respot_speed_matches_the_original", "ai_gate_matches_the_original", "a_wreck_is_respotted_when_the_crash_camera_hands_over_not_when_the_wreck_time_runs_out", "without_a_crash_camera_the_wreck_time_decides"]
check("cargo test -p ss-modes --test wreck: the seven replays and the two timeline tests", r.returncode == 0 and all(f"{x} ... ok" in r.stdout for x in want_t), (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "wreck", "--", "--nocapture", "--test-threads=1"])
check("cargo test -p ss-sandbox --test wreck: the chain on nem_storm (crash state, 3 s of crash camera, 0.5 s of state 2, one update of state 3, 70 mph, 80 m behind the next truck), the offscreen frames, the autopilot never wrecks",
      r.returncode == 0 and ("3 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "modes_flow", "a_survival_event", "--", "--nocapture"])
check("the Survival event from the menu still runs to the results screen with the crash machine on", r.returncode == 0 and ("1 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG " in l], sep="\n")
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-modes", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-modes, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-modes/src/wreck.rs") + rd("ss/ss-sandbox/src/survival.rs")
check("the new sources do no I/O and the crates forbid unsafe code", "std::fs" not in src and "std::net" not in src and all("#![forbid(unsafe_code)]" in rd(f"ss/{k}/src/lib.rs") for k in ("ss-modes", "ss-sandbox")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has section 6.17 with the camera ids, the rider machine, the triggers, the crash camera and the Nemesis placement", all(s in doc for s in ("### 6.17", "0xa9a274", "0x431f70", "0x4399a0", "0x43a450", "0x43a6a0", "check_e34_wreck_respot.py")))
check("annex row", "check_e34_wreck_respot.py" in rd("docs/review/17-annexes.md"))
done()
