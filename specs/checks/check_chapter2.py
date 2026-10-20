"""SPEC ch2-1: numbers of docs/review/02-data-and-archives.md, re-measured from the 42 archives and the exe.

  A. inventory: families, sizes, entry kinds (empty / stored / compressed), compression ratio, table order, shared hashes
  B. LZSS: independent decode of the small archives, the ring-fill trap, the decoder in the exe (0x5747c0)
  C. the path hash: h = h*31 + c in the archives, h = h*31 + tolower(c) in the exe (0x571080), the lookup (0x5710c0)
  D. names: the 22,692 recovered paths, grades, stages, what stays anonymous
  E. content: magics per family, text kinds, textures inside SXET containers
"""
import bisect
import collections
import csv
import glob
import mmap
import os
import re
import struct
import subprocess

import capstone
from common import GAME, ROOT, SSARK, arks, check, done, hash_path

EXE = GAME + "/SplitSecond.exe"
exe = open(EXE, "rb").read()
TL, TS = 0x401000, 0x799F91
text = exe[0x1000:0x1000 + TS]
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
X86 = capstone.x86
fns = sorted((int(r[0], 16), int(r[2])) for r in list(csv.reader(open(ROOT + "/analysis/functions.tsv"), delimiter="\t"))[1:])
starts = [f[0] for f in fns]
fsize = dict(fns)
STR = list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]


def ins(f):
    return list(md.disasm(text[f - TL:f - TL + fsize[f]], f))


def owner(a):
    i = bisect.bisect_right(starts, a) - 1
    return starts[i]


def family(p):
    b = os.path.basename(p)
    return ("stream" if b.endswith(".stream.ark") else "static" if b.endswith(".static.ark") else "powerplays" if b.endswith("powerplays.ark")
            else "global" if b in ("resident.ark", "seclusion.ark") else "level")


def sniff(h):
    if h[:4] == b"IRDS":
        return "IRDS"
    if h[:4] == b"RDHS":
        return "RDHS"
    if h[:4] == b"CXF\0":
        return "CXF"
    if h[:4] == b"SXET":
        return "SXET"
    if h[:3] == b"GFX":
        return "GFX"
    if h[:8] == bytes.fromhex("57e0e05710c0c010"):
        return "w57"
    if h[:4] == bytes.fromhex("01000800"):
        return "r0108"
    if all(32 <= c < 127 or c in (9, 10, 13) for c in h[:16]):
        return "text"
    return "bin"


def lzss(src, size, fill=0):
    ring, r, out, i = bytearray([fill]) * 4096, 4078, bytearray(), 0
    while i < len(src) and len(out) < size:
        flags = src[i]
        i += 1
        for b in range(8):
            if len(out) >= size or i >= len(src):
                break
            if flags >> b & 1:
                c = src[i]
                i += 1
                out.append(c)
                ring[r] = c
                r = (r + 1) & 4095
            else:
                if i + 1 >= len(src):
                    break
                pos, n = src[i] | (src[i + 1] & 0xF0) << 4, (src[i + 1] & 15) + 3
                i += 2
                for k in range(n):
                    c = ring[(pos + k) & 4095]
                    out.append(c)
                    ring[r] = c
                    r = (r + 1) & 4095
    return bytes(out)


# --- A. inventory ------------------------------------------------------------------------------------------------------
files = arks()
fam = collections.defaultdict(collections.Counter)
hashes = collections.defaultdict(dict)
sniffed = collections.Counter()
text_kind = collections.Counter()
first_magic = {}
sorted_tables = dup_in_table = header_bad = bad_flag = 0
for p in files:
    f = family(p)
    with open(p, "rb") as fh, mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as m:
        w = struct.unpack_from("<6I", m, 0)
        n = w[2]
        header_bad += w != (0x10000, 0x10 + 20 * n, n, 0x10, 0, 0x10 + 20 * n)
        fam[f]["archives"] += 1
        fam[f]["bytes"] += len(m)
        hs = []
        for i in range(n):
            flag, off, st, sz, h = struct.unpack_from("<5I", m, 0x18 + 20 * i)
            hs.append(h)
            bad_flag += flag not in (0, 1)
            fam[f]["entries"] += 1
            if st == 0:
                fam[f]["empty"] += 1
                continue
            if flag:
                real = struct.unpack_from("<I", m, off)[0]
                fam[f]["lzss"] += 1
                head = lzss(bytes(m[off + 4:off + 84]), 16)
            else:
                real = st
                fam[f]["stored"] += 1
                head = bytes(m[off:off + 16])
            fam[f]["stored_bytes"] += st
            fam[f]["real_bytes"] += real
            head = head[:real]
            kind = sniff(head)
            fam[f]["m_" + kind] += 1
            sniffed[kind] += 1
            if kind == "text":
                text_kind["params" if head.startswith(b"!directory: /") else "xml" if head[:1] == b"<" else "other"] += 1
            hashes[h][os.path.basename(p)] = (flag, st, real, f)
            first_magic.setdefault(h, kind)
        sorted_tables += hs == sorted(hs)
        dup_in_table += len(hs) - len(set(hs))
