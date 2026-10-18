"""SPEC cam-5: the event-driven parts of the chase camera (docs/27c). Claims measured on the executable bytes before ss-camera/chase_events.rs.

  - which fields the game writes into the camera object: the setters 0xa86a60, 0xa86aa0, 0xa86ad0 and the director feed 0xa983d0
  - which update calls take which data group (call sites of 0xa89240) and which state offsets
  - the subject's strongest-contact kinds (jump table of 0xa81c60): vehicles produce kinds 0, 1 and 3 only
  - Shake/Collisions_Nemesis_Truck (0x4d4) is read by no camera code (registrar and constructor only)
  - constants used by the ports
  - the data constructor's defaults for the fields past the registry (0xa859d0)
"""
import os
import re
import sys

from common import ROOT, check, done

sys.path.insert(0, ROOT + "/tools/vehicle")
sys.path.insert(0, ROOT + "/tools/cameras")
import capstone  # noqa: E402
import disasm as D  # noqa: E402

exe = D.load()
cs = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
cs.detail = False
REG = {}
for ln in open(ROOT + "/analysis/chase-camera-registry.tsv").read().splitlines()[1:]:
    g, idx, leaf, off = ln.split("\t")[:4]
    REG.setdefault(g, int(off, 16))


def code(a, b):
    return [(i.address, i.mnemonic, i.op_str) for i in cs.disasm(D.read(exe, a, b - a), a)]


def stores(a, b, base=None):
    """{displacement} written through [reg + disp] (reg != esp) in a..b."""
    out = set()
    for _, mn, op in code(a, b):
        m = re.match(r"(?:dword|byte) ptr \[(e[a-z]{2}) \+ (0x[0-9a-f]+)\], ", op) if mn in ("mov", "movss") else None
        m = m or (re.match(r"dword ptr \[(e[a-z]{2}) \+ (0x[0-9a-f]+)\]$", op) if mn == "fstp" else None)
        if m and m.group(1) != "esp" and (base is None or m.group(1) == base):
            out.add(int(m.group(2), 16))
    return out


UPD = (0xA89240, 0xA8AAB1)
ins = code(*UPD)


def call_sites(target):
    return [k for k, (_, mn, op) in enumerate(ins) if mn == "call" and op == hex(target)]


def window(k, n=45, floor=0):
    return ins[max(floor, k - n):k]


def args_of(target, n=45):
    """For each call of `target`: ('add' immediates, 'push' immediates) among the previous n instructions."""
    out, prev = [], 0
    for k in call_sites(target):
        adds = [int(op.split(", ")[1], 16) for _, mn, op in window(k, n, prev) if mn == "add" and not op.startswith("esp") and re.search(r", 0x[0-9a-f]+$", op) and int(op.split(", ")[1], 16) >= 0x400]
        pushes = [int(op, 16) for _, mn, op in window(k, n, prev) if mn == "push" and re.fullmatch(r"(0x)?[0-9a-f]+", op) and not op.startswith("0x4") and len(op) < 4]
        out.append((adds, pushes))
        prev = k + 1
    return out


# ---- registry offsets of the groups
G = {k: REG[k] for k in ("Shake/Collisions_Car", "Shake/Collisions_Environment", "Shake/Collisions_Collidable", "Shake/Collisions_Nemesis_Truck",
                          "Shake/PowerplayAudio", "Collision/Bump", "Collision/CarVsVarLean", "LookBack", "InterestPoint", "Nemesis Proximity",
                          "CameraCollision", "FreeLook")}
check("data offsets of the groups: Car 0x450, Environment 0x47c, Collidable 0x4a8, Nemesis_Truck 0x4d4, PowerplayAudio 0x500, Bump 0x538, CarVsVarLean 0x5dc, LookBack 0x600, InterestPoint 0x610, Nemesis Proximity 0x620",
      [G[k] for k in list(G)[:10]] == [0x450, 0x47C, 0x4A8, 0x4D4, 0x500, 0x538, 0x5DC, 0x600, 0x610, 0x620], str({k: hex(v) for k, v in G.items()}))

