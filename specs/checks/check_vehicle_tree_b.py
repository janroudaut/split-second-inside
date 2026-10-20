"""SPEC phys-4: tree B (/Vehicles/Handling/Default) has no reader; the 32 collision layers have names; cRejectRaycastChassisListener role.

  (a) Only two of the 612 settings are named by strings of the exe (full paths); each is bound once by a tweak registration thunk (0x487ae0)
      whose float storage is never read. Nothing else in the code names the tree.
  (b) The exe holds the 32-name layer enum as a pointer table at 0xd37308 (id = index). The names are checked against the layer table replayed
      by check_physics_rest.py (0x7da200) and against the seven flag names.
  (c) cRejectRaycastChassisListener::collidableAddedCallback (0x8c4c00) rejects the chassis's own collidable from the wheel-ray phantom (layer 8).
"""
import contextlib
import io
import os
import re
import struct
from common import GAME, ROOT, check, done, out_walk

exe = open(GAME + "/SplitSecond.exe", "rb").read()


def off(va):
    if va >= 0xCF5000:
        return va - 0xCF5000 + 0x8F5000
    if va >= 0xB9B000:
        return va - 0xB9B000 + 0x79B000
    return va - 0x401000 + 0x1000


def u32(va):
    return struct.unpack_from("<I", exe, off(va))[0]


def f32(va):
    return struct.unpack_from("<f", exe, off(va))[0]


def cstr(va):
    o = off(va)
    return exe[o:exe.index(b"\0", o)].decode("latin1")


def at(va, hexbytes):
    b = bytes.fromhex(hexbytes)
    return exe[off(va):off(va) + len(b)] == b


TEXT = exe[0x1000:0x1000 + 0x799F91]


def text_refs(lo, hi):
    """VAs in .text where a 32-bit immediate or displacement falls in [lo, hi]."""
    return [0x401000 + i for i in range(len(TEXT) - 3) if lo <= struct.unpack_from("<I", TEXT, i)[0] <= hi]


# ---- (a) tree B ----
B = open(ROOT + "/out/resident/_unnamed/90cdaf0b.txt", encoding="latin1").read()
groups = re.findall(r"^/(\S.*):$", B, re.M)
settings = re.findall(r"^\t.+ = .+;$", B, re.M)
quoted = [x for x in settings if x.startswith("\t'")]
unquoted = sorted({x.split(" = ")[0].strip() for x in settings if not x.startswith("\t'")})
check("tree B (hash 90cdaf0b) has 64 groups and 629 settings: 612 with a quoted name plus 17 unquoted (16 'Likelihood', 1 'ForcedPSTimer')",
      len(groups) == 64 and len(settings) == 629 and len(quoted) == 612 and unquoted == ["ForcedPSTimer", "Likelihood"] and len(settings) - len(quoted) == 17,
      f"{len(groups)}/{len(settings)}/{len(quoted)}")

full = [m.start() for m in re.finditer(rb"Vehicles/Handling/Default", exe)]
names = [exe[o:exe.index(b"\0", o)].decode() for o in full]
check("exactly two strings of the exe start with 'Vehicles/Handling/Default' (both under Mods/AreaOfEffect)",
      len(full) == 2 and all(n.startswith("Vehicles/Handling/Default/Mods/AreaOfEffect/") for n in names), names)
check("no other string of the exe mentions 'Handling/Default' or a '/Mods/' path",
      len(re.findall(rb"Handling/Default", exe)) == 2 and len(re.findall(rb"/Mods/", exe)) == 2)
hdrs = []
for dp, _d, fs in out_walk(ROOT + "/out"):
    for f in fs:
        if f.endswith(".txt"):
            h = open(os.path.join(dp, f), "rb").read(60)
            if h.startswith(b"!directory: /Vehicles/Handling/"):
                hdrs.append(h.split(b"\n")[0][len(b"!directory: /Vehicles/Handling/"):].decode().strip())
check("/Vehicles/Handling holds 34 headers: Default, Tuning/Default and 32 per-vehicle ones (Truck_03 twice)",
      len(hdrs) == 34 and hdrs.count("Truck_03") == 2 and "Tuning/Default" in hdrs and hdrs.count("Default") == 1, len(hdrs))
check("the file hash 0x90cdaf0b does not occur in the exe (the path is not hard-coded as a hash either)", struct.pack("<I", 0x90CDAF0B) not in exe)