sumf = lambda k: sum(fam[f][k] for f in fam)
check("42 archives: 2 global (resident, seclusion), 7 powerplays (6 levels and the front-end), 11 levels, 11 static, 11 stream",
      sumf("archives") == 42 and [fam[f]["archives"] for f in ("global", "powerplays", "level", "static", "stream")] == [2, 7, 11, 11, 11],
      {f: fam[f]["archives"] for f in fam})
check("total size 4,617,290,039 bytes (4.30 GiB); resident.ark alone 833,114,112 bytes (794.5 MiB)",
      sumf("bytes") == 4617290039 and os.path.getsize(GAME + "/data/resident.ark") == 833114112, sumf("bytes"))
check("all 42 headers follow the skeleton [0x10000, 0x10 + 20n, n, 0x10, 0, 0x10 + 20n]; every table is sorted by ascending hash; no hash repeats inside an archive; the flag field is 0 or 1 everywhere",
      header_bad == 0 and sorted_tables == 42 and dup_in_table == 0 and bad_flag == 0, (header_bad, sorted_tables, dup_in_table, bad_flag))
check("37,113 entries: 51 empty (23 powerplays, 5 level, 23 resident/seclusion), 11,933 stored uncompressed, 25,129 compressed",
      (sumf("entries"), sumf("empty"), sumf("stored"), sumf("lzss")) == (37113, 51, 11933, 25129) and (fam["powerplays"]["empty"], fam["level"]["empty"], fam["global"]["empty"]) == (23, 5, 23),
      (sumf("entries"), sumf("empty"), sumf("stored"), sumf("lzss")))
check("static archives: 8,424 entries, all stored; stream archives: 9,613 entries, all compressed; powerplays 2,645 stored of 8,595 non-empty; levels 329 of 3,586; global 535 of 6,844",
      (fam["static"]["entries"], fam["static"]["stored"], fam["stream"]["entries"], fam["stream"]["lzss"]) == (8424, 8424, 9613, 9613)
      and (fam["powerplays"]["stored"], fam["level"]["stored"], fam["global"]["stored"]) == (2645, 329, 535))
tot_st, tot_real = sumf("stored_bytes"), sumf("real_bytes")
check("4,616,523,434 stored payload bytes expand to 6,908,488,991 (ratio 0.668); stream archives: 2,259,949,061 -> 3,169,816,320 (0.713), levels 651,337,734 -> 1,155,272,973 (0.564), global 834,631,752 -> 1,423,344,780 (0.586)",
      (tot_st, tot_real) == (4616523434, 6908488991) and round(tot_st / tot_real, 3) == 0.668
      and (fam["stream"]["stored_bytes"], fam["stream"]["real_bytes"]) == (2259949061, 3169816320) and round(fam["stream"]["stored_bytes"] / fam["stream"]["real_bytes"], 3) == 0.713
      and (fam["level"]["stored_bytes"], fam["level"]["real_bytes"]) == (651337734, 1155272973) and round(fam["level"]["stored_bytes"] / fam["level"]["real_bytes"], 3) == 0.564
      and (fam["global"]["stored_bytes"], fam["global"]["real_bytes"]) == (834631752, 1423344780), (tot_st, tot_real))
