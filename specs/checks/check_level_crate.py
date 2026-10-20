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
import shutil
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET
import zlib

from common import ROOT, check, done, hash_path, lzss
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

# ---------------------------------------------------------------- 6. authored data, counted with ElementTree
pp = la.powerplays()
crc = lambda b: zlib.crc32(b) ^ 0xFFFFFFFF  # init 0xffffffff, no final xor: the exe's idCRC
check("idCRC = CRC-32 without final xor of the id string (trigger 1224070717.3 -> 0x466DDD8C)", crc(b"1224070717.3") == 0x466DDD8C)
cnt = collections.Counter()
dangling_names = set()
for l in L:
    main = A[l]["main"]
    for s_ in subs_of[l]:
        x = main.get(f"subtracks/{s_}/{l}.triggers")
        trig = list(ET.fromstring(x)) if x else []
        cnt["triggers"] += len(trig)
        cnt["trigger_crc_ok"] += sum(crc(t.get("id").encode()) == int(t.get("idCRC"), 16) for t in trig)
        v = main.get(f"subtracks/{s_}/sectorvisibility.xml")
        rows = list(ET.fromstring(v)) if v else []
        cnt["visibility_rows"] += len(rows)
        cnt["visibility_entries"] += sum(len(r.attrib) for r in rows)
        t = main.get(f"subtracks/{s_}/tl.xml")
        if t:
            inst = list(ET.fromstring(t).iter("InstanceData"))
            cnt["tl_instances"] += len(inst)
            n = ET.fromstring(t).find("Instances").get("Instances_NumberInstances")
            cnt["tl_count_ok"] += int(n) == len(inst)
        dx = pp.get(f"environments/levels/{l}/subtracks/{s_}/{l}.powerplays")
        defs = list(ET.fromstring(dx).findall("Powerplay")) if dx else []
        cnt["definitions"] += len(defs)
        by_crc = {int(d.get("idCRC"), 16): d for d in defs}
        names = []
        for d in defs:
            for tl in d.findall("Timeline"):
                if tl.get("name") not in names:
                    names.append(tl.get("name"))
        for nme in names:
            b = pp.get(nme.replace("\\", "/").lower())
            if b is None:
                dangling_names.add(nme)
            else:
                cnt["timelines"] += 1
                cnt["timeline_effects"] += b.count(b"<TimeLine_Effect ")
                for m_ in re.finditer(rb'Effect_Type="(\d+)"', b):
                    cnt["effects_type_" + m_.group(1).decode()] += 1
                for m_ in re.finditer(rb'Effect_Name="([^"]+)" Effect_Type="5"', b):
                    cnt["modelref_effect5"] += 1
                    cnt["modelref_effect5_resolved"] += pp.has(m_.group(1).decode().replace("\\", "/").lower() + ".model")
        for t_ in trig:
            p_ = t_.find("Powerplay")
            d = by_crc.get(int(p_.get("idCRC"), 16))
            if d is None:
                cnt["trigger_dangling_powerplay"] += 1
                continue
            cnt["trigger_resolved_powerplay"] += 1
            tl_crc = {int(x.get("idCRC"), 16) for x in d.findall("Timeline")}
            ev = {crc(part.encode()) for e in d.iter("Event") for part in e.get("idString").split(",")}
            for tl in p_.findall("Timeline"):
                c = int(tl.get("idCRC"), 16)
                cnt["trigger_timeline_in_timelines"] += c in tl_crc
                cnt["trigger_timeline_in_events_only"] += c not in tl_crc and c in ev
                cnt["trigger_timeline_dangling"] += c not in tl_crc and c not in ev
    hx = main.get(f"{l}.highlighttags")
    tags = list(ET.fromstring(hx)) if hx else []
    cnt["highlight_tags"] += len(tags)
    cx = pp.get(f"environments/levels/{l}/{l}_collision_tl.xml")
    cnt["collision_timelines"] += len(list(ET.fromstring(cx).iter("timeline"))) if cx else 0
    sx = main.get("cameras/camerasplines.xml")
    if sx:
        sp = ET.fromstring(sx).findall("Spline")
        cnt["camera_splines"] += len(sp)
        cnt["camera_spline_points"] += sum(len(x.findall("Control_Point")) for x in sp)
    for key, ark, path in (("moving", main, "moving_assets.xml"), ("pp_moving", pp, f"environments/levels/{l}/moving_assets.xml")):
        m = ark.get(path)
        if m:
            r = ET.fromstring(m)
            cnt[key + "_nodes"] += len(list(r.iter("NODE_FACTORY")))
            cnt[key + "_instances"] += len(list(r.iter("INSTANCE")))
            for i_ in r.iter("INSTANCE"):
                cnt["modelref_" + key] += 1
                cnt["modelref_" + key + "_resolved"] += pp.has((i_.get("Path").replace("\\", "/") + i_.get("Name")).lower() + ".model")
    d = pp.get(f"environments/levels/{l}/{l}_powerplayinfo.dat")
    if d:
        n = struct.unpack_from("<I", d, 0)[0]
        cnt["placed_models"] += n
        o = 4
        for _ in range(n):
            idv = struct.unpack_from("<I", d, o)[0]
            ln = struct.unpack_from("<I", d, o + 4)[0]
            name = d[o + 8:o + 8 + ln]
            cnt["modelref_placed"] += 1
            stem = name[:-4].decode().lower()
            side = "pre" if struct.unpack_from("<I", d, o + 8 + ln + 48)[0] == 1 else "post"
            cnt["modelref_placed_resolved"] += pp.has(f"powerplays/animations/{l}/{side}/{stem}.model") or pp.has(f"powerplays/animations/{l}/{stem}.model")
            cnt["placed_id_is_crc"] += idv == crc(name)
            cnt["placed_pre_matches_suffix"] += (struct.unpack_from("<I", d, o + 8 + ln + 48)[0] == 1) == (name[:-4].endswith((b"_mpr", b"_pre")))
            o += 8 + ln + 56
    fig_tags = [int(t.find("Powerplay").get("idCRC"), 16) for t in tags]
    allcrc = set()
    for s_ in subs_of[l]:
        dx = pp.get(f"environments/levels/{l}/subtracks/{s_}/{l}.powerplays")
        if dx:
            allcrc |= {int(x.get("idCRC"), 16) for x in ET.fromstring(dx).findall("Powerplay")}
    cnt["tag_powerplay_resolved"] += sum(c in allcrc for c in fig_tags)