# leaf: (name VA, float storage, handle word, range max, value in the file)
REG = {"Time limit for Crash and Impulse": (0xC23438, 0xD40FD4, 0xD40FD8, 5.0, 0.5),
       "Impulse effect at boundary": (0xC23488, 0xD40FDC, 0xD40FE0, 1.0, 0.6)}
for leaf, (name_va, store, handle, mx, filev) in REG.items():
    m = re.search(r"^\t'?" + re.escape(leaf) + r"'? = ([\d.-]+) \(0\.0, ([\d.]+)\);$", B, re.M)
    pat = b"\x68" + struct.pack("<I", store) + b"\x68" + struct.pack("<I", name_va) + b"\xe8"
    p = exe.find(pat)
    tgt = None if p < 0 else 0x401000 + p - 0x1000 + len(pat) + 4 + struct.unpack_from("<i", exe, p + len(pat))[0]
    check(f"'{leaf}': one registration (push storage {store:#x}, push name, call 0x487ae0, handle stored in {handle:#x}); path string matches; range max {mx} equals the file's",
          cstr(name_va) == "Vehicles/Handling/Default/Mods/AreaOfEffect/" + leaf and m and float(m.group(2)) == mx
          and tgt == 0x487AE0 and exe.count(pat) == 1 and exe.find(b"\xa3" + struct.pack("<I", handle), p, p + 40) > 0, tgt and hex(tgt))
    check(f"'{leaf}': storage {store:#x} and handle {handle:#x} have a single code reference each (the registration), so the value is never read",
          len(text_refs(store, store + 3)) == 1 and len(text_refs(handle, handle + 3)) == 1, [hex(x) for x in text_refs(store, handle + 3)])
    check(f"'{leaf}': compiled initial value {f32(store)} differs from the file's {filev}", abs(f32(store) - filev) > 0.1 and float(m.group(1)) == filev, f32(store))
check("no pointer in .rdata/.data reaches the four words 0xd40fd4..0xd40fe0 (no table, no indirect reader)",
      all(struct.pack("<I", a) not in exe[0x79B000:0x965000] for a in (0xD40FD4, 0xD40FD8, 0xD40FDC, 0xD40FE0)))

# ---- (b) layer names ----
TABLE = 0xD37308
LAYERS = [cstr(u32(TABLE + 4 * i)) for i in range(32)]
check("pointer table at 0xd37308: 32 layer names, followed by the next table (particle task names) at 0xd37388",
      all(re.fullmatch(r"[A-Za-z_0-9]+", n) for n in LAYERS) and cstr(u32(0xD37388)) == "Particles Update", LAYERS[:3])
check("the two placeholder entries sit at ids 21 and 25 ('__unused_enum_entry_N__' carries its own index)",
      [i for i, n in enumerate(LAYERS) if n.startswith("__unused")] == [21, 25] and LAYERS[21] == "__unused_enum_entry_21__" and LAYERS[25] == "__unused_enum_entry_25__")

src = open(os.path.join(ROOT, "specs/checks/check_physics_rest.py")).read().rsplit("\ndone()", 1)[0]
g = {"__name__": "replay"}
with contextlib.redirect_stdout(io.StringIO()):
    exec(compile(src, "check_physics_rest.py", "exec"), g)
TAB = g["TAB"]
only0 = [i for i in range(32) if TAB[i] == 1]
check("the layers that collide with layer 0 only (replay of 0x7da200) are exactly the three named NON_COLLIDABLE",
      only0 == [i for i, n in enumerate(LAYERS) if "NON_COLLIDABLE" in n] == [1, 18, 20], only0)
check("layer 0, DONT_ASSIGN_TO_ANYTHING, is the layer that collides with all 32", LAYERS[0] == "DONT_ASSIGN_TO_ANYTHING" and TAB[0] == 0xFFFFFFFF)
flag_layers = {2: "COLLIDABLE_RIGIDBODIES", 7: "DYNAMIC_CAR_PART", 11: "AREA_OF_EFFECT", 16: "DEBRIS_COLLIDABLE"}
check("the layers used by the seven flag tweaks (furniture 2, dynamic part 7, area-of-effect 11, debris 16) carry matching names",
      all(LAYERS[k] == v for k, v in flag_layers.items()), {k: LAYERS[k] for k in flag_layers})
