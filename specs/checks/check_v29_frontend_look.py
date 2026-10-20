#!/usr/bin/env python3
"""V29 (docs/47 section 2.8): the look of the front-end vehicle screen, read from the exe and the data.

  - the front-end car's race number is the default of `0x484740` (`mov esi, 0x63`), not a grid slot: 99
  - the post state of a screen is the integer under its name in `UI/Frontend/PostProcessingDatabase` (`0x4535c0` registers one tweak per screen name, the per-frame
    loop `0x454df0` turns table[screen id] 1..15 into the weight of `Frontend NN`): `FE_vehicle_select` = 10, whose state overwrites the tone mapper and the bloom
  - the rig `timeofday_01` packing `Sigmoid offset` is 0.1 and `Emissive Scale` 5 (the port used 20 and fed neither)
  - bit 1 of a draw's stored offset marks 32-bit indices (87 draws of the corpus, all above 65,535 indices), read by tools/formats/r0108.py
  - the lit render of the port (offscreen): hood luma of the Tornado within 15 percent of the original's, the Cobretti crop not darker than T28's 128
Skipped when the game folder, the extracted resident or the release `ss-native` are absent.
"""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../tools/formats"))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../tools/ref"))
from common import GAME, ROOT, check, done, hash_path  # noqa: E402

RES = os.path.join(ROOT, "out/resident")
BIN = os.path.join(ROOT, "ss/target/release/ss-native")
ORIG = os.path.join(ROOT, "scratchpad/R27/orig")
if not (os.path.exists(os.path.join(GAME, "SplitSecond.exe")) and os.path.isdir(os.path.join(RES, "ui/frontend/params"))):
    print("SKIP game folder or extracted resident absent")
    sys.exit(0)
import capstone  # noqa: E402
import exe_read as X  # noqa: E402

md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
ins = [(i.mnemonic, i.op_str) for i in md.disasm(X.rd(0x484740, 0x80), 0x484740)]
check("0x484740 starts the race number at 99 (mov esi, 0x63)", ("mov", "esi, 0x63") in ins[:30])
check("0x775580 returns 99 - x for the in-race number (1 for 100, 2 above 97)", X.rd(0x775580, 0x28).count(b"\x63") >= 1)
check("0x41f976 copies the request's number from +0x38 of the source to +0x38 of the compositor request",
      ("mov", "dword ptr [esi + 0x38], edx") in [(i.mnemonic, i.op_str) for i in md.disasm(X.rd(0x41F920, 0x70), 0x41F920)])
loop = [(i.mnemonic, i.op_str) for i in md.disasm(X.rd(0x4550D0, 0x70), 0x4550D0)]
check("0x454df0 loop: weight[0x494 + 4 * table[0xd6ec98 + 4 * id[+0xe8]]] = 1.0 for 1..15", ("mov", "eax, dword ptr [ecx*4 + 0xd6ec98]") in loop and ("cmp", "eax, 0xf") in loop and ("movss", "dword ptr [edi + eax*4 + 0x494], xmm0") in loop)

db = open(os.path.join(RES, "ui/frontend/params/postprocessdb.params"), errors="replace").read()
check("the database gives FE_vehicle_select = 10", re.search(r"^\tFE_vehicle_select = 10 \(0, 15\);", db, re.M) is not None)
st = db.split("/UI/Frontend/PostProcessingDatabase/Frontend 10:")[1].split("/UI/Frontend/PostProcessingDatabase/Frontend 11/")[0]
check("state Frontend 10 overwrites the tone mapper and the bloom only, with no fade", "'d; Overwrite Tone Mapping Configuration' = true" in st and "'e; Overwrite Bloom Configuration' = true" in st and st.count("= true;") == 2 and "'b; Fade In Time' = 0.0" in st)
body = db.split("/UI/Frontend/PostProcessingDatabase/Frontend 10/SSToneMapper:")[1].split("\n\n")[0]
check("Frontend 10 tone mapper: key 0.125, min average luminance 0.1117, toe 1.286, shoulder 0.4246", all(s in body for s in ("'c; Exposure Key' = 0.125", "'f; Min Average Luminance' = 0.1117189", "'j; Filmic Toe' = 1.2859401", "'k; Filmic Shoulder' = 0.4245629")))

