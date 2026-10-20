"""SPEC materials-1: the material system data (docs/33) - CXF structure, RDHS/IRDS/CXF agreement, the device-variant digit,
the link from a model's material key to a shader pair, and the pass keys - measured twice: by the `ss-materials` Rust tests
(FIG lines) and by independent Python (tools/formats parsers, a bounded exe disassembly).

  - the 1,280 CXF files (by magic) parse to the last byte: header, N blocks (name, vertex stage, pixel stage), `DNE\\0`;
    37,815 blocks, equal to the RDHS blocks archive by archive; no shader name has two different bytecodes in one archive
  - a stage table lists float4 constants (kind 2) and samplers (kind 3); every IRDS parameter and sampler whose name is in
    the table has the same register / slot / count (121,252 parameters, 50,974 samplers); IRDS names with no table row are
    constants the compiler removed (12,917 parameters, 509 samplers)
  - the table is not the CTAB of the bytecode: `gPackedOutput` is remapped (15,176 of 75,630 stages), a few more differ, 10,526
    rows have no CTAB entry (vertex-texture skinning, deform, particle fragments) and 335 CTAB entries have no row
  - the first character of the block name is a device variant: the exe (0x5105f0) overwrites it with '0' + the depth-texture
    mode byte of the device object (0x50d340: INTZ 1, RAWZ 2, DF24/DF16 3, none 0) and falls back to the stored name
  - every IRDS record has its shader in the library of its archive; digits 0 and 2 exist for all 43,079 records, 1/3/4 for 8,554
  - the IRDS record key is read from the file (0x507f90 stores a virtual read at +0x6c) and no code hashes it; records are
    kept per file in a key-sorted array (0x512d00 insertion, 0x512ee0 lookup)
  - 12,361 models, 317,767 (pass, material) entries, 19 pass keys (CRC-32 of 19 names): 317,389 entries resolve to a record
    and a shader pair in the library of their archive; 378 name a key no IRDS record has (all in `.static` archives of levels)
  - a record is per (material, pass): 18,095 of 18,300 (archive, key) pairs are used under one pass key, 203 under two, 2 under three
  - in every set of five digits the pixel shader of 0, 1, 3, 4 is one bytecode and the vertex shader of 1, 3, 4 is one (3,323 sets)
  History: the first CTAB equality claim ("the stage table is the CTAB") failed on 17,316 of 75,630 stages and was replaced by the
  per-row classification above. The first duplicate-key claim ("keys are unique per archive") failed: 23,425 records repeat a key
  of another IRDS file of the same archive, 474 with different content (sampler states only).
"""
import collections
import os
import re
import subprocess
import sys
import zlib

import capstone
from common import GAME, ROOT, check, done, out_walk

sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import cxf  # noqa: E402
import irds  # noqa: E402
import r0108  # noqa: E402
import rdhs  # noqa: E402
from fcommon import OUT  # noqa: E402

SS = os.path.join(ROOT, "ss")
PER_MAT = {1: 18095, 2: 203, 3: 2}

# ---------------------------------------------------------------- 1. Rust side
env = dict(os.environ, CARGO_BUILD_JOBS="2")
env.setdefault("CARGO_TARGET_DIR", os.path.join(SS, "target"))
LOG = os.environ.get("SS_MATERIALS_CARGO_LOG")
if LOG and os.path.exists(LOG):
    r = subprocess.CompletedProcess([], 0, open(LOG).read(), "")
else:
    r = subprocess.run(["cargo", "test", "--release", "-p", "ss-materials", "--", "--nocapture", "--test-threads=1"], cwd=SS, env=env, capture_output=True, text=True)
    if LOG:
        open(LOG, "w").write(r.stdout)
check("cargo test --release -p ss-materials passes (4 unit tests + 6 data tests with their assertions)", r.returncode == 0, r.stdout[-200:].replace("\n", " | ") + r.stderr[-200:])
fig = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            if v.lstrip("-").isdigit():
                fig[k] = int(v)
fig["hits"] = [int(x) for x in re.findall(r"hits_by_digit=\[([^\]]*)\]", r.stdout)[0].split(",")] if "hits_by_digit" in r.stdout else []
import ast  # noqa: E402

