"""SPEC cam-2: the Cameras/Data signatures match the *Data classes of the executable, and the 4:3 field of view is never selected.

  Class matching (tools/cameras/classes.py): a *Data vtable holds three tweak-variable setters (float, bool, string/int) that forward
  to functions comparing the variable name with string literals; the literals reachable in two call levels are the class's parameters
  (minus true/false and the three tokens of the shared curve reader). Measured: 88 *Data vtables; 48 of the 49 signatures equal the
  parameter set of exactly one class, the 49th (Amplitude, Frequency, NumberOfOctaves, Persistence) of two (cShake, cRandomZoom).
  FOV: FieldOfView16To9 / 4To3 are stored at data +0x6c / +0x70 (cFixedToWorldCameraData, 0xa75c80) and copied by the update of the four
  fixed/free cameras to camera +0x44 / +0x48 in radians. The three functions that test the screen ratio against 1.778 and 1.333
  (0x4513e0, 0xa74960, 0x4b8dd0) discard the result; the consumers of the final camera read +0x44 only.
"""
import collections
import json
import re
import struct
import sys
from common import ROOT, check, done
sys.path.insert(0, ROOT + "/tools/cameras")
import classes
import capstone

sizes = {int(r[0], 16): int(r[2]) for r in classes.tsv("functions.tsv") if re.fullmatch("[0-9a-f]+", r[0])}
cs = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
d = json.load(open(ROOT + "/analysis/camera-knowledge.json"))
table = classes.class_table()
check("88 *Data vtables with setters in the Tripod and Cameras namespaces", len(table) == 88, str(len(table)))

sigs = d["signatures"]
exact = [len(s["classes"]) for s in sigs]
check("48 signatures match exactly one class, one matches two", exact.count(1) == 48 and exact.count(2) == 1, str(sorted(set(exact))))
amb = [s for s in sigs if len(s["classes"]) == 2][0]
check("the ambiguous signature is the 4-parameter noise (cRandomZoom/cShake) with 304 sections",
      amb["classes"] == ["cRandomZoomBehaviorData", "cShakeBehaviorData"] and amb["count"] == 304, str(amb["classes"]))
used = {c for s in sigs for c in s["classes"]}
check("50 classes have data, 38 have none (2 of them are the bases cBehaviorData and cCameraData)",
      len(used) == 50 and len(d["classes_without_data"]) == 38 and {"cBehaviorData", "cCameraData"} <= set(d["classes_without_data"]),
      f"{len(used)} / {len(d['classes_without_data'])}")
check("the parameter sets agree with the raw data: every parameter of every section is in its class",
      all(set(s["params"]) <= table[c][2] for s in sigs for c in s["classes"]))
spot = {"cRollBehaviorData": {"RollAngle"}, "cClipPlaneBehaviorData": {"Far", "Near"}, "cDeltaTimeResetBehaviorData": {"Unused"},
        "cFixedToWorldCameraData": {"FieldOfView16To9", "FieldOfView4To3", "InitFromPreviousCam", "Orientation.qs", "Orientation.qx", "Orientation.qy",
                                    "Orientation.qz", "Position.x", "Position.y", "Position.z", "Range", "UseSetOrientation", "UseSetPosition"}}
check("spot checks: Roll, ClipPlane (Near/Far), DeltaTimeReset, FixedToWorld", all(table[c][2] == p for c, p in spot.items()))
lab = {s["label"]: s["classes"] for s in sigs if len(s["classes"]) == 1}
check("labels follow the classes: the Near/Far sections are cClipPlane (not depth of field), DOF sections are cDOF/cDOFLinear",
      lab["clip-planes"] == ["cClipPlaneBehaviorData"] and {c for s in sigs if s["label"] == "depth-of-field" for c in s["classes"]} == {"cDOFBehaviorData", "cDOFLinearBehaviorData"})
v, sl, _ = table["cFixedToSplineCameraData"]
calls = collections.defaultdict(set)
for r in classes.tsv("calls.tsv"):
    calls[r[0]].add(r[1])
check("cFixedToSplineCameraData: vtable 0xc53804, float setter slot 2 = thunk 0xa64580 whose only callee is 0xa75850",
      (v, sl[2]) == (0xC53804, 0xA64580) and calls["00a64580"] == {"00a75850"} and "FieldOfView16To9" in classes.literals(sizes, 0xA75850))


def ins(f, n=0x700):
    return list(cs.disasm(classes.rd(f, n), f))


def find(f, text, n=0x700):
    return next((i for i in ins(f, n) if f"{i.mnemonic} {i.op_str}" == text), None)


# FOV fields in the data object and their copy by the camera updates
fov, cur = {}, None
for i in ins(0xA75C80, sizes[0xA75C80]):
    t = f"{i.mnemonic} {i.op_str}"
    m = re.fullmatch(r"push (0x[0-9a-f]+)", t)
    if m:
        cur = classes.literal(int(m.group(1), 16))
    m = re.fullmatch(r"movss dword ptr \[\w+ \+ (0x[0-9a-f]+)\], xmm0", t)
    if m and cur and cur not in fov:
        fov[cur] = int(m.group(1), 16)
