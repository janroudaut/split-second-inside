#!/usr/bin/env python3
"""B5 (docs/47 section 2.6, docs/43): the live 3D front-end: where the exe takes the menu light rig, the animation update of the models, the textures of the
podium car, and the glass shards' pass.

  - `0x4630f0` passes `timeofday_01` and `Resident(noassert)|UI/Frontend/Models` to the environment constructor `0x88bf20`, which reaches the file-name format
    `%sLightRigs/%s/%s.params` (`0x84d750`) through `0x8276f0` and `0x851930`; the file `ui/frontend/models/lightrigs/timeofday_01/timeofday_01.params` and its
    five siblings (`.lights .fxc .shaders .shaderinst .textures`) are in resident.ark; the rig is dim (sun diffuse ramp 0.04 to 0.5, no sky file)
  - the runtime model constructor `0x45c610` copies animAxis, animSpeed, oscillator, arcAngle from the map model (`+0x15c .. +0x168`) to `+0x98 .. +0xa4`; the update `0x45bdd0`
    scales the phase by `dt * 30`, wraps it at 2 pi (spin) or at `4 * arcAngle` (oscillator), and calls the x, y or z rotation builders `0x577190`, `0x577200`, `0x577360`
  - the animated models of the map: 3,922 with animAxis 1 to 3, 3,921 spinning `FE_glass_*` shards and one oscillating poster
  - the glass shards' draws are keyed `ss_water` (CRC-32 `a54b25b6`), a pass without render-state setter
  - the 21 textures a front-end car body asks for and its own banks lack are in `vehicles/generic/textures/generic.textures`
  - Rust tests, wasm32 build, `forbid(unsafe_code)`
"""
import os
import re
import subprocess
import sys
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import GAME, ROOT, check, done, hash_path  # noqa: E402

RES = os.path.join(ROOT, "out/resident")
if not os.path.exists(os.path.join(GAME, "SplitSecond.exe")) or not os.path.exists(os.path.join(RES, "ui/frontend/frontendmapv2.xml")):
    print("SKIP game folder or extracted resident absent")
    sys.exit(0)

sys.path.insert(0, os.path.join(ROOT, "tools/ref"))
import capstone  # noqa: E402
import exe_read as X  # noqa: E402

md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
ins = list(md.disasm(X.rd(0x4630f0, 0x30), 0x4630f0))
pushes = [int(i.op_str, 16) for i in ins if i.mnemonic == "push" and i.op_str.startswith("0x")][:4]
call = next(i for i in ins if i.mnemonic == "call")
check("0x4630f0 pushes 'timeofday_01' and 'Resident(noassert)|UI/Frontend/Models' and calls 0x88bf20", (X.cstr(pushes[0]), X.cstr(pushes[3]), int(call.op_str, 16)) == ("timeofday_01", "Resident(noassert)|UI/Frontend/Models", 0x88BF20), pushes)

def fn_calls(start, size):
    return {int(i.op_str, 16) for i in md.disasm(X.rd(start, size), start) if i.mnemonic == "call" and i.op_str.startswith("0x")}


rows = {int(a, 16): int(s) for a, _, s in (l.split("\t")[:3] for l in open(os.path.join(ROOT, "analysis/functions.tsv")).read().splitlines()[1:])}
chain = [0x88BF20, 0x8276F0, 0x851930, 0x84D750]
check("0x88bf20 reaches 0x84d750 through 0x8276f0 and 0x851930", all(b in fn_calls(a, rows[a]) for a, b in zip(chain, chain[1:])), [hex(c) for c in chain])
fmt = "%sLightRigs/%s/%s.params"
check("0x84d750 formats '%sLightRigs/%s/%s.params'", fmt.encode() in open(os.path.join(GAME, "SplitSecond.exe"), "rb").read() and 0x84D750 in {i.address for i in md.disasm(X.rd(0x84D750, 0x40), 0x84D750)} and any(X.cstr(int(i.op_str, 16)) == fmt for i in md.disasm(X.rd(0x84D750, rows[0x84D750]), 0x84D750) if i.mnemonic == "push" and i.op_str.startswith("0xc")))

unnamed = {f.split(".")[0]: f for f in os.listdir(os.path.join(RES, "_unnamed"))}
base = "ui/frontend/models/lightrigs/timeofday_01/timeofday_01"
have = [e for e in ("params", "lights", "fxc", "shaders", "shaderinst", "textures") if "%08x" % hash_path(f"{base}.{e}") in unnamed]
check("timeofday_01 rig files (.params .lights .fxc .shaders .shaderinst .textures) are in resident.ark under ui/frontend/models/lightrigs", len(have) == 6, have)
text = open(os.path.join(RES, "_unnamed", unnamed["%08x" % hash_path(base + ".params")]), errors="replace").read()
val = lambda g, k: float(re.search(r"^/Lighting/%s:\n(?:.*\n)*?\t'?%s'? = (-?[\d.]+)" % (g, k), text, re.M).group(1))
check("the rig's sun: rotation -0.3846, elevation 0.6591, diffuse ramp top 0.5 (blue)", (val("sun", "rotation"), val("sun", "elevation"), val("sun/diffuse", "5_b")) == (-0.3845999, 0.6590999, 0.5))
check("the rig's Sky group has an empty Filename (no dome)", "/Lighting/Sky:\n\tHeight = 0.0 (-100.0, 100.0);\n\tRotation = 0.0 (0.0, 360.0);\n\tFilename = ;" in text)