mat = [list(map(int, l.split("\t"))) for l in open(ROOT + "/analysis/collision-type-matrix.tsv").read().splitlines() if l.strip()]
chassis = {3: "CAR_VS_ENV_SKIN", 6: "CAR_CORE_SKIN", 26: "CRASHINGCAR_VS_ENV_SKIN"}
same = all(mat[a][c] == mat[3][c] for a in chassis for c in (9, 19, 24)) and mat[3][31] == mat[26][31] == 9 and mat[6][31] == 0
check("layers 3, 6, 26 (identical type rows against 9, 19, 24; 31 only for 3 and 26) are the three chassis-skin layers", same and all(LAYERS[k] == v for k, v in chassis.items()), same)
check("layers 4/6 meet as type 1 (CAR_VS_CAR_SKIN / CAR_CORE_SKIN) and 31 is the nemesis-truck skin that gives type 9 against 3 and 26",
      mat[4][6] == 1 and LAYERS[4] == "CAR_VS_CAR_SKIN" and mat[3][31] == mat[26][31] == 9 and LAYERS[31] == "NEMESIS_TRUCKS_VS_CAR_SKIN")
used = [i for i in range(32) if any(mat[i])]
check("the 15 layers of the type matrix all have a real name; layers 8, 21 and 25 never appear in it",
      used == [2, 3, 4, 5, 6, 7, 9, 16, 17, 19, 24, 26, 27, 28, 31] and not any(LAYERS[i].startswith("__") for i in used) and not any(mat[8]), used)
check("the enum table has no code reader (no reference to any of its 32 slots in .text)", not text_refs(TABLE, TABLE + 0x7F))

# ---- (c) cRejectRaycastChassisListener ----
VT = [l.split("\t") for l in open(ROOT + "/analysis/physics-vtables.tsv").read().splitlines()]
slot0 = {r[1]: r[3].split()[0] for r in VT if r[0].startswith("cRejectRaycastChassisListener")}
check("the vehicle and keyframed-truck variants share slot 0 of their listener vtable (0xc35f84, 0xc23e34): 0x8c4c00",
      slot0.get("0xc35f84") == slot0.get("0xc23e34") == "8c4c00" and u32(0xC35F84) == 0x8C4C00 and u32(0xC23E34) == 0x8C4C00)
check("0x8c4c00 = 'if (event.collidable == this.chassisCollidable) event.accept = 1': compare [event+4] with [this+4], store 1 at [event+8]",
      at(0x8C4C00, "8b4424048b50043b510475" "07c7400801000000c20400"))
check("vehicle 0x8c5af0: filter info [+0x1c8] = 8, phantom alloc 0xd0 + ctor 0x6307c0, listener field [+0x37c] = chassis body [+0x584] + 0x10, add listener 0x642a80, add phantom 0x62afb0",
      at(0x8C5B17, "c786c801000008000000") and at(0x8C5BC5, "6a3168d0000000") and at(0x8C5BF3, "e8c8abd6ff")
      and at(0x8C5C04, "8b8a8405000083c110") and at(0x8C5C1D, "898e7c030000") and at(0x8C5C32, "e849ced7ff") and at(0x8C5C41, "e86a53d6ff"))
check("keyframed truck 0x82fb60: same with filter info 8, chassis body [+0x330] + 0x10 stored at [+0x13c], phantom at [+0]",
      at(0x82FB85, "6a3168d0000000") and at(0x82FB9D, "6a08") and at(0x82FBB0, "e80b0ce0ff") and at(0x82FBB5, "8b96300300008" "3c210")
      and at(0x82FBD0, "89963c010000") and at(0x82FBE5, "e8962ee1ff") and at(0x82FBF1, "e8bab3dfff"))
check("layer 8 (filter info of both phantoms) is CARWHEELS", LAYERS[8] == "CARWHEELS")
cos_va = 0xD487A8
check("the 'non vertical surface' rejection is elsewhere: tweak MGF/CarWheelRaycasts/RejectWheelRaycastWithNonVerticalSurfacesCosLimit (default 0.35) is read only at 0x8c604e (in 0x8c5c60)",
      cstr(0xC35FA0).endswith("RejectWheelRaycastWithNonVerticalSurfacesCosLimit") and abs(f32(cos_va) - 0.35) < 1e-6 and text_refs(cos_va, cos_va + 3) == [0x8C604E, 0xB8B35F],
      [hex(x) for x in text_refs(cos_va, cos_va + 3)])
check("0x8c604a..0x8c6059: movss xmm0,[0xd487a8]; comiss xmm0,[esi-0x10]; jbe +0x5f (the hit is kept when the limit is not above the field)",
      at(0x8C604A, "f30f1005a8874d00".replace("4d00", "d400")) and at(0x8C6055, "0f2f46f0765f"))
done()
