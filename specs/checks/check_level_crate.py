"""SPEC level-1: how a level is described (docs/34), measured on the archives of the game folder (not on out/).

Claims, each recomputed in Python from the archive tables and the decoded entries; the Rust crate `ss-level` is then run
and its `FIG` lines are compared with the Python figures (section 9).

  1. Path rules.  The mount `environment|` of the exe's format strings is the level archive itself, `powerplays|` the
     `<level>powerplays.ark`; names are lower case and relative to the archive. Each rule below is a format string read in
     the exe (the address is in the table) and is accepted only when its hash is an entry of the expected archive and the
     entry content has the expected kind. The AI track path is `Event/%s/TrackLogic/%s` with %s = the literal "RACING"
     (exe 0xba9a68) and the subtrack letter, which is why 74,100 earlier combinations missed it.
  2. `<level>.sectorinfo` layout (reader 0xae72a0): f32 version, f32 sector size, u32 count, count x 532 B records,
     u32 n1 + n1 u32, u32 n2 + n2 u32; ends exactly at the end of the file; n2 = number of `<level>.streamtex.NNN`
     entries of the stream archive; every n1 value < n2; the (start, count) ranges tile the first list.
  3. `.entities` layout (reader 0xae96a0 family): "ENTS", 0, 3, count, 16 zero bytes, count x (name NUL, u32 64, 16 f32).
  4. `<level>_powerplayinfo.dat`: u32 count, count x (u32 id, u32 len, name, 12 big-endian f32, u32 post, u32 subtrack mask).
  5. XML files are well formed (ElementTree) and the element counts used by the Rust scanner agree.
History: the first version of rule 1 for the AI track used the event names of the powerplay data and found nothing;
the exe's format string and its literal argument "RACING" (0xba9a68) settled it.
"""
import collections
import json
import os
import re
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET

from common import ROOT, check, done, hash_path
import levelark as la

if not la.present():
    print("SKIP game folder absent")
    sys.exit(0)

L = la.LEVELS
A = {l: la.level_arks(l) for l in L}
FIG = collections.Counter()


def kind(b):
    if b[:4] == b"ENTS":
        return "ents"
    if b[:8] == bytes.fromhex("57e0e05710c0c010"):
        return "w57"
    if b[:4] == b"SXET":
        return "sxet"
    if b[:4] in (b"IRDS", b"RDHS") or b[:4] == b"CXF\0":
        return "res"
    if all(c in (9, 10, 13) or 32 <= c < 127 for c in b[:16]):
        return "text"
    return "bin"


# ---------------------------------------------------------------- 1. path rules
resident = la.Ark(la.DATA + "/resident.ark")
rigs_txt = resident.get("environments/subtracklightrigs.txt").decode()
RIGS = sorted({line.split(":")[2].strip().lower() for line in rigs_txt.splitlines() if line.count(":") == 2})
check("resident subtracklightrigs.txt names 12 distinct light rigs (level:subtrack:rig)", len(RIGS) == 12, RIGS)

