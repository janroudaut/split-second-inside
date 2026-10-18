"""Builds analysis/chase-camera-registry.tsv: every setting of cChaseCameraData with its offset, type and range.

usage: chase_registry.py [--check]

Source: the registrar 0xa824b0 (slot 5 of the data vtable 0xc5ae04) and its four sub-registrars, read from the executable on disk
(static disassembly only). A setting is a name string pushed to the comparator 0x41f880 (or a call of 0x4220d0 for the ones with a
scalar range) followed by a call of the scalar registrar 0x487ae0 / 0x487b40 / the curve registrar 0x488620 on `[this + offset]`.
Group paths are taken from the `MuscleChaseLowEnd` file (vehicles/cameras/chasecameras/musclechaselowend.params, an unnamed
entry of resident.ark, hash 4b354296): each registrar entry is assigned to the file entry of the same leaf name, range and group.
Ranges are the code's (the files carry the range of the day they were saved: 4 settings differ between cars). Offsets the disassembly does not expose (`lea reg, [base]`) follow the layout of the object: sequential, 4 bytes per scalar,
0x48 bytes per curve in the sub-registrars (capacity 10) and 0x4c in the main one (capacity 11).
"""
import collections
import csv
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import disasm as D  # noqa: E402

OUT = os.path.join(ROOT, "analysis/chase-camera-registry.tsv")
FILE = os.path.join(ROOT, "out/resident/_unnamed/4b354296.txt")
MAIN = (0xA824B0, 0xA859D0, "esi")
SUBS = [  # (start, end, base register, offset in the data object, file group)
    (0xAAF800, 0xAAF800 + 827, "ebp", 0x54, "VerticalFov"),
    (0xAAF3E0, 0xAAF3E0 + 1054, "edi", 0x3E8, "Shake/SpeedShake"),
    (0xAAFB40, 0xAAFB40 + 592, "edi", 0xA44, "LandingSpring"),
    (0xAAFD90, 0xAAFD90 + 2558, "edi", 0x68C, "SpeedToPositionSpring/Standard"),
    (0xAAFD90, 0xAAFD90 + 2558, "edi", 0x868, "SpeedToPositionSpring/Drift"),
]
MANUAL = [  # rows whose registration goes through helpers the extractor does not follow (0x78d8b0 curve, 0xa82390 vec3, 0x422130 int)
    ("Collision/CarVsVarLean", "LeanOffset.x", 0x5F0), ("Collision/CarVsVarLean", "LeanOffset.y", 0x5F4),
    ("Collision/CarVsVarLean", "LeanOffset.z", 0x5F8), ("LookYaw", "LookYawVsSideSpeed", 0xC4),
    ("LookYaw", "LookYawScaleVsForwardSpeed", 0x110), ("Roll", "RollVsSideSpeed", 0x164), ("Roll", "RollScaleVsForwardSpeed", 0x1B0),
    ("Shake/Collisions_Car", "NoiseNumberOfOctaves", 0x464), ("Shake/Collisions_Environment", "NoiseNumberOfOctaves", 0x490),
    ("Shake/Collisions_Collidable", "NoiseNumberOfOctaves", 0x4BC), ("Shake/Collisions_Nemesis_Truck", "NoiseNumberOfOctaves", 0x4E8),
    ("Shake/PowerplayAudio", "NoiseNumberOfOctaves", 0x514), ("Nemesis Proximity", "Shake NoiseNumberOfOctaves", 0x660),
]
ELEVATION = {  # the code nests the groups in a way the extractor does not follow: ramps of the 0x344 set and of the 0x38c set
    **{o: "Elevation/Position/DistanceChange" for o in (0x34C, 0x350, 0x36C, 0x370)},
    **{o: "Elevation/Position/HeightChange" for o in (0x35C, 0x360, 0x37C, 0x380)},
    **{o: "Elevation/FocalPoint/HeightChange" for o in (0x394, 0x398, 0x3A4, 0x3A8)},
}
REG = {"0x487ae0": "f", "0x487b40": "i", "0x488620": "curve", "0x488820": "vec"}
_exe = D.load()


def cstr(va):
    try:
        b = D.read(_exe, va, 120)
    except ValueError:
        return None
    s = b.split(b"\0")[0]
    return s.decode("latin1") if s and all(32 <= c < 127 for c in s) else None


def f32(va):
    try:
        return struct.unpack("<f", D.read(_exe, va, 4))[0]
    except ValueError:
        return None


def listing(start, end):
    return [(i.address, i.mnemonic, i.op_str) for i in D.disasm(_exe, start, end)]


def ranges(win):
    st, m = None, {}
    for _, op, a in win:
        if op == "fld":
            mm = re.match(r"dword ptr \[(0x[0-9a-f]+)\]$", a)
            st = f32(int(mm.group(1), 16)) if mm else None
        elif op == "fld1":
            st = 1.0
        elif op == "fldz":
            st = 0.0
        elif op == "fstp":
            if a == "dword ptr [esp + 4]":
                m["max"] = st
            elif a == "dword ptr [esp]":
                m["min"] = st
    return m