TABLE = {"global": (2, 6867, 23, 535, 6309, 834770944, 834631752, 1423344780), "powerplays": (7, 8618, 23, 2645, 5950, 312936448, 312754265, 602204296),
         "level": (11, 3591, 5, 329, 3257, 651421696, 651337734, 1155272973), "static": (11, 8424, 0, 8424, 0, 558019366, 557850622, 557850622),
         "stream": (11, 9613, 0, 0, 9613, 2260141585, 2259949061, 3169816320)}
check("the family table of the chapter (archives, entries, empty, stored, compressed, file bytes, payload stored bytes, payload real bytes) matches the archives",
      all(tuple(fam[f][k] for k in ("archives", "entries", "empty", "stored", "lzss", "bytes", "stored_bytes", "real_bytes")) == v for f, v in TABLE.items()),
      {f: tuple(fam[f][k] for k in ("archives", "entries", "empty", "stored", "lzss", "bytes", "stored_bytes", "real_bytes")) for f in TABLE})
multi = {h: a for h, a in hashes.items() if len(a) > 1}
same = sum(len({v[2] for v in a.values()}) == 1 for a in multi.values())
check("26,665 distinct non-empty hashes; 3,880 occur in more than one archive but only 326 of those have the same decompressed size everywhere (a shared path usually names different content)",
      (len(hashes), len(multi), same) == (26665, 3880, 326), (len(hashes), len(multi), same))
famsets = collections.Counter(tuple(sorted({v[3] for v in a.values()})) for a in hashes.values())
check("the hashes partition by family: powerplays 8,328, stream 6,998, resident+seclusion 6,826+16, static 3,182, level 1,313, and 2 shared by powerplays and resident",
      famsets[("powerplays",)] == 8328 and famsets[("stream",)] == 6998 and famsets[("global",)] == 6842 and famsets[("static",)] == 3182
      and famsets[("level",)] == 1313 and famsets[("global", "powerplays")] == 2 and sum(famsets.values()) == 26665, dict(famsets))

# --- B. LZSS -----------------------------------------------------------------------------------------------------------
dec = {}
for name in ("seclusion.ark", "frontendpowerplays.ark", "end_sequencepowerplays.ark"):
    d = open(GAME + "/data/" + name, "rb").read()
    ok = n_lz = 0
    diff_fill = 0
    for i in range(struct.unpack_from("<I", d, 8)[0]):
        flag, off, st, sz, h = struct.unpack_from("<5I", d, 0x18 + 20 * i)
        if st and flag:
            real = struct.unpack_from("<I", d, off)[0]
            out = lzss(d[off + 4:off + st], real)
            n_lz += 1
            ok += len(out) == real == sz
            diff_fill += lzss(d[off + 4:off + st], real, 0x20) != out
    dec[name] = (n_lz, ok, diff_fill)
check("independent decode: every compressed entry of seclusion.ark (16), frontendpowerplays.ark (21) and end_sequencepowerplays.ark (310) yields exactly its prefix size, equal to the table size",
      dec["seclusion.ark"][:2] == (16, 16) and dec["frontendpowerplays.ark"][:2] == (21, 21) and dec["end_sequencepowerplays.ark"][:2] == (310, 310), dec)
check("ring-fill trap: with a 0x20 fill, 0 of 21 entries of the XML-only frontend archive change but all 16 of seclusion.ark (and 282 of 310 in end_sequencepowerplays.ark) do, so the fill is 0x00",
      dec["frontendpowerplays.ark"][2] == 0 and dec["seclusion.ark"][2] == 16 and dec["end_sequencepowerplays.ark"][2] == 282, {k: v[2] for k, v in dec.items()})
for name, n in (("seclusion.ark", 16), ("frontendpowerplays.ark", 21)):
    r = subprocess.run([SSARK, "verify", GAME + "/data/" + name], capture_output=True, text=True).stdout
    check(f"the Rust reader agrees: ssark verify {name}", f"entries={n} ok={n} fail=0" in r, r.strip())
hits = [TL + m.start() for m in re.finditer(b"\xee\x0f\x00\x00", text)]
dis = ins(0x5747C0)
imms = {op.imm for i in dis for op in i.operands if op.type == X86.X86_OP_IMM}
check("the constant 4078 (0xfee) occurs twice in .text; the occurrence at 0x574833 is inside 0x5747c0, which also uses the 4096-byte ring mask 0xfff, the flag sentinel 0xff00, the nibble masks 0xf0 / 0xf and the 0x400-byte read block",
      len(hits) == 2 and owner(hits[0]) == 0x5747C0 and owner(hits[1]) == 0x8B2E80 and {0xFEE, 0xFFF, 0xFF00, 0xF0, 0xF, 0x400} <= imms, [hex(h) for h in hits])

