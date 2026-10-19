"""SPEC audio-6: the engine sound of the AI cars and their 3D law (docs/42 section 9, task G23).

  - the executable's own facts, read from the file on disk: the table of 22 recordings, the preload `0x7f30c0` (generator, probing, comparison with the human
    cars), the controller `0x840160` (an AI car skips the contact, landing, scrape and tyre sounds and runs only the roll / crash controller), the AI branch of the
    engine object (`0x85c170` creation, `0x85bda0` update: only the volume, the position and the velocity are set), the message fields behind the volume
    (speed in mph, wrecked flag), the voice property table and response curves of `cVoice3D` (`0x8b9a80`, `0xae2630`), the focus tweaks
  - the vectors of the picks (`tools/audio/golden_ai_pick.py`, 342 rows: the executable's `0x7f30c0` run in the interpreter), of the volume update
    (`golden_ai_volume.py`, 40 rows of 180 frames: `0x840160` itself) and of the 3D voice (`golden_voice3d.py`, 520 rows: `0xae2630` and the whole routine `0x8ba3b0`)
    are regenerated from the executable's bytes and equal the committed files; `cargo test` replays them in Rust
  - the FMOD data: 21 of the 22 recordings are projects of `resident.ark` (one is not), their events, properties, loop and parameters
  - offline renders (`ss-sandbox/tests/audio_ai.rs`, out/audio-ai): the distance law on the rendered loop, the speed law, a wrecked car, the focus factor,
    seven cars at once, a pass-by, the option for the roll and crash events
"""
import os
import re
import sqlite3
import struct
import subprocess
import sys
import wave

import numpy as np

from common import GAME, ROOT, check, done

EXE_PATH = GAME + "/SplitSecond.exe"
SS = ROOT + "/ss"
if not os.path.exists(EXE_PATH):
    print("SKIP game data absent")
    sys.exit(0)
exe = open(EXE_PATH, "rb").read()
sys.path.insert(0, ROOT + "/tools/vehicle")
import capstone  # noqa: E402

MD = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
MD.detail = False


def at(va, fmt):
    return struct.unpack_from(fmt, exe, va - 0x400000)[0]


def cstr(va):
    o = va - 0x400000
    return exe[o:exe.index(b"\0", o)].decode("latin1")


def dis(lo, hi):
    return [(i.address, i.mnemonic, i.op_str) for i in MD.disasm(exe[lo - 0x400000:hi - 0x400000], lo)]


def calls(lo, hi):
    return [int(o, 16) for _, m, o in dis(lo, hi) if m == "call" and o.startswith("0x")]


db = sqlite3.connect(ROOT + "/analysis/analysis.sqlite")

# --- 1. the executable ---------------------------------------------------------------------------------------------------------
rust_names = re.findall(r'"([A-Z][a-z]+_\d\d)"', open(SS + "/ss-audio/src/ai_engine.rs").read().split("pub const SEED")[0])
exe_names = [cstr(at(0xD3E428 + 4 * k, "<I")) for k in range(22)]
check("the table at 0xd3e428 holds the 22 recording names, in the order of ss_audio::ai_engine::AI_NAMES", exe_names == rust_names and len(set(exe_names)) == 22, exe_names)
check("the strings the preload builds: 'Vehicles/CPU/%s' (0xc1dadc), '%s/Tonic/%s' (0xc1dac8), group 'CPUCar' (0xc1dad4)",
      (cstr(0xC1DADC), cstr(0xC1DAC8), cstr(0xC1DAD4)) == ("Vehicles/CPU/%s", "%s/Tonic/%s", "CPUCar"))
seed_refs = [0x401000 + m_.start() for m_ in re.finditer(re.escape(struct.pack("<I", 0xD3DB98)), exe[0x1000:0x79B000])]
check("the generator: state 123456789 (0xd3db98), multiplier 31415821 (0xd3db9c), modulus 2^30 (0xbd335c), shift 15 (0xbd3354); a dword scan of the code finds the state only in the two reads of 0x7f30c0, so the picks are deterministic and the grain generator (0xd47ae4) is another variable",
      (at(0xD3DB98, "<I"), at(0xD3DB9C, "<I"), at(0xBD335C, "<I"), at(0xBD3354, "<I")) == (123456789, 31415821, 1 << 30, 15)
      and len(seed_refs) == 2 and all(0x7F30C0 <= a < 0x7F33F3 for a in seed_refs) and sum(1 for _ in re.finditer(re.escape(struct.pack("<I", 0xD47AE4)), exe[0x1000:0x79B000])) >= 3, [hex(a) for a in seed_refs])