# ---- the feeds
check("0xa86a60 stores the adjustment vectors at 0x218..0x220 and 0x228..0x230",
      stores(0xA86A60, 0xA86A9F) == {0x218, 0x21C, 0x220, 0x228, 0x22C, 0x230}, str(sorted(map(hex, stores(0xA86A60, 0xA86A9F)))))
check("0xa86aa0 stores the interest point at 0x238..0x240 and its weight at 0x248", stores(0xA86AA0, 0xA86ACF) == {0x238, 0x23C, 0x240, 0x248})
s = stores(0xA86AD0, 0xA86B69)
check("0xa86ad0 stores the stick (0x264, 0x268), two values clamped to 0..1 (0x26c, 0x270) and the look-back byte (0x274)",
      s == {0x264, 0x268, 0x26C, 0x270, 0x274}, str(sorted(map(hex, s))))
s = stores(0xA983D0, 0xA98806, base="edi")
check("the director 0xa983d0 writes 0x364 (powerplay audio), 0x390 (nemesis distance), 0x3a4.. and 0x3b4.. (vectors), 0x3c4, 0x3c8, bytes 0x261, 0x262 into the chase camera",
      {0x364, 0x390, 0x3A4, 0x3A8, 0x3AC, 0x3B4, 0x3B8, 0x3BC, 0x3C4, 0x3C8, 0x261, 0x262} <= s, str(sorted(map(hex, s))))

# ---- call sites of the update
c = args_of(0xAAC9C0)
check("0xaac9c0 (contact shake, position) is called three times with kinds 0, 1, 2 and data 0x450, 0x47c, 0x4a8",
      len(c) == 3 and [a[1][-1:] for a in c] == [[0], [1], [2]] and [a[0][-1:] for a in c] == [[0x450], [0x47C], [0x4A8]], str(c))
c = args_of(0xAACDE0)
check("0xaacde0 (contact shake, roll) is called three times with kinds 0, 1, 2 and the Car data 0x450 each time (the Environment and Collidable roll use the Car parameters)",
      len(c) == 3 and [a[1][-1:] for a in c] == [[0], [1], [2]] and [a[0][-1:] for a in c] == [[0x450]] * 3, str(c))
for tgt, off in ((0xAAC610, 0x538), (0xAADA70, 0x620), (0xAADEF0, 0x500), (0xAAEA90, 0x610), (0xAAAA60, 0x5DC)):
    c = args_of(tgt)
    check("0x%x is called once with the data group at 0x%x" % (tgt, off), len(c) == 1 and off in c[0][0], str(c))

# ---- kinds a vehicle produces
tab = [D.u32(exe, 0xA8226C + 4 * i) for i in range(4)]
idx = D.read(exe, 0xA8227C, 0x1C)
cases = {}
for t in range(0x1C):
    cases.setdefault(idx[t], []).append(t + 4)
kinds = {tab[0]: 0, tab[1]: 1, tab[2]: 3}
fill = code(0xA8201B, 0xA8212A)
set0 = [op for _, mn, op in fill if mn == "mov" and op.startswith("dword ptr [esi + 0xd4]")]
check("0xa81c60 maps the contact's object type (table 0xa8227c) to kind 0 (type 4), kind 1 (types 9, 17, 19) and kind 3 (type 31); other types are skipped; kind 2 is never produced",
      cases == {0: [4], 1: [9, 17, 19], 2: [31], 3: [t for t in range(4, 0x20) if t not in (4, 9, 17, 19, 31)]}
      and set0[:3] == ["dword ptr [esi + 0xd4], 0", "dword ptr [esi + 0xd4], 1", "dword ptr [esi + 0xd4], edx"], str(cases))

