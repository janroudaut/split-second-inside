"""SPEC assets-1: the `ss-assets` crate reads the game data to the figures of docs/17 and docs/23, and the Python
references agree with it.

  The Rust tests (`cargo test --release -p ss-assets`) assert and print `FIG key=value` lines; this check runs them,
  then recomputes the same quantities in Python from independent code (tools/formats, a bounded archive sniff, regular
  expressions over the extracted `.params`, the exe's lexer tables) and compares.
  Differences with the older checks that this one measures instead of assuming:
  - check_chapter2.py sniffs 16 bytes at `offset`, which runs into the next entry for entries under 16 bytes; those
    entries sniff as `bin` there and as `text` here (100 entries).
  - 15 entries whose recovered name has another extension also carry the r0108 magic; they are outside the 12,346
    files of the older r0108 checks (11 variant A, 4 variant B).
  - the exe's lexer ends a word at `;`: the 6,306 lines `name; = bool;` lose their name and are never loaded.
  History: the first census asserted the figures of check_chapter2 (13,639 bin / 3,023 text) and failed by 100 entries;
  the cause was measured (bounded head) before the expectation changed. The first SXET pairing (entry 2j <-> image j for
  every doubled container) failed on 529 entries; pairs share a hash (5,411), other entries have no known image.
"""
import collections
import glob
import mmap
import os
import re
import struct
import subprocess
import sys

import numpy as np
from common import GAME, ROOT, check, done, out_glob, out_walk

sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import r0108  # noqa: E402
import sxet  # noqa: E402
from common import lzss  # noqa: E402

SS = os.path.join(ROOT, "ss")

# ---------------------------------------------------------------- 1. Rust side
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(SS, "target"), CARGO_BUILD_JOBS="3")
LOG = os.environ.get("SS_ASSETS_CARGO_LOG")  # reuse the output of an earlier run while editing the Python part
if LOG and os.path.exists(LOG):
    r = subprocess.CompletedProcess([], 0, open(LOG).read(), "")
else:
    r = subprocess.run(["cargo", "test", "--release", "-p", "ss-assets", "--", "--nocapture", "--test-threads=1"], cwd=SS, env=env, capture_output=True, text=True)
    if LOG:
        open(LOG, "w").write(r.stdout)
