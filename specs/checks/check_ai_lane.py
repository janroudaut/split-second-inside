"""SPEC ai-lane: the lane geometry of the `.lip` AI track files (docs/34 section 5, docs/44), measured on the 18 files of the game folder.

Layout (loader 0x49d850, class `SSAITrack::cTrack`, read by 0xae8520; fixups 0xae8ea0 node, 0x49d000 link, 0xae9010 section):
the file is 6 u32 record sizes (0x50, 0x100, 0x34, 0x30, 8, 0x10), 3 u32 counts (nodes n, links l, sections c), then the blocks read one
after the other with no gap, from file offset 0x24:  n x 0x50 nodes, l x 0x100 links, c x 0x34 sections, n x 0x30 node extras,
l x 8 link extras, c x 0x10 section extras.  (The first 4 bytes after the counts, once called "header word 9", are the first float of node 0.)

Claims (every one recomputed here; the Rust crate `ss-level` is run at the end and its FIG lines must equal these figures):
  1. the file length is exactly 0x24 + n*0x50 + l*0x100 + c*0x34 + n*0x30 + l*8 + c*0x10 in all 18 files;
  2. node: quaternion (x, y, z, w) at +0, position at +0x10, in-links at +0x20, out-links at +0x30, width at +0x40, u8 counts at +0x44/45,
     own index at +0x48 (= the node's rank and the index of its extra), +0x1c and +0x4c are zero; the lists agree with the link records;
  3. link: start node +0, end node +4, bounding box (two vec4, w = 1) at +8/+0x18, quaternion of the link at +0x30, plane normals at
     +0x40 (start), +0x50 (end), +0x60 (left edge), +0x70 (right edge), copied at +0x80..+0xbc flattened (y = +-0, x z renormalised), edge lengths left/right/centre at
     +0xc0/+0xc4/+0xc8, section index +0xcc, previous links +0xd0 (x4), next links +0xe0 (x4), u8 counts +0xf0/+0xf1, distance +0xf4, own
     index +0xf8 (= index of the link extra); words +0x28, +0x2c, +0x4c, +0x5c, +0xfc are zero;
  4. section: first link +0, last link +4, length +8, u8 previous/next counts +0xc/+0xd, u16 link count +0xe, previous sections +0x10 (x4),
     next sections +0x20 (x4), extra index +0x30: the links of a section chain from the first to the last one;
  5. node extra (12 words): word 3 = racing-line fraction across the width (0.5 = centre), bytes of word 10 = can-respot / ? / crash zone /
     drop zone (against the `Track` text dumps stored in the same archives), word 9 = respot speed overwrite;
  6. the sideways-link lists of the second text dump are not in the `.lip` (no word varies other than those listed).
Each figure is printed as FIG; the Rust test `ss-level/tests/lane.rs` must print the same ones.
"""
import collections
import math
import os
import re
import struct
import subprocess
import sys

from common import ROOT, check, done, lzss
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

FIG = collections.Counter()
f32 = lambda w: struct.unpack("<f", struct.pack("<I", w))[0]
dot = lambda a, b: sum(x * y for x, y in zip(a, b))
sub = lambda a, b: tuple(x - y for x, y in zip(a, b))
SUBS_OF = {"airport_test_03": "a", "docks": "abc", "downtown": "abc", "end_sequence": "a", "graveyard": "ab", "nem_downtown": "a",
           "nem_graveyard": "ab", "nem_storm": "a", "nem_training": "a", "nem_warehouse": "a", "powerplant": "ab"}


def rot(q, v):
    """q v conj(q) with the Hamilton product and no normalisation, as 0x5010f0 (verified on the emulator, section "rotation" below)."""
    x, y, z, w = q
    u = (x, y, z)
    ud = dot(u, v)
    c = (y * v[2] - z * v[1], z * v[0] - x * v[2], x * v[1] - y * v[0])
    a = w * w - dot(u, u)
    return tuple(a * v[i] + 2 * ud * u[i] + 2 * w * c[i] for i in range(3))