pre = dis(0x7F30C0, 0x7F33F3)
cl = [int(o, 16) for _, m, o in pre if m == "call" and o.startswith("0x")]
check("0x7f30c0 draws with 0x576500, scales by 22 (imul 0x16), probes by one past 22, compares the name with both human cars (0x530880 twice), then formats the project and event names and hands them to 0x7f2fa0 and 0x8359a0",
      cl.count(0x576500) == 1 and cl.count(0x530880) == 2 and 0x7F2FA0 in cl and 0x8359A0 in cl and cl.count(0x532610) >= 2
      and any(m == "imul" and o.endswith("0x16") for _, m, o in pre) and any(m == "cmp" and o.endswith("0x16") for _, m, o in pre) and any(m == "mov" and "0xd3e428" in o for _, m, o in pre))
ctl = dis(0x840160, 0x840480)
cl_ctl = [(a, int(o, 16)) for a, m, o in ctl if m == "call" and o.startswith("0x")]
ai_branch = [a for a, m, o in ctl if a == 0x8403F8]
check("controller 0x840160: the kind byte of the message (+4) selects the AI branch, which calls only the roll / crash controller 0x83f030; the player branch calls 0x840040 (collisions), 0x83f2d0 (landing), 0x83f600 (scrape) and the tyre object 0x85bab0",
      any(a == 0x84027C and m == "cmp" and o == "byte ptr [esi + 4], 0" for a, m, o in ctl) and any(a == 0x840287 and m == "je" and o == "0x8403f8" for a, m, o in ctl)
      and (0x8403F8, 0x83F030) in cl_ctl and {t for a, t in cl_ctl if 0x84028D <= a < 0x8403F8} == {0x840040, 0x83F2D0, 0x83F600, 0x85BAB0}
      and (0x840273, 0x85BDA0) in cl_ctl)
check("volume of an AI car: target 0 when the wrecked flag (+0x38) is set, else clamp(speed x 0.04, 0, 1) with 0.04 at 0xc1d840 and the speed at message +0x40; smoothed at 4 per second (0xc2382c) from 1.0 (set by 0x83f00f)",
      round(at(0xC1D840, "<f"), 6) == 0.04 and at(0xC2382C, "<f") == 4.0 and at(0xBA0B20, "<f") == 1.0
      and any(a == 0x8401B7 and m == "movss" and o.endswith("[esi + 0x40]") for a, m, o in ctl) and any(a == 0x84019B and m == "cmp" and o == "byte ptr [esi + 0x38], 0" for a, m, o in ctl)
      and any(m == "movss" and o == "dword ptr [esi + 0x21c], xmm0" for _, m, o in dis(0x83EFE4, 0x83F020)))
# engine object: AI branch of the update (0x85c0cb..0x85c167) and creation (0x85c2dc..0x85c35a)
upd = dis(0x85C0CB, 0x85C16D)
props = []
for k, (_, m, o) in enumerate(upd):
    if m == "push" and k + 1 < len(upd) and o in ("0", "0x18", "0x19", "0x1e", "2"):
        props.append(o)
setters = {t for t in calls(0x85C0CB, 0x85C16D)}
check("engine object update, AI branch (0x85bda0 from 0x85c0cb): sets attribute 0 (volume), 0x18 (position, message +0xe0) and 0x19 (velocity, +0xf0), starts the event once; no named parameter is set",
      props == ["0", "0x18", "0x19"] and setters <= {0x8B88B0, 0x8B8900, 0x8A7770, 0x8B8940, 0x8B8970, 0x836F70, 0x839190, 0x83EE70}
      and 0x8A7170 not in setters and 0x8A7290 not in setters)