other = {op.imm for i in ins(0x8B2E80) for op in i.operands if op.type == X86.X86_OP_IMM}
check("the other 0xfee constant (in 0x8b2e80, 310 bytes) has none of the ring mask 0xfff, the sentinel 0xff00 or the 0x400 block, so it is not an LZSS decoder", not ({0xFFF, 0xFF00, 0x400} & other), sorted(hex(x) for x in other))

# --- C. the hash -------------------------------------------------------------------------------------------------------
d = open(GAME + "/data/frontendpowerplays.ark", "rb").read()
ents = [struct.unpack_from("<5I", d, 0x18 + 20 * i) for i in range(struct.unpack_from("<I", d, 8)[0])]
first = min((e for e in ents if e[2]), key=lambda e: e[1])
names = [x for x in lzss(d[first[1] + 4:first[1] + first[2]], struct.unpack_from("<I", d, first[1])[0]).decode().split("\n") if x]
check("the front-end archive lists 19 paths and all 19 hash (h = h*31 + c) to an entry of its own table", len(names) == 19 and {hash_path(x) for x in names} <= {e[4] for e in ents}, len(names))
h = ins(0x571080)
tx = [f"{i.mnemonic} {i.op_str}" for i in h]
check("0x571080 (the exe's path hash) loops over the string: call 0x5312f0 on each character, then h = (h << 5) - h + result",
      "call 0x5312f0" in tx and "shl ecx, 5" in tx and "sub ecx, esi" in tx and "add eax, ecx" in tx and tx[-1].strip() == "ret", tx)
lc = ins(0x5312F0)
check("0x5312f0 maps 'A'..'Z' to +0x20 in its first four instructions (lower-casing; the rest handles Latin-1 letters)",
      [f"{i.mnemonic} {i.op_str}" for i in lc[:5]] == ["mov ecx, dword ptr [esp + 4]", "lea eax, [ecx - 0x41]", "cmp eax, 0x19", "ja 0x531300", "lea eax, [ecx + 0x20]"])
fd = ins(0x5710C0)
tf = [f"{i.mnemonic} {i.op_str}" for i in fd]
check("0x5710c0 (the lookup) hashes the name, then binary-searches a table of 20-byte entries by the u32 at +0x10 with an unsigned compare (jae); the count is read at [this], the table at [this+4]",
      "call 0x571080" in tf and "mov edx, dword ptr [ebx + edx*4 + 0x10]" in tf and "lea edx, [eax + eax*4]" in tf and "jae 0x571102" in tf and "mov ecx, dword ptr [ebp]" in tf and "mov ebx, dword ptr [ebp + 4]" in tf)
check("the same function falls back to a second table, binary-searched by string comparison (call 0x530970) when the hash is not found",
      "call 0x530970" in tf and "cmp dword ptr [ebp + 0xc], 0" in tf, tf[:3])
callers = set()
for i in range(len(text) - 4):
    if text[i] == 0xE8 and TL + i + 5 + struct.unpack_from("<i", text, i + 1)[0] == 0x5710C0:
        callers.add(owner(TL + i))
check("0x5710c0 is called from 0x571390 (the function named by the string 'ArkLoader::do_open(\"%s\")' in strings.tsv)",
      callers == {0x571390, 0x571A60} and any(r[1].startswith('ArkLoader::do_open("%s"): mInstanceCount') and "00571390" in r[2] for r in STR), sorted(hex(c) for c in callers))
vt = {(r[0][4:-2], int(r[3], 16)) for r in (l.split() for l in open(ROOT + "/analysis/rtti-all.txt") if l.startswith(".?AV")) if r[0][4:-2] in ("ArkFactory", "ArkFileFinder", "ArkLoader", "CachedLoader")}
check("RTTI: ArkFactory vtable 0xba0338, ArkLoader 0xba03a4, ArkFileFinder 0xba03ec, CachedLoader 0xba08bc",
      {("ArkFactory", 0xBA0338), ("ArkLoader", 0xBA03A4), ("ArkFileFinder", 0xBA03EC), ("CachedLoader", 0xBA08BC)} <= vt, sorted(vt))