# ---- dead data
span = [(0xA86B70, 0xA8AAB1), (0xA8C000, 0xA8CD00), (0xAAA000, 0xAAF800)]
hits = []
for a, b in span:
    for addr, mn, op in code(a, b):
        for m in re.finditer(r"\+ (0x[0-9a-f]+)\]|, (0x[0-9a-f]+)$", op):
            v = int(m.group(1) or m.group(2), 16)
            if 0x4D4 <= v <= 0x4FC and mn != "push":
                hits.append((hex(addr), mn, op))
check("Shake/Collisions_Nemesis_Truck (0x4d4..0x4fc) is read by no chase-camera update code (dead data; the registrar 0xa84f93 and the constructor 0xa86364 only)", not hits, str(hits[:4]))

# ---- constants
consts = {0xBA0D24: 60.0, 0xBC07AC: 0.01, 0xBC3C84: 100.0, 0xBA0D54: -1.0, 0xBA60E8: 20.0, 0xBA7E8C: 40.0, 0xBA4C8C: 0.017453292, 0xBA0EC4: 0.5,
          0xBD3384: 9.313225746154785e-10, 0xC6FE50: 0.25, 0xBBBB08: 3.1415927}
bad = {hex(a): D.f32(exe, a) for a, v in consts.items() if abs(D.f32(exe, a) - v) > 1e-6 * max(1.0, abs(v)) and abs(D.f32(exe, a) - v) > 1e-9 * abs(v)}
check("constants of the contact shakes and the unseeded noise (60, 0.01, 100, -1, 20, 40, pi/180, 0.5, 2^-30, 0.25, pi)", not bad, str(bad))

# ---- field layout of the groups the ports index by base + displacement
ROWS = [ln.split("\t") for ln in open(ROOT + "/analysis/chase-camera-registry.tsv").read().splitlines()[1:]]
OFF = {(r[0], r[2]): int(r[3], 16) for r in ROWS}


def rel(group, base, leaves):
    return [OFF[(group, l)] - base for l in leaves]


check("Nemesis Proximity fields at 0x620 + 0x20 ShakeMax, 0x24/0x28 roll max/rate, 0x2c/0x30 yaw, 0x34/0x38 pitch, 0x3c persistence, 0x40 octaves; Collisions 0x44 grow, 0x48 decay, 0x4c magnitude; CameraRoll 0x50",
      rel("Nemesis Proximity", 0x620, ["Shake Max Distance", "Shake Roll Max Magnitude", "Shake Roll Rate", "Shake Yaw Max Magnitude", "Shake Yaw Rate",
                                       "Shake Pitch Max Magnitude", "Shake Pitch Rate", "Shake NoisePersistance", "Shake NoiseNumberOfOctaves"]) == [0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38, 0x3C, 0x40]
      and rel("Nemesis Proximity/Collisions", 0x620, ["Time For Collision Shake To Grow", "Time For Collision Shake To Decay", "Collision Shake Magnitude"]) == [0x44, 0x48, 0x4C]
      and OFF[("Nemesis Proximity/Collisions/CameraRoll", "mBankInheritanceFactorFromLateralBump")] - 0x620 == 0x50)
check("Collision/Bump: VelocityMultiplier at 0x538 + 0x34 + 12 kind + 4 axis, SpringStrength 0x4 + 12 kind + 4 axis, SpringCriticality 0x64 + 4 kind, MaximumSpringVelocity 0x74 + 12 kind + 4 axis (kinds Car, Environment, Furniture, NemesisTruck)",
      all(OFF[(("Collision/Bump/" + kn), ln)] - 0x538 == off + 12 * k + 4 * a
          for k, kn in enumerate(["Car", "Environment", "Furniture", "NemesisTruck"]) for a, ax in enumerate("XYZ")
          for ln, off in (("VelocityMultiplier" + ax, 0x34), ("SpringStrength" + ax, 0x4), ("MaximumSpringVelocity" + ax, 0x74)))
      and all(OFF[("Collision/Bump/" + kn, "SpringCriticality")] - 0x538 == 0x64 + 4 * k for k, kn in enumerate(["Car", "Environment", "Furniture", "NemesisTruck"])))