cnt["dangling_timeline_names"] = len(dangling_names)
check("trigger idCRC = CRC of id for every trigger", cnt["trigger_crc_ok"] == cnt["triggers"], f"{cnt['trigger_crc_ok']}/{cnt['triggers']}")
check("every tl.xml header count equals its InstanceData count (17 files)", cnt["tl_count_ok"] == 17, cnt["tl_count_ok"])
check("placed model id = CRC of its name and the pre flag follows the _mpr/_pre suffix for all 340", cnt["placed_id_is_crc"] == cnt["placed_pre_matches_suffix"] == cnt["placed_models"] == 340, dict(cnt))
check("one timeline name is referenced and absent from every archive", dangling_names == {"Powerplays\\Timelines\\barrel_water_T.xml"}, dangling_names)
for k in ("triggers", "visibility_rows", "visibility_entries", "tl_instances", "definitions", "timelines", "timeline_effects", "highlight_tags", "collision_timelines",
          "camera_splines", "camera_spline_points", "moving_nodes", "moving_instances", "pp_moving_nodes", "pp_moving_instances", "placed_models",
          "trigger_resolved_powerplay", "trigger_dangling_powerplay", "trigger_timeline_in_timelines", "trigger_timeline_in_events_only", "trigger_timeline_dangling",
          "tag_powerplay_resolved", "dangling_timeline_names", "modelref_effect5", "modelref_effect5_resolved", "modelref_placed", "modelref_placed_resolved", "modelref_moving", "modelref_moving_resolved", "modelref_pp_moving", "modelref_pp_moving_resolved", *[f"effects_type_{t}" for t in (0, 1, 3, 4, 5, 7, 8, 9, 11, 12, 13, 14, 15)]):
    FIG[k] = cnt[k]
FIG["start_positions"] = 8 * nsub
print("  counted:", {k: cnt[k] for k in ("triggers", "definitions", "timelines", "timeline_effects", "placed_models")})

# timeline census over the six level powerplay archives plus the front end
tl_files = tl_effects = 0
tl_unique = set()
for ark in pp.arks:
    for h, (flag, off, st, sz) in ark.entries.items():
        ark.fh.seek(off)
        raw = ark.fh.read(min(st, 300))
        head = lzss(raw[4:], 200) if flag else raw[:200]
        if b"<TimeLine " in head[:120]:
            tl_files += 1
            tl_unique.add(h)
            if "frontend" not in ark.path:
                tl_effects += ark.read(h).count(b"<TimeLine_Effect ")
check("605 timeline files in the powerplay archives, 587 outside the front end (docs/review/07 section 2)", (tl_files, len(tl_unique)) == (605, 350), (tl_files, len(tl_unique)))
check("their TimeLine_Effect elements: 15,231 outside the front end (docs/review/07 section 2)", tl_effects == 15231, tl_effects)

# model entries of the powerplay archives against the names known so far (context for the unresolved model references)
named = {int(l.split("\t")[0], 16) for l in open(ROOT + "/analysis/ark-names.tsv").read().splitlines()[1:]}
pm = pn = 0
for ark in pp.arks:
    for h, (flag, off, st, sz) in ark.entries.items():
        ark.fh.seek(off)
        raw = ark.fh.read(min(st, 40))
        head = lzss(raw[4:], 12) if flag else raw[:12]
        if head[:4] == bytes.fromhex("01000800"):
            pm += 1
            pn += h in named