n_h = 26665
check("birthday bound: 26,665 hashes of 32 bits give n(n-1)/2 / 2^32 = 0.083 expected colliding pairs", round(n_h * (n_h - 1) / 2 / 2**32, 3) == 0.083, n_h * (n_h - 1) / 2 / 2**32)
rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
check("all 24,145 recovered paths are lower case with '/' separators and hash to their entry (the exe lower-cases before hashing, so only the lower-case form can match)",
      len(rows) == 24145 and all(r["path"] == r["path"].lower() and "\\" not in r["path"] and hash_path(r["path"]) == int(r["hash"], 16) for r in rows))
upper = [r for r in rows if r["path"].upper() != r["path"]][:200]
check("the hash is case-sensitive without the lower-casing step: upper-casing a recovered path changes its hash (200 samples)", all(hash_path(r["path"].upper()) != int(r["hash"], 16) for r in upper))
arkref = {r[1]: set(r[2].split(",")) for r in STR}
check("string references: %s.Static.ark and %s.Stream.ark by 0x7c6140, %sPowerplays.ark and FrontendPowerplays.ark by 0x7a5100",
      arkref["%s.Static.ark"] == {"007c6140"} and arkref["%s.Stream.ark"] == {"007c6140"} and arkref["%sPowerplays.ark"] == {"007a5100"} and arkref["FrontendPowerplays.ark"] == {"007a5100"})
arkstr = {r[1] for r in STR}
check("the exe also holds prefixed names: data|Resident.ark, installData|%s.ARK, installData|%sPOWERPLAYS.ARK, Resident(noassert)|Vehicles/Handling/Configs/",
      {"data|Resident.ark", "installData|%s.ARK", "installData|%sPOWERPLAYS.ARK", "Resident(noassert)|Vehicles/Handling/Configs/"} <= {r[1] for r in STR})
check("the exe builds archive names from %s.Static.ark, %s.Stream.ark, %sPowerplays.ark (function 0x7c6140 and 0x7a5100), and names Resident.ark, Seclusion.ark, FrontendPowerplays.ark, Data/resident.ark and the -noark switch",
      {"%s.Static.ark", "%s.Stream.ark", "%sPowerplays.ark", "Resident.ark", "Seclusion.ark", "FrontendPowerplays.ark", "Data/resident.ark", "-noark"} <= arkstr)

# --- D. names ----------------------------------------------------------------------------------------------------------
grades = collections.Counter(r["grade"] for r in rows)
p11 = [r for r in rows if r["method"].startswith("P11 ")]
base = [r for r in rows if not r["method"].startswith(("level rule", "P11 ", "P18 ", "R1 ", "R7 ", "W3 ", "J24 "))]
j24 = [r for r in rows if r["method"].startswith("J24 ")]
r7 = [r for r in rows if r["method"].startswith("R7 ")]
w3 = [r for r in rows if r["method"].startswith("W3 ")]
base_grades = collections.Counter(r["grade"] for r in base)
p11_grades = collections.Counter(r["grade"] for r in p11)
p18 = [r for r in rows if r["method"].startswith("P18 ")]
check("24,145 of 26,665 hashes recovered (90.5 %): grade A 22,011, B 1,425, L 528, C 181; 5,520 of them from the level rules (grade A), 1,134 from the P11 rules (A 1,129, B 5), 13 from the P18 rules (A 13), 13,156 from the R1 rules (A 13,156), 211 from the R7 names (A 211), 199 from the W3 rules (A 59, B 140), 1,453 from the J24 rules (A 1,424, B 29), the other 2,459 from the first stages; ssark/names.tsv keeps the 23,964 non-C rows",
      (len(rows), dict(grades)) == (24145, {"A": 22011, "B": 1425, "L": 528, "C": 181}) and round(100 * len(rows) / len(hashes), 1) == 90.5
      and (len(base), dict(base_grades)) == (2459, {"A": 499, "B": 1251, "L": 528, "C": 181})
      and (len(p11), dict(p11_grades)) == (1134, {"A": 1129, "B": 5})
      and len(p18) == 13 and {r["grade"] for r in p18} == {"A"}
      and (len(r7), {r["grade"] for r in r7}) == (211, {"A"}) and (len(w3), dict(collections.Counter(r["grade"] for r in w3))) == (199, {"A": 59, "B": 140})
      and (len(j24), dict(collections.Counter(r["grade"] for r in j24))) == (1453, {"A": 1424, "B": 29})
      and len(open(ROOT + "/ssark/names.tsv").read().splitlines()) == 23964)
