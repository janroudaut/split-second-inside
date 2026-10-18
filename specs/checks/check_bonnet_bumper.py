"""SPEC cam-5: the bonnet and bumper cameras of the player's car are data-driven and ported (docs/27b-bonnet-bumper-cameras.md).

  - the 9 camera parameter files named by vehicledatabase.xml (3 bonnet, 6 bumper) exist in resident.ark as unnamed entries of the
    lowercase path hash
  - the registries analysis/{bonnet,bumper}-camera-registry.tsv equal the extraction of the registrars 0xa8e220 / 0xa8aac0 (167 / 119
    settings), the constructor defaults equal the original constructors run on the interpreter, the generated Rust params equal the generator
  - entries of a file that the registrar never reads are dead data (DefaultBonnet: 82 of 167 settings receive a value, the shake groups
    are filed at another path), a missing setting keeps the constructor default
  - vtable slots, constants and the cycle rule (button handler 0xa99d70, selector 0xa99c30, tweak variable `CameraDirector/Default Player
    Cam`) are the ones the port cites
  - the original reset / update, run on the interpreter, put the cameras where the data say; the helpers the port leaves out change nothing
    in the scenarios; fresh golden vectors equal the committed ones; the Rust replay of every scenario matches
"""
import os
import re
import subprocess
import sys

from common import ROOT, check, done, hash_path

sys.path.insert(0, ROOT + "/tools/cameras")
sys.path.insert(0, ROOT + "/tools/vehicle")
import bb_oracle as B  # noqa: E402
import disasm as D  # noqa: E402

UN = ROOT + "/out/resident/_unnamed/%08x.txt"
db = open(ROOT + "/out/resident/vehicles/vehicledatabase.xml").read()
for kind, attr, want in (("bonnet", "BonnetCamFile", {"DefaultBonnet", "Musclecar_07Bonnet", "Supercar_07Bonnet"}),
                         ("bumper", "BumperCamFile", {"DefaultBumper", "MusclecarBumper", "SupercarHighBumper", "SupercarLowBumper", "TruckHighBumper", "TruckLowBumper"})):
    names = set(re.findall(attr + r'="(\w+)"', db))
    check("vehicledatabase.xml names the %d %s camera files (%s)" % (len(want), kind, ", ".join(sorted(want))), names == want, str(sorted(names)))
    missing = [n for n in sorted(names) if not os.path.exists(UN % hash_path("vehicles/cameras/%scameras/%s.params" % (kind, n.lower())))]
    check("the %s files exist as unnamed entries of resident.ark (lowercase path hash h*31+c)" % kind, not missing, str(missing))
    hashes = {n: "%08x" % hash_path("vehicles/cameras/%scameras/%s.params" % (kind, n.lower())) for n in sorted(names)}
    check("the hashes of the task (and of B.FILES, the files the oracle loads) are those of the paths", all(h in hashes.values() for h in B.FILES[kind].values()) and
          (kind != "bonnet" or hashes["DefaultBonnet"] == "5935e29d"), str(hashes))
check("Musclecar_12 (the sandbox car) uses DefaultBonnet and MusclecarBumper", re.search(r'ID="Musclecar_12"[^>]*BonnetCamFile="DefaultBonnet"[^>]*BumperCamFile="MusclecarBumper"', db) is not None
      or (re.search(r'ID="Musclecar_12"[^>]*BumperCamFile="MusclecarBumper"', db) is not None and re.search(r'ID="Musclecar_12"[^>]*BonnetCamFile="DefaultBonnet"', db) is not None))

for script in ("bb_registry.py", "bb_defaults.py", "gen_bb.py"):
    r = subprocess.run([sys.executable, ROOT + "/tools/cameras/" + script, "--check"], capture_output=True, text=True)
    check("%s --check: committed output equals the extraction" % script, r.returncode == 0, (r.stdout + r.stderr).strip()[-200:])

reg = {k: [ln.split("\t") for ln in open(ROOT + "/analysis/%s-camera-registry.tsv" % k).read().splitlines()[1:]] for k in ("bonnet", "bumper")}
check("167 bonnet and 119 bumper registry rows with distinct (group, leaf) and distinct offsets",
      len(reg["bonnet"]) == 167 and len(reg["bumper"]) == 119 and all(len({(a[0], a[2]) for a in r}) == len(r) and len({a[3] for a in r}) == len(r) for r in reg.values()))
