"""SPEC formats-open: the five open points of docs/17 section 11, measured on the whole corpus and on the exe.

  B  r0108 variant B (961 files) = the variant A body behind a prefix: W2 records of 24 bytes, G groups of 36 bytes
     describing three extra vertex streams per vertex buffer (float16 position + normal, bone indices, blend weights).
  H  the 1,255 meshes outside their node box are float16 meshes whose error is the float16 rounding step.
  S  the SRDS sections of RDHS are empty; the shader names of every RDHS block are listed in the CXF files.
  T  the .bin files without r0108 are streamed DDS textures, the large half of the SXET entry pairs.
  P  the pass keys are the engine string hash (CRC-32, exe 0xa37720) of the pass names registered at 0x7a0ce0..0x7a1700.
  History (statements that failed first and were corrected, never loosened to pass):
  - B groups: "c == vertex count" failed on 673 of 1,899 groups; the data show count, count + 1, or one extra 512-chunk.
  - B stream 1 positions: "100% equal" failed on 376 rows; they sit in 5 groups (one declaration picked by stride alone,
    four with 16 zero rows), so the claim became >= 99.98% with exactly 5 groups named.
  - SXET: "n == 2 x images means pairs" is false in resident (85 files); restricted to the 11 level containers.
  - DDS size: cube maps (6 faces, 170) and uncompressed images (30) were missing from the first size formula.
  - Archive scope: named CXF/RDHS files under resident subfolders were assigned to the wrong archive.
  - Pass-key entry total: 312,866 was a guess, measured 317,608. The 8 float16 exceptions were first attributed to the
    airport_test_03 model of the same stem; they are in the graveyard one (draw == node index holds there too).
"""
import collections
import csv
import os
import re
import struct
import sys
import numpy as np
from common import GAME, ROOT, check, done, out_walk

sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import irds  # noqa: E402
import r0108  # noqa: E402
import rdhs  # noqa: E402
import sxet  # noqa: E402
from fcommon import OUT, crc_name, files  # noqa: E402
from link_streams import stream_stem  # noqa: E402

EXE = open(GAME + "/SplitSecond.exe", "rb").read()


def scope(f):
    return os.path.relpath(os.path.dirname(os.path.dirname(f)), OUT)


def ulp16(v):
    return 2.0 ** (np.floor(np.log2(np.maximum(np.abs(v), 2.0 ** -14))) - 10)


def archive_of(f):
    rel = os.path.relpath(f, OUT).split(os.sep)
    return "/".join(rel[:2]) if rel[0] == "levels" else rel[0]


def u32(d, o):
    return struct.unpack_from("<I", d, o)[0]


def outside_by_half_step(m, r):
    """True when the mesh exceeds its node box by at most half a float16 step per axis."""
    nd = r["nodes"][m["node"]]
    p = m["pos"][m["used"]]
    lo, hi = np.array(nd["min"]), np.array(nd["max"])
    ex = np.maximum(np.maximum(lo - p.min(0), p.max(0) - hi), 0)
    mag = np.abs(np.stack([p.min(0), p.max(0), lo, hi])).max(0)
    return bool((ex <= ulp16(mag) / 2 * 1.001 + 1e-6).all())