stages = list(csv.DictReader(open(ROOT + "/analysis/ark-names-stages.tsv"), delimiter="\t"))
new_by_grade = collections.Counter()
exp_by_grade = collections.Counter()
for s in stages:
    new_by_grade[s["grade"]] += int(s["new"])
    exp_by_grade[s["grade"]] += float(s["chance_hits_bound"])
superseded = {"B": 101, "C": 33, "A": 1}
check("the stage table accounts for every first-stage row (2,594 as run; 135 left the set: 33 grade C and 5 grade B chance hits superseded by P11 and R7 rules, 96 grade B rows re-found with the same path by a grade A P11 rule and upgraded, 1 grade A template guess replaced by an R7 row; the 2,459 left equal their grade counts); its summed chance-hit bound is 27.74 for the 1,852 grade A and B hits as run (1.5 %) and 99.79 for the 214 grade C hits (47 %)",
      all(new_by_grade[g] - superseded.get(g, 0) == base_grades[g] for g in new_by_grade) and round(exp_by_grade["A"] + exp_by_grade["B"], 2) == 27.74 and round(exp_by_grade["C"], 2) == 99.79,
      (dict(new_by_grade), {k: round(v, 2) for k, v in exp_by_grade.items()}))
st_by = {x["stage"]: x for x in stages}
check("the stage 'data paths x .model' adds 1,030 names and the single-slot template stages test 75,871 candidates each; a chance hit has probability 26,665 / 2^32 = 6.2e-6 per candidate",
      int(st_by["data paths x .model"]["new"]) == 1030 and st_by["template %s.model"]["candidates"] == "75871" and round(26665 / 2**32 * 1e6, 1) == 6.2)
grp = collections.Counter()
for r in rows:
    grp[r["group"]] += 1
fam_of = {h: tuple(sorted({v[3] for v in a.values()})) for h, a in hashes.items()}
res = collections.Counter(fam_of[int(r["hash"], 16)] for r in rows)
check("resolved per family: powerplays 8,294, resident+seclusion 4,915 (the 16 seclusion entries included), level 754, stream 6,998, static 3,182, powerplays+resident 2",
      (res[("powerplays",)], res[("global",)], res[("level",)], res[("stream",)], res[("static",)], res[("global", "powerplays")]) == (8294, 4915, 754, 6998, 3182, 2)
      and len(rows) - sum(res.values()) == 0, dict(res))
rs = {int(r["hash"], 16) for r in rows}
anon = collections.Counter((fam_of[h][0] if len(fam_of[h]) == 1 else "+".join(fam_of[h]), first_magic[h]) for h in hashes if h not in rs)
big = {k: v for k, v in anon.items() if v > 50}
check("unresolved hashes (2,520) by family and sniffed type (above 50): resident/seclusion text 749, SXET 153, CXF 223, RDHS 221, IRDS 220, r0108 218, bin 121; level text 140, bin 149, SXET 59, CXF/IRDS/RDHS 57 each",
      sum(anon.values()) == 2520 and big == {("global", "text"): 749, ("global", "SXET"): 153, ("global", "bin"): 121, ("global", "CXF"): 223, ("global", "RDHS"): 221, ("global", "IRDS"): 220,
                                              ("global", "r0108"): 218, ("level", "text"): 140, ("level", "bin"): 149, ("level", "SXET"): 59, ("level", "CXF"): 57,
                                              ("level", "IRDS"): 57, ("level", "RDHS"): 57}, (sum(anon.values()), big))
mod = [r for r in rows if r["path"].endswith(".model")]
check("6,615 recovered paths end in .model and every one names an r0108 entry",
      len(mod) == 6615 and all(first_magic[int(r["hash"], 16)] == "r0108" for r in mod)
      )