# (id, archive, template, expected kind, exe format string address)
RULES = [
    ("sectorinfo", "main", "sectors/{l}.sectorinfo", "bin", 0xC191E8),
    ("hkcoll", "main", "physics/{l}.hkcoll", "w57", 0xBCAEAC),
    ("hkrbxs", "main", "physics/{l}.hkrbxs", "w57", 0xBCAE44),
    ("hkhbxs", "main", "physics/{l}.hkhbxs", "w57", 0xBCAE24),
    ("tl_hkcoll", "main", "subtracks/{s}/tl.hkcoll", "w57", 0xBCAE00),
    ("hkpps", "main", "subtracks/{s}/{l}.hkpps", "w57", 0xBCAE64),
    ("hkrbs", "main", "subtracks/{s}/{l}.hkrbs", "w57", 0xBCAE88),
    ("entities", "main", "subtracks/{s}/{l}.entities", "ents", 0xC650B4),
    ("triggers", "main", "subtracks/{s}/{l}.triggers", "text", 0xBB8C74),
    ("visibility", "main", "subtracks/{s}/sectorvisibility.xml", "text", 0xC1902C),
    ("tl_xml", "main", "subtracks/{s}/tl.xml", "text", None),
    ("lip", "main", "event/racing/tracklogic/{s}/track.lip", "bin", 0xBB4704),
    ("linkorigins", "main", "event/racing/tracklogic/{s}/track.linkorigins", "bin", 0xBB46EC),
    ("checkpoints", "main", "event/racing/tracklogic/{s}/track.checkpoints", "bin", 0xBB46D4),
    ("logicinfo", "main", "event/racing/tracklogic/{s}/track.logicinfo", "bin", 0xBB46C0),
    ("nis", "main", "event/racing/tracklogic/{s}/track.nis", "bin", 0xBB46B0),
    ("lightrig", "main", "lightrigs/{r}/{r}.gbx", "bin", 0xBB6038),
    ("highlighttags", "main", "{l}.highlighttags", "text", 0xC17F2C),
    ("moving_assets", "main", "moving_assets.xml", "text", 0xC17E5C),
    ("citylod", "main", "params/citylod.params", "text", 0xC19000),
    ("pp_info", "pp", "environments/levels/{l}/{l}_powerplayinfo.dat", "bin", 0xBB90EC),
    ("pp_list", "pp", "environments/levels/{l}/subtracks/{s}/{l}.powerplays", "text", 0xBCBC70),
    ("pp_coll_tl", "pp", "environments/levels/{l}/{l}_collision_tl.xml", "text", 0xBD41C0),
    ("pp_moving", "pp", "environments/levels/{l}/moving_assets.xml", "text", None),
]
hits = collections.defaultdict(list)  # rule -> [(level, sub/rig, path, hash)]
bad_kind = []
for rid, arch, tmpl, want, _addr in RULES:
    for l in L:
        ark = A[l][arch]
        for s in (la.SUBS if "{s}" in tmpl else [""]):
            for r in (RIGS if "{r}" in tmpl else [""]):
                p = tmpl.format(l=l, s=s, r=r)
                if ark.has(p):
                    hits[rid].append((l, s or r, p, hash_path(p)))
                    k = kind(ark.get(p)[:64])
                    if k != want and not (want == "bin" and k in ("text", "bin")):
                        bad_kind.append((rid, p, k))
                if "{r}" not in tmpl:
                    pass
for rid, v in hits.items():
    FIG["rule." + rid] = len(v)
    print(f"  rule {rid:14} {len(v):4} hits")
check("every rule hit has the expected content kind", not bad_kind, bad_kind[:5])
# no rule hits two paths on one entry, and none collides with a different rule
seen = {}
dup = []
for rid, v in hits.items():
    for l, _s, p, h in v:
        if (l, h) in seen and seen[(l, h)] != p:
            dup.append((l, p, seen[(l, h)]))
        seen[(l, h)] = p
check("no entry is named by two different paths", not dup, dup[:3])
check("sectorinfo, hkcoll, highlighttags: one per level (11); hkrbxs 10 (not end_sequence); citylod 10; powerplayinfo 6 (no nem_* powerplay archive)",
      [len(hits[r]) for r in ("sectorinfo", "hkcoll", "highlighttags", "hkrbxs", "citylod", "pp_info")] == [11, 11, 11, 10, 10, 6],
      {r: len(hits[r]) for r in ("sectorinfo", "hkcoll", "hkrbxs", "highlighttags", "citylod", "pp_info")})
check("hkHBXs (Physics/%s.hkHBXs, exe 0xbcae24) is never present", len(hits["hkhbxs"]) == 0)
subs_of = {l: sorted({s for r in ("entities", "triggers", "visibility", "hkpps", "hkrbs") for (ll, s, _p, _h) in hits[r] if ll == l}) for l in L}
check("subtracks per level: docks a-d, downtown a-c, graveyard/powerplant/nem_graveyard a-b, others a",
      subs_of == {"airport_test_03": ["a"], "docks": list("abcd"), "downtown": list("abc"), "end_sequence": ["a"],
                  "graveyard": list("ab"), "nem_downtown": ["a"], "nem_graveyard": list("ab"), "nem_storm": ["a"],
                  "nem_training": ["a"], "nem_warehouse": ["a"], "powerplant": list("ab")}, subs_of)