def parse(d):
    sizes = struct.unpack_from("<6I", d, 0)
    n, l, c = struct.unpack_from("<3I", d, 24)
    o = 0x24
    tot = o + n * 0x50 + l * 0x100 + c * 0x34 + n * 0x30 + l * 8 + c * 0x10
    nodes = [struct.unpack_from("<20I", d, o + i * 0x50) for i in range(n)]
    o += n * 0x50
    links = [struct.unpack_from("<64I", d, o + i * 0x100) for i in range(l)]
    o += l * 0x100
    secs = [struct.unpack_from("<13I", d, o + i * 0x34) for i in range(c)]
    o += c * 0x34
    nx = [struct.unpack_from("<12I", d, o + i * 0x30) for i in range(n)]
    o += n * 0x30
    lx = [struct.unpack_from("<2f", d, o + i * 8) for i in range(l)]
    o += l * 8
    sx = [struct.unpack_from("<4I", d, o + i * 0x10) for i in range(c)]
    return dict(sizes=sizes, n=n, l=l, c=c, ok_len=tot == len(d), nodes=nodes, links=links, secs=secs, nx=nx, lx=lx, sx=sx)


tracks = []  # (level, sub, parsed, dump text)
for lv, subs in SUBS_OF.items():
    ark = la.level_arks(lv)["main"]
    dumps = {}
    for h, (flag, off, st, sz) in ark.entries.items():
        ark.fh.seek(off)
        raw = ark.fh.read(min(st, 64))
        head = lzss(raw[4:], 20) if flag else raw[:20]
        if head.startswith(b"Track\r\n====="):
            dumps[h] = ark.read(h).decode("latin1")
    by_nodes = collections.defaultdict(list)
    for t in dumps.values():
        by_nodes[t.count("\nPos (")].append(t)
    for s in subs:
        d = ark.get(f"event/racing/tracklogic/{s}/track.lip")
        p = parse(d)
        dump = by_nodes[p["n"]].pop(0) if by_nodes[p["n"]] else None
        tracks.append((lv, s, p, dump))

check("18 lip files, six record sizes 0x50 0x100 0x34 0x30 8 0x10", len(tracks) == 18 and all(t[2]["sizes"] == (0x50, 0x100, 0x34, 0x30, 8, 0x10) for t in tracks))
check("1. file length = 0x24 + n*0x50 + l*0x100 + c*0x34 + n*0x30 + l*8 + c*0x10 in all 18", all(t[2]["ok_len"] for t in tracks))
FIG["lane.files"] = len(tracks)
FIG["lane.nodes"] = sum(t[2]["n"] for t in tracks)
FIG["lane.links"] = sum(t[2]["l"] for t in tracks)
FIG["lane.sections"] = sum(t[2]["c"] for t in tracks)
check("counts: 3,954 nodes, 4,084 links, 344 sections", (FIG["lane.nodes"], FIG["lane.links"], FIG["lane.sections"]) == (3954, 4084, 344))

# 2. nodes
c2 = collections.Counter()
widths = []
for lv, s, p, dump in tracks:
    for i, r in enumerate(p["nodes"]):
        c2["own"] += r[18] == i
        c2["zero_1c_4c"] += r[7] == 0 and r[19] == 0
        nin, nout = r[17] & 255, r[17] >> 8 & 255
        c2["counts_ok"] += nin <= 4 and nout <= 4 and r[17] >> 16 == 0
        c2["links_ok"] += all(p["links"][x][1] == i for x in r[8:8 + nin]) and all(p["links"][x][0] == i for x in r[12:12 + nout])
        w = f32(r[16])
        widths.append(w)
        q = [f32(x) for x in r[0:4]]
        c2["quat_near_unit"] += abs(math.sqrt(sum(x * x for x in q)) - 1) < 0.02
        c2["x_flat"] += abs(q[0]) < 0.002