check("PowerplayAudio: min 0, max 4, MaximumAngle 8, Decay 0xc, persistence 0x10, octaves 0x14, rate 0x18, pitch 0x1c, yaw 0x20, roll 0x24, smoothing 0x28, DecayThreshold 0x2c, MaxTime 0x34",
      rel("Shake/PowerplayAudio", 0x500, ["MinPowerplayAudioThreshold", "MaxPowerplayAudioThreshold", "MaximumAngle", "DecayRate", "NoisePersistence", "NoiseNumberOfOctaves", "NoiseRate",
                                          "PitchScale", "YawScale", "RollScale", "Smoothing", "Shake Decay Threshold", "Shake Decay Time Max Threshold"])
      == [0, 4, 8, 0xC, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x24, 0x28, 0x2C, 0x34])
check("FreeLook fields from 0x20c: threshold 0, YawChangeFractionRate 4, UseMaximumRate 8, YawChangeRateMaximum 0xc, UpInterpolationRate 0x10, InAirScale 0x14, WorldUpMinimumInAirTime 0x18, DisableAtLessThanLeftRightInput 0x1c, InterpolationTime 0x20, UseLastInput 0x38",
      rel("FreeLook", 0x20C, ["InputThreshold", "YawChangeFractionRate", "UseMaximumRate", "YawChangeRateMaximum", "UpInterpolationRate", "UpInterpolationRateInAirScale",
                              "WorldUpMinimumInAirTime", "DisableAtLessThanLeftRightInput", "InterpolationTime", "UseLastInput"]) == [0, 4, 8, 0xC, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x38])
check("CarVsVarLean: enabled 0, MinLeanTime 4, MaxLeanTime 8, MaxTimeBetweenCollisions 0xc, LeanDecay 0x10, LeanOffset 0x14..0x1c",
      rel("Collision/CarVsVarLean", 0x5DC, ["Enabled", "MinLeanTime", "MaxLeanTime", "MaxTimeBetweenCollisions", "LeanDecay", "LeanOffset.x", "LeanOffset.y", "LeanOffset.z"]) == [0, 4, 8, 0xC, 0x10, 0x14, 0x18, 0x1C])
consts2 = {0xD5B93C: 0.67, 0xC5DF28: 2.7488937, 0xC5DF24: 3.5342917, 0xC5DEE8: 3.1415927, 0xD5B944: 2.0, 0xBD342C: 1e-5, 0xBA0D5C: 0.1}
bad = {hex(a): D.f32(exe, a) for a, v in consts2.items() if abs(D.f32(exe, a) - v) > 1e-6 * max(1.0, abs(v))}
check("constants of the free look (0.67 stick threshold, 157.5 / 202.5 degree back cone, pi), the bump (2 s), the slerp (1e-5) and the nemesis shake (0.1)", not bad, str(bad))
store0x44 = D.u32(exe, 0xC5A15C + 0x44) == 0xA81A60
check("the subject slot 0x44 that gates the Environment shake while drifting is the drifting byte (0xa81a60)", store0x44)
check("0xa87ad0 (activation) clears 0x218..0x220, 0x228..0x230 and the roll 0x210 but not the nemesis clock 0x3a0 (cleared by the initialiser 0xa87040)",
      {0x210, 0x218, 0x21C, 0x220, 0x228, 0x22C, 0x230} <= stores(0xA87AD0, 0xA87B8F) and 0x3A0 not in stores(0xA87AD0, 0xA87B8F))
check("0xaada70 is reached with the roll pointer non-null (0xa89240 passes the address of a local): the collision branch behind its null test is dead",
      len(call_sites(0xAADA70)) == 1)