# runtime model constructor and update
ctor = [(i.mnemonic, i.op_str) for i in md.disasm(X.rd(0x45C610, 0x1D0), 0x45C610)]
want = [("mov", "ecx, dword ptr [ebp + 0x15c]"), ("mov", "dword ptr [esi + 0x98], ecx"), ("fld", "dword ptr [ebp + 0x160]"), ("fstp", "dword ptr [esi + 0x9c]"), ("mov", "dl, byte ptr [ebp + 0x164]"), ("mov", "byte ptr [esi + 0xa0], dl"), ("fld", "dword ptr [ebp + 0x168]"), ("fstp", "dword ptr [esi + 0xa4]")]
it = iter(ctor)
check("0x45c610 copies animAxis, animSpeed, oscillator, arcAngle from +0x15c/+0x160/+0x164/+0x168 to +0x98/+0x9c/+0xa0/+0xa4", all(any(w == x for x in it) for w in want))
upd = list(md.disasm(X.rd(0x45BDD0, 0x240), 0x45BDD0))
txt = "\n".join(f"{i.mnemonic} {i.op_str}" for i in upd)
f = lambda va: X.f32(va)
consts = [f(0xBA4C8C), f(0xC2382C), f(0xBA38DC), f(0xBA0C10), f(0xBAba60)]
check("0x45bdd0: degrees to radians 0.017453, period factor 4, 30 per second, 2 pi, pi/2", [round(c, 5) for c in consts] == [0.01745, 4.0, 30.0, 6.28319, 1.5708], consts)
check("0x45bdd0 reads +0x98 axis, +0xa0 oscillator, +0xa4 arc, +0x9c speed, accumulates +0xac, takes sin, calls the three rotation builders", all(s in txt for s in ["dword ptr [esi + 0x98]", "byte ptr [esi + 0xa0], 0", "dword ptr [esi + 0xa4]", "dword ptr [esi + 0x9c]", "dword ptr [esi + 0xac], xmm0", "fsin", "call 0x577190", "call 0x577200", "call 0x577360"]))

xml = open(os.path.join(RES, "ui/frontend/frontendmapv2.xml"), encoding="latin1").read()
models = re.findall(r"<Model [^>]*>", xml)
anim = [m for m in models if re.search(r'animAxis="[1-9]', m)]
osc = [m for m in anim if 'oscillator="true"' in m]
check("animated map models: 3,922 with animAxis 1 to 3; 3,921 spin and are FE_glass_*, the one oscillator is FE_Asset_EpisodeSelectPoster (axis 1, arc 1.5)", len(anim) == 3922 and len(osc) == 1 and 'fileName="FE_Asset_EpisodeSelectPoster" animAxis="1"' in osc[0] and all('fileName="FE_glass_' in m for m in anim if m not in osc) and {re.search(r'animAxis="(\d)"', m).group(1) for m in anim} == {"1", "2", "3"}, len(anim))
check("the pass key of ss_water is the exe's CRC-32 without final inversion, a54b25b6", zlib.crc32(b"ss_water") ^ 0xFFFFFFFF == 0xA54B25B6)

# the car's textures
miss = [int(h, 16) for h in "3de9cb82 a25ab8e2 3531f963 d41a09fe e755b506 90ae2e12 f11161f4 1899ccfa 74b75231 6c3ea42d 52882929 3145feb5 3d1929d4 c846d281 604f6ffd a1f33721 8663ad74 54e89787 7d98bad0 586af0bd 7506bad1".split()]
gen = "%08x" % hash_path("vehicles/generic/textures/generic.textures")
d = open(os.path.join(RES, "_unnamed", unnamed[gen]), "rb").read()
import struct  # noqa: E402

n = struct.unpack_from("<I", d, 0x10)[0]
hs = {struct.unpack_from("<I", d, 0x28 + 0x40 * k + 4)[0] for k in range(n)}
own = open(os.path.join(RES, "_unnamed", unnamed["%08x" % hash_path("vehicles/frontend/bodies/musclecar_01/musclecar_01.textures")]), "rb").read()
no = struct.unpack_from("<I", own, 0x10)[0]
ohs = {struct.unpack_from("<I", own, 0x28 + 0x40 * k + 4)[0] for k in range(no)}
check("the 21 textures of the front-end Musclecar_01 body found in no bank of its own are in vehicles/generic/textures/generic.textures (56 entries, 2d3117e6)", gen == "2d3117e6" and n == 56 and set(miss) <= hs, (gen, n, len(set(miss) & hs)))

env = dict(os.environ, CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "--release", "-j", "3", "-p", "ss-sandbox", "--lib", "frontend3d"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test -p ss-sandbox frontend3d passes (spin, oscillator, rotation)", r.returncode == 0 and re.search(r"test result: ok\. [3-9] passed", r.stdout) is not None, (r.stdout[-120:] + r.stderr[-120:]).replace("\n", " | "))
for pkg in ("ss-sandbox", "ss-frontend"):
    r = subprocess.run(["cargo", "check", "-j", "3", "--target", "wasm32-unknown-unknown", "-p", pkg], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check(f"wasm32 builds {pkg}", r.returncode == 0, r.stderr[-150:])
srcs = [os.path.join(ROOT, "ss", p) for p in ("ss-sandbox/src/frontend3d.rs", "ss-sandbox/src/menu.rs", "ss-sandbox/src/rig.rs")]
check("the touched modules have no unsafe", all("unsafe" not in open(s).read().replace("forbid(unsafe_code)", "") for s in srcs))
done()