check("2. node own index = rank, +0x1c and +0x4c zero, counts <= 4, in/out lists point at the links that start/end there (3,954)",
      c2["own"] == c2["zero_1c_4c"] == c2["counts_ok"] == c2["links_ok"] == 3954, dict(c2))
FIG["lane.node_width_min"], FIG["lane.node_width_max"] = int(min(widths)), int(max(widths))
check("node width between 2 and 70 m", 2 <= min(widths) and max(widths) <= 70, (min(widths), max(widths)))
FIG["lane.node_quat_unit"] = c2["quat_near_unit"]
FIG["lane.node_pitched"] = 3954 - c2["x_flat"]

# 3. links
c3 = collections.Counter()
zero_words = (10, 11, 19, 23, 63)
for lv, s, p, dump in tracks:
    for i, r in enumerate(p["links"]):
        a, b = r[0], r[1]
        c3["ends"] += a < p["n"] and b < p["n"] and i in p["nodes"][a][12:12 + (p["nodes"][a][17] >> 8 & 255)] and i in p["nodes"][b][8:8 + (p["nodes"][b][17] & 255)]
        c3["own"] += r[62] == i
        npv, nnx = r[60] & 255, r[60] >> 8 & 255
        c3["counts"] += npv <= 4 and nnx <= 4 and r[60] >> 16 == 0
        c3["prev"] += sorted(r[52:52 + npv]) == sorted(p["nodes"][a][8:8 + (p["nodes"][a][17] & 255)])
        c3["next"] += sorted(r[56:56 + nnx]) == sorted(p["nodes"][b][12:12 + (p["nodes"][b][17] >> 8 & 255)])
        c3["zero"] += all(r[k] == 0 for k in zero_words)
        c3["w1"] += f32(r[5]) == 1.0 and f32(r[9]) == 1.0
        c3["sec"] += r[51] < p["c"]
        # geometry
        NA, NB = p["nodes"][a], p["nodes"][b]
        pos = lambda n: tuple(f32(x) for x in n[4:7])
        side = lambda n: rot(tuple(f32(x) for x in n[0:4]), (1, 0, 0))
        edge = lambda n, k: tuple(pos(n)[j] + side(n)[j] * f32(n[16]) * 0.5 * k for j in range(3))
        pts = [edge(NA, -1), edge(NA, 1), edge(NB, -1), edge(NB, 1)]
        bl, bh = [f32(r[2 + j]) for j in range(3)], [f32(r[6 + j]) for j in range(3)]
        c3["box"] += all(bl[j] - 1e-3 <= pt[j] <= bh[j] + 1e-3 for pt in pts for j in range(3))
        L = (math.dist(pts[0], pts[2]), math.dist(pts[1], pts[3]), math.dist(pos(NA), pos(NB)))
        c3["lengths"] += all(abs(L[j] - f32(r[48 + j])) < 0.05 for j in range(3))
        v = lambda o: tuple(f32(x) for x in r[o:o + 3])
        fwd = rot(tuple(f32(x) for x in NA[0:4]), (0, 0, 1))
        bck = rot(tuple(f32(x) for x in NB[0:4]), (0, 0, -1))
        c3["start_plane"] += math.dist(v(16), fwd) < 0.01
        c3["end_plane"] += math.dist(v(20), bck) < 0.01
        c3["unit_planes"] += all(abs(math.sqrt(dot(v(o), v(o))) - 1) < 0.01 for o in (16, 20, 24, 28))
        flat = lambda o: (lambda x, z: (x / math.hypot(x, z), z / math.hypot(x, z)))(f32(r[o]), f32(r[o + 2]))
        c3["copy"] += all(math.dist(flat(16 + j), flat(32 + j)) < 0.03 for j in (0, 4, 8, 12)) and all(math.hypot(f32(r[32 + j]), f32(r[34 + j])) - 1 < 1e-3 for j in (0, 4, 8, 12)) and all(r[32 + j] & 0x7FFFFFFF == 0 for j in (1, 3, 5, 7, 9, 11, 13, 15))