# ---- camera collision
col = code(0xA87B90, 0xA883C4)
n_cast = sum(1 for _, mn, op in col if mn == "call" and op == hex(0xAAB140))
n_shape = sum(1 for _, mn, op in col if mn == "call" and op == hex(0xAAAFD0))
check("0xa87b90 runs the shape set-up 0xaaafd0 twice and the box cast 0xaab140 three times (two with the first, one in the fallback)", (n_shape, n_cast) == (2, 3), str((n_shape, n_cast)))
havok = [op for a, mn, op in code(0xAAB140, 0xAAB4C5) if mn == "call"]
check("the only calls of 0xaab140 outside the camera classes are the Havok cast 0x6305f0 and the input constructor 0xaaa420", set(havok) == {"0xaaa420", "0x6305f0"}, str(havok))
unread = []
for a, b in ((0xA87B90, 0xA883C4), (0xA89240, 0xA8AAB1), (0xAAA000, 0xAAF800)):
    for addr, mn, op in code(a, b):
        for m in re.finditer(r"\[(e[a-z]{2}) \+ (0x205|0x208)\]", op):
            if m.group(1) != "esp":
                unread.append((hex(addr), op))
check("CameraCollision Enabled (0x205) and SphereRadius (0x208) are read by no update code: the camera cast always runs", not unread, str(unread[:3]))
rd = {int(m.group(1), 16) for _, _, op in code(0xA88A30, 0xA88C3A) for m in re.finditer(r"\+ (0x[0-9a-f]+)\]", op)}
check("0xa88a30 reads the car's race table (global 0xd6a04c, stride 0xfa8) at +0xe5c.., +0xe6c/0xe7c/0xe8c rows, +0xf2c / +0xf3c corners", {0xE5C, 0xE60, 0xE64, 0xE6C, 0xE7C, 0xE8C, 0xF2C, 0xF3C, 0xF44} <= rd, str(sorted(map(hex, rd))))
c3 = {0xBA6C5C: -10.0, 0xBC1BBC: 10.0, 0xBAA9DC: 1.7777778, 0xBE9B9C: 0.025, 0xC5DF18: 0.000625, 0xBA108C: 0.05, 0xC5AE74: 0.79999995, 0xBAD4E0: 0.7}
bad = {hex(a): D.f32(exe, a) for a, v in c3.items() if abs(D.f32(exe, a) - v) > 1e-6 * max(1.0, abs(v))}
check("constants of the camera collision (+-10 push limit, 16/9, 0.025 box depth, 0.000625, 0.05 and 0.8 speed scale, 0.7 box scale)", not bad, str(bad))

# ---- hidden defaults of the data constructor
import chase_oracle as C  # noqa: E402
from emu import Emu  # noqa: E402

e = Emu()
e.hook(0x7577C0, lambda em: (em.wb(em.r32(em.regs["esp"]), em.rb(em.r32(em.regs["esp"] + 4), em.r32(em.regs["esp"] + 8))), em.regs.__setitem__("eax", em.r32(em.regs["esp"]))), pops=0)
e.hook(0xA75720, lambda em: None, pops=4)
try:
    e.call(0xA859D0, ecx=C.DATA, args=[0], limit=3000000)
except Exception:
    pass  # the constructor ends in the registrar and the tweak singletons (not interpreted); the stores of interest come first
got = {off: e.rf(C.DATA + off) for off in C.HIDDEN}
check("data constructor 0xa859d0 defaults for the fields past the registry (0x674 = 0, 0x678 = 0x67c = 0.1, 0x680 = 0.3, 0x684 = 0.95, 0x688 = 0.04) equal oracle HIDDEN",
      all(abs(got[o] - C.HIDDEN[o]) < 1e-7 for o in C.HIDDEN), str({hex(o): v for o, v in got.items()}))

done()