check("offsets lie in the data objects (bonnet < 0x580, bumper < 0x2b0)", max(int(a[3], 16) for a in reg["bonnet"]) < 0x580 and max(int(a[3], 16) for a in reg["bumper"]) < 0x2B0)


def live(kind, h):
    keys = {(a[0], a[2]) for a in reg[kind]}
    g, n = None, 0
    for ln in open(UN % int(h, 16)).read().splitlines():
        m = re.match(r"/\w+Cameras/[^/]+\.params/(.*):$", ln)
        if m:
            g = m.group(1)
            continue
        m = re.match(r"\t'\d+;(.*?)' = ", ln)
        if m and (g, m.group(1)) in keys:
            n += 1
    return n


check("DefaultBonnet: 82 entries land on a registry row (the Collisions_*, PowerplayAudio groups sit at another path than Shake/*, VerticalFov is the stale layout)",
      live("bonnet", "5935e29d") == 82, str(live("bonnet", "5935e29d")))
check("the 6 bumper files carry all 119 settings", all(live("bumper", h) >= 119 for h in ("f219ddbb", "4d5b883d", "8c913269", "b26cdc03", "088c4cbd", "f03b272f")))

exe = D.load()
v = lambda base, slot: D.u32(exe, base + slot)
check("cBonnetCamera vtable 0xc5b3dc: slot 3 reset 0xa92490, slot 5 update 0xa92520; cBonnetCameraData 0xc5b3a8 slot 5 registrar 0xa8e220",
      (v(0xC5B3DC, 12), v(0xC5B3DC, 20), v(0xC5B3A8, 20)) == (0xA92490, 0xA92520, 0xA8E220))
check("cBumperCamera vtable 0xc5b1dc: slot 3 reset 0xa8d4c0, slot 5 update 0xa8d9a0; cBumperCameraData 0xc5b1ac slot 5 registrar 0xa8aac0",
      (v(0xC5B1DC, 12), v(0xC5B1DC, 20), v(0xC5B1AC, 20)) == (0xA8D4C0, 0xA8D9A0, 0xA8AAC0))
consts = {0xBA67FC: 1 / 3, 0xBA0D20: 1 / 60, 0xD5AA10: 0.65, 0xD5AA18: 0.8, 0xD5AA20: 1.0, 0xD5AA28: 0.5, 0xBB7CC4: 2.2374146, 0xBA4C8C: 0.017453292,
          0xBA0C14: 1 / 30, 0xBC4A50: 90.0, 0xBA1058: 0.75, 0xBAD4E0: 0.7, 0xBA0F50: 0.3, 0xBA0D24: 60.0, 0xBC07ac: 0.01, 0xBC3C84: 100.0, 0xBB7F0C: 999.0, 0xBA1A80: 0.2}
bad = {hex(a): D.f32(exe, a) for a, x in consts.items() if abs(D.f32(exe, a) - x) > 1e-6 * max(1.0, abs(x))}
check("the constants of the ports (1/3 s warm-up step, 1/60 s bumper reset step, 0.65 stick threshold, 0.8 look-back FoV, 0.5 spring weight, ...) are in the executable", not bad, str(bad))
ctor_b = bytes.fromhex("c706dcb3c500")  # mov dword ptr [esi], 0xc5b3dc
check("the bonnet constructor 0xa919a0 stores vtable 0xc5b3dc and the warm-up of the reset is 30 calls of 0xa52430 with dt 0xba67fc",
      D.read(exe, 0xA919C1, 6) == ctor_b and D.read(exe, 0xA924F9, 5) == bytes.fromhex("bf1e000000") and D.read(exe, 0xA92500, 6)[:2] == bytes.fromhex("d905") and D.u32(exe, 0xA92502) == 0xBA67FC)
check("the bumper reset 0xa8d4c0 calls the base update 0xa52430 once, with dt 0xba0d20", D.read(exe, 0xA8D4C8, 2) == bytes.fromhex("d905") and D.u32(exe, 0xA8D4CA) == 0xBA0D20)

# the cycle rule
h = D.read(exe, 0xA99E63, 0xB4)
check("director update 0xa99d70: input byte +0x35 with latch +0x635, index [mgr+0x59c] toggled 0 -> 1 and 1 -> 0 (chase <-> bumper), latch set",
      h[:4] == bytes.fromhex("80 7f 35 00".replace(" ", "")) and bytes.fromhex("c7869c050000" "01000000") in h and bytes.fromhex("c7869c050000" "00000000") in h and h.count(bytes.fromhex("c6863506000001")) == 2)