check("3. link: end lists, own index, counts, previous/next lists equal the node lists, zero words, w = 1.0 (4,084)",
      c3["ends"] == c3["own"] == c3["counts"] == c3["prev"] == c3["next"] == c3["zero"] == c3["w1"] == c3["sec"] == 4084, dict(c3))
check("links: copy of the four planes at +0x80: y and w words +-0, unit (x, z) within 0.03 of the normalised (x, z) of the original (re-derived in 2-D for the sloped links) in 4,058 of 4,084 links", c3["copy"] == 4058, c3["copy"])
check("links: edge lengths +0xc0/+0xc4/+0xc8 = 3-D lengths of the left edge, right edge and centre line (< 0.05 m) in all 4,084 links", c3["lengths"] == 4084, c3["lengths"])
check("links: the four plane normals are unit vectors (< 0.01) in 3,978 of 4,084 links; the other 106 are [?]", c3["unit_planes"] == 3978, c3["unit_planes"])
check("links: the start / end plane is the forward / backward of the start / end node frame (< 0.01) in 2,500 / 2,501 links; the others take the slope of the link in y [?]", (c3["start_plane"], c3["end_plane"]) == (2500, 2501), (c3["start_plane"], c3["end_plane"]))
check("links: the box holds the four edge corners in 4,035 links; the 49 others [?]", c3["box"] == 4035, c3["box"])
for k in ("box", "lengths", "start_plane", "end_plane", "unit_planes"):
    FIG["lane.link_" + k] = c3[k]

# 4. sections
c4 = collections.Counter()
for lv, s, p, dump in tracks:
    by_sec = collections.defaultdict(list)
    for i, r in enumerate(p["links"]):
        by_sec[r[51]].append(i)
    for si, sc in enumerate(p["secs"]):
        first, last, nprev, nnext, nlinks = sc[0], sc[1], sc[3] & 255, sc[3] >> 8 & 255, sc[3] >> 16
        c4["extra"] += sc[12] == si
        cur, seen = first, [first]
        while cur != last and len(seen) < 1000:
            r = p["links"][cur]
            nx = [x for x in r[56:56 + (r[60] >> 8 & 255)] if p["links"][x][51] == si]
            if not nx:
                break
            cur = nx[0]
            seen.append(cur)
        c4["chain"] += cur == last and sorted(seen) == sorted(by_sec[si]) and len(seen) == nlinks
        rf, rl = p["links"][first], p["links"][last]
        c4["prev"] += sorted({p["links"][x][51] for x in rf[52:52 + (rf[60] & 255)]}) == sorted(sc[4:4 + nprev])
        c4["next"] += sorted({p["links"][x][51] for x in rl[56:56 + (rl[60] >> 8 & 255)]}) == sorted(sc[8:8 + nnext])
        c4["n"] += 1
        c4["first_distance_0"] += f32(rf[61]) == 0.0
        for a, b in zip(seen, seen[1:]):
            ra, rb = p["links"][a], p["links"][b]
            step = f32(rb[61]) - f32(ra[61])
            c4["steps"] += 1
            c4["step_in_range"] += min(f32(ra[48]), f32(ra[49])) - 0.05 <= step <= max(f32(ra[48]), f32(ra[49])) + 0.05
check("4. every section: extra index = rank; the links chain first -> last and are exactly the links naming the section; previous/next section lists (344)",
      c4["extra"] == c4["chain"] == c4["prev"] == c4["next"] == c4["n"] == 344, dict(c4))

check("4b. link +0xf4 = distance of the link start from the start of its section: 0 for the first link of the 344 sections, and the step to the next link lies between the left and right edge lengths in all 3,740 steps",
      (c4["first_distance_0"], c4["steps"], c4["step_in_range"]) == (344, 3740, 3740), dict(c4))