def extract(ins, base):
    """[(leaf, offset or None, kind, min, max)] and the stream of events ('G', group name) / ('R', row)."""
    leas = lambda win: [int(m.group(1), 16) for _, op, a in win if op == "lea" and (m := re.match(r"e\w\w, \[%s \+ (0x[0-9a-f]+)\]$" % base, a))]
    last, prev, stream = None, 0, []
    for i, (_, op, a) in enumerate(ins):
        if op == "push" and a.startswith("0x") and 0xB00000 <= int(a, 16) < 0xD80000 and cstr(int(a, 16)):
            last = cstr(int(a, 16))
        if op != "call":
            continue
        if a == "0x56e830":
            stream.append(("G", last))
        elif a in ("0x41f880", "0x4220d0"):
            if a == "0x41f880":
                j = i + 1
                while ins[j][2] not in REG and j < i + 60:
                    j += 1
                win, kind = ins[i + 1:j + 1], REG.get(ins[j][2])
                off = leas(win) or leas(ins[prev:i])[-1:]
            else:
                win, kind = ins[prev:i + 1], "f"
                off = leas(win)[-1:]
            r = ranges(win)
            stream.append(("R", (last, off[0] if off else None, kind, r.get("min"), r.get("max"))))
        prev = i
    return stream


def file_entries():
    ents, g = [], None
    for ln in open(FILE).read().splitlines():
        m = re.match(r"/ChaseCameras/MuscleChaseLowEnd\.params/(.*):$", ln)
        if m:
            g = m.group(1)
            continue
        m = re.match(r"\t'(\d+);(.*?)' = (.*?)(?: \((\S+), (\S+)\))?;$", ln)
        if m:
            ents.append(dict(g=g, idx=m.group(1), leaf=m.group(2), val=m.group(3), mn=m.group(4), mx=m.group(5)))
    prim = [e for e in ents if e["val"].startswith("[") or not any(o["val"].startswith("[") and o["g"] == e["g"] and o["idx"] == e["idx"] and e["leaf"].startswith(o["leaf"] + "_") for o in ents)]
    return prim


def kind_of(e):
    v = e["val"].strip()
    if v.startswith("["):
        return "curve"
    if v in ("true", "false"):
        return "bool"
    return "int" if re.fullmatch(r"-?\d+", v) else "float"


def build():
    prim = file_entries()
    used, picked = set(), []
    cur = []
    groups = sorted({e["g"] for e in prim})

    def consume(row, base=0, force=None):
        leaf, off, kind, mn, mx = row
        free = [e for e in prim if id(e) not in used and e["leaf"] == leaf]
        ok = [e for e in free if e["mn"] is None or mn is None or (abs(float(e["mn"]) - mn) < 1e-3 and abs(float(e["mx"]) - mx) < 1e-3)]
        pool = ok or free
        force = force or ELEVATION.get(off)
        pref = [e for e in pool if e["g"] == force] if force else [e for e in pool if e["g"] in cur]
        pick = (pref or pool)[0]
        used.add(id(pick))
        picked.append((pick, off, base, mn, mx))

    for k, x in extract(listing(MAIN[0], MAIN[1]), MAIN[2]):
        if k == "G":
            cur = [g for g in groups if g.split("/")[-1] == x]
        else:
            consume(x)
    for s, e, reg, base, grp in SUBS:
        for k, x in extract(listing(s, e), reg):
            if k == "R":
                consume(x, base, grp)
    for g, leaf, off in MANUAL:
        pick = [e for e in prim if e["g"] == g and e["leaf"] == leaf and id(e) not in used]
        assert len(pick) == 1, (g, leaf)
        used.add(id(pick[0]))
        picked.append((pick[0], off, None, None, None))
    assert len(used) == len(prim), [(e["g"], e["leaf"]) for e in prim if id(e) not in used]
    rows, prev = [], None
    for e, off, base, mn, mx in picked:
        if base is None:
            o = off
        elif off is None:
            o = (prev[0] + (0x48 if kind_of(prev[1]) == "curve" else 4)) if prev and prev[2] == base else base
        else:
            o = off + base
        prev = (o, e, base)
        rows.append((e, o, mn, mx))
    rows.sort(key=lambda r: r[1])
    return rows


def text(rows):
    out = ["group\tidx\tleaf\toffset\tkind\tmin\tmax"]
    for e, o, mn, mx in rows:
        lo, hi = ("%.7g" % mn, "%.7g" % mx) if mn is not None else (str(e["mn"]), str(e["mx"]))
        out.append("\t".join([e["g"], e["idx"], e["leaf"], "0x%x" % o, kind_of(e), lo, hi]))
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    t = text(build())
    if "--check" in sys.argv:
        if open(OUT).read() != t:
            print("analysis/chase-camera-registry.tsv differs from the extraction")
            sys.exit(1)
    else:
        open(OUT, "w").write(t)