check("cargo test --release -p ss-assets passes (unit tests + 6 data tests with their assertions)", r.returncode == 0, r.stdout[-200:].replace("\n", " | ") + r.stderr[-200:])
fig = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            fig[k] = int(v)
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-assets"], cwd=SS, env=env, capture_output=True, text=True)
check("ss-assets builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
check("the crate forbids unsafe code and does no I/O (no std::fs / std::io / std::net in src/)",
      "#![forbid(unsafe_code)]" in open(SS + "/ss-assets/src/lib.rs").read()
      and not re.search(r"std::(fs|net|io::(Read|Write|Seek))|File::", "".join(open(p).read() for p in glob.glob(SS + "/ss-assets/src/*.rs"))))

# ---------------------------------------------------------------- 2. archive census (bounded head)
arks = sorted(glob.glob(GAME + "/data/**/*.ark", recursive=True))


def sniff(h):
    if h[:4] == b"IRDS": return "IRDS"
    if h[:4] == b"RDHS": return "RDHS"
    if h[:4] == b"CXF\0": return "CXF"
    if h[:4] == b"SXET": return "SXET"
    if h[:3] == b"GFX": return "GFX"
    if h[:8] == bytes.fromhex("57e0e05710c0c010"): return "w57"
    if h[:4] == bytes.fromhex("01000800"): return "r0108"
    if all(32 <= c < 127 or c in (9, 10, 13) for c in h[:16]): return "text"
    return "bin"


bounded, spill = collections.Counter(), collections.Counter()
params_n = entries = 0
for p in arks:
    with open(p, "rb") as fh, mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as m:
        n = struct.unpack_from("<I", m, 8)[0]
        for i in range(n):
            flag, off, st, sz, h = struct.unpack_from("<5I", m, 0x18 + 20 * i)
            entries += 1
            if st == 0:
                continue
            if flag:
                real = struct.unpack_from("<I", m, off)[0]
                a, b = lzss(bytes(m[off + 4:off + 4 + st - 4]), 16), lzss(bytes(m[off + 4:off + 84]), 16)
            else:
                real = st
                a, b = bytes(m[off:off + min(16, st)]), bytes(m[off:off + 16])
            a = a[:min(real, 16)]
            bounded[sniff(a)] += 1
            spill[sniff(b)] += 1
            params_n += a.startswith(b"!directory: /") and sniff(a) == "text"
check("42 archives, 37,113 entries", len(arks) == 42 and entries == 37113 == fig["entries"] and fig["archives"] == 42, f"{len(arks)}, {entries}")
check("the unbounded 16-byte sniff (check_chapter2 before the fix, reading past short entries) gives 13,639 bin / 3,023 text; bounded to the entry it gives 13,539 / 3,123: 100 entries move",
      (spill["bin"], spill["text"], bounded["bin"], bounded["text"]) == (13639, 3023, 13539, 3123), (dict(spill), dict(bounded)))
check("Rust kinds equal the bounded Python census (r0108, IRDS, RDHS, CXF, SXET, w57, GFX, bin, text, params)",
      (fig["bin"], fig["r0108"], fig["irds"], fig["text"], fig["rdhs"], fig["cxf"], fig["sxet"], fig["w57"], fig["gfx"], fig["params"])
      == (bounded["bin"], bounded["r0108"], bounded["IRDS"], bounded["text"], bounded["RDHS"], bounded["CXF"], bounded["SXET"], bounded["w57"], bounded["GFX"], params_n),
      {k: fig[k] for k in ("bin", "r0108", "irds", "text", "params")})

# ---------------------------------------------------------------- 3. r0108: Python parser on every file with the magic
totals = collections.Counter()
odd = collections.Counter()
for dp, _d, fs in out_walk(os.path.join(ROOT, "out")):
    for f in fs:
        path = os.path.join(dp, f)
        with open(path, "rb") as fh:
            head = fh.read(8)
        if head[:4] != bytes.fromhex("01000800"):
            continue
        d = open(path, "rb").read()
        is_odd = not f.endswith(".r0108")
        variant_b = struct.unpack_from("<I", d, 4)[0] != 0x10
        rr = r0108.parse(d, variant_b)
        for t in (totals, odd) if is_odd else (totals,):
            t["files"] += 1
            t["B" if variant_b else "A"] += 1
            t["decls"] += len(rr["decls"])
            t["nodes"] += len(rr["nodes"])
            t["draws"] += len(rr["draws"])
            t["buffers"] += len(rr["buffers"])
            t["bounds"] += len(rr["bounds"])
            t["records"] += sum(len(b["records"]) for b in rr["bounds"])
            t["members"] += sum(len(m["entries"]) for m in rr["members"])
            if not variant_b:
                t["A_nodes"] += len(rr["nodes"])
                t["bound_nodes_A"] += sum(nd["draw"] is not None for nd in rr["nodes"])
        if is_odd:
            st = None
            if variant_b:
                st = r0108.parse_b_prefix(d)["stream_start"]
            else:
                st = r0108.stream_start(d, rr)
            if st is not None and rr["bounds"] and rr["nodes"]:
                ms = r0108.meshes(d, rr, d[st:])
                odd["B_meshes" if variant_b else "A_meshes"] += len(ms)
                odd["B_draws" if variant_b else "A_draws"] += len(rr["draws"])
                odd["B_good" if variant_b else "A_good"] += sum(m["score"] > 0.95 for m in ms)
check("every file with the r0108 magic in out/ parses in Python: 12,361 = 12,346 .r0108 + 15 with another extension",
      totals["files"] == 12361 == fig["model.models"] and odd["files"] == 15, (totals["files"], odd["files"]))
check("variant split A 11,396 / B 965 equals Rust; the 15 odd files are 11 A + 4 B (so 11,385 / 961 for the .r0108 files of docs/17)",
      (totals["A"], totals["B"]) == (fig["model.A"], fig["model.B"]) == (11396, 965) and (odd["A"], odd["B"]) == (11, 4), (dict(totals), dict(odd)))
check("Python and Rust agree on the sums of declarations, nodes, draws, buffers, bounds elements, pass records and entries over all 12,361 files",
      all(totals[k] == fig["model.all_" + k] for k in ("decls", "nodes", "draws", "buffers", "bounds", "records", "members")),
      {k: (totals[k], fig.get("model.all_" + k)) for k in ("decls", "nodes", "draws", "buffers", "bounds", "records", "members")})
check("pass entries: 317,767 over the 12,361 files, 317,608 (docs/17 section 5.6) without the odd files", totals["members"] - odd["members"] == 317608 and totals["members"] == fig["model.all_members"])
check("variant A: 299,537 nodes of which 299,521 bound (Rust equals Python); the .r0108 files alone have the 299,460 nodes of docs/17, so the odd files add 77",
      totals["A_nodes"] == fig["model.A_nodes"] == 299537 and totals["bound_nodes_A"] == fig["model.A_nodes_bound"] == 299521 and totals["A_nodes"] - odd["A_nodes"] == 299460,
      (totals["A_nodes"], odd["A_nodes"], totals["bound_nodes_A"]))
check("meshes of the odd files (internal streams): the Rust totals are the documented figures plus the odd files (A 298,426 + , B 6,035 +; V29: the 32-bit draws add 26 A and 1 B meshes to the T28 figures)",
      fig["model.A_meshes"] == 298426 + odd["A_meshes"] + 0 and fig["model.A_good"] == 297171 + odd["A_good"]
      and fig["model.B_meshes"] == 6035 + odd["B_meshes"] and fig["model.B_draws"] == 6035 + odd["B_draws"],
      (fig["model.A_meshes"], odd["A_meshes"], fig["model.A_good"], odd["A_good"], fig["model.B_meshes"], odd["B_meshes"]))

# ---------------------------------------------------------------- 4. SXET layout (independent Python walk)
c = collections.Counter()
FM = {b"DXT1": 33, b"DXT4": 36, b"DXT5": 37, b"\0\0\0\0": 2}
for f in sorted(out_glob(os.path.join(ROOT, "out/**/*.sxet"))):
    d = open(f, "rb").read()
    if len(d) < 0x40:
        continue
    u = lambda o: struct.unpack_from("<I", d, o)[0]
    n = u(0x10)
    ents = [struct.unpack_from("<9I", d, 0x28 + 64 * k) for k in range(n)]
    p, imgs = u(0xC) + 16, []
    while d[p + 4:p + 8] == b"DDS ":
        imgs.append((p + 4, u(p)))
        p += 4 + u(p)
    doubled = n > 0 and u(0x18) * 2 == n
    c["containers"] += 1
    c["image_count_ok"] += len(imgs) == (n // 2 if doubled else n)
    c["doubled"] += doubled
    if p < len(d):
        c["tail"] += 1
        if d[p:p + 4] != b"MN2C":
            continue
        q, names = p + 4, []
        while q < len(d):
            hh, ln = struct.unpack_from("<2I", d, q)
            names.append(hh)
            q += 8 + ln
        c["tail_tiles"] += q == len(d) and len(names) == len(imgs)
    for o, s in imgs:
        c["dds"] += 1
        caps2 = u(o + 112)
        c["cube"] += bool(caps2 & 0x200)
        c["volume"] += bool(caps2 & 0x200000)
        lv = sxet.dds_levels(d, o)
        if lv and not caps2 & 0x200000:
            c["size_prefix_exact"] += o + s == lv[2]
            c["size_prefix_n"] += 1
    if doubled:
        for j, (o, s) in enumerate(imgs):
            if ents[2 * j][1] == ents[2 * j + 1][1]:
                c["pairs"] += 1
                e = ents[2 * j]
                c["pair_even_agrees"] += (e[3], e[5], e[6], e[7]) == (FM[d[o + 84:o + 88]], max(u(o + 28), 1), u(o + 16), u(o + 12))
    elif n:
        te = 0x28 + 64 * n
        ds = u(0xC) + 16
        by = {o - 4 - ds: (o, s) for o, s in imgs}
        for k, e in enumerate(ents):
            off = u(te + 16 + 12 * k + 8)
            c["plain_entries"] += 1
            if off in by:
                o = by[off][0]
                c["plain_dir_resolves"] += 1
                c["plain_agrees"] += (e[3], e[5], e[6], e[7]) == (FM[d[o + 84:o + 88]], max(u(o + 28), 1), u(o + 16), u(o + 12))
check("SXET: 1,138 containers of 0x40 bytes or more; the data starts at W3 + 16 and holds n images (1,040) or n/2 (98), each behind a u32 size",
      c["containers"] == 1138 and c["image_count_ok"] == 1138 and c["doubled"] == 98, dict(c))
check("SXET: the size prefix equals the computed DDS length for every 2D and cube image", c["size_prefix_exact"] == c["size_prefix_n"] > 10000, (c["size_prefix_exact"], c["size_prefix_n"]))
check("SXET: 1,128 containers end with 'MN2C' + one (hash, length, name) per image, tiling the file exactly", c["tail"] == 1128 == c["tail_tiles"] == fig["tex.sxet_named"], (c["tail"], c["tail_tiles"]))
check("SXET: plain containers: every directory offset resolves to an image and the entry agrees (format, mips, width, height)",
      c["plain_entries"] == c["plain_dir_resolves"] == c["plain_agrees"], (c["plain_entries"], c["plain_dir_resolves"], c["plain_agrees"]))
check("SXET: 5,411 pairs (hash(2j) == hash(2j+1)) in the doubled containers; the even entry agrees with image j",
      c["pairs"] == c["pair_even_agrees"] == fig["tex.streamed_half"] == 5411, (c["pairs"], c["pair_even_agrees"]))
check("Rust agrees: 9,767 entries have an image and all agree; 278 cube maps and 121 volume textures among the 10,654 DDS",
      fig["tex.entry_with_image"] == fig["tex.entry_matches_image"] == c["plain_entries"] + c["pair_even_agrees"] == 9767
      and (fig["tex.dds_cube"], fig["tex.dds_volume"], fig["tex.dds"]) == (c["cube"], c["volume"], c["dds"]) == (278, 121, 10654),
      (c["cube"], c["volume"], c["dds"]))

# ---------------------------------------------------------------- 5. .params
sys.path.insert(0, os.path.join(ROOT, "tools/cameras"))
ASSIGN = re.compile(r"^(?:\t|    )('(?:[^'\\]|\\.)*'|[^\s=]+) = (.*?);\s*$")
tot = collections.Counter()
for dp, _d, fs in out_walk(os.path.join(ROOT, "out")):
    for f in fs:
        path = os.path.join(dp, f)
        with open(path, "rb") as fh:
            if fh.read(11) != b"!directory:":
                continue
        tot["files"] += 1
        for line in open(path, encoding="latin1").read().replace("\r", "").split("\n"):
            m = ASSIGN.match(line)
            if not m:
                continue
            tot["assign"] += 1
            name, body = m.groups()
            tot["unloadable_bool"] += not name.startswith("'") and name.endswith(";") and body in ("true", "false")
            tot["empty"] += body == ""
            tot["quoted"] += body.startswith("'")
check("params: 1,302 files, 390,935 assignment lines (regular expression)", tot["files"] == 1302 == fig["params.files"] and tot["assign"] == 390935, dict(tot))
check("params: the lines `name; = bool;` number 6,306; the Rust parser loads exactly the other lines minus the 25 whose value the exe drops",
      tot["unloadable_bool"] == 6306 and fig["params.entries"] + fig["params.empty"] + fig["params.dropped_values"] + tot["unloadable_bool"] == tot["assign"],
      (tot["unloadable_bool"], fig["params.entries"], fig["params.empty"], fig["params.dropped_values"]))
check("params: empty values (10,248) and quoted strings (24,912) equal the regex counts", (fig["params.empty"], fig["params.str_quoted"]) == (tot["empty"], tot["quoted"]) == (10248, 24912))

# the lexer tables of the exe
exe = open(GAME + "/SplitSecond.exe", "rb").read()
SECS = [(0x401000, 0x1000, 0x799F91), (0xB9B000, 0x79B000, 0x159837), (0xCF5000, 0x8F5000, 0x70000)]
fo = lambda va: next(f + va - v for v, f, s in SECS if v <= va < v + s)
tab = exe[fo(0xABB52C):fo(0xABB52C) + 0x3D]
tg = struct.unpack_from("<2I", exe, fo(0xABB524))
word = {chr(0x23 + i) for i in range(0x3D) if tg[tab[i]] == 0xABB519}
check("exe 0xabb4f0 (word character): letters, digits and exactly '# . @ _' from its table; ';' is not a word character",
      word == set("#.@_") and tg == (0xABB519, 0xABB51D) and ";" not in word, sorted(word))
from capstone import CS_ARCH_X86, CS_MODE_32, Cs  # noqa: E402

dis = {i.address: f"{i.mnemonic} {i.op_str}" for i in Cs(CS_ARCH_X86, CS_MODE_32).disasm(exe[fo(0xABC460):fo(0xABC460) + 844], 0xABC460)}
check("parser 0xabc460: a name token must be followed by token 9 ('='), a path by token 3 (':'), else the pair is dropped (jne 0xabc743)",
      dis[0xABC5DF] == "cmp edi, 9" and dis[0xABC5E2] == "jne 0xabc743" and dis[0xABC591] == "cmp edi, 3" and dis[0xABC594] == "jne 0xabc743")
check("parser: after '=' the value cases are 0xd int, 0xe float, 0xb string/bool, 5 list; any other id (0xa path included) calls no slot",
      [dis[a] for a in (0xABC5FE, 0xABC625, 0xABC653, 0xABC6CB)] == ["cmp edi, 0xd", "cmp edi, 0xe", "cmp edi, 0xb", "cmp edi, 5"])
done()