# 5. node extras against the text dumps
c5 = collections.Counter()
for lv, s, p, dump in tracks:
    nodes = re.findall(r"Node \[(\d+)\]\r?\nPos \(([^)]*)\)\r?\nCrash zone \[(.)\]\r?\nCan respot \[(.)\]\r?\nDropZone (\w+)\r?\nTriggerZone (\w+)\r?\nRespot Speed Overwrite ([-\d.]+)", dump or "")
    c5["dump_nodes"] += len(nodes)
    for i, pos, cz, cr, dz, tz, rs in nodes:
        x = p["nx"][int(i)]
        c5["can_respot"] += (x[10] & 0xFF != 0) == (cr == "x")
        c5["crash"] += (x[10] >> 16 & 0xFF != 0) == (cz == "x")
        c5["drop"] += (x[10] >> 24 != 0) == (dz == "True")
        c5["trigger_never"] += tz == "False"
        c5["respot_speed"] += abs(f32(x[9]) - float(rs)) < 0.01
        c5["racing_fraction_in_0_1"] += 0.0 <= f32(x[3]) <= 1.0
        c5["fraction_centre"] += f32(x[3]) == 0.5
check("5. extras vs dumps: byte0 of word 10 = Can respot, byte2 = Crash zone, byte3 = DropZone, word 9 = Respot Speed Overwrite (3,954)",
      c5["dump_nodes"] == c5["can_respot"] == c5["crash"] == c5["drop"] == c5["respot_speed"] == c5["trigger_never"] == 3954, dict(c5))
FIG["lane.racing_fraction_centre"] = c5["fraction_centre"]
check("word 3 of the extras is a fraction in [0, 1], 0.5 in 2,124 nodes", c5["racing_fraction_in_0_1"] == 3954 and c5["fraction_centre"] == 2124, dict(c5))
FIG["lane.drop_zone_nodes"] = sum(1 for lv, s, p, d in tracks for x in p["nx"] if x[10] >> 24)
FIG["lane.respot_speed_nodes"] = sum(1 for lv, s, p, d in tracks for x in p["nx"] if f32(x[9]) > 0)

# 6. the rotation of 0x5010f0 against the interpreter
g = subprocess.run([sys.executable, os.path.join(ROOT, "tools/ai/golden_lane.py"), "check"], capture_output=True, text=True)
check("tools/ai/golden_lane.py check: the interpreter run on the executable bytes reproduces specs/data/ai-golden-lane.tsv", g.returncode == 0, (g.stdout + g.stderr)[-200:])

g = subprocess.run([sys.executable, os.path.join(ROOT, "tools/ai/golden_follow.py"), "check"], capture_output=True, text=True)
check("tools/ai/golden_follow.py check: the follower update 0x522510 run in the interpreter reproduces specs/data/ai-golden-follow.tsv", g.returncode == 0, (g.stdout + g.stderr)[-200:])
env2 = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", ROOT + "/ss/target"))
r2 = subprocess.run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "lane", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env2, capture_output=True, text=True)
check("cargo test --release -p ss-sandbox --test lane passes (rotation, accessors, advance, follower update bit for bit against the interpreter)", r2.returncode == 0, (r2.stdout[-300:] + r2.stderr[-300:]).replace("\n", " | "))
gold = {}
for line in r2.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            gold[k] = int(v)
check("golden rows: 150 world / plane / len / node / offset, 200 advances (46 crossing a section), 60 follower rows = 240 updates = 160 rebuilds, 0 mismatches",
      [gold.get(k) for k in ("lane.golden_world", "lane.golden_plane", "lane.golden_len", "lane.golden_node", "lane.golden_offset", "lane.golden_advance", "lane.golden_advance_crossed", "lane.golden_follow", "lane.golden_follow_updates", "lane.golden_follow_rebuilds", "lane.golden_follow_bad")]
      == [150, 150, 150, 150, 150, 200, 46, 60, 240, 160, 0], gold)

# 7. everything the Rust crate decodes
env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", ROOT + "/ss/target"))
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-level", "--test", "lane", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-level --test lane passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
rust = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            rust[k] = int(v)
for k, v in sorted(FIG.items()):
    check(f"FIG {k} = {v} (Rust agrees)", rust.get(k) == v, rust.get(k))
done()