check("cFixedToWorldCameraData setter 0xa75c80: FieldOfView16To9 -> +0x6c, FieldOfView4To3 -> +0x70",
      (fov.get("FieldOfView16To9"), fov.get("FieldOfView4To3")) == (0x6C, 0x70), str(fov))
check("deg-to-rad constant 0xba4c8c is 0.017453292", abs(struct.unpack("<f", classes.rd(0xBA4C8C, 4))[0] - 0.017453292) < 1e-9)
for name, f in (("world", 0xA62E10), ("subject", 0xA63A40), ("spline", 0xA630E0), ("free", 0xA62540)):
    body = [f"{i.mnemonic} {i.op_str}" for i in ins(f, sizes[f])]
    wr = {int(m.group(1), 16) for t in body for m in [re.match(r"(?:movss|fstp) dword ptr \[\w+ \+ (0x44|0x48)\]", t)] if m}
    check(f"camera update {name} (0x{f:x}) stores both field-of-view values (+0x44, +0x48) after scaling by 0xba4c8c",
          wr == {0x44, 0x48} and any("[0xba4c8c]" in t for t in body))

# Blenders interpolate +0x44..+0x50 together
for f in (0xA73C80, 0xB2D260, 0xB2CD00):
    body = [f"{i.mnemonic} {i.op_str}" for i in ins(f, 0x600)]
    st = {int(m.group(1), 16) for t in body for m in [re.match(r"movss dword ptr \[e\w\w \+ (0x4[48])\], xmm", t)] if m}
    check(f"blender 0x{f:x} writes the camera fields +0x44 and +0x48", st == {0x44, 0x48}, str(sorted(st)))

# The ratio test: result never used
def slot(i):
    m = re.search(r"\[esp \+ (0x[0-9a-f]+)\]", i.op_str)
    return int(m.group(1), 16) if m else None


i1 = {i.address: i for i in ins(0x4513E0, sizes[0x4513E0])}
check("0x4513e0: ratio compared with 1.778 (0xbaa9e4) and 1.333 (0xbaa9e0), tolerance 0.01 (0xbc07ac)",
      {f"{i.mnemonic} {i.op_str}" for i in i1.values()} >= {"subss xmm1, dword ptr [0xbaa9e4]", "subss xmm0, dword ptr [0xbaa9e0]", "movss xmm1, dword ptr [0xbc07ac]"})
j = i1[0x451642]
check("0x4513e0: the only conditional jump of the test skips to 0x451656, where the slot [esp+0x10] is overwritten by the camera field of view [ebp+0x44]",
      f"{j.mnemonic} {j.op_str}" == "ja 0x451656" and f"{i1[0x451656].mnemonic} {i1[0x451656].op_str}" == "movss xmm0, dword ptr [ebp + 0x44]"
      and f"{i1[0x45165b].mnemonic} {i1[0x45165b].op_str}" == "movss dword ptr [esp + 0x10], xmm0")
i2 = {i.address: i for i in ins(0xA74960, sizes[0xA74960])}
check("0xa74960: same test, jump to 0xa74b63 reading [edi+0x44], then the slot is overwritten (0xa74b72)",
      f"{i2[0xA74B4F].mnemonic} {i2[0xA74B4F].op_str}" == "ja 0xa74b63" and f"{i2[0xA74B63].mnemonic} {i2[0xA74B63].op_str}" == "movss xmm0, dword ptr [edi + 0x44]"
      and f"{i2[0xA74B72].mnemonic} {i2[0xA74B72].op_str}" == "movss dword ptr [esp + 0x10], xmm0")
i3 = ins(0x4B8DD0, sizes[0x4B8DD0])
j3 = next(i for i in i3 if i.address == 0x4B8F3B)
later = [i for i in i3 if i.address >= 0x4B8F4F and slot(i) in (0x14, 0x1C)]
check("0x4b8dd0: same test; the slots [esp+0x14] and [esp+0x1c] it writes are never read after the jump target 0x4b8f4f",
      f"{j3.mnemonic} {j3.op_str}" == "ja 0x4b8f4f" and not later, str([hex(i.address) for i in later]))

# Consumers of the final camera: none reads +0x48
cons = [0x4504C0, 0x4513E0, 0x463820, 0x47F7A0, 0xA74960, 0xA56EA0, 0xA59950, 0xA5C540, 0xA5C940, 0xA61670, 0xA619D0, 0xA61EA0, 0xA97150]
reads = [(hex(f), hex(i.address)) for f in cons for i in ins(f, sizes[f])
         if re.search(r"(movss|fld|mulss|addss|subss|divss|cvtss2sd) .*\[(?!esp)\w+ \+ 0x48\]", f"{i.mnemonic} {i.op_str}")]
check("the 4 callers of the final-camera accessor 0x45fff0 and the 9 other functions computing a tangent of the camera angle read no field +0x48",
      not reads, str(reads))
callers = sorted(int(r[0], 16) for r in classes.tsv("calls.tsv") if r[1] == "0045fff0")
check("callers of 0x45fff0 are exactly 0x4504c0, 0x4513e0, 0x463820, 0x47f7a0", callers == cons[:4], str([hex(c) for c in callers]))
done()