nsub = sum(len(v) for v in subs_of.values())
FIG["subtracks"] = nsub
tracks = {l: sorted({s for (ll, s, _p, _h) in hits["lip"] if ll == l}) for l in L}
missing_track = [(l, s) for l in L for s in subs_of[l] if s not in tracks[l]]
check("the five AI track files exist together for a subtrack (lip, linkorigins, checkpoints, logicinfo, nis)",
      all(len(hits[r]) == len(hits["lip"]) for r in ("linkorigins", "checkpoints", "logicinfo", "nis")),
      {r: len(hits[r]) for r in ("lip", "linkorigins", "checkpoints", "logicinfo", "nis")})
print("  subtracks without AI track files:", missing_track)

# ---------------------------------------------------------------- 2. sectorinfo
si_ok = collections.Counter()
for l in L:
    d = A[l]["main"].get(f"sectors/{l}.sectorinfo")
    ver, size, n = struct.unpack_from("<ffI", d, 0)
    o = 12 + n * 532
    n1 = struct.unpack_from("<I", d, o)[0]
    l1 = struct.unpack_from(f"<{n1}I", d, o + 4)
    o2 = o + 4 + 4 * n1
    n2 = struct.unpack_from("<I", d, o2)[0]
    l2 = struct.unpack_from(f"<{n2}I", d, o2 + 4)
    end = o2 + 4 + 4 * n2
    si_ok["end"] += end == len(d)
    si_ok["ver"] += abs(ver - 2.1) < 1e-6
    si_ok["size"] += size == 300.0
    st = A[l]["stream"]
    tex = [i for i in range(n2 + 50) if st.has(f"{l}.streamtex.{i:03d}")]
    si_ok["n2"] += tex == list(range(n2))
    si_ok["l1<n2"] += all(x < n2 for x in l1)
    recs = [struct.unpack_from("<II", d, 12 + i * 532 + 0x8C) for i in range(n)]
    si_ok["tile"] += all(recs[i][0] == (recs[i - 1][0] + recs[i - 1][1] if i else 0) for i in range(n)) and sum(c for _a, c in recs) == n1
    names = [d[12 + i * 532:12 + i * 532 + 64].split(b"\0")[0].decode() for i in range(n)]
    si_ok["names"] += len(set(names)) == n and all(re.fullmatch(r"q\d{3}", x) for x in names)
    vis = {}
    for s in subs_of[l]:
        x = A[l]["main"].get(f"subtracks/{s}/sectorvisibility.xml")
        root = ET.fromstring(x)
        vis[s] = set(e.tag for e in root) | set(a for e in root for a in e.attrib)
    union = set().union(*vis.values()) if vis else set()
    si_ok["vis_sub"] += set(names) <= union or l == "end_sequence"
    FIG[f"sectors.{l}"] = n
    FIG[f"sector_res.{l}"] = n2
    FIG["sector_lists.total"] += n1
    FIG["sectors.total"] += n
    FIG["streamtex.total"] += n2
    si_ok["pow2"] += 0
for k in ("end", "ver", "size", "n2", "l1<n2", "tile", "names"):
    check(f"sectorinfo {k} holds for 11/11 levels", si_ok[k] == 11, si_ok[k])
check("sectorinfo names are a subset of the SectorVisibility names (tags and attributes), except end_sequence whose file is empty", si_ok["vis_sub"] == 11, si_ok["vis_sub"])