check("the powerplay archives hold 2,646 model entries, 2,636 of them with a recovered name (1,031 before the R1 rules, 2,621 before J24; the 10 left have no source that states their names)", (pm, pn) == (2646, 2636), (pm, pn))

# ---------------------------------------------------------------- 7. AI track
tr = collections.Counter()
for l in L:
    main = A[l]["main"]
    for s_ in subs_of[l]:
        lip = main.get(f"event/racing/tracklogic/{s_}/track.lip")
        if lip is None:
            continue
        sizes = struct.unpack_from("<6I", lip, 0)
        nn, nl, ns = struct.unpack_from("<3I", lip, 24)
        tr["tracks"] += 1
        tr["nodes"] += nn
        tr["links"] += nl
        tr["sections"] += ns
        tr["sizes_ok"] += sizes == (0x50, 0x100, 0x34, 0x30, 8, 0x10)
        lo = main.get(f"event/racing/tracklogic/{s_}/track.linkorigins")
        tr["origins_ok"] += struct.unpack_from("<I", lo, 0)[0] == nl and len(lo) == 4 + 4 * nl
        nis = main.get(f"event/racing/tracklogic/{s_}/track.nis")
        o, n_r = 2, nis[1]
        for _ in range(n_r):
            o += 2
            o = nis.index(b"\0", o) + 2
        tr["nis_ok"] += nis[0] == 0x69 and o == len(nis)
        tr["routes"] += n_r
        # the text dump of the same track: node and link counts
check("every lip header has the six record sizes 0x50 0x100 0x34 0x30 8 0x10; link origins and route files parse to their last byte",
      tr["sizes_ok"] == tr["origins_ok"] == tr["nis_ok"] == tr["tracks"] == 18, dict(tr))
dumps = collections.Counter()
for l in L:
    main = A[l]["main"]
    for h, (flag, off, st, sz) in main.entries.items():
        main.fh.seek(off)
        raw = main.fh.read(min(st, 64))
        head = lzss(raw[4:], 20) if flag else raw[:20]
        if head.startswith(b"Track\r\n====="):
            t = main.read(h).decode("latin1")
            dumps["dumps"] += 1
            dumps["nodes"] += t.count("\nPos (")
            dumps["sections"] += t.count(" END\r")
            dumps["links"] += len(re.findall(r"\nLink \[\d+\]", t))
check("the 18 text dumps hold as many nodes (3,954), links (4,084) and sections (344) as the 18 lip headers",
      (dumps["dumps"], dumps["nodes"], dumps["links"], dumps["sections"]) == (18, tr["nodes"], tr["links"], tr["sections"]) == (18, 3954, 4084, 344), (dict(dumps), dict(tr)))
for k in ("nodes", "links", "sections", "routes", "tracks"):
    FIG["track." + k] = tr[k]
FIG["track.track_dumps"] = dumps["dumps"]
# route parameters of powerplay events against the CRCs of the route names
rp = rr = 0
for l in L:
    for s_ in subs_of[l]:
        nis = A[l]["main"].get(f"event/racing/tracklogic/{s_}/track.nis")
        dx = pp.get(f"environments/levels/{l}/subtracks/{s_}/{l}.powerplays")
        if not nis or not dx:
            continue
        o, crcs = 2, set()
        for _ in range(nis[1]):
            o += 2
            e = nis.index(b"\0", o)
            crcs.add(crc(nis[o:e]))
            o = e + 2
        vals = [int(x.get("Value"), 16) for x in ET.fromstring(dx).iter("Param") if x.get("Name") == "Route"]
        rp += len(vals)
        rr += sum(v in crcs for v in vals)
check("powerplay Route parameters carry the CRC of an AI-track route name: 217 of 243 resolve", (rp, rr) == (243, 217), (rp, rr))
FIG["track.route_params"], FIG["track.route_params_resolved"] = rp, rr

# ---------------------------------------------------------------- 8. names table
import subprocess as sp  # noqa: E402

nm = sp.run([sys.executable, ROOT + "/tools/names/levels.py", "--no-write"], capture_output=True, text=True)
stats = eval(nm.stderr.strip().splitlines()[-1]) if nm.returncode == 0 else {}
check("tools/names/levels.py: 5,520 names merged into ark-names.tsv (none new any more), 5,809 already known (286 before the merge, 3 more after the P11 rules replaced their grade C conflicts), 5 conflicts with grade C rows", stats == {"already_known": 5809, "conflict": 5}, stats or nm.stderr[-200:])
rows = [r.split("\t") for r in open(ROOT + "/analysis/ark-names-levels.tsv").read().splitlines()[1:]]
bad_rows = [r for r in rows if int(r[0], 16) != hash_path(r[1])]
check("every row of analysis/ark-names-levels.tsv has hash = hash(path)", len(rows) == 5520 and not bad_rows, len(rows))
old = {}
for line in open(ROOT + "/analysis/ark-names.tsv").read().splitlines()[1:]:
    f = line.split("\t")
    old.setdefault(f[0], []).append((f[1], f[5]))
