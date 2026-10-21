"""SPEC hud-1: the in-race HUD (docs/43): `ss-hud`, `ss-gfx-vm` render.rs, `ss-render` overlay.rs, `ss-sandbox` hud.rs.

Claims, compared with the `FIG` lines of `cargo test -p ss-hud`:
  1. The font library and texture bank names hash into resident.ark (h*31) and the five HUD movies are present.
  2. $HudFontB / $HudFontA are fonts 17 / 20 of gfxfontlib (found in the Rust test through the text it draws: no missing glyph).
  3. Infobar texts, glow filters, power ring and the bright-core box of the position block are the figures of the doc.
  4. The DICT key hash (lookup2, lower-cased key, seed of the header) matches 444 of the 488 TEXT_ keys of the exe.
  5. Repository rules: forbid unsafe, no I/O in ss-hud, wasm32 builds, docs/43 in the README and sidebar, annex row.
"""
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done
import levelark as la

rd = lambda p: open(os.path.join(ROOT, p)).read()
sys.path.insert(0, os.path.join(ROOT, "tools/names"))
import lib

for name, h in (("ui/hud/textures/hud.textures", 0x0fd414f3), ("ui/fonts/gfxfontlib.gfx", 0x48533c4e), ("ui/hud/dialsinfo.gfx", 0x2eb23869), ("ui/hud/dialspower.gfx", 0x9332dae0), ("ui/hud/hud.gfx", 0xe20ad1ef)):
    check(f"{name} hashes to {h:08x}", lib.h(name) == h)

M = 0xFFFFFFFF
def mix(a, b, c):
    a = (a - b - c) & M; a ^= c >> 13
    b = (b - c - a) & M; b ^= (a << 8) & M
    c = (c - a - b) & M; c ^= b >> 13
    a = (a - b - c) & M; a ^= c >> 12
    b = (b - c - a) & M; b ^= (a << 16) & M
    c = (c - a - b) & M; c ^= b >> 5
    a = (a - b - c) & M; a ^= c >> 3
    b = (b - c - a) & M; b ^= (a << 10) & M
    c = (c - a - b) & M; c ^= b >> 15
    return a, b, c
def lookup2(k, init):
    a = b = 0x9E3779B9; c = init; n = len(k); L = n; p = 0
    while L >= 12:
        a = (a + struct.unpack_from("<I", k, p)[0]) & M; b = (b + struct.unpack_from("<I", k, p + 4)[0]) & M; c = (c + struct.unpack_from("<I", k, p + 8)[0]) & M
        a, b, c = mix(a, b, c); p += 12; L -= 12
    c = (c + n) & M; t = k[p:]
    for i, sh in ((10, ("c", 24)), (9, ("c", 16)), (8, ("c", 8)), (7, ("b", 24)), (6, ("b", 16)), (5, ("b", 8)), (4, ("b", 0)), (3, ("a", 24)), (2, ("a", 16)), (1, ("a", 8)), (0, ("a", 0))):
        if L > i:
            v = t[i] << sh[1]
            if sh[0] == "a": a = (a + v) & M
            elif sh[0] == "b": b = (b + v) & M
            else: c = (c + v) & M
    return mix(a, b, c)[2]

dict_path = os.path.join(ROOT, "out/resident/_unnamed/9ffa88c5.txt")
strings = os.path.join(ROOT, "analysis/strings.tsv")
if os.path.exists(dict_path):
    b = open(dict_path, "rb").read()
    seed, n = struct.unpack_from("<I", b, 8)[0], struct.unpack_from("<I", b, 16)[0]
    hs = {struct.unpack_from("<III", b, 0x18 + 12 * i)[2] for i in range(n)}
    keys = [p[1] for p in (l.split("\t") for l in open(strings, encoding="utf8", errors="replace")) if len(p) > 1 and re.fullmatch(r"TEXT_[A-Z0-9_]+", p[1])]
    hit = sum(1 for k in keys if lookup2(k.lower().encode(), seed) in hs)
    check("DICT: seed 0xf5e9b889, 2,144 entries", seed == 0xF5E9B889 and n == 2144)
    check("DICT key hash (lookup2, lower case, seed): 444 of 488 TEXT_ keys of the exe", (len(keys), hit) == (488, 444), (len(keys), hit))

if la.present() and os.path.exists(os.path.join(ROOT, "out/resident/ui/hud/dialsinfo.gfx")):
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
    r = subprocess.run(["cargo", "test", "--release", "-p", "ss-hud", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check("cargo test -p ss-hud passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
    fig = {}
    for line in r.stdout.splitlines():
        if "FIG " in line:
            for kv in line.split("FIG ", 1)[1].split():
                k, _, v = kv.partition("="); fig[k] = v
    check("no missing glyph: both HUD fonts resolve through gfxfontlib", fig.get("hud.missing_glyphs") == "0", fig.get("hud.missing_glyphs"))
    check("infobar draws 14 non-empty texts and 11 filtered (glow) nodes", fig.get("hud.info_texts") == "14" and fig.get("hud.filtered_nodes") == "11", fig)
    check("bitmap fills skipped: 20 in the zero-power race HUD (infobar frame, ring unfed since T36), 42 in the power ring at 100 / 60 / 0", fig.get("hud.bitmap_fills") == "20" and fig.get("hud.power_bitmap_fills") == "42", fig)
    check("bright core of the position block x 968..1029, y 1236..1284 (original: 973..1029, 1236..1283)", [fig.get(k) for k in ("hud.core_x0", "hud.core_x1", "hud.core_y0", "hud.core_y1")] == ["968", "1029", "1236", "1284"], fig)
else:
    print("SKIP game data absent (Rust figures)")

vm = rd("ss/ss-hud/src/lib.rs") + rd("ss/ss-gfx-vm/src/render.rs")
check("ss-hud forbids unsafe and does no I/O", "#![forbid(unsafe_code)]" in vm and not re.search(r"std::fs|std::net|std::process", "".join(rd("ss/ss-hud/src/" + f) for f in os.listdir(os.path.join(ROOT, "ss/ss-hud/src")))))
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-hud", "-p", "ss-render", "-p", "ss-gfx-vm"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-hud, ss-render, ss-gfx-vm", r.returncode == 0, r.stderr[-200:])
check("docs/43 in README and sidebar", "43-hud.md" in rd("docs/README.md") and "43-hud.md" in rd("docs/_sidebar.md"))
check("docs/18 has the ss-hud row", "| `ss-hud` |" in rd("docs/18-rust-skeleton.md"))
check("annex row", "check_hud.py" in rd("docs/review/17-annexes.md"))
done()