cre = dis(0x85C2DC, 0x85C35A)
check("creation of the AI branch (0x85c170, from 0x85c2dc): the event is created by the name of the car's slot (0x8a4cd0), attribute 2 set (0x8391d0), attribute 0 = 1.0 and 0x1e = 0 (0x836f70); it is not started there",
      calls(0x85C2DC, 0x85C35A) == [0x8B8AE0, 0x8B92A0, 0x8A4CD0, 0x8391D0, 0x836F70, 0x836F70] and [o for _, m, o in cre if m == "push" and o in ("2", "0x1e")] == ["2", "0x1e"]
      and not any(m == "call" and not o.startswith("0x") for _, m, o in cre))
named_param_setters = set(r[0] for r in db.execute("select distinct src from xrefs where dst=? and kind='call'", (0x8A7170,)))
check("the setters of named event parameters (0x8a7170) are called from the nemesis manager, the roll / crash, landing, scrape, collision and player-engine code, never from the AI branch of the engine object",
      all(not (0x85C0CB <= s < 0x85C16D or 0x85C2DC <= s < 0x85C35A) for s in named_param_setters))
strs = {r[0] for r in db.execute("select value from strings")}
check("the executable holds no string 'rpm' or 'load', nor 'TakeDownCPUCar', 'CPUCars', 'CPU/Skid' (the AI events' parameters are never named, two events of the CPU projects are never started)",
      not ({"rpm", "load"} & strs) and all(exe.find(s.encode()) < 0 for s in ("TakeDownCPUCar", "CPUCars", "CPU/Skid")))
# message fields
bld = dis(0x4BC3AB, 0x4BC3C0)
check("the message builder 0x4bc300 sends 'UpdateCar' (0x15c bytes) for every active vehicle; the flag at +0x38 and the speed at +0x40 come from the audio record: 0x8c29d0 stores veh+0x17fc x 2.2374146 at +0xf4c and the 'not in state 0x1d' flag at +0xf7c",
      any(m == "cmp" and o == "byte ptr [esi + 0x58], 0" for _, m, o in bld) and cstr(0xBB7ADC) == "UpdateCar" and abs(at(0xBB7CC4, "<f") - 2.2374146) < 1e-6
      and any(m == "movss" and o == "dword ptr [esi + 0xf4c], xmm1" for _, m, o in dis(0x8C2F36, 0x8C2F4A)) and any(m == "mov" and o == "byte ptr [esi + 0xf7c], al" for _, m, o in dis(0x8C2F1C, 0x8C2F2A))
      and any(m == "cmp" and o == "dword ptr [edi + 0x67c], eax" for _, m, o in dis(0x8C2EC1, 0x8C2ED6)))
# slot table
check("the manager keeps 8 car objects of 0x3f8 bytes at +0x180 (constructor 0x835aa0) and 8 event-name slots of 0x78 bytes at +0x2140 (store 0x8359a0)",
      any(m == "push" and o == "0x3f8" for _, m, o in dis(0x835ADC, 0x835AED)) and any(m == "push" and o == "8" for _, m, o in dis(0x835ADC, 0x835AED))
      and any(m == "lea" and o.endswith("+ 0x2140]") for _, m, o in dis(0x8359A0, 0x8359B8)) and any(m == "mov" and o == "ecx, 8" for _, m, o in dis(0x835B64, 0x835B72)))
# voice property table
desc = {}
for name, a in [("InnerRadius", None), ("OuterRadius", None), ("VolumeFalloffResponse", None), ("VolumeAtInnerRadius", None), ("VolumeAtOuterRadius", None), ("OmniAtInnerRadius", None), ("DopplerShiftRange", None), ("IgnoreFocus", None)]:
    i = exe.find(name.encode() + b"\0")
    desc[name] = i >= 0
check("the voice's registered properties include InnerRadius, OuterRadius, VolumeFalloffResponse, VolumeAtInner/OuterRadius, OmniAtInnerRadius, DopplerShiftRange and IgnoreFocus; the response is described as '0=Linear, 1=Exponential 2=Inverse Exponential'",
      all(desc.values()) and b"0=Linear, 1=Exponential 2=Inverse Exponential\0" in exe)
curve = dis(0xAE2630, 0xAE2655)
check("0xae2630 is the response curve: kind 0 returns x, kind 1 x x x, kind 2 2x - x x, any other kind returns x",
      [m for _, m, _ in curve][:6] == ["mov", "fld", "sub", "je", "sub", "je"] and any(m == "fmul" and o == "st(0), st(0)" for _, m, o in curve) and any(m == "fsubrp" for _, m, o in curve))
