"""SPEC a1-visuals-1: the original's car, the by-unit sampler bug, the airport span and the first same-camera pair (docs/40 section 22), task A1.

Claims:
  1. Data: the `DICT` of `resident.ark` names the cars (`TEXT_truck_03` = RYBACK TORNADO, the season's vehicle screen; `TEXT_musclecar_01` =
     RYBACK BRAWLER; `TEXT_musclecar_12` = RYBACK BRAWLER GSX, the sandbox default); the key hash is Bob Jenkins' lookup2 with the table's seed.
  2. Port, livery: in `truck_03_high` the engine-fed samplers sit on different units per shader (`vehicle_diffuseMap` 10, the paraboloid map
     10 / 11 / 12) and 19 materials have their own texture on unit 10; `visual.rs` binds the two by name (`set_named_view`) and no longer forces
     unit 10; the rear underbody is the same with and without the livery (mean difference under 15 levels, 48.8 before the fix).
  3. Port, airport span: the main route is level at 8.3 to 8.5 m over a 79 m link while the collision world falls under it; pinned by
     `ss-sandbox/tests/airport_route.rs` (inverted by B2, `check_b2_powerplay_rest.py`: the deck is `roadanim2`, stood with its bodies).
  4. Same-camera pair: the port frame (`--car truck_03 --slot 1`, `SS_SPAWN_AHEAD=5`, free drive) against the statistics of the original's idle
     frame kept in `tools/ref/measurements.tsv`: saturation 0.26 to 0.35 (0.43 in the original, 0.23 before the `Morning` cube alias of the sunrise
     rig), histogram distance at most 0.08 (0.082 before); the remaining gap is stated, not hidden.
  5. wasm32 build of ss-scene and ss-sandbox, `forbid(unsafe_code)`, docs and annex row.
"""
import csv
import os
import re
import struct
import subprocess
import sys
import tempfile

from common import ROOT, check, done
import levelark as la

rd = lambda p: open(os.path.join(ROOT, p)).read()
M = 0xFFFFFFFF


def mix(a, b, c):
    a = ((a - b - c) & M) ^ (c >> 13)
    b = ((b - c - a) & M) ^ ((a << 8) & M)
    c = ((c - a - b) & M) ^ (b >> 13)
    a = ((a - b - c) & M) ^ (c >> 12)
    b = ((b - c - a) & M) ^ ((a << 16) & M)
    c = ((c - a - b) & M) ^ (b >> 5)
    a = ((a - b - c) & M) ^ (c >> 3)
    b = ((b - c - a) & M) ^ ((a << 10) & M)
    c = ((c - a - b) & M) ^ (b >> 15)
    return a, b, c


def lookup2(key, seed):
    a = b = 0x9E3779B9
    c = seed
    w = lambda s: int.from_bytes(s, "little")
    n, k = len(key), key
    while len(k) >= 12:
        a, b, c = (a + w(k[0:4])) & M, (b + w(k[4:8])) & M, (c + w(k[8:12])) & M
        a, b, c = mix(a, b, c)
        k = k[12:]
    c = (c + n) & M
    a = (a + w(k[:4])) & M
    if len(k) > 4:
        b = (b + w(k[4:8])) & M
    if len(k) > 8:
        c = (c + (w(k[8:]) << 8)) & M
    return mix(a, b, c)[2]


def dict_table(d):
    seed, n = struct.unpack_from("<I", d, 8)[0], struct.unpack_from("<I", d, 0x10)[0]
    tab = {}
    for i in range(n + 1):
        at = 0x14 + 12 * i
        h, off = struct.unpack_from("<II", d, at)
        if off:
            p = at + 4 + off + 1
            tab[h] = d[p:d.index(b"\0", p)].decode("latin1")
    return seed, tab


have_game = la.present()
if have_game:
    resident = la.Ark(la.DATA + "/resident.ark")
    for lang, h in (("English", 0x69B0AB81), ("French", 0x9FFA88C5)):
        seed, tab = dict_table(resident.read(h))
        name = lambda car: tab.get(lookup2(("TEXT_" + car).lower().encode(), seed))
        check(f"{lang} DICT: truck_03 is RYBACK TORNADO, musclecar_01 RYBACK BRAWLER, musclecar_12 RYBACK BRAWLER GSX",
              (name("truck_03"), name("musclecar_01"), name("musclecar_12")) == ("RYBACK TORNADO", "RYBACK BRAWLER", "RYBACK BRAWLER GSX"),
              (name("truck_03"), name("musclecar_01"), name("musclecar_12")))
else:
    print("SKIP game folder absent (claims 1 to 4)")

vis, scn, post, sim = rd("ss/ss-sandbox/src/visual.rs"), rd("ss/ss-scene/src/scene.rs"), rd("ss/ss-sandbox/src/post.rs"), rd("ss/ss-sandbox/src/sim.rs")
check("load_car binds the livery and the reflection map by sampler name", 'set_named_view("vehicle_diffuseMap"' in vis and 'set_named_view("ParaboloidEnvMap_paraboloidEnvMapFront"' in vis)
check("no call forces a texture on unit 10 for the whole car", "set_forced_view(" not in vis and "set_missing_texture(device, queue, 10, 0, false)" in vis)
check("the scene keeps the engine sampler names of each material and looks them up before the by-unit stand-in",
      "engine_samplers: Vec<(u32, String)>" in scn and ".find(|e| e.0 == s.unit)" in scn and "self.named.get(&e.1)" in scn)
check("post.rs: the sunrise rig falls back on the Morning colour-cube set", "fn cube_set(" in post and '"morning"' in post)
check("sim.rs: SS_SPAWN_AHEAD moves the car along the slot axis", "SS_SPAWN_AHEAD" in sim)

