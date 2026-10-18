"""SPEC frontend-1: the front-end menus and the settings screen (docs/47): `ss-frontend`, `ss-settings`, `ss-pad`, `ss-sandbox` menu, `ss-native` pads.

Claims:
  1. The 22 screen ids of `flow::SCREENS` are the immediates pushed with the layer literal in each constructor of the exe.
  2. The main-menu handler `0x47edd0` pushes the target ids of the doc and `0x4dca10` the Flash key codes.
  3. The DICT slot rule (value at 0x19 + 12 * slot + off) resolves all 1,787 occupied slots of the French table and the
     strings of the screenshots, in the five languages.
  4. The SXET stem rule resolves 425 of 525 external images of the front-end movies, 388 of them with embedded pixels.
  5. The Rust tests pass (frontend, settings, pad, sandbox menu, native router); wasm32 builds the library crates.
  6. Repository rules: forbid unsafe, no I/O outside storage.rs, the settings file never in the original save folder, docs rows.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
db = os.path.join(ROOT, "analysis/analysis.sqlite")
resident = os.path.join(ROOT, "out/resident")

flow = rd("ss/ss-frontend/src/flow.rs")
rows = re.findall(r'\((0x[0-9a-f]+|\d+), "(FE_\w+)", "(\w+)", (0x[0-9a-f]+)\)', flow)
check("flow.rs lists 22 screens", len(rows) == 22, len(rows))

if os.path.exists(db):
    c = sqlite3.connect(db)
    strings = {v: a for a, v in c.execute("select addr, value from strings")}

    def num(o):
        t = o.split(",")[-1].strip()
        try:
            return int(t, 0)
        except ValueError:
            return None
    bad = []
    for sid, layer, cls, ctor in rows:
        a, i = int(ctor, 16), int(sid, 0)
        ins = c.execute("select mnem, ops from insns where addr >= ? and addr < ? order by addr", (a, a + 0x60)).fetchall()
        pushes = {num(o) for m, o in ins if m == "push"}
        if i not in pushes or strings.get(layer, -1) not in pushes:
            bad.append((layer, hex(i), hex(strings.get(layer, -1))))
    check("22 constructors push their id and layer literal before the base call 0x456a40", not bad, bad[:3])

    def imms(fn, size):
        return {o for _, o in c.execute("select mnem, ops from insns where addr >= ? and addr < ? and (mnem = 'push' or mnem = 'mov')", (fn, fn + size))}

    def has(ops, v):
        return v in {num(o) for o in ops}

    ops = imms(0x47EDD0, 0x6A0)
    check("main menu handler pushes 0x36, 0x24, 0x1e, 0x38, 0x1c and the back target 7 (call 0x451db0)", all(has(ops, v) for v in (0x36, 0x24, 0x1E, 0x38, 0x1C, 0x7)), sorted(ops)[:8])
    ops = imms(0x4DCA10, 0x120)
    check("0x4dca10 sends 0x25..0x28, 0x0d, 0x20, 0x10, 0x11 as key codes", all(has(ops, v) for v in (0x25, 0x26, 0x27, 0x28, 0x0D, 0x20, 0x10, 0x11)))
else:
    print("SKIP analysis.sqlite absent (exe claims)")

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
    a = b = 0x9E3779B9; c = init; L = len(k); p = 0; n = L
    while n >= 12:
        a = (a + int.from_bytes(k[p:p + 4], "little")) & M; b = (b + int.from_bytes(k[p + 4:p + 8], "little")) & M; c = (c + int.from_bytes(k[p + 8:p + 12], "little")) & M
        a, b, c = mix(a, b, c); p += 12; n -= 12
    c = (c + L) & M; t = k[p:]
    if n >= 9: c = (c + (int.from_bytes(t[8:], "little") << 8)) & M
    if n >= 5: b = (b + int.from_bytes(t[4:8], "little")) & M
    a = (a + int.from_bytes(t[:4], "little")) & M
    return mix(a, b, c)[2]


def table(path):
    d = open(path, "rb").read()
    seed, n = struct.unpack_from("<I", d, 8)[0], struct.unpack_from("<I", d, 16)[0]
    slots = {}
    for i in range(n + 1):
        h, off, _ = struct.unpack_from("<3I", d, 0x14 + 12 * i)
        if off:
            slots[h] = 0x19 + 12 * i + off
    def get(k):
        p = slots.get(lookup2(k.lower().encode(), seed))
        return None if p is None else d[p:d.index(b"\0", p)].decode("utf8")
    return d, slots, get


langs = {"9ffa88c5": ("TEXT_BACK", "RETOUR"), "69b0ab81": ("TEXT_BACK", "BACK"), "0bbc887d": ("TEXT_BACK", "VOLVER"), "332da382": ("TEXT_BACK", "ZURÜCK"), "5bc9e3ea": ("TEXT_BACK", "TORNA")}
if os.path.exists(os.path.join(resident, "_unnamed/9ffa88c5.txt")):
    d, slots, get = table(os.path.join(resident, "_unnamed/9ffa88c5.txt"))
    ok = 0
    for p in slots.values():
        try:
            d[p:d.index(b"\0", p)].decode("utf8"); ok += 1
        except (ValueError, UnicodeDecodeError):
            pass
    check("French table: 1,787 occupied slots, all inside the file and valid UTF-8", (len(slots), ok) == (1787, 1787), (len(slots), ok))
    check("screenshot strings: MENU PRINCIPAL, SÉLECT., TR, ER, DÉRAPAGE", [get(k) for k in ("TEXT_MAIN_MENU", "TEXT_SELECT", "TEXT_LAP", "TEXT_POSITION_1_SUFFIX", "TEXT_DRIFT")] == ["MENU PRINCIPAL", "SÉLECT.", "TR", "ER", "DÉRAPAGE"])
    check("press start line", get("TEXT_PRESS_START") == "APPUIE SUR ENTRÉE POUR DÉMARRER")
    for f, (k, v) in langs.items():
        check(f"{f}: {k} = {v}", table(os.path.join(resident, f"_unnamed/{f}.txt"))[2](k) == v)
else:
    print("SKIP extracted resident absent (DICT)")

if os.path.exists(os.path.join(resident, "_unnamed/8ffc02ac.sxet")):
    import glob

    names = {}
    for f in glob.glob(os.path.join(resident, "_unnamed/*.sxet")):
        d = open(f, "rb").read()
        n = struct.unpack_from("<I", d, 0x10)[0]
        dbl = n > 0 and struct.unpack_from("<I", d, 0x18)[0] * 2 == n
        i = d.rfind(b"MN2C")
        if i < 0:
            continue
        ents = {}
        for k in range(n):
            e = struct.unpack_from("<16I", d, 0x28 + 0x40 * k)
            ents.setdefault(e[1], []).append(e[6] * e[7])
        p = i + 4
        while p + 8 <= len(d):
            h, l = struct.unpack_from("<II", d, p)
            nm = re.sub(r"_(dxt\d|raw)$", "", d[p + 8:p + 8 + l].decode("latin1").lower())
            names.setdefault(nm, []).append((dbl, any(px > 1 for px in ents.get(h, []))))
            p += 8 + l
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
    movies = [f"../out/resident/ui/{s}/{n}" for s, n in (("frontend/flash", "*.gfx"), ("bootup", "*.gfx"), ("commonui", "*.gfx"), ("ingame", "*.gfx"))]
    files = sorted(sum((glob.glob(os.path.join(ROOT, "ss", m)) for m in movies), []))
    r = subprocess.run(["cargo", "run", "--release", "-q", "-p", "ss-hud", "--example", "fe_stems", "--"] + files, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    stems = [l.split("\t")[1].lower() for l in r.stdout.splitlines() if "\t" in l]
    found = [s for s in stems if s in names]
    pix = [s for s in found if any((not d) and px for d, px in names[s])]
    check("SXET stem rule: 525 external images, 425 named by a bank, 388 with embedded pixels", (len(stems), len(found), len(pix)) == (525, 425, 388), (len(stems), len(found), len(pix)))
    hud = open(os.path.join(resident, "_unnamed/0fd414f3.sxet"), "rb").read()
    check("hud.textures: 232 entries, 116 embedded 1x1 stubs", struct.unpack_from("<I", hud, 0x10)[0] == 232 and hud.count(b"DDS ") == 116)
else:
    print("SKIP extracted resident absent (SXET)")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
for pkg, extra in (("ss-settings", []), ("ss-pad", []), ("ss-frontend", []), ("ss-native", []), ("ss-sandbox", ["--test", "menu"])):
    r = subprocess.run(["cargo", "test", "--release", "-p", pkg] + extra, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check(f"cargo test -p {pkg} {' '.join(extra)}".strip() + " passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-frontend", "-p", "ss-settings", "-p", "ss-pad", "-p", "ss-hud", "-p", "ss-gfx-vm"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-frontend, ss-settings, ss-pad, ss-hud, ss-gfx-vm", r.returncode == 0, r.stderr[-200:])

for crate in ("ss-frontend", "ss-settings"):
    src = {f: rd(f"ss/{crate}/src/{f}") for f in os.listdir(os.path.join(ROOT, f"ss/{crate}/src"))}
    check(f"{crate} forbids unsafe", "#![forbid(unsafe_code)]" in src["lib.rs"])
    io = [f for f, t in src.items() if re.search(r"std::fs|std::net|std::process|std::env::var", t) and f != "storage.rs"]
    check(f"{crate}: no I/O outside storage.rs", not io, io)
st = rd("ss/ss-settings/src/storage.rs")
check("the settings file refuses the original save folder and nothing opens config_ss.cfg", "disney interactive studios" in st and "config_ss" not in st and "config_ss" not in rd("ss/ss-native/src/main.rs") + rd("ss/ss-native/src/pads.rs"))
check("docs/47 in README and sidebar", "47-frontend-settings.md" in rd("docs/README.md") and "47-frontend-settings.md" in rd("docs/_sidebar.md"))
check("docs/18 has the ss-frontend and ss-settings rows", "| `ss-frontend` |" in rd("docs/18-rust-skeleton.md") and "| `ss-settings` |" in rd("docs/18-rust-skeleton.md"))
check("annex row", "check_frontend.py" in rd("docs/review/17-annexes.md"))
done()