# ---------------------------------------------------------------- B: variant B
c = collections.Counter()
arch = collections.Counter()
for f in files("r0108"):
    d = open(f, "rb").read()
    if u32(d, 4) == 0x10:
        continue
    c["B"] += 1
    arch[archive_of(f)] += 1
    w1, w2, w3, g, ptr = struct.unpack_from("<5I", d, 4)
    c["header"] += w3 == 0x10 and ptr == 0x18 + 24 * w2 - 8 and w1 == ptr + 36 * g
    r = r0108.parse(d, True)
    pb = r0108.parse_b_prefix(d)
    c["body"] += bool(r["nodes"]) and bool(r["buffers"])
    c["decls_at"] += r["decls_at"] == w1 + 12
    recs = pb["records"]
    c["rec_fixed"] += all(x[1] == 0 and x[3] == 2 and x[5] == 16 and x[0] < len(r["decls"]) for x in recs)
    c["rec_pairs"] += all((x[2], x[4]) == (0, 0) or (x[2] > 0 and x[4] == 8) for x in recs)
    c["footer"] += struct.unpack_from("<5I", d, pb["stream_start"] - 20) == (1, 0, 0, len(d) - pb["stream_start"], 0)
    c["internal"] += struct.unpack_from("<2I", d, len(d) - 8) != (1, 1)
    st = d[pb["stream_start"]:]
    grp_ok = size_ok = chain_ok = True
    wnz = {}
    for gr in pb["groups"]:
        buf = r["buffers"][gr["buffer"]] if gr["buffer"] < len(r["buffers"]) else None
        n = gr["c"] * gr["m"]
        k = buf["count"] if buf else 0
        grp_ok &= buf is not None and (gr["m"] == 1 and gr["c"] in (k, k + 1) or gr["c"] == 512 and gr["m"] - -(-k // 512) in (0, 1))
        c["extra_unit"] += buf is not None and (gr["m"] == 1 and gr["c"] == k + 1 or gr["c"] == 512 and gr["m"] > -(-k // 512))
        size_ok &= (gr["size1"], gr["size2"], gr["size3"]) == (16 * n, 8 * n, 8 * n)
        chain_ok &= gr["off2"] == gr["off1"] + gr["size1"] and gr["off3"] == gr["off2"] + gr["size2"]
        if buf is None:
            continue
        a1, a2, a3 = r0108.aux_streams(d, pb, gr)
        k = buf["count"]
        vb = np.frombuffer(st[buf["offset"]:buf["offset"] + k * buf["stride"]], dtype="u1").reshape(k, buf["stride"])
        decl = next(x for x in r["decls"] if x["stride"] == buf["stride"])
        pos = r0108.decode_positions(vb, decl)
        c["rows"] += k
        eq = np.isclose(a1[:k, :3].astype(np.float32), pos, rtol=2 ** -10, atol=1e-3, equal_nan=True).all(1)
        c["pos_eq"] += int(eq.sum())
        c["pos_bad_groups"] += not eq.all()
        c["w_is_1"] += int((a1[:k, 3] == 1).sum())
        c["idx_int"] += int((a2[:k] == np.round(a2[:k])).all(1).sum())
        w = a3[:k].astype(np.float64)
        sm = w.sum(1)
        c["w_ok"] += int(((w >= 0).all(1) & (w <= 1).all(1) & ((np.abs(sm - 1) < 0.02) | (sm == 0))).sum())
        c["w_zero"] += int((sm == 0).sum())
        wnz[gr["buffer"]] = sm > 0
        c["groups"] += 1
    ms = r0108.meshes(d, r, st)
    c["b_draws"] += len(r["draws"])
    c["b_meshes"] += len(ms)
    for m in ms:
        inside = m["score"] > 0.95
        c["b_out_half"] += not inside and outside_by_half_step(m, r)
        if m["buffer"] not in wnz:
            c["b_nogroup_in"] += inside
            c["b_nogroup_out"] += not inside
        elif wnz[m["buffer"]][m["used"]].mean() > 0.5:
            c["b_weighted_in"] += inside
            c["b_weighted_out"] += not inside
        else:
            c["b_rigid_in"] += inside
            c["b_rigid_out"] += not inside
    c["groups_ok"] += grp_ok
    c["sizes_ok"] += size_ok
    c["chain_ok"] += chain_ok
n = c["B"]
check("variant B: 961 files, header relations W3 = 0x10, ptr = 0x18 + 24*W2 - 8, W1 = ptr + 36*G", n == 961 and c["header"] == n, f"B={n}, header={c['header']}")
check("variant B: found only in the powerplay archives and resident (no level archive, no .static)",
      dict(arch) == {"resident": 203, "downtownpowerplays": 201, "powerplantpowerplays": 159, "dockspowerplays": 132, "graveyardpowerplays": 102,
                     "airport_test_03powerplays": 82, "end_sequencepowerplays": 82}, f"{dict(arch)}")
check("variant B: the declarations start at W1 + 8 and the variant A body parses (nodes, buffers)", c["body"] == n and c["decls_at"] == n, f"parsed={c['body']}")
check("variant B: 24-byte records (decl, 0, element, 2, offset, 16), offset 0 for element 0 else 8", c["rec_fixed"] == n and c["rec_pairs"] == n, f"fixed={c['rec_fixed']}, pairs={c['rec_pairs']}")
check("variant B: 36-byte groups name a vertex buffer, c*m = vertex count (m=1) or 512-chunks, plus at most one unit; sizes 16/8/8 bytes per vertex, contiguous", c["groups_ok"] == n and c["sizes_ok"] == n and c["chain_ok"] == n, f"groups={c['groups']}, ok={c['groups_ok']}/{c['sizes_ok']}/{c['chain_ok']}, with one extra unit={c['extra_unit']}")
check("variant B: all streams internal, footer [1,0,0,P,0] ends exactly at the last auxiliary stream", c["internal"] == n and c["footer"] == n, f"internal={c['internal']}, footer={c['footer']}")
check("variant B: stream 1 positions equal the vertex buffer positions (float16 rounding) for >= 99.98% of the rows; the rest sits in 5 groups",
      c["pos_eq"] >= 0.9998 * c["rows"] and c["pos_bad_groups"] == 5, f"rows={c['rows']}, equal={c['pos_eq']}, groups with a difference={c['pos_bad_groups']}")
check("variant B: stream 1 w component is 1.0 for >= 98% of the rows", c["w_is_1"] >= 0.98 * c["rows"], f"w=1 for {c['w_is_1']}/{c['rows']}")
check("variant B: stream 2 values are integers (bone indices) for 100% of the rows", c["idx_int"] == c["rows"], f"{c['idx_int']}/{c['rows']}")
check("variant B: stream 3 values are weights in [0,1] summing to 1 or to exactly 0, for 100% of the rows", c["w_ok"] == c["rows"], f"{c['w_ok']}/{c['rows']}, zero-weight rows={c['w_zero']}")

check("variant B: the body decodes like variant A (6,034 meshes for 6,035 draws)", c["b_draws"] == 6035 and c["b_meshes"] == 6034, f"meshes={c['b_meshes']}, draws={c['b_draws']}")
check("variant B: every mesh whose vertices carry weights lies inside its node box; the 1,729 zero-weight meshes outside it exceed it by more than a float16 step",
      c["b_out_half"] == 0 and c["b_weighted_out"] == 0 and c["b_weighted_in"] == 2889 and c["b_rigid_out"] == 1729 and c["b_rigid_in"] == 135 and c["b_nogroup_out"] == 0 and c["b_nogroup_in"] == 1281,
      f"weighted in/out={c['b_weighted_in']}/{c['b_weighted_out']}, zero-weight in/out={c['b_rigid_in']}/{c['b_rigid_out']}, no group in/out={c['b_nogroup_in']}/{c['b_nogroup_out']}")

# RDHS vertex inputs and the skinning shader of the exe data
inp = collections.Counter()
for f in files("rdhs"):
    for b in rdhs.parse(open(f, "rb").read())["blocks"]:
        for v in b["inputs"]:
            if v["name"] in ("indices", "weights"):
                inp[(v["name"], v["fmt"], v["usage"])] += 1
check("RDHS declares vertex inputs indices (usage 2 BLENDINDICES) and weights (usage 1 BLENDWEIGHT), 4 components",
      inp[("weights", 4, 1)] == 1838 and inp[("indices", 4, 2)] == 12683, f"weights={inp[('weights', 4, 1)]}, indices={inp[('indices', 4, 2)]}")
skin = open(ROOT + "/out/resident/shaders/skin.ops", "rb").read()
check("skin.ops (shader bytecode of the data) names the inputs vertexBoneIndex and vertexWeight, and the exe the vertex texture skinning",
      b"vertexBoneIndex\0" in skin and b"vertexWeight\0" in skin and b"vertexTextureSkinning_packedData\0" in EXE, "")

# ---------------------------------------------------------------- H: float16 meshes outside their node box
h = collections.Counter()
odd = set()
for f in files("r0108"):
    d = open(f, "rb").read()
    if u32(d, 4) != 0x10:
        continue
    r = r0108.parse(d)
    s = r0108.stream_start(d, r)
    stream = d[s:] if s is not None else None
    adir = os.path.basename(os.path.dirname(os.path.dirname(f)))
    if stream is None and adir.endswith(".static") and r["buffers"]:
        bf = f"{OUT}/levels/{adir[:-7]}.stream/_unnamed/{stream_stem(int(os.path.basename(f).split('.')[0], 16)):08x}.bin"
        if os.path.exists(bf):
            stream = open(bf, "rb").read()[12:]
    if stream is None or not r["bounds"] or not r["nodes"]:
        continue
    for m in r0108.meshes(d, r, stream):
        h["meshes"] += 1
        if m["score"] > 0.95:
            continue
        h["out"] += 1
        decl = r["decls"][m["decl"]]
        h["f16"] += next(e[2] for e in decl["elements"] if e[3] == 0) == 16
        h["internal"] += s is not None
        ok = outside_by_half_step(m, r)
        h["half_ulp"] += ok
        h["small"] += len(m["tris"]) < 30
        if not ok:
            odd.add(os.path.relpath(f, OUT))
check("1,255 meshes have < 95% of their vertices inside the node box (as in check_r0108_format)", h["out"] == 1255 and h["meshes"] == 298400, f"outside={h['out']}/{h['meshes']}")
check("all of them are float16 position meshes of internal streams", h["f16"] == h["out"] and h["internal"] == h["out"], f"float16={h['f16']}, internal={h['internal']}")
check("1,247 of them lie outside the box by at most half a float16 step at their coordinate magnitude", h["half_ulp"] >= 1247, f"within half step={h['half_ulp']}/{h['out']}")
check("the other 8 all belong to one model (graveyard, c14a787d)", len(odd) == 1 and next(iter(odd)).endswith("c14a787d.r0108"), f"models={sorted(odd)}")

# ---------------------------------------------------------------- S: SRDS and CXF
magic = collections.defaultdict(list)
for root, _, fl in out_walk(OUT):
    for fn in fl:
        p = os.path.join(root, fn)
        with open(p, "rb") as fh:
            m = fh.read(4)
        if m == b"CXF\0":
            magic["cxf"].append(p)
        elif m == b"RDHS":
            magic["rdhs"].append(p)
names_by_scope = collections.defaultdict(set)
for p in magic["rdhs"]:
    for b in rdhs.parse(open(p, "rb").read())["blocks"]:   # parse() raises on a non-empty SRDS
        names_by_scope[archive_of(p)].add(b["name"])
pat = re.compile(rb"[0-4]x[0-9a-f]{8}\0")
cxf_names = collections.defaultdict(set)
count_ok = 0
for p in magic["cxf"]:
    d = open(p, "rb").read()
    s = {m.group()[:-1].decode() for m in pat.finditer(d)}
    cxf_names[archive_of(p)] |= s
    count_ok += u32(d, 0xC) == len(s)
all_blocks = set().union(*names_by_scope.values())
all_cxf = set().union(*cxf_names.values())
check("1,280 RDHS files by magic (6 under other extensions) parse with every SRDS section empty", len(magic["rdhs"]) == 1280, f"rdhs={len(magic['rdhs'])}")
check("1,280 CXF files by magic (9 under other extensions)", len(magic["cxf"]) == 1280, f"cxf={len(magic['cxf'])}")
check("every CXF header word 3 equals the number of block names stored in it", count_ok == 1280, f"{count_ok}/1280")
check("the 5,330 distinct RDHS block names are exactly the names stored in the CXF files", len(all_blocks) == 5330 and all_blocks == all_cxf, f"blocks={len(all_blocks)}, cxf names={len(all_cxf)}")
check("in each of the 18 archives with shaders the CXF names equal the RDHS block names", len(names_by_scope) == 18 and all(names_by_scope[s] == cxf_names[s] for s in names_by_scope), f"archives={len(names_by_scope)}")

# ---------------------------------------------------------------- T: streamed textures
stream_bins = [f for f in files("bin") if ".stream/" in f]
res_bins = [f for f in files("bin") if f"{os.sep}resident{os.sep}" in f and re.fullmatch(r"[0-9a-f]{8}\.bin", os.path.basename(f))]
nohdr = []
for f in stream_bins + res_bins:
    d = open(f, "rb").read()
    if not (len(d) >= 12 and struct.unpack_from("<3I", d, 0) == (0, len(d) - 12, 0)):
        nohdr.append(f)
check("5,751 hex-named .bin files without the (0,size,0) r0108 stream header, in the .stream archives and resident",
      len(nohdr) == 5751, f"count={len(nohdr)}")
sb = [f for f in nohdr if ".stream/" in f]
dds_ok = size_ok = 0
kinds = collections.Counter()
bin_info = {}
for f in sb:
    d = open(f, "rb").read()
    lv = sxet.dds_levels(d, 4) if d[4:12] == sxet.DDS_MAGIC else None
    dds_ok += lv is not None
    size_ok += lv is not None and u32(d, 0) == len(d) - 4 == lv[2] - 4
    if lv:
        bin_info[f] = (lv, d)
        kinds[(lv[0], lv[3])] += 1
check("every one of the 5,409 .bin of the .stream archives is u32 size + a DDS whose header size matches", len(sb) == 5409 and dds_ok == 5409 and size_ok == 5409, f"dds={dds_ok}, exact size={size_ok}/{len(sb)}")
check("the 5,409 textures are DXT1 3,104 (170 cube maps of 6 faces), DXT4 2,275 and 30 uncompressed",
      kinds == {(b"DXT1", 1): 2934, (b"DXT1", 6): 170, (b"DXT4", 1): 2275, (b"\0\0\0\0", 1): 30}, f"{dict(kinds)}")
rb = [f for f in nohdr if f not in sb]
rdds = sum(open(f, "rb").read(12)[4:12] == sxet.DDS_MAGIC for f in rb)
check("in resident: 342 hex-named files without header, 87 DDS (the others are other payloads or under 12 bytes)", len(rb) == 342 and rdds == 87, f"files={len(rb)}, dds={rdds}")

sx = {}
for f in files("sxet"):
    d = open(f, "rb").read()
    if len(d) >= 0x40:
        sx[f] = (sxet.parse(d), d)
levels = sorted({os.path.basename(os.path.dirname(os.path.dirname(f))).replace(".stream", "").split("__")[0] for f in sb})
lv_ok = lv_n = ord_ok = ord_n = 0
tail_ok = tail_n = tail_same = 0
placeholders = {}
for f, (p, d) in sx.items():
    for i in p["images"]:
        r = sxet.dds_levels(d, i)
        if r and r[3] == 1 and max(r[1][0][:2]) <= 64 and r[2] <= len(d):
            placeholders.setdefault((r[0], r[1][0][0], r[1][0][1], d[r[1][0][2]:r[2]]), set()).add(scope(f))
for lvl in levels:
    big = collections.Counter()
    seq = []
    for f, (p, d) in sx.items():
        if scope(f) == f"levels/{lvl}" and len(p["entries"]) == 2 * len(p["images"]) and p["images"]:
            e = p["entries"][1::2]
            big.update((x["fmt"], x["faces"] if x["faces"] == 6 else 1, x["width"], x["height"], x["mips"]) for x in e)
            seq.append(e)
    bins = sorted(f for f in sb if os.path.basename(os.path.dirname(os.path.dirname(f))).startswith(lvl + "__"))
    cnt = collections.Counter()
    for f in bins:
        lv, d = bin_info[f]
        cnt[({b"DXT1": 33, b"DXT4": 36}.get(lv[0], 2), lv[3], lv[1][0][0], lv[1][0][1], len(lv[1]))] += 1
    lv_n += len(bins)
    lv_ok += sum((big & cnt).values())
    if len(seq) == 1 and len(seq[0]) == len(bins):
        ord_n += len(bins)
        ord_ok += sum((x["width"], x["height"], x["mips"]) == (bin_info[f][0][1][0][0], bin_info[f][0][1][0][1], len(bin_info[f][0][1])) for x, f in zip(seq[0], bins))
for f, (lv, d) in bin_info.items():
    if lv[3] != 1:
        continue
    tail_n += 1
    for a, b, o, s in lv[1][1:]:
        if max(a, b) <= 64 and (lv[0], a, b, d[o:lv[2]]) in placeholders:
            tail_ok += 1
            tail_same += scope(f).split("__")[0] in placeholders[(lv[0], a, b, d[o:lv[2]])]
            break
check("per level, the large entries of the paired SXET entries and the .bin headers (format, size, mips) agree for 100%", lv_ok == lv_n == 5409, f"agree={lv_ok}/{lv_n}, levels={len(levels)}")
check("the 1,138 SXET files hold n or n/2 images", all(len(p["images"]) in (len(p["entries"]), len(p["entries"]) // 2) for p, _ in sx.values()), f"sxet={len(sx)}")
pairs = [(lvl, p) for lvl in levels for f, (p, _) in sx.items() if scope(f) == f"levels/{lvl}" and len(p["entries"]) == 2 * len(p["images"]) and len(p["images"]) > 100]
check("each of the 11 levels has one streaming SXET: entries 2j (embedded) and 2j+1 (large) share a hash",
      len(pairs) == 11 and all(p["entries"][2 * j]["hash"] == p["entries"][2 * j + 1]["hash"] and p["entries"][2 * j]["width"] <= 16 for _, p in pairs for j in range(len(p["images"]))),
      f"streaming sxet={len(pairs)}, pairs={sum(len(p['images']) for _, p in pairs)}")
check("when one SXET holds a level's pairs, bins sorted by name follow its entry order (size and mips)", ord_n > 0 and ord_ok == ord_n, f"in order={ord_ok}/{ord_n}")
check("the small mips of a streamed .bin equal an embedded SXET texture (placeholder), mostly in the same level", tail_ok >= 0.98 * tail_n and tail_same >= 0.99 * tail_ok, f"matched={tail_ok}/{tail_n}, same level={tail_same}")

gaps = collections.Counter()
for lvl in levels:
    st = sorted(int(os.path.basename(f)[:8], 16) for f in sb if os.path.basename(os.path.dirname(os.path.dirname(f))).startswith(lvl + "__"))
    gaps.update(b - a for a, b in zip(st, st[1:]))
carry = {1} | {31 ** (k - 1) - 9 * (31 ** (k - 1) - 1) // 30 for k in range(2, 8)}
carry_n = sum(v for g, v in gaps.items() if g in carry)
check("name gaps in a level are those of a decimal counter under h*31+c (1, 22, 673, ...): >= 99%", carry_n >= 0.99 * sum(gaps.values()), f"counter gaps={carry_n}/{sum(gaps.values())}, other={[(g, v) for g, v in gaps.items() if g not in carry][:6]}")

# ---------------------------------------------------------------- P: pass keys
tab = struct.unpack_from("<256I", EXE, 0x7C53D8)
std = []
for i in range(256):
    x = i
    for _ in range(8):
        x = (x >> 1) ^ 0xEDB88320 if x & 1 else x >> 1
    std.append(x)
code = EXE[0xA37720 - 0x400000:0xA37760 - 0x400000]
check("exe 0xbc53d8 holds the standard CRC-32 table and 0xa37720 xors it per byte with init -1, no final xor, no case folding",
      list(tab) == std and bytes.fromhex("83caff") in code and bytes.fromhex("33148dd8" + "53bc00") in code and bytes.fromhex("5e8910") in code and b"\xf7\xd2" not in code,
      "table equal, loop bytes present")
cnt_keys = collections.Counter()
keyfile = collections.defaultdict(set)
for f in files("r0108"):
    d = open(f, "rb").read()
    for m in r0108.parse(d, True)["members"]:
        cnt_keys[m["key"]] += len(m["entries"])
code = EXE[0x7A0CE0 - 0x400000:0x7A1700 - 0x400000]
reg = {}
for m in re.finditer(rb"\x68(....)\xb9(....)", code):
    a = struct.unpack("<I", m.group(1))[0]
    if 0xB00000 < a < 0xD00000:
        s = EXE[a - 0x400000:EXE.index(b"\0", a - 0x400000)]
        if 2 < len(s) < 40 and s.isascii():
            reg[crc_name(s)] = s.decode()
pool = {}
for r in list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]:
    if len(r) > 1 and 2 <= len(r[1]) <= 60:
        pool[crc_name(r[1])] = r[1]
check("19 distinct pass keys in the r0108 records", len(cnt_keys) == 19 and sum(cnt_keys.values()) == 317_608, f"keys={len(cnt_keys)}, entries={sum(cnt_keys.values())}")
check("15 keys are the hash of a pass name literal registered in the exe functions 0x7a0d60..0x7a1658", len(set(cnt_keys) & set(reg)) == 15, f"registered names={len(reg)}, keys matched={len(set(cnt_keys) & set(reg))}")
check("18 keys are the hash of a string of the exe (the others: default, skydome, opaque_far)", len(set(cnt_keys) & set(pool)) == 18 and {pool[k] for k in set(cnt_keys) - set(reg) if k in pool} == {"default", "skydome", "opaque_far"},
      f"matched={len(set(cnt_keys) & set(pool))}, missing={['%08x' % k for k in set(cnt_keys) - set(pool)]}")
check("the most frequent key 0xf7748979 is 'opaque' (216,944 entries); 'alpha_motion' (inferred, no exe string) hashes to the last key",
      pool.get(0xF7748979) == "opaque" and cnt_keys[0xF7748979] == 216_944 and crc_name("alpha_motion") == 0xF101821C and 0xF101821C in cnt_keys,
      f"entries={cnt_keys[0xF7748979]}")

# the same hash names shader programs; the IRDS ids are not hashes of any known string
blk = {int(n[2:], 16) for n in all_blocks}
res = {pool[k] for k in blk if k in pool}
rows = list(csv.reader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))[1:]
strings = {r[1] for r in rows} | set(pool.values())
ikeys = set()
for f in files("irds"):
    ikeys.update(r["key"] for r in irds.parse(open(f, "rb").read())["records"])


def h31(b):
    x = 0
    for ch in b:
        x = (x * 31 + ch) & 0xFFFFFFFF
    return x


none = sum(crc_name(v) in ikeys or crc_name(v.lower()) in ikeys or h31(v.encode()) in ikeys or h31(v.lower().encode()) in ikeys for v in strings)
check("61 of the 2,074 shader name hashes (the 8 digits of 0x...) are the hash of an exe string ('error', 'PointLight', 'SpotLight'...)",
      len(blk) == 2074 and len(res) == 61 and {"error", "PointLight", "SpotLight", "GaussianFilter"} <= res, f"hashes={len(blk)}, resolved={len(res)}")
check(f"the {len(ikeys):,} IRDS record keys match no string of the exe nor of ark-names (CRC or h*31+c, case kept or folded)", none == 0, f"hits={none}, strings tried={len(strings)}")
done()