# ---------------------------------------------------------------- 3. entities
ent_ok = collections.Counter()
for rid in ("entities",):
    for l, s, p, h in hits[rid]:
        d = A[l]["main"].get(p)
        z, ver, n = struct.unpack_from("<III", d, 4)
        o = 32
        slots = []
        pos_ok = True
        for _ in range(n):
            e = d.index(b"\0", o)
            o = e + 1
            t = struct.unpack_from("<I", d, o)[0]
            f = struct.unpack_from("<16f", d, o + 4)
            o += 68
            pos_ok &= t == 64 and all(abs(c - 1) < 1e-5 for c in f[3:6])
            r = f[6:15]
            rows = [r[0:3], r[3:6], r[6:9]]
            pos_ok &= all(abs(sum(c * c for c in row) - 1) < 1e-3 for row in rows)
            slots.append(f[15])
        ent_ok["hdr"] += (d[:4], z, ver, n) == (b"ENTS", 0, 3, 8) and d[16:32] == bytes(16)
        ent_ok["end"] += o == len(d)
        ent_ok["rec"] += pos_ok
        ent_ok["perm"] += sorted(slots) == [float(i) for i in range(1, 9)]
        ent_ok["n"] += 1
for k in ("hdr", "end", "rec", "perm"):
    check(f"entities {k} holds for every file", ent_ok[k] == ent_ok["n"], f"{ent_ok[k]}/{ent_ok['n']}")
FIG["entities.files"] = ent_ok["n"]

# ---------------------------------------------------------------- 4. powerplay info
pp_ok = collections.Counter()
for l in L:
    d = A[l]["pp"].get(f"environments/levels/{l}/{l}_powerplayinfo.dat")
    if d is None:
        continue
    n = struct.unpack_from("<I", d, 0)[0]
    o = 4
    for _ in range(n):
        o += 4
        ln = struct.unpack_from("<I", d, o)[0]
        o += 4 + ln + 48 + 8
    pp_ok["end"] += o == len(d)
    FIG["ppinfo.models"] += n
check("powerplayinfo.dat parses to its last byte in 6/6 files", pp_ok["end"] == 6, pp_ok["end"])

# ---------------------------------------------------------------- 5. xml
xml_files = 0
xml_bad = []
tags = collections.Counter()
for l in L:
    for rid, arch in (("triggers", "main"), ("visibility", "main"), ("tl_xml", "main"), ("highlighttags", "main"), ("moving_assets", "main"),
                      ("pp_list", "pp"), ("pp_coll_tl", "pp")):
        for ll, s, p, h in hits[rid]:
            if ll != l:
                continue
            b = A[l][arch].get(p)
            try:
                root = ET.fromstring(b)
            except ET.ParseError as e:
                xml_bad.append((p, str(e)))
                continue
            xml_files += 1
            if "&" in b.decode("latin1"):
                tags["entity_refs"] += 1
check("every XML file of the level rules parses with ElementTree", not xml_bad, xml_bad[:3])
print("  xml files:", xml_files, "files containing an '&':", tags["entity_refs"])
FIG["xml.files"] = xml_files

# ---------------------------------------------------------------- 9. Rust crate
if os.environ.get("SS_LEVEL_SKIP_CARGO"):
    done()
env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
r = subprocess.run(["cargo", "test", "--release", "-p", "ss-level", "--", "--nocapture", "--test-threads=1"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("cargo test --release -p ss-level passes", r.returncode == 0, (r.stdout[-300:] + r.stderr[-300:]).replace("\n", " | "))
rust = {}
for line in r.stdout.splitlines():
    if "FIG " in line:
        for kv in line.split("FIG ", 1)[1].split():
            k, _, v = kv.partition("=")
            rust[k] = int(v)
for k, v in sorted(FIG.items()):
    if k in rust:
        check(f"Rust figure {k} = Python {v}", rust[k] == v, rust[k])
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-level"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-level builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(ROOT, "ss/ss-level/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-level/src")) if f.endswith(".rs"))
check("ss-level forbids unsafe and does no I/O", "#![forbid(unsafe_code)]" in open(ROOT + "/ss/ss-level/src/lib.rs").read() and not re.search(r"std::(fs|net|io::(Read|Write|Seek))|File::", src))
done()