# --- the .stream naming rule ----------------------------------------------------------------------------------------------
K, SFX = pow(31, 7, 2**32), hash_path(".stream")
matched, total, streams = set(), 0, 0
for p in arks():
    if p.endswith(".static.ark"):
        sib = open(p.replace(".static.ark", ".stream.ark"), "rb").read()
        sh = {struct.unpack_from("<5I", sib, 0x18 + 20 * i)[4] for i in range(struct.unpack_from("<I", sib, 8)[0])}
        st = open(p, "rb").read()
        for i in range(struct.unpack_from("<I", st, 8)[0]):
            hh = struct.unpack_from("<5I", st, 0x18 + 20 * i)[4]
            total += 1
            if (hh * K + SFX) & 0xFFFFFFFF in sh:
                matched.add((os.path.basename(p), (hh * K + SFX) & 0xFFFFFFFF))
check("hash('.stream') = 0x4c33f52e, so hash(path + '.stream') = hash(path) * 31^7 + 0x4c33f52e; 4,204 of the 8,424 static models have that hash in their sibling stream archive (the others keep their stream inside the model), out of 9,613 stream entries",
      SFX == 0x4C33F52E and total == 8424 and len(matched) == 4204, (hex(SFX), total, len(matched)))

# --- E. content --------------------------------------------------------------------------------------------------------
check("magics over all 37,062 non-empty entries: bin 13,539, r0108 12,361, IRDS 3,918, text 3,123, RDHS 1,280, CXF 1,280, SXET 1,230, w57 195, GFX 136",
      dict(sniffed) == {"bin": 13539, "r0108": 12361, "IRDS": 3918, "text": 3123, "RDHS": 1280, "CXF": 1280, "SXET": 1230, "w57": 195, "GFX": 136}, dict(sniffed))
MAG = {"powerplays": {"IRDS": 2646, "r0108": 2646, "bin": 2623, "text": 668, "RDHS": 6, "CXF": 6},
       "level": {"r0108": 364, "CXF": 340, "SXET": 514, "text": 847, "IRDS": 340, "bin": 739, "w57": 102, "RDHS": 340},
       "static": {"r0108": 8424}, "stream": {"bin": 9613},
       "global": {"RDHS": 934, "r0108": 927, "text": 1608, "SXET": 716, "bin": 564, "CXF": 934, "IRDS": 932, "w57": 93, "GFX": 136}}
check("magic by family (the table of section 6): " + str(MAG),
      all({k[2:]: v for k, v in fam[f].items() if k.startswith("m_")} == m for f, m in MAG.items()), {f: {k[2:]: v for k, v in fam[f].items() if k.startswith("m_")} for f in MAG})
check("every stream-archive entry has no magic (bin, 9,613); every static-archive entry is r0108 (8,424); IRDS and RDHS entries occur in powerplays, level and resident archives only",
      fam["stream"]["m_bin"] == 9613 and fam["static"]["m_r0108"] == 8424 and fam["static"]["m_IRDS"] == fam["stream"]["m_IRDS"] == fam["static"]["m_RDHS"] == fam["stream"]["m_RDHS"] == 0)
check("text entries: 3,123, of which 1,302 start with '!directory: /' (settings files, the count of check_params_format), the others XML or other text",
      text_kind["params"] == 1302 and sum(text_kind.values()) == 3123, dict(text_kind))
dds = collections.Counter()
none = 0
for p in glob.glob(ROOT + "/out/**/*.sxet", recursive=True):
    b = open(p, "rb").read()
    k = [m.start() for m in re.finditer(re.escape(b"DDS \x7c\x00\x00\x00"), b)]
    none += not k
    for i in k:
        dds[b[i + 84:i + 88]] += 1
check("1,230 SXET containers hold 10,654 DDS headers (DXT1 5,977, DXT4 4,015, DXT5 116, uncompressed 546); 100 containers hold none",
      len(glob.glob(ROOT + "/out/**/*.sxet", recursive=True)) == 1230 and sum(dds.values()) == 10654
      and (dds[b"DXT1"], dds[b"DXT4"], dds[b"DXT5"], dds[b"\0\0\0\0"], none) == (5977, 4015, 116, 546, 100), (dict(dds), none))
check("the executable has no format-signature constant for IRDS, RDHS, SXET, CXF or the packfile magic (resources are read by position, not by sniffing)",
      not any(m in text for m in (b"IRDS", b"RDHS", b"SXET", b"CXF\0", bytes.fromhex("57e0e05710c0c010"))))
done()