# focus tweaks and the config copy 0x8a60e0
tw = {}
for m_ in re.finditer(rb"\x68(....)\x68(....)\xe8(....)", exe[0x1000:0x79B000], re.S):
    var, name = struct.unpack("<II", m_.group(1) + m_.group(2))
    if 0xC00000 < name < 0xC60000 and 0xD40000 < var < 0xD99000:
        try:
            n = cstr(name)
        except ValueError:
            continue
        if n.startswith("Audio/Voice/Focus/") or n.startswith("Audio/Voice/Doppler Shift/Enabled") or n.startswith("Audio/Voice/Distance Filter/Enable"):
            tw[n] = (var, at(var, "<f") if var - 0x400000 < 0x965000 else None, at(var, "<I") if var - 0x400000 < 0x965000 else None)
cfg = dis(0x8A60E0, 0x8A6211)
check("focus tweaks (0xd47d9c..0xd47dc4): sphere 10 / 30 m, cone 50 / 70 degrees, outer volume -3 dB, focus system enabled; 'Volume - Inner (db)' lives in the zero-initialised tail of the data segment (0 dB); 0x8a60e0 copies them to the listener configuration +0x10..+0x24 and the enable bytes to +0x58..+0x5a",
      tw["Audio/Voice/Focus/Shape - Sphere - Inner Radius"][1] == 10.0 and tw["Audio/Voice/Focus/Shape - Sphere - Outer Radius"][1] == 30.0 and tw["Audio/Voice/Focus/Shape - Cone - Inner Angle (degrees)"][1] == 50.0
      and tw["Audio/Voice/Focus/Shape - Cone - Outer Angle (degrees)"][1] == 70.0 and tw["Audio/Voice/Focus/Volume - Outer (db)"][1] == -3.0 and tw["Audio/Voice/Focus/Enable Focus System"][2] == 1
      and tw["Audio/Voice/Focus/Volume - Inner (db)"][1] is None
      and any(m == "mov" and o == "byte ptr [eax + 0x59], dl" for _, m, o in cfg) and any(m == "movss" and o == "dword ptr [eax + 0x24], xmm0" for _, m, o in cfg))

# --- 2. vectors ----------------------------------------------------------------------------------------------------------------
TOOLS = ROOT + "/tools/audio"
for tool, golden, name in [("golden_ai_pick.py", "audio-ai-pick-golden.tsv", "recording picks (0x7f30c0)"), ("golden_ai_volume.py", "audio-ai-volume-golden.tsv", "engine volume (0x840160)"), ("golden_voice3d.py", "audio-voice3d-golden.tsv", "3D voice (0xae2630, 0x8ba3b0)")]:
    out_path = ROOT + "/out/g23-" + golden
    os.makedirs(ROOT + "/out", exist_ok=True)
    r = subprocess.run(["timeout", "900", "python3", "-I", TOOLS + "/" + tool, out_path], capture_output=True, text=True)
    same = r.returncode == 0 and open(out_path).read() == open(ROOT + "/specs/data/" + golden).read()
    check(f"vectors of the {name} regenerated from the executable equal specs/data/{golden}", same, r.stdout.strip() or r.stderr[-200:])


def cargo(*a, **k):
    return subprocess.run(["cargo", a[0], "-j", "3", *a[1:]], cwd=SS, capture_output=True, text=True, **k)


r = cargo("test", "-q", "-p", "ss-audio", "--lib", "--", "--nocapture")
txt = r.stdout + r.stderr
check("cargo test -p ss-audio --lib: the picks (342 rows), the volume updates (7200 frames bit for bit), the curves (40 rows bit for bit) and the 480 voice rows (error below 2e-5) replay in Rust",
      r.returncode == 0 and "FIG ai_engine.golden rows=342" in txt and "FIG ai_engine.volume_golden rows=40 frames=7200" in txt and "curves=40 voices=480" in txt, txt[-300:])
