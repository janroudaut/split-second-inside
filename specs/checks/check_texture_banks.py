"""SPEC texture-banks-1: the full-size images of the resident doubled `.textures` containers (docs/47 section 5, docs/43 section 4).

Claims, measured on `out/resident` (extracted `resident.ark`) and the exe:
  1. The exe builds `<dir>/<name>.streamtex` next to a bank (format strings at 0xc6f804, 0xc191b0 and 0xba59f4, xrefs from the bank
     loader 0xb1c190 / 0xb1c380 and the sector loader 0x7c6140); the in-game UI creates its banks as (dir, name) pairs
     (`UI/HUD/Textures` + `Hud`, `UI/InGame/Textures` + `InGame1..3`).
  2. Every one of the 87 resident doubled containers has halves that share hashes (entry j and j + n/2), and the 87 resident
     `bin` entries that are `u32 size | DDS` repeated are exactly the 87 `.streamtex` files (each tiles its file).
  3. For the 47 doubled containers with a known path, hash(`x.streamtex`) is such an entry and its images, in order, have the
     (format, width, height, mips) of the entries n/2..n.
  4. hud.textures, ingame1, ingame2, ingame3 and vehicleselect resolve to their streamtex by path; the two unnamed banks of docs/47
     (`2b22bbe5`, `1f6c2d04`) are ingame2 and ingame3.
  5. The Rust tests of ss-assets (streamtex walker) and ss-frontend (full HUD bank: 116 images) pass; wasm32 builds the libraries.
"""
import csv
import os
import sqlite3
import struct
import subprocess

from common import ROOT, check, done, hash_path

res = os.path.join(ROOT, "out/resident/_unnamed")
db = sqlite3.connect(os.path.join(ROOT, "analysis/analysis.sqlite"))
exe = open("/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe", "rb").read()

for va, text in ((0xC6F804, b"%s(noassert)|%s/%s.streamtex"), (0xC191B0, b"%s|%s.streamtex"), (0xBA59F4, b"%s(noassert)|%s/%s/%s.streamtex")):
    off = va - 0x400000
    check(f"exe string at {va:#x} is {text.decode()}", exe[off:off + len(text) + 1] == text + b"\0")
refs = lambda va: {f"{f:x}" for (f,) in db.execute("select f.addr from xrefs x join functions f on f.addr=(select max(addr) from functions where addr<=x.src) where x.dst=?", (va,))}
check("0xc6f804 is used by the bank loader 0xb1c190 and 0xb1c380", refs(0xC6F804) == {"b1c190", "b1c380"}, refs(0xC6F804))
check("0xc191b0 is used by the sector loader 0x7c6140", refs(0xC191B0) == {"7c6140"}, refs(0xC191B0))
for lit in (b"UI/HUD/Textures\0", b"UI/InGame/Textures\0", b"InGame1\0", b"InGame2\0", b"InGame3\0", b"Hud\0"):
    check(f"exe holds {lit[:-1].decode()}", lit in exe)
check("the in-game UI constructor 0x79aa70 refers to the HUD and InGame bank literals", {"79aa70"} <= refs(0xC1457C) | refs(0xC145A4), (refs(0xC1457C), refs(0xC145A4)))

if os.path.exists(os.path.join(res, "0fd414f3.sxet")):
    FC = {b"DXT1": 33, b"DXT4": 36, b"DXT5": 37}

    def walk(d):
        out, p = [], 0
        while p + 8 <= len(d):
            sz = struct.unpack_from("<I", d, p)[0]
            if d[p + 4:p + 8] != b"DDS " or p + 4 + sz > len(d):
                return None
            h = struct.unpack_from("<7I", d, p + 8)
            out.append((FC.get(d[p + 88:p + 92], 2), h[3], h[2], h[6] or 1))
            p += 4 + sz
        return out or None

    sx, st = {}, {}
    for f in os.listdir(res):
        d = open(os.path.join(res, f), "rb").read()
        if f.endswith(".sxet"):
            n, i = struct.unpack_from("<II", d, 0x10)[0], struct.unpack_from("<I", d, 0x18)[0]
            sx[f[:8]] = (n, i, [struct.unpack_from("<16I", d, 0x28 + 0x40 * k) for k in range(n)])
        elif f.endswith(".bin"):
            w = walk(d)
            if w:
                st[f[:8]] = w
    dbl = {k: v for k, v in sx.items() if v[1]}
    check("87 resident doubled containers and 87 streamtex-shaped bin entries", (len(dbl), len(st)) == (87, 87), (len(dbl), len(st)))
    check("halves share hashes in all 87", all(all(e[j][1] == e[j + n // 2][1] for j in range(n // 2)) for n, _, e in dbl.values()))
    names = {r[0]: r[1] for r in csv.reader(open(os.path.join(ROOT, "analysis/ark-names.tsv")), delimiter="\t")}
    named = [k for k in dbl if k in names]
    ok = 0
    for k in named:
        n, _, e = dbl[k]
        s = st.get(f"{hash_path(names[k].replace('.textures', '.streamtex')):08x}")
        ok += s == [(x[3], x[6], x[7], x[5]) for x in e[n // 2:]]
    check("47 named doubled containers: hash(x.streamtex) is an entry whose images are entries n/2..n", (len(named), ok) == (47, 47), (len(named), ok))
    for path, bank, stream in (("ui/hud/textures/hud", "0fd414f3", "1481c1cc"), ("ui/ingame/textures/ingame1", "36d94ac6", "ce234659"),
                               ("ui/ingame/textures/ingame2", "2b22bbe5", "6307f91a"), ("ui/ingame/textures/ingame3", "1f6c2d04", "f7ecabdb"),
                               ("ui/ingame/vehicleselect/textures/vehicleselect", "773cf831", "9a35464e")):
        check(f"{path}: .textures {bank}, .streamtex {stream}", (f"{hash_path(path + '.textures'):08x}", f"{hash_path(path + '.streamtex'):08x}") == (bank, stream) and bank in dbl and stream in st)
    hud = dbl["0fd414f3"]
    check("hud.textures: 232 entries, 116 stubs, streamtex 116 images, 2,939,856 bytes",
          hud[0] == 232 and len(st["1481c1cc"]) == 116 and os.path.getsize(os.path.join(res, "1481c1cc.bin")) == 2939856)
else:
    print("SKIP extracted resident absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
for pkg, extra in (("ss-assets", ["--lib", "texture"]), ("ss-frontend", [])):
    r = subprocess.run(["cargo", "test", "--release", "-p", pkg] + extra, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check(f"cargo test -p {pkg} {' '.join(extra)}".strip() + " passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-assets", "-p", "ss-frontend", "-p", "ss-hud"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("wasm32 builds ss-assets, ss-frontend, ss-hud", r.returncode == 0, r.stderr[-200:])
done()