sel = D.read(exe, 0xA99C30, 0x72)
check("selector 0xa99c30: [0xd9a2b8] 0 = camera [mgr+0x5a0+0x59c*4], 1 = by name \"Bumper Cam\", 2 = by name \"Bonnet Cam\"",
      bytes.fromhex("a1b8a2d900") in sel and D.read(exe, 0xC5BAD4, 11) == b"Bumper Cam\0" and D.read(exe, 0xC5BAE0, 11) == b"Bonnet Cam\0")
init = D.read(exe, 0xB8FD90, 0x1A)
check("the initializer 0xb8fd90 registers the integer tweak variable \"CameraDirector/Default Player Cam\" (range 0..2) at 0xd9a2b8",
      init[:8] == bytes.fromhex("6a026a0068b8a2d9") and D.u32(exe, 0xB8FD9A) == 0xC5BB00 and D.read(exe, 0xC5BB00, 34) == b"CameraDirector/Default Player Cam\0")

# the original code, run on the interpreter
import bb_golden as BG  # noqa: E402

for kind, who in (("bumper", "MusclecarBumper"), ("bonnet", "DefaultBonnet")):
    e = B.BB(kind, open(UN % int(B.FILES[kind]["real"], 16)).read())
    sc = BG.scenarios(kind)["rest"]
    BG.put(e, sc[0][1])
    e.reset()
    pose = e.pose()
    data = lambda off: e.rf(B.DATA + off)
    if kind == "bumper":
        want = [sc[0][1]["pos"][0], sc[0][1]["pos"][1] + data(0x54), sc[0][1]["pos"][2] + data(0x4C)]
        check("%s: the original reset mounts the camera on the car at (0, 0.5 + Height, Distance)" % who, all(abs(a - b) < 1e-6 for a, b in zip(pose[:3], want)), str(pose[:3]))
        check("%s: the base update's field of view starts at 10 deg (0.16 rad) and moves toward the speed curve" % who, abs(pose[12] - 0.16) < 0.01, str(pose[12]))
    else:
        check("%s: the original reset puts the camera at (0, 0.5 + Height, Distance) behind the course (30 settling updates)" % who,
              abs(pose[0]) < 1e-5 and abs(pose[1] - (0.5 + data(0x54))) < 1e-3 and abs(pose[2] - data(0x4C)) < 1e-3, str(pose[:3]))

import bb_idle  # noqa: E402

for k in ("bonnet", "bumper"):
    rep = bb_idle.report(k, "jump", 90)
    check("%s: the helpers left out (%s) run and change nothing in the camera, output or data objects (jump scenario)" % (k, ", ".join(sorted(rep))),
          rep and all(c == 0 for _, c in rep.values()), str(rep))

r = subprocess.run([sys.executable, ROOT + "/tools/cameras/bb_golden.py", "check", "--scen=rest"], capture_output=True, text=True)
check("fresh golden vectors of the rest scenario (bonnet and bumper, real and perturbed) equal the committed ones", r.returncode == 0, (r.stdout + r.stderr).strip()[-200:])

cargo = ["cargo", "test", "--manifest-path", ROOT + "/ss/Cargo.toml", "-p", "ss-camera"]
r = subprocess.run(cargo + ["--test", "bb_golden", "--test", "bonnet_bumper"], capture_output=True, text=True)
check("ss-camera tests pass: 7 scenarios x 2 parameter sets x 2 cameras plus the bonnet in-air scenario against the original, the 9 shipped files parse", r.returncode == 0, r.stdout[-300:] + r.stderr[-300:] if r.returncode else "")
r = subprocess.run(cargo + ["--lib", "camera_set"], capture_output=True, text=True)
check("camera_set: cycle and select unit tests pass", r.returncode == 0 and "2 passed" in r.stdout, r.stdout[-200:])
src = ROOT + "/ss/ss-camera/src/"
check("the crate keeps #![forbid(unsafe_code)] and the new modules do no I/O", "forbid(unsafe_code)" in open(src + "lib.rs").read() and
      not any(re.search(r"std::(fs|io|net|process)|println!", open(src + f).read()) for f in ("bonnet.rs", "bumper.rs", "cam_common.rs", "camera_set.rs", "bonnet_params.rs", "bumper_params.rs")))
done()