if have_game:
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3", SS_GAME_DIR=la.GAME)
    fig = {}

    def run(args):
        r = subprocess.run(["cargo", "test", "--release"] + args + ["--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
        check("cargo test " + " ".join(args) + " passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
        for line in r.stdout.splitlines():
            if "FIG " in line:
                for kv in line.split("FIG ", 1)[1].split():
                    k, _, v = kv.partition("=")
                    fig[k] = v

    run(["-p", "ss-sandbox", "--test", "car_samplers"])
    run(["-p", "ss-sandbox", "--test", "airport_route"])
    check("airport span: 4 or more of 15 samples of the main link have no deck 1.5 m under the route in the level world alone, over a 79.0 m link",
          int(fig["airport.route_samples_without_deck"].split("/")[0]) >= 4 and fig["airport.route_link_m"] == "79.0",
          (fig.get("airport.route_samples_without_deck"), fig.get("airport.route_link_m")))

    import numpy as np
    from PIL import Image

    b = subprocess.run(["cargo", "build", "-q", "--release", "-p", "ss-native"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
    check("ss-native builds", b.returncode == 0, b.stderr[-300:])
    exe = os.path.join(ROOT, "ss/target/release/ss-native")
    os.makedirs(os.path.join(ROOT, "scratchpad"), exist_ok=True)
    tmp = tempfile.mkdtemp(prefix="a1check-", dir=os.path.join(ROOT, "scratchpad"))

    def render(name, ticks, extra_env, args):
        out = os.path.join(tmp, name)
        r = subprocess.run([exe, "--adapter", "llvmpipe", "--level", "airport_test_03", "--car", "truck_03", "--size", "1280x800", "--png", str(ticks), "--every", str(ticks), "--out", out] + args,
                           env=dict(env, **extra_env), capture_output=True, text=True, timeout=600)
        f = os.path.join(out, "frame_%04d.png" % ticks)
        check(f"offscreen render {name}", r.returncode == 0 and os.path.exists(f), r.stderr[-200:])
        return np.asarray(Image.open(f).convert("RGB"), dtype=np.float64)

    # The livery's carbon panels are opaque in the base layer: the underbody differs by about 20 levels between the two renders once the paint is the exe's navy
    # (docs/40 section 24), so the sampler-binding proxy holds the paint at the stored (display) palette, the feed of the 7.8 figure.
    orbit = {"SS_ORBIT": "180,4.2,1.0", "SS_PAINT": "0.084214,0.126953,0.290196,0.1081119,0.1299619,0.290196,0.218224,0.420019,0.647059"}
    liv = render("rear_livery", 60, orbit, ["--slot", "8"])
    nol = render("rear_nolivery", 60, dict(orbit, SS_NO_LIVERY="1"), ["--slot", "8"])
    diff = float(np.abs(liv[600:780, 300:980] - nol[600:780, 300:980]).mean())
    check("rear underbody: with and without the livery the same within 15 levels (48.8 before the by-name binding)", diff < 15.0, round(diff, 2))

    rows = {r["key"]: r for r in csv.DictReader(open(os.path.join(ROOT, "tools/ref/measurements.tsv"), encoding="utf-8"), delimiter="\t")}
    note = rows["rest_frame_original"]["value"]
    o_sat = float(re.search(r"saturation ([0-9.]+)", note).group(1))
    o_hist = [float(x) for x in re.search(r"histogram \(8 bins\) ([0-9. ]+);", note).group(1).split()]
    pair = render("pair", 180, {"SS_SPAWN_AHEAD": "5"}, ["--slot", "1"])
    y = pair @ np.array([0.299, 0.587, 0.114])
    mx, mn = pair.max(axis=2), pair.min(axis=2)
    sat = float(np.where(mx > 0, (mx - mn) / np.maximum(mx, 1e-9), 0.0).mean())
    h = np.histogram(y, bins=8, range=(0, 256))[0] / y.size
    emd = float(np.abs(np.cumsum(h) - np.cumsum(o_hist)).sum() / 7)
    check("same-camera pair: port saturation 0.26 to 0.35 (original 0.428, 0.228 before the cube alias)", 0.26 < sat < 0.35 and sat < o_sat, round(sat, 3))
    check("same-camera pair: luma histogram distance to the original at most 0.08 (0.082 before)", emd <= 0.08, round(emd, 3))
    check("the remaining gap is real: the port has under half of the original's bright pixels (above 230)", float((y > 230).mean()) < 0.038, round(float((y > 230).mean()), 3))

w = subprocess.run("cargo check -q --target wasm32-unknown-unknown -p ss-scene -p ss-sandbox", shell=True, cwd=ROOT + "/ss", env=dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3"), capture_output=True, text=True)
check("ss-scene and ss-sandbox build for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
check("ss-scene and ss-sandbox forbid unsafe", all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-scene", "ss-sandbox")))
d40, d38, d48 = rd("docs/40-lighting.md"), rd("docs/38-reference-captures.md"), rd("docs/48-effects.md")
check("docs/40 section 22, docs/38 follow-up and docs/48 section 6.6 carry the findings", "## 22. A1:" in d40 and "Follow-up (A1)" in d38 and "### 6.6 Bloom against a same-camera pair" in d48)
check("docs/38 and docs/40 use no first person", not re.search(r"\b(I|we|my|our)\b", d38.split("Follow-up (A1)")[1].split("## Comparison")[0]) and not re.search(r"\b(I|we|my|our) ", d40.split("## 22. A1:")[1].split("### 22.7")[0]))
check("the annex of docs/review/17 lists this check", "check_a1_visuals.py" in rd("docs/review/17-annexes.md"))
done()