reg = ast.literal_eval(re.search(r"registers=(\{.*?\})\n", r.stdout).group(1)) if "registers=" in r.stdout else {}
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-materials"], cwd=SS, env=env, capture_output=True, text=True)
check("ss-materials builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(SS, "ss-materials/src", f)).read() for f in os.listdir(os.path.join(SS, "ss-materials/src")))
check("the crate forbids unsafe code and does no I/O (no std::fs / std::net / File:: in src/)",
      "#![forbid(unsafe_code)]" in open(SS + "/ss-materials/src/lib.rs").read() and not re.search(r"std::(fs|net|io::(Read|Write|Seek))|File::", src))

# ---------------------------------------------------------------- 2. corpus by magic
M = collections.defaultdict(list)
for root, _, fl in out_walk(OUT):
    for fn in fl:
        p = os.path.join(root, fn)
        with open(p, "rb") as fh:
            m = fh.read(4)
        if m in (b"CXF\0", b"RDHS", b"IRDS"):
            M[m].append(p)


def archive(p):
    rel = os.path.relpath(p, OUT).split(os.sep)
    return "levels/" + rel[1] if rel[0] == "levels" else rel[0]


cx = collections.defaultdict(list)       # archive -> parsed CXF files
for p in M[b"CXF\0"]:
    cx[archive(p)].append(cxf.parse(open(p, "rb").read()))
check("1,280 CXF files by magic parse to the last byte (header, blocks, DNE terminator)", len(M[b"CXF\0"]) == 1280 == fig["cxf_files"], len(M[b"CXF\0"]))
nb = sum(len(f["blocks"]) for fs in cx.values() for f in fs)
rd = collections.defaultdict(list)
for p in M[b"RDHS"]:
    rd[archive(p)] += rdhs.parse(open(p, "rb").read())["blocks"]
check("37,815 CXF blocks = 37,815 RDHS blocks, and the block names are the same set in each of the 18 archives",
      nb == fig["cxf_blocks"] == fig["rdhs_blocks"] == sum(len(v) for v in rd.values()) == 37815
      and len(cx) == 18 and all({b["name"] for f in cx[a] for b in f["blocks"]} == {b["name"] for b in rd[a]} for a in cx), nb)
conflict = 0
digits = collections.Counter()
for a, fs in cx.items():
    seen = {}
    for f in fs:
        sets = collections.defaultdict(str)
        for b in f["blocks"]:
            key = (b["vs"]["code"], b["ps"]["code"])
            if seen.setdefault(b["name"], key) != key:
                conflict += 1
            sets[b["name"][1:]] += b["name"][0]
        for d in sets.values():
            digits["".join(sorted(d))] += 1
share = collections.Counter()
for a, fs in cx.items():
    for f in fs:
        g = collections.defaultdict(dict)
        for b in f["blocks"]:
            g[b["name"][1:]][b["name"][0]] = b
        for d in g.values():
            if len(d) == 5:
                share["sets"] += 1
                share["ps 0=1=3=4"] += d["0"]["ps"]["code"] == d["1"]["ps"]["code"] == d["3"]["ps"]["code"] == d["4"]["ps"]["code"]
                share["vs 1=3=4"] += d["1"]["vs"]["code"] == d["3"]["vs"]["code"] == d["4"]["vs"]["code"]
                share["vs 0!=1"] += d["0"]["vs"]["code"] != d["1"]["vs"]["code"]
                share["ps 2!=0"] += d["2"]["ps"]["code"] != d["0"]["ps"]["code"]
check("in every five-digit set the pixel shader of 0, 1, 3, 4 is one bytecode and the vertex shader of 1, 3, 4 is one; the vertex shader of 0 and the pixel shader of 2 differ from them",
      share["sets"] == 3323 and all(share[k] == 3323 for k in ("ps 0=1=3=4", "vs 1=3=4", "vs 0!=1", "ps 2!=0")), dict(share))
check("no shader name has two different bytecodes inside one archive (library lookup by name is unambiguous)", conflict == 0 == fig["conflicting_shaders"], conflict)
check("each base name has either the digits {0,2} (10,600 per-file sets) or {0,1,2,3,4} (3,323)",
      dict(digits) == {"02": 10600, "01234": 3323} and fig["errors"] == 0, dict(digits))

# stage table against the CTAB of the bytecode
same = differ = packed = table_only = ctab_only = stages = 0
kinds = set()
for fs in cx.values():
    for f in fs:
        for b in f["blocks"]:
            for st in (b["vs"], b["ps"]):
                stages += 1
                ct = {c[0]: c for c in cxf.ctab(st["code"]) if c[1] in (2, 3)}
                names = {c["name"] for c in st["consts"]}
                for c in st["consts"]:
                    kinds.add(c["kind"])
                    t = ct.get(c["name"])
                    if t is None:
                        table_only += 1
                    elif (t[2], t[3]) == (c["register"], c["count"]):
                        same += 1
                    else:
                        differ += 1
                        packed += c["name"] == "gPackedOutput"
                ctab_only += sum(1 for n in ct if n not in names)
check("75,630 stages: the Rust CTAB comparison equals the Python one (same / differ / gPackedOutput / table only / CTAB only)",
      (stages, same, differ, packed, table_only, ctab_only) == (fig["shaders_parsed"], fig["same"], fig["differ"], fig["differ_gpackedoutput"], fig["table_only"], fig["ctab_only"])
      == (75630, 556608, 15230, 15176, 10526, 335), (stages, same, differ, packed, table_only, ctab_only))
check("stage-table kinds are only 2 (float4) and 3 (sampler)", kinds == {2, 3}, kinds)

# IRDS records against the stage tables
recs = collections.defaultdict(list)
for p in M[b"IRDS"]:
    recs[archive(p)] += irds.parse(open(p, "rb").read())["records"]
nrec = sum(len(v) for v in recs.values())
hit = collections.Counter()
ptot = pin = pok = stot = sin = sok = 0
for a, rs in recs.items():
    byname = {}
    for f in cx[a]:
        for b in f["blocks"]:
            byname.setdefault(b["name"], b)
    for rec in rs:
        for d in range(6):
            hit[d] += (str(d) + rec["name"][1:]) in byname
        blk = byname[rec["name"]]
        for ents, st in ((rec["g0"], blk["vs"]), (rec["g1"], blk["ps"])):
            for e in ents:
                ptot += 1
                row = next((c for c in st["consts"] if c["name"] == e["name"] and c["kind"] == 2), None)
                pin += row is not None
                pok += row is not None and (row["register"], row["count"]) == (e["id"], e["count"])
        for s in rec["g2"]:
            stot += 1
            row = next((c for c in blk["ps"]["consts"] if c["name"] == s["name"] and c["kind"] == 3), None)
            sin += row is not None
            sok += row is not None and row["register"] == s["slot"]
check("43,079 IRDS records in 3,918 files; every record has its base shader in the CXF library of its archive",
      nrec == fig["records"] == 43079 and hit[0] == nrec and len(M[b"IRDS"]) == fig["irds_files"] == 3918, (nrec, hit[0]))
check("variant digits: 0 and 2 exist for every record, 1/3/4 for 8,554, 5 for none (Rust fallback test agrees)",
      [hit[d] for d in range(6)] == [43079, 8554, 43079, 8554, 8554, 0] == fig["hits"], [hit[d] for d in range(6)])
check("every IRDS parameter and sampler present in the stage table has the same register / slot / count; the others were removed by the compiler",
      (ptot, pin, pok, stot, sin, sok) == (fig["params"], fig["params_in_table"], fig["params_register_ok"], fig["samplers"], fig["samplers_in_table"], fig["samplers_slot_ok"])
      and pin == pok == 121252 and sin == sok == 50974 and ptot == 134169 and stot == 51483, (ptot, pin, pok, stot, sin, sok))

check("the stored bytecode reads the CTAB register of gPackedOutput (15,176 of 15,176 stages), never the stage-table one; of the other 38 float rows with another register 36 are read at both and 2 at the CTAB one",
      reg.get("  gPackedOutput: CTAB only") == 15176 == reg.get("  (gPackedOutput)") and reg.get("  code reads the CTAB register only") == 15178 and reg.get("  code reads both") == 36
      and reg.get("float rows with other registers") == 15214 and reg.get("  code reads neither", 0) == 0, reg)
check("the 6,418 float rows and 4,108 sampler rows that only the stage table lists are not used by the stored code (6,413 float rows unread, 4,108 samplers undeclared): they belong to code the engine links in",
      reg.get("float table-only rows") == 6418 and reg.get("  code does not read it") == 6413 and reg.get("  code reads the table register") == 5
      and reg.get("sampler table-only rows") == 4108 and reg.get("  not declared there") == 4108, reg)

# ---------------------------------------------------------------- 3. pass keys
KEYS = {
    "opaque": 0xf7748979, "alphatest": 0x800c69b3, "shadow_opaque": 0xd926c6b4, "shadow_alphatest": 0xebff0f9c,
    "corona": 0x984930d9, "decal_alphablend": 0x5426fba6, "pre_zed": 0x019e6c8c, "opaque_far": 0x8d80f6c4,
    "opaquebackdrop": 0x4aeae701, "unlit": 0x718cb0e2, "decal_alphatest": 0x63f5f0f3, "alpha": 0x2f1fc695,
    "default": 0x1ca1ff20, "posh_alpha": 0x187abcc0, "alphatest_reflection": 0x669719d0, "opaque_reflection": 0xff9d9911,
    "skydome": 0x33a6fb64, "ss_water": 0xa54b25b6, "alpha_motion": 0xf101821c,
}
crc = lambda s: zlib.crc32(s.encode()) ^ 0xFFFFFFFF
check("the 19 pass keys of the models are the CRC-32 (no final inversion) of 19 lower-case names; 'error' hashes to the error shader a222438e",
      all(crc(n) == k for n, k in KEYS.items()) and crc("error") == 0xa222438e)

# ---------------------------------------------------------------- 4. models: key -> record -> shader pair
lib = {a: {r["key"] for r in rs} for a, rs in recs.items()}


def lib_of(a):
    return "levels/" + a.split("/")[1].split("__")[0] if a.startswith("levels/") and "__sectors__" in a else a


entries = resolved = models = 0
unres_by = collections.Counter()
per_mat = collections.defaultdict(set)
passes = set()
for root, _, fl in out_walk(OUT):
    for fn in fl:
        p = os.path.join(root, fn)
        with open(p, "rb") as fh:
            head = fh.read(8)
        if head[:4] != bytes.fromhex("01000800"):
            continue
        d = open(p, "rb").read()
        rr = r0108.parse(d, int.from_bytes(head[4:8], "little") != 0x10)
        models += 1
        keys = lib.get(lib_of(archive(p)), set())
        for m in rr["members"]:
            passes.add(m["key"])
            for e in m["entries"]:
                entries += 1
                per_mat[(lib_of(archive(p)), e["material"])].add(m["key"])
                if e["material"] in keys:
                    resolved += 1
                else:
                    unres_by[lib_of(archive(p))] += 1
check("12,361 models, 317,767 (pass, material) entries, 19 distinct pass keys, all of them named",
      (models, entries, len(passes)) == (fig["models"], fig["entries"], fig["pass_keys"]) == (12361, 317767, 19) and passes == set(KEYS.values()), (models, entries, len(passes)))
check("317,389 entries resolve to a record in the library of their archive (and so to a shader pair), 378 do not; Rust and Python agree",
      resolved == fig["resolved"] == 317389 and entries - resolved == fig["unresolved_record"] == 378 and fig["unresolved_shader"] == 0
      and all(k.startswith("levels/") for k in unres_by) and fig["resolved_in_other_archive"] == 0, (resolved, dict(unres_by)))
check("a material key is used under one pass key in all but a few cases: pass keys per (archive, key) pair: 18,095 pairs with one, 203 with two, 2 with three",
      sum(collections.Counter(len(v) for v in per_mat.values()).values()) == len(per_mat) and collections.Counter(len(v) for v in per_mat.values()) == PER_MAT, collections.Counter(len(v) for v in per_mat.values()))
check("32 draws are referenced by no entry and 36 entries name a node without a draw (documented, not resolved)",
      (fig["unreferenced_draws"], fig["entries_no_draw"]) == (32, 36), (fig["unreferenced_draws"], fig["entries_no_draw"]))

# ---------------------------------------------------------------- 5. exe facts (bounded disassembly)
exe = open(GAME + "/SplitSecond.exe", "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def dis(va, n):
    return [(i.address, f"{i.mnemonic} {i.op_str}") for i in md.disasm(exe[va - 0x400000:va - 0x400000 + n], va)]


def has(va, n, *texts):
    lines = [t for _, t in dis(va, n)]
    return all(any(x in t for t in lines) for x in texts)


f5105f0 = [t for _, t in dis(0x5105f0, 0x110)]
check("0x5105f0 builds the name with sprintf, then overwrites its first character with '0' + byte [[0xd64708] + 0xb50]",
      all(x in f5105f0 for x in ("mov ecx, dword ptr [0xd64708]", "mov dl, byte ptr [ecx + 0xb50]", "add dl, 0x30", "mov byte ptr [0xd72364], dl")))
check("0x5105f0 falls back to the name as stored and reports \"couldn't find shader %s\" (0xbc0488) when neither exists",
      "push 0xbc0488" in f5105f0 and exe[0xbc0488 - 0x400000:].startswith(b"couldn't find shader %s"))
f50d340 = [t for _, t in dis(0x50d340, 0x1c0)]
w50d = [t for t in f50d340 if "[esi + 0xb50]" in t and t.startswith("mov dword ptr")]
check("0x50d340 stores the depth-texture mode: INTZ 1, RAWZ 2, DF24 3, DF16 3, none 0, and 5 when a later format test fails",
      w50d == ["mov dword ptr [esi + 0xb50], ebx", "mov dword ptr [esi + 0xb50], 2", "mov dword ptr [esi + 0xb50], edi",
               "mov dword ptr [esi + 0xb50], edi", "mov dword ptr [esi + 0xb50], 0", "mov dword ptr [esi + 0xb50], 5"]
      and all(x in f50d340 for x in ("mov ebx, 1", "mov edi, 3", "push 0x5a544e49", "push 0x5a574152", "push 0x34324644", "push 0x36314644")), w50d)
check("0x50d340 runs on the object [0xd64708] (call site 0xa1392f: mov ecx, [0xd64708]; call 0x50d340)",
      has(0xa13922, 0x14, "mov ecx, dword ptr [0xd64708]", "call 0x50d340"))
check("0x507f90 stores the first 32-bit value read from the stream into the material at +0x6c (the record key), unhashed",
      has(0x507fb7, 0x10, "call edx", "mov dword ptr [esi + 0x6c], eax"))
check("0x512d00 reads 'SSNI' (0x494e5353), builds one material per record with 0x507f90 and inserts it in a key-sorted array; 0x512ee0 searches it with 0x53c5e0, reports \"Can't find material combo with CRC 0x%08x\" and then builds the material \"error\" (0xbc05c8)",
      has(0x512d40, 8, "0x494e5353") and has(0x512db4, 0x80, "call 0x508130", "call 0x507f90") and has(0x512ee0, 0x90, "call 0x53c5e0", "push 0xbc05d0")
      and exe[0xbc05d0 - 0x400000:].startswith(b"Can't find material combo with CRC 0x%08x") and exe[0xbc05c8 - 0x400000:].startswith(b"error\0")
      and has(0x512f52, 0x40, "push 0xbc05c8"))
f516a80 = [t for _, t in dis(0x516a80, 0x290)]
check("0x516a80 applies a sampler state block: SetSamplerState (device slot +0x114) with types 1..9, 0xa, 0xb, 0xc, 0xd; vertex samplers at index + 0xf1",
      sum("dword ptr [ebp + 0x114]" in t or "dword ptr [edx + 0x114]" in t or "dword ptr [ebx + 0x114]" in t or "dword ptr [ecx + 0x114]" in t for t in f516a80) >= 13
      and "add ecx, 0xf1" in f516a80 and {f"push {n}" for n in range(1, 10)} | {f"push 0x{n:x}" for n in range(10, 14)} <= set(f516a80))
done()