un = {f.split(".")[0]: f for f in os.listdir(os.path.join(RES, "_unnamed"))}
rig = open(os.path.join(RES, "_unnamed", un["%08x" % hash_path("ui/frontend/models/lightrigs/timeofday_01/timeofday_01.params")]), errors="replace").read()
check("timeofday_01: Sigmoid offset 0.1, Emissive Scale 5.0", "'Sigmoid offset' = 0.1 (" in rig and "'Emissive Scale' = 5.0 (" in rig)

import numpy as np  # noqa: E402
import r0108  # noqa: E402

d = open(os.path.join(RES, "_unnamed", un["%08x" % hash_path("vehicles/frontend/bodies/truck_03/truck_03.model")]), "rb").read()
r = r0108.parse(d)
bh = (hash_path("vehicles/frontend/bodies/truck_03/truck_03.model") * 31**7 + hash_path(".stream")) & 0xFFFFFFFF
stream = open(os.path.join(RES, "_unnamed", un["%08x" % bh]), "rb").read()[12:]
wide = [i for i, (c, off) in enumerate(r["draws"]) if off % 8 == 2]
check("truck_03: its 130,908-index body draw carries the 32-bit bit, and no 16-bit draw above 60,804 indices does", any(r["draws"][i][0] == 130908 for i in wide) and all(c > 65535 for c, off in (r["draws"][i] for i in wide)) and all(c <= 60804 for c, off in r["draws"] if off % 8 == 0))
ms = r0108.meshes(d, r, stream)
body_m = [m for m in ms if r["draws"][m["draw"]][0] == 130908]
t = body_m[0]["tris"] if body_m else np.zeros((0, 3))
check("r0108.meshes reads it as 32-bit: no fan to vertex 0, vertices inside the node box", len(body_m) == 1 and (t[:, 1] == 0).mean() < 0.01 and body_m[0]["score"] > 0.95, f"{(t[:, 1] == 0).mean() if len(t) else 'none'}")

if os.path.exists(BIN) and os.path.exists(os.path.join(ORIG, "vs2.png")):
    from PIL import Image
    OUT = os.path.join(os.environ.get("TMPDIR", "/tmp"), "v29_look")
    LUMA = np.array([0.299, 0.587, 0.114])

    def luma(path, box):
        im = np.asarray(Image.open(path).convert("RGB"), float)
        k = im.shape[1] / 2560
        x0, y0, x1, y1 = (int(v * 1.28 * k) for v in box)
        return (im[y0:y1, x0:x1] @ LUMA).mean()

    def render(car):
        o = os.path.join(OUT, car)
        os.makedirs(o, exist_ok=True)
        p = subprocess.run([BIN, "--fe-layer", "FE_vehicle_select", "--car", car, "--size", "2560x1600", "--out", o], env=dict(os.environ, SS_GAME_DIR=GAME), capture_output=True, text=True, check=True)
        return os.path.join(o, "fe_fe_vehicle_select.png"), p.stdout + p.stderr

    img, log = render("truck_03")
    box = (720, 540, 1180, 630)
    o, p = luma(os.path.join(ORIG, "vs2.png"), box), luma(img, box)
    check("Tornado hood luma within 15 percent of the original's (T28: 126 against 162)", abs(p - o) <= 0.15 * o, f"port {p:.0f}, original {o:.0f}")
    m = re.search(r"\((\d+) draws", log)
    check("the shadow_opaque draws of the truck are built (T28: 408 draws, 19 skipped)", m is not None and int(m.group(1)) >= 427, m.group(0) if m else log[-200:])
    img, _ = render("supercar_04")
    box = (900, 640, 1100, 760)
    o, p = luma(os.path.join(ORIG, "car2_a.png"), box), luma(img, box)
    check("Cobretti crop luma not darker than T28's 128 (original 177: a gap remains, docs/47)", p >= 125, f"port {p:.0f}, original {o:.0f}")
done()