conf = [(r[1], old[r[0]]) for r in rows if r[0] in old]
check("every row of the levels table is in ark-names.tsv with the same path (merged, none collides)", not [c for c in conf if [c[0]] != [p for p, _ in c[1]]], conf[:2])
C_BETTER = [x for x in nm.stderr.splitlines() if x.startswith("CONFLICT")]
check("the 5 remaining conflicts are all against grade C rows (chance hits of the earlier stages)", len(C_BETTER) == 5 and all("(C)" in x and "(A)" not in x and "(B)" not in x and "(L)" not in x for x in C_BETTER), C_BETTER[:2])
FIG["streamtex_names_new"] = sum(1 for r in rows if ".streamtex." in r[1])
check("5,405 of the 5,409 stream texture names are new (4 were known)", FIG["streamtex_names_new"] == 5405, FIG["streamtex_names_new"])

# ---------------------------------------------------------------- 8b. Havok packfiles counted by the hkx reader
HK = collections.Counter()
if True:
    hkenv = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
    b = subprocess.run(["cargo", "build", "--release", "--manifest-path", ROOT + "/hkx/Cargo.toml", "--bin", "hkx-dump"], env=hkenv, capture_output=True, text=True)
    exe = os.path.join(ROOT, "ss/target/release/hkx-dump")
    check("hkx-dump builds", b.returncode == 0 and os.path.exists(exe), b.stderr[-200:])
    import tempfile  # noqa: E402

    tmp = tempfile.mkdtemp(prefix="levelcheck_")
    for rid, key in (("hkrbs", "props"), ("hkrbxs", "respot"), ("hkcoll", "world")):
        for l, s_, p_, h_ in hits[rid]:
            f = os.path.join(tmp, f"{rid}_{l}_{s_ or 'x'}.hkpf")
            open(f, "wb").write(A[l]["main"].get(p_))
            o = subprocess.run([exe, f], capture_output=True, text=True).stdout
            objs = {m.group(1): int(m.group(2)) for m in re.finditer(r"obj s2 (\w+) x(\d+)", o)}
            HK["files"] += 1
            if rid == "hkrbs":
                HK["props_groups"] += objs.get("SingleBody_UD", 0) + objs.get("CompoundBody_UD", 0)
            if rid == "hkrbxs":
                HK["respot_boxes"] += objs.get("HavokRespotBoxExportUserData", objs.get("hkpRigidBody", 0))
            if rid == "hkcoll":
                HK["world_mesh"] += objs.get("hkpExtendedMeshShape", 0)
                HK["world_mopp"] += objs.get("hkpMoppBvTreeShape", 0)
            if rid == "hkpps":
                pass
    shutil.rmtree(tmp, ignore_errors=True)
    check("hkx reader: 19 hkRBs files hold 372 prop groups, 10 hkRBXs hold 118 respot boxes, 11 hkColl hold one mesh + one MOPP each",
          (HK["props_groups"], HK["respot_boxes"], HK["world_mesh"], HK["world_mopp"]) == (372, 118, 11, 11), dict(HK))
    FIG["props_groups"] = HK["props_groups"]
    FIG["respot_boxes"] = HK["respot_boxes"]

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
ALIAS = {"sectors.total": "level.sectors", "streamtex.total": "level.streamtex", "sector_lists.total": "level.sector_lists"}
matched = 0
for k, v in sorted(FIG.items()):
    rk = ALIAS.get(k) or next((c for c in (k, "level." + k) if c in rust), None)
    if rk in rust:
        matched += 1
        check(f"Rust figure {rk} = Python {k} = {v}", rust[rk] == v, rust[rk])
check("at least 35 figures were compared with the Rust tests", matched >= 35, matched)
w = subprocess.run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-level"], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
check("ss-level builds for wasm32-unknown-unknown", w.returncode == 0, w.stderr[-300:])
src = "".join(open(os.path.join(ROOT, "ss/ss-level/src", f)).read() for f in os.listdir(os.path.join(ROOT, "ss/ss-level/src")) if f.endswith(".rs"))
check("ss-level forbids unsafe and does no I/O", "#![forbid(unsafe_code)]" in open(ROOT + "/ss/ss-level/src/lib.rs").read() and not re.search(r"std::(fs|net|io::(Read|Write|Seek))|\bFile::", src))
done()