m = re.search(r"worst_abs_error=(\S+)", txt)
check(f"worst difference between the Rust voice law (distance, response, focus) and the executable's routine over the 480 rows: {m.group(1) if m else '?'}", bool(m) and float(m.group(1)) < 2e-5)
r = cargo("check", "-q", "-p", "ss-audio-formats", "-p", "ss-audio", "-p", "ss-sandbox", "-p", "ss-web", "--target", "wasm32-unknown-unknown")
check("ss-audio-formats, ss-audio, ss-sandbox and ss-web build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:])
r = cargo("check", "-q", "-p", "ss-native", "--features", "audio", "--target", "x86_64-pc-windows-gnu")
check("ss-native with the audio feature (the SS_AI_ENGINES option) builds for x86_64-pc-windows-gnu", r.returncode == 0, r.stderr[-300:])
src = open(SS + "/ss-audio/src/ai_engine.rs").read() + open(SS + "/ss-audio/src/voice3d.rs").read()
check("the new modules contain no unsafe block and the crate keeps forbid(unsafe_code)", "unsafe " not in src and "forbid(unsafe_code)" in open(SS + "/ss-audio/src/lib.rs").read())

# --- 3. the FMOD data and the renders ------------------------------------------------------------------------------------------
if not os.path.isdir(GAME + "/data"):
    print("SKIP render analysis: game data absent")
    done()
r = cargo("test", "--release", "-q", "-p", "ss-sandbox", "--test", "audio_ai", "--", "--nocapture", "--test-threads=1")
out = r.stdout + r.stderr
check("the sandbox tests of the AI audio pass", r.returncode == 0 and "7 passed" in out, out[-400:])
listed = {l.split("\t")[1].split("/")[-1][:-4] for l in open(ROOT + "/analysis/ark-names-r7.tsv") if "vehicles/cpu/" in l and l.split("\t")[1].endswith(".fev")}
in_list = [n.lower() for n in exe_names]
check(f"resident.ark holds {len(listed)} CPU projects; 21 of the 22 recordings of the table are among them, Truck_07 is not (that car cannot load its project; its silence is inferred)",
      len(listed) == 30 and sum(n in listed for n in in_list) == 21 and "truck_07" not in listed and "truck_07" in in_list, sorted(set(in_list) - listed))
m = re.search(r"FIG ai.events=(\S+)", out)
check("the 21 events 'Tonic/<name>' exist in their projects; their voice properties are InnerRadius 5, OuterRadius 50, VolumeFalloffResponse 1, volume 1 -> 0, omni 0.5 -> 0, DopplerShiftRange 0 (asserted per event by the test)",
      bool(m) and m.group(1).count(":true") == 21)
m = re.search(r"FIG ai.clips=(\S+)", out)
lens = [float(x.split(":")[1]) for x in m.group(1).split(",")] if m else []
check(f"each event plays one looped mono 44.1 kHz recording, {min(lens):.2f} to {max(lens):.2f} s, gain 1, pitch 1 (the fine tune 0.7756 is not applied)", len(lens) == 21 and 7.0 < min(lens) and max(lens) < 10.5)
m = re.search(r"FIG ai.database_names_in_list=(\d+)", out)
check(f"the AudioFile attributes of the vehicle database that name a listed recording spell it exactly as the table does ({m.group(1) if m else '?'} names), so the byte comparison of 0x7f30c0 skips the human car's recording", bool(m) and int(m.group(1)) >= 15)
m = re.search(r"FIG ai.distance=(\S+)", out)
rows = [tuple(float(v) for v in x.split(":")) for x in m.group(1).split(",")] if m else []
check("rendered loop level against distance (car straight ahead, 100 mph): equal to (1 - t)^2 with t between 5 and 50 m, full inside 5 m, zero from 50 m; largest difference "
      f"{max(abs(a - b) for _, a, b in rows):.1e}", len(rows) == 10 and all(abs(a - b) < 2e-3 for _, a, b in rows) and rows[3][1] < 0.8 and rows[-1][1] == 0.0)
m = re.search(r"FIG ai.speed=(\S+)", out)
sp = dict(x.split(":") for x in m.group(1).split(",")) if m else {}
check("rendered level against speed: 0 mph silent, 6.25 / 12.5 / 18.75 mph give 0.25 / 0.5 / 0.75, 25 mph and above full; a wrecked car at 60 mph is silent (" + ", ".join(f"{k}: {float(v):.4f}" for k, v in sp.items()) + ")",
      bool(sp) and float(sp["0"]) < 1e-3 and abs(float(sp["12.5"]) - 0.5) < 2e-3 and abs(float(sp["25"]) - 1) < 2e-3 and float(sp["wrecked60"]) < 1e-3)
m = re.search(r"FIG ai.focus=(\S+)", out)
fc = dict(x.split(":") for x in m.group(1).split(",")) if m else {}
m3 = 10 ** (-3 / 20)
check("focus factor in the render: 1 straight ahead, 0.854 at 20 m beside or behind (halfway between the sphere radii), 0.708 (-3 dB) at 40 m beside, 1 within 10 m: " + str(fc),
      bool(fc) and abs(float(fc["20@0"]) - 1) < 1e-4 and abs(float(fc["20@90"]) - (m3 + (1 - m3) * 0.5)) < 1e-3 and abs(float(fc["40@90"]) - m3) < 1e-3 and abs(float(fc["4@180"]) - 1) < 1e-4)
m = re.search(r"FIG ai.seven=(\S+)", out)
check("seven AI cars start seven distinct events (the picks for the human car Supercar_04 at the default seed): " + (m.group(1) if m else "?"), bool(m) and len(set(m.group(1).split("+"))) == 7)
m = re.search(r"FIG ai.roll off=\(Some\(([\d.]+)\), Some\(([\d.]+)\)\) on=\(Some\(([\d.]+)\), Some\(([\d.]+)\)\) law=([\d.]+)", out)
check("with the option on the AI crash and roll events follow their own law (radii 15 / 80, linear): both gains " + (f"{float(m.group(3)):.4f} against {float(m.group(1)):.4f} and {float(m.group(2)):.4f} without" if m else "?"),
      bool(m) and abs(float(m.group(3)) - float(m.group(5))) < 1e-4 and abs(float(m.group(1)) - 1.0) < 1e-6)


def load_wav(name):
    w = wave.open(f"{ROOT}/out/audio-ai/{name}.wav")
    return np.frombuffer(w.readframes(w.getnframes()), dtype="<i2").reshape(-1, 2).astype(np.float64) / 32768


RATE = 44100
x = load_wav("passby")
win = RATE // 10
rm = np.array([np.sqrt((x[k * win:(k + 1) * win] ** 2).mean()) for k in range(len(x) // win)])
t = (np.arange(len(rm)) + 0.5) * 0.1
v = 60 / 2.2374146
z = -90 + v * t
d = np.hypot(8.0, z)
pred = np.clip(1 - (d - 5) / 45, 0, 1) ** 2
c = float(np.corrcoef(rm, pred)[0, 1])
check(f"pass-by at 60 mph, 8 m to the side from 90 m away: silent until the car is within 50 m, loudest at {t[rm.argmax()]:.1f} s (closest approach at 3.4 s), window level follows the predicted law with correlation {c:.3f}",
      rm[:5].max() < 1e-3 and rm[-5:].max() < 1e-3 and 3.0 < t[rm.argmax()] < 4.0 and c > 0.9)
check("pass-by: the car on the right is mostly in the right channel (rms right / left %.2f)" % (np.sqrt((x[:, 1] ** 2).mean()) / np.sqrt((x[:, 0] ** 2).mean())), np.sqrt((x[:, 1] ** 2).mean()) > 1.5 * np.sqrt((x[:, 0] ** 2).mean()))
s = load_wav("speed")
a, b = np.sqrt((s[:RATE // 20] ** 2).mean()), np.sqrt((s[-RATE // 2:] ** 2).mean())
check(f"a car that starts at full volume and stands still fades out: level in the first 50 ms {a:.4f}, in the last half second {b:.5f} (ratio {a / max(b, 1e-9):.0f}, the volume falls as exp(-4 t))", a > 0.05 and a / max(b, 1e-9) > 30)
g = load_wav("grid")
clip = float((abs(g) >= 0.999).mean())
check("seven cars 15 to 19 m ahead (volume 0.5 to 0.6 each) render finite audio: rms %.3f, peak %.2f, %.1f%% of the samples at the clamp (the DynamicMixer groups and the player's bus levels are not ported, so the balance with the player's engine is not calibrated)" % (np.sqrt((g ** 2).mean()), abs(g).max(), clip * 100),
      np.isfinite(g).all() and 0.01 < np.sqrt((g ** 2).mean()) < 0.6 and abs(g).max() <= 1.0)
done()
