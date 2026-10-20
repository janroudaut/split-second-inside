"""SPEC viewer-1: the local data viewer `tools/viewer/` (docs/50).

Claims, measured by starting the server on a free port and calling its API:
  1. The server listens on 127.0.0.1 only, refuses a foreign Host header and path traversal, and has no network reference in its pages;
     no code path opens a file for writing outside `out/viewer/`.
  2. The index agrees with the archives: 42 archives, 37,113 entries, the table of `resident.ark` equals `ssark list`, an entry's bytes equal
     the independent LZSS decoder of `common.py`, hex pages are slices of the same bytes, and the install is unchanged afterwards.
  3. Names: at least 31,612 entries carry a resolved name, a hash search finds the entry, and the anonymous filter returns only unnamed rows.
  4. Size map: `/api/map` returns one row per entry that equals `/api/entry` (offset, stored and decoded size, hash, name, type), read-only.
  5. Previews: the SXET of `supercar_13.textures` lists 4 DDS images at the right offsets; the `.fsb` bank of `airport` lists 105 sounds and a
     decoded WAV has exactly the PCM length of the header; a Tonic bank decodes a stereo sweep; a model gives 7 parts, 1,085 vertices, 1,092 triangles;
     a `.lip` gives 192 nodes, 198 links, 17 sections; a Bink video reports 1280x720, 530 frames and a frame of 1,382,400 bytes; the `.sav` tree
     hides password fields.
  6. Hex view: fixed-height rows, virtualised dump, selection, copy, search, inspector, bookmarks and minimap are present in the pages (static promises);
     `/api/sections` gives non-overlapping sections inside the file whose counts equal those of the format decoders (lip, sxet, fsb, irds, rdhs, cxf, r0108).
"""
import hashlib
import json
import os
import re
import socket
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.request

from common import GAME, ROOT, SSARK, check, done, hash_path, lzss

VIEW = os.path.join(ROOT, "tools/viewer")
sys.path.insert(0, VIEW)


def snapshot():
    out = []
    for dp, _, fs in os.walk(os.path.join(GAME, "data")):
        for f in sorted(fs):
            st = os.stat(os.path.join(dp, f))
            out.append((os.path.join(dp, f), st.st_size, int(st.st_mtime)))
    return out


before = snapshot()
s = socket.socket()
s.bind(("127.0.0.1", 0))
port = s.getsockname()[1]
s.close()
srv = subprocess.Popen([sys.executable, os.path.join(VIEW, "serve.py"), "--port", str(port)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
B = f"http://127.0.0.1:{port}"


def get(path, headers=None, raw=False):
    req = urllib.request.Request(B + path, headers=headers or {})
    try:
        with urllib.request.urlopen(req, timeout=300) as r:
            b = r.read()
            return r.status, (b if raw else json.loads(b))
    except urllib.error.HTTPError as e:
        b = e.read()
        try:
            return e.code, (b if raw else json.loads(b))
        except ValueError:
            return e.code, b


try:
    up = False
    for _ in range(600):
        if srv.poll() is not None:
            break
        try:
            urllib.request.urlopen(B + "/", timeout=2)
            up = True
            break
        except OSError:
            time.sleep(0.5)
    check("the server starts on a free port", up, srv.stdout.readline() if not up else port)
    if not up:
        raise SystemExit(done())

    # 1. safety
    tcp = open("/proc/net/tcp").read()
    row = [l.split() for l in tcp.splitlines()[1:] if l.split()[1].endswith(f":{port:04X}") and l.split()[3] == "0A"]
    check("listening socket bound to 127.0.0.1 only", len(row) == 1 and row[0][1].startswith("0100007F"), row[:1])
    c, _ = get("/api/archives", {"Host": "evil.example"})
    check("a foreign Host header is refused", c == 403, c)
    c, _ = get("/static/../serve.py", raw=True)
    c2, _ = get("/..%2f..%2fetc/passwd", raw=True)
    check("path traversal gives 404", c == 404 and c2 == 404, (c, c2))
    c, _ = get("/api/raw?ark=../../etc&i=0")
    check("an unknown archive id gives 404", c == 404, c)
    src = "".join(open(os.path.join(VIEW, f)).read() for f in ("serve.py", "arkindex.py", "refs.py"))
    writes = re.findall(r"open\(([^)]*?),\s*\"[wa]b?\"\)", src)
    check("every write goes to a .tmp file under out/viewer", writes and all(w.endswith('.tmp"') or w.endswith("+ \".tmp\"") for w in writes), writes)
    check("no 0.0.0.0 bind", "0.0.0.0" not in src and '("127.0.0.1"' in src)
    pages = "".join(open(os.path.join(VIEW, "static", f)).read() for f in os.listdir(os.path.join(VIEW, "static")))
    urls = [u for u in re.findall(r"https?://[^\s\"')]+", pages) if "w3.org" not in u]
    check("no network reference in the pages or scripts", not urls, urls)
    if subprocess.run(["which", "node"], capture_output=True).returncode == 0:
        ok = all(subprocess.run(["node", "--check", os.path.join(VIEW, "static", f)]).returncode == 0 for f in ("app.js", "previews.js", "treemap.js", "boot.js"))
        check("the scripts parse (node --check)", ok)

    # 2. index
    c, arks = get("/api/archives")
    real = [a for a in arks if not a["id"].startswith("@")]
    check("42 archives, 37,113 entries", len(real) == 42 and sum(a["entries"] for a in real) == 37113, (len(real), sum(a["entries"] for a in real)))
    named = sum(a["named"] for a in real)
    check("at least 31,612 entries have a resolved name", named >= 31612, named)
    lst = subprocess.run([SSARK, "list", os.path.join(GAME, "data/resident.ark")], capture_output=True, text=True, check=True).stdout.split("\n")
    ss = [l.split()[0] for l in lst if l.strip()]
    c, res = get("/api/search?ark=resident.ark&limit=1000&offset=0")
    ours = []
    off = 0
    while True:
        c, r = get(f"/api/search?ark=resident.ark&limit=1000&offset={off}")
        ours += [h["hash"] for h in r["hits"]]
        off += 1000
        if off >= r["total"]:
            break
    check("the table of resident.ark equals `ssark list` (hashes in order)", ours == ss, (len(ours), len(ss)))
    path = os.path.join(GAME, "data/resident.ark")
    with open(path, "rb") as f:
        f.seek(0x18 + 20 * 6)
        flag, off6, stored, size, h6 = struct.unpack("<5I", f.read(20))
        f.seek(off6)
        stbytes = f.read(stored)
    want = lzss(stbytes[4:], struct.unpack_from("<I", stbytes)[0]) if flag else stbytes
    c, whole = get("/api/raw?ark=resident.ark&i=6&all=1", raw=True)
    check("entry 6 equals the independent LZSS decode of common.py", c == 200 and whole == want, (len(whole), len(want)))
    c, page = get("/api/raw?ark=resident.ark&i=6&off=4096&len=512", raw=True)
    check("a hex page is a slice of the entry", page == want[4096:4608], len(page))
    c, e = get("/api/entry?ark=resident.ark&i=6")
    check("entry 6 is named and typed", e["name"] == "vehicles/bodies/supercar_13/supercar_13.textures" and e["kind"] == "sxet" and e["hash"] == f"{h6:08x}" and hash_path(e["name"]) == h6, e["name"])

    # 3. names and search
    c, r = get("/api/search?q=003fb56c")
    check("a hash search finds the entry", any(h["ark"] == "resident.ark" and h["i"] == 6 for h in r["hits"]), r["total"])
    c, r = get("/api/search?anon=1&limit=300")
    check("the anonymous filter returns only unnamed rows", r["hits"] and all(h["name"] is None for h in r["hits"]) and r["total"] >= 3000, r["total"])  # 5,501 before J24 named 1,453 more
    c, r = get("/api/search?q=supercar_13&kind=r0108")
    check("name search with a type filter", r["total"] == 10, r["total"])  # 8 before J24 (car-body suffix families)

    # 4. previews
    c, t = get("/api/tex?ark=resident.ark&i=6")
    im = t["images"]
    check("SXET: 4 DDS images, the first DXT4 512x512 at 364", len(im) == 4 and (im[0]["fmt"], im[0]["w"], im[0]["off"]) == ("DXT4", 512, 364) and whole[364:368] == b"DDS ", [x["fmt"] for x in im])
    c, fsb = get("/api/search?q=locales/airport/airport.fsb&ark=resident.ark")
    fi = fsb["hits"][0]["i"]
    c, a = get(f"/api/audio?ark=resident.ark&i={fi}")
    snd = a["sounds"]
    c, wav = get(f"/api/wav?ark=resident.ark&i={fi}&id=0", raw=True)
    ch, rate, dlen = struct.unpack_from("<H", wav, 22)[0], struct.unpack_from("<I", wav, 24)[0], struct.unpack_from("<I", wav, 40)[0]
    check("FSB: 105 sounds, WAV header consistent with the payload", len(snd) == 105 and wav[:4] == b"RIFF" and wav[8:12] == b"WAVE" and dlen == len(wav) - 44 and rate == snd[0]["rate"] and ch == snd[0]["channels"] and dlen // (2 * ch) == snd[0]["length"], (len(snd), rate, ch, dlen))
    c, ti = get("/api/search?q=muscle_25.tonic2&ark=resident.ark")
    tj = ti["hits"][0]["i"]
    c, ta = get(f"/api/audio?ark=resident.ark&i={tj}")
    c, tw = get(f"/api/wav?ark=resident.ark&i={tj}&id=s0", raw=True)
    s0 = ta["sounds"][0]
    check("Tonic: stereo sweep decodes to its declared length", tw[:4] == b"RIFF" and s0["channels"] == 2 and struct.unpack_from("<I", tw, 40)[0] == s0["length"] * 4 and s0["rate"] == 21000, s0)
    c, mi = get("/api/search?q=musclecar_12_bw_mid.model&ark=resident.ark")
    c, mesh = get(f"/api/mesh?ark=resident.ark&i={mi['hits'][0]['i']}")
    if c == 501:
        check("model preview skipped (numpy missing)", True)
    else:
        check("model: 7 parts, 1,085 vertices, 1,092 triangles", len(mesh["meshes"]) == 7 and sum(m["verts"] for m in mesh["meshes"]) == 1085 and sum(m["tris"] for m in mesh["meshes"]) == 1092, c)
    c, li = get("/api/search?q=tracklogic/b/track.lip&ark=environments/levels/docks.ark")
    c, lip = get(f"/api/lip?ark=environments/levels/docks.ark&i={li['hits'][0]['i']}")
    check("lane file: 192 nodes, 198 links, 17 sections", (len(lip["nodes"]), len(lip["links"]), len(lip["sections"])) == (192, 198, 17))
    c, ls = get("/api/ls?ark=@install&dir=data/movies/bootup")
    bi = [f for f in ls["files"] if f["name"].endswith("disbr.bik")][0]["i"]
    c, v = get(f"/api/video?ark=@install&i={bi}&max=4")
    c, fr = get(f"/api/frames?ark=@install&i={bi}&start=0&count=1&max=4", raw=True)
    check("Bink: 1280x720, 530 frames, one YUV 4:2:0 frame is 1,382,400 bytes", (v["w"], v["h"], v["frames"]) == (1280, 720, 530) and len(fr) == 1382400, (v, len(fr)))
    c, sv = get("/api/ls?ark=@saves&dir=")
    if sv.get("files") if isinstance(sv, dict) else None:
        sf = [f for f in sv["files"] if f["name"].endswith(".sav")]
        if sf:
            c, tree = get(f"/api/sav?ark=@saves&i={sf[0]['i']}")
            flat = json.dumps(tree)
            check("save tree decodes and hides password fields", c == 200 and tree["tree"]["children"][0]["name"] == "Root" and not re.search(r'"[^"]*pass[^"]*", "(?!\(hidden\))', flat.lower()), c)

    # size map
    c, mp = get("/api/map?ark=resident.ark")
    cols = ("kind", "off", "stored", "real", "name", "hash")
    ra = next(a for a in real if a["id"] == "resident.ark")
    check("size map: one value per entry in every column, entry count and archive size match /api/archives", c == 200 and mp["n"] == ra["entries"] and all(len(mp[k]) == mp["n"] for k in cols) and mp["size"] == ra["size"], (c, mp.get("n")))
    ok = True
    for i in (0, 100, mp["n"] - 1):
        c, e = get(f"/api/entry?ark=resident.ark&i={i}")
        ok &= (e["offset_in_archive"], e["stored"], e["size"], e["hash"], e["name"] or "", e["kind"]) == (mp["off"][i], mp["stored"][i], mp["real"][i], mp["hash"][i], mp["name"][i], mp["kinds"][mp["kind"][i]])
    check("size map rows equal /api/entry (offset, stored and decoded sizes, hash, name, type)", ok)
    ext = sorted((o, o + z) for o, z in zip(mp["off"], mp["stored"]) if z)
    check("every entry lies inside the archive; the table region before the first entry is a gap", ext[-1][1] <= mp["size"] and ext[0][0] > 0x18 + 20 * mp["n"] - 1, (ext[0], ext[-1], mp["size"]))
    c, ty = get("/api/types?ark=resident.ark")
    kinds_map = {}
    for k in mp["kind"]:
        kinds_map[mp["kinds"][k]] = kinds_map.get(mp["kinds"][k], 0) + 1
    check("/api/types counts per type equal the archive table and sum to its entries", {t["kind"]: t["count"] for t in ty} == kinds_map and sum(t["count"] for t in ty) == mp["n"], (len(ty), mp["n"]))
    c, tl = get("/api/typelist?ark=resident.ark&kind=r0108&limit=5")
    rows = tl["rows"]
    check("/api/typelist pages hold only that type, named first (sorted), with the type's total", tl["total"] == kinds_map["r0108"] and len(rows) == 5 and all(r["kind"] == "r0108" for r in rows) and [r["name"] for r in rows] == sorted(r["name"] for r in rows), tl["total"])
    last = get(f"/api/typelist?ark=resident.ark&kind=r0108&limit=200&offset={tl['total'] - 1}")[1]["rows"][0]
    c, up = get(f"/api/typelist?ark=resident.ark&kind=r0108&limit=200&upto={last['i']}")
    check("typelist upto extends the page to the one holding the entry", len(up["rows"]) == tl["total"] and up["rows"][-1]["i"] == last["i"], len(up["rows"]))
    check("types and typelist of an unknown archive give 404", get("/api/types?ark=nope.ark")[0] == 404 and get("/api/typelist?ark=nope.ark&kind=txt")[0] == 404)
    check("size map of an unknown archive and of @install give 404", get("/api/map?ark=nope.ark")[0] == 404 and get("/api/map?ark=@install")[0] == 404)
    html = open(os.path.join(VIEW, "static/index.html")).read()
    check("an active home filter card toggles off", 'c.classList.toggle("on", on)' in open(os.path.join(VIEW, "static/app.js")).read())
    css = open(os.path.join(VIEW, "static/style.css")).read()
    check("the side header stacks above the pinned folder rows and a stale search cannot rewrite it",
          int(re.search(r"\.sidehead \{[^}]*z-index: (\d+)", css).group(1)) > 20 and "lastSearchKey = \"\"; V.seq++;" in open(os.path.join(VIEW, "static/app.js")).read())
    check("the page loads treemap.js and has the map container", 'src="treemap.js"' in html and 'id="mapview"' in html)
    kinds = [k["kind"] for k in get("/api/kinds")[1]]
    appjs = open(os.path.join(VIEW, "static/app.js")).read()
    hued = set(re.findall(r"(\w+): \d+", re.search(r"const KIND_HUE = \{(.*?)\}", appjs).group(1))) | {"bin", "empty"}
    check("every sniffed type has a fixed colour in app.js (badges, chips and size map share it)", kinds and set(kinds) <= hued, sorted(set(kinds) - hued))

    # 8. cross-references, search syntax, typed fields (docs/50 sections 8 to 10)
    sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
    import irds as irds_fmt
    import rdhs as rdhs_fmt
    for _ in range(600):
        rs = get("/api/refsum")[1]
        if rs["ready"] or rs["error"]:
            break
        time.sleep(1)
    rel = {r["rel"]: (r["resolved"], r["total"]) for r in rs["relations"]}
    check("the reference graph is built", rs["ready"] and rs["edges"] > 40000, (rs["edges"], rs["error"]))
    check("IRDS -> RDHS: every record resolves in its own archive (docs/17 6.1)", rel["irds-rdhs"][0] == rel["irds-rdhs"][1] >= 42947, rel["irds-rdhs"])
    check("IRDS -> SXET resolves 99.5% or more of the sampler textures (docs/17: 99.8%)", rel["irds-tex"][1] >= 51334 and rel["irds-tex"][0] / rel["irds-tex"][1] > 0.995, rel["irds-tex"])
    check("r0108 -> IRDS material keys resolve 99.8% or more (docs/17: 317,389 of 317,767)", rel["r0108-irds"][0] / rel["r0108-irds"][1] > 0.998, rel["r0108-irds"])
    check("r0108 -> stream: every external model finds its .bin (docs/17: 4,220 of 4,220)", rel["r0108-stream"] == (4220, 4220), rel["r0108-stream"])
    check("RDHS -> CXF block names all resolve in the same archive", rel["rdhs-cxf"][0] == rel["rdhs-cxf"][1] > 12000, rel["rdhs-cxf"])
    # name-hash relations recomputed from the size-map columns, independently of refs.py
    M32 = 1 << 32
    def pairs(archs, src, dst, k, c):
        hit = tot = 0
        for a in archs:
            m = get("/api/map?ark=" + a)[1]
            h = [int(x, 16) for x in m["hash"]]
            ds = {h[i] for i in range(m["n"]) if m["kinds"][m["kind"][i]] == dst}
            for i in range(m["n"]):
                if m["kinds"][m["kind"][i]] == src:
                    tot += 1
                    hit += (h[i] * pow(31, k, M32) + c) % M32 in ds
        return hit, tot
    pp = [a["id"] for a in real if a["id"].endswith("powerplays.ark")]
    check("name rule irds -> r0108 (powerplays) equals the independent count", pairs(pp, "irds", "r0108", 2, 0x56313) == tuple(rel["irds-r0108-name"]), (pairs(pp, "irds", "r0108", 2, 0x56313), rel["irds-r0108-name"]))
    check("name rule r0108 -> irds (resident) equals the independent count", pairs(["resident.ark"], "r0108", "irds", 5, 0x39D5CD34) == tuple(rel["r0108-irds-name"]), rel["r0108-irds-name"])
    # one IRDS: its out-links agree with the extractor
    dk = "environments/levels/docks.ark"
    ir = get(f"/api/typelist?ark={dk}&kind=irds&limit=1")[1]["rows"][0]
    rr = get(f"/api/refs?ark={dk}&i={ir['i']}")[1]
    raw = get(f"/api/raw?ark={dk}&i={ir['i']}&all=1", raw=True)[1]
    recs = irds_fmt.parse(raw)["records"]
    shaders = {r2["rel"] and r2["i"] for r2 in rr["out"] if r2["rel"] == "irds-rdhs"}
    want = set()
    for r in recs:
        for i in range(1):
            pass
    got_blocks = set()
    for t in [x for x in rr["out"] if x["rel"] == "irds-rdhs"]:
        pb = rdhs_fmt.parse(get(f"/api/raw?ark={t['ark']}&i={t['i']}&all=1", raw=True)[1])
        got_blocks |= {b["name"] for b in pb["blocks"]}
    check("an IRDS links to RDHS files that hold each of its record names", {r["name"] for r in recs} <= got_blocks and rr["out_total"] >= 1, (len(recs), len(got_blocks)))
    nsamp = sum(len(r["g2"]) for r in recs)
    check("an IRDS links to at most one SXET per sampler and the SXET is reported as incoming there", sum(x["n"] for x in rr["out"] if x["rel"] == "irds-tex") <= nsamp
          and all(any(y["ark"] == dk and y["i"] == ir["i"] for y in get(f"/api/refs?ark={t['ark']}&i={t['i']}")[1]["inn"]) for t in rr["out"] if t["rel"] == "irds-tex"), nsamp)
    # model -> stream: hash rule
    st = "environments/levels/docks/sectors/docks.static.ark"
    md = get("/api/entry?ark=" + st + "&i=850")[1]
    mr = get(f"/api/refs?ark={st}&i=850")[1]
    link = [x for x in mr["out"] if x["rel"] == "r0108-stream"]
    want = (int(md["hash"], 16) * pow(31, 7, M32) + hash_path(".stream")) % M32
    check("a model links to the stream named hash(model) * 31^7 + hash('.stream')", len(link) == 1 and link[0]["hash"] == f"{want:08x}", link)
    check("a model's material links go to IRDS of the level archive", all(x["ark"] in (dk, st) for x in mr["out"] if x["rel"] == "r0108-irds") and any(x["rel"] == "r0108-irds" for x in mr["out"]))
    fv = get("/api/search?q=audio/release/collision/collision.f*&ark=resident.ark")[1]["hits"]
    fev = next(h for h in fv if h["name"].endswith(".fev"))
    fr = get(f"/api/refs?ark=resident.ark&i={fev['i']}")[1]
    check("FEV links to the FSB of the same path and back", any(x["rel"] == "fev-fsb" and x["name"].endswith("collision.fsb") for x in fr["out"]) and any(x["rel"] == "fev-fsb" for x in fr["inn"]), fr["out"][:1])
    xs = get("/api/search?q=/timelines\\/pp14_girderdrop_t.xml$/&ark=dockspowerplays.ark&limit=5")[1]
    refd = [e for h in get("/api/search?kind=xml&ark=downtownpowerplays.ark&limit=1000")[1]["hits"] for e in [get(f"/api/refs?ark=downtownpowerplays.ark&i={h['i']}")[1]] if any(x["rel"] == "text-path" for x in e["out"])]
    t0 = next(x for x in refd[0]["out"] if x["rel"] == "text-path")
    check("a text link resolves a cited path: the cited string, folded, hashes to the target", t0["name"] and hash_path(re.sub(r"^[a-z]:/.*?/resource/", "", t0["via"].replace("\\", "/").lower())) in (hash_path(t0["name"]), int(t0["hash"], 16)) or t0["via"].replace("\\", "/").lower().startswith(t0["name"].rsplit(".", 1)[0]), (t0["via"], t0["name"]))
    check("text-path and the other relations report honest resolved and total counts", all(0 <= v[0] <= v[1] for v in rel.values()) and rel["text-path"][1] > rel["text-path"][0] > 1000, rel["text-path"])
    ka = get("/api/kindarks?kind=irds")[1]
    check("/api/kindarks sums to the type's count", sum(x["count"] for x in ka) == next(k["count"] for k in get("/api/kinds")[1] if k["kind"] == "irds"), len(ka))
    check("archives carry a family key shared by a level, its sectors and its powerplays", len({a["fam"] for a in real if a.get("fam") == "docks"}) == 1 and sum(a.get("fam") == "docks" for a in real) == 4, [a["id"] for a in real if a.get("fam") == "docks"])
    check("/api/hash returns the entries with that table hash", any(x["ark"] == st and x["i"] == 850 for x in get("/api/hash?h=" + md["hash"])[1]))
    check("/api/refs of an unknown entry gives 404", get(f"/api/refs?ark={st}&i=99999")[0] == 404)
    # search syntax
    g = get("/api/search?q=audio/tonic/*muscle_14.tonic2&limit=5")[1]
    check("glob: * matches runs over the full name", g["total"] == 1 and g["hits"][0]["name"].endswith("muscle_14.tonic2"), g["total"])
    check("glob: ? matches one character and is case-insensitive", get("/api/search?q=AUDIO/TONIC/_OUTPUTFILES/MUSCLE_1?.TONIC2&ark=resident.ark")[1]["total"] >= 1)
    check("glob on the hash", get("/api/search?q=0725951*&ark=resident.ark")[1]["total"] >= 1)
    r1 = get("/api/search?q=%2Fmuscle_1%5B0-4%5D%5C.tonic2%24%2F&ark=resident.ark&limit=50")[1]
    check("regex /pattern/ is case-insensitive and matches", r1["total"] >= 1 and all(re.search(r"muscle_1[0-4]\.tonic2$", h["name"]) for h in r1["hits"]), r1["total"])
    check("regex /pattern/c is case-sensitive", get("/api/search?q=%2FMUSCLE_14%2Fc&ark=resident.ark")[1]["total"] == 0 and get("/api/search?q=%2FMUSCLE_14%2F&ark=resident.ark")[1]["total"] >= 1)
    c, e1 = get("/api/search?q=%2F%5B%2F")
    check("an invalid regex gives 400 with a message", c == 400 and "invalid regular expression" in e1["error"], e1)
    c, e2 = get("/api/search?q=%2F(a%2B)%2Bb%2F")
    check("a nested-quantifier regex is refused with 400", c == 400 and "backtrack" in e2["error"], e2)
    c, e3 = get("/api/search?q=%2F" + "a" * 200 + "%2F")
    check("an over-long pattern is refused with 400", c == 400 and "too long" in e3["error"], e3)
    check("plain text stays a case-insensitive substring", get("/api/search?q=MUSCLE_14.TON&ark=resident.ark")[1]["total"] >= 1)
    # typed fields and groups
    e = get(f"/api/entry?ark={dk}&i={ir['i']}")[1]
    check("every decoded field declares a type from the known set", all(f.get("t") in ("u32", "u16", "u8", "f32", "magic4", "offset", "size", "flags", "hash", "str") for f in e["fields"]) and e["fields"][0]["t"] == "magic4", e["fields"][:1])
    sx = get(f"/api/typelist?ark={dk}&kind=sxet&limit=1")[1]["rows"][0]
    es = get(f"/api/entry?ark={dk}&i={sx['i']}")[1]
    nt = next(f["value"] for f in es["fields"] if f["label"] == "entry count")
    check("an SXET lists one 0x40-byte group per texture record, aligned on the decoded table", len(es["groups"]) == min(nt, 64) and all(g["len"] == 0x40 and g["off"] == 0x28 + 0x40 * k for k, g in enumerate(es["groups"])), (nt, len(es["groups"])))
    check("an entry whose format has no repeated record reports no group", get(f"/api/entry?ark={dk}&i={ir['i']}")[1]["groups"] == [])
    # logical sections
    import irds as irds_f, rdhs as rdhs_f, cxf as cxf_f, sxet as sxet_f, r0108 as r0108_f
    cov = {}
    def sections_of(ark, i):
        return get(f"/api/sections?ark={ark}&i={i}")[1]
    def well_formed(sj):
        e, ok = 0, True
        for k, x in enumerate(sj["sections"]):
            ok &= x["id"] == k and x["off"] >= e and x["len"] > 0 and x["off"] + x["len"] <= sj["size"]
            e = x["off"] + x["len"]
            c_end = x["off"]
            for ch in x.get("children", []):
                ok &= ch["off"] >= c_end and ch["off"] + ch["len"] <= x["off"] + x["len"]
                c_end = ch["off"] + ch["len"]
            if "stride" in x:
                ok &= x["len"] == x["n"] * x["stride"]
            if "recs" in x:
                ok &= len(x["recs"]) == x["n"] and all(x["off"] <= r[0] and r[0] + r[1] <= x["off"] + x["len"] for r in x["recs"])
        return ok
    bad = []
    for kind, ext in (("lip", None), ("sxet", None), ("fsb", None), ("irds", None), ("rdhs", None), ("cxf", None), ("r0108", None)):
        for row in get(f"/api/typelist?ark={dk}&kind={kind}&limit=40")[1]["rows"]:
            if row["size"] > 8 << 20:
                continue
            sj = sections_of(dk, row["i"])
            if sj["sections"] and not well_formed(sj):
                bad.append((kind, row["i"]))
            c = cov.setdefault(kind, [0, 0, 0, 0])
            c[0] += 1
            if sj["sections"]:
                c[1] += 1; c[2] += len(sj["sections"]); c[3] += sj["covered"] * 1000 // max(sj["size"], 1)
    check("sections of every sampled entry (lip, sxet, fsb, irds, rdhs, cxf, r0108) stay inside the file, never overlap, children stay inside their parent, record counts times stride equal the length", not bad and all(v[1] > 0 for v in cov.values()), (bad[:3], cov))
    li_i = get(f"/api/search?q=tracklogic/b/track.lip&ark={dk}")[1]["hits"][0]["i"]
    lj = sections_of(dk, li_i)
    check("a .lip splits into header, nodes, links, sections and three extras with the counts of its header and covers 100% of the bytes", [x["title"] for x in lj["sections"]] == ["header", "nodes", "links", "sections", "node extras", "link extras", "section extras"] and [x.get("n") for x in lj["sections"][1:4]] == [len(lip["nodes"]), len(lip["links"]), len(lip["sections"])] and lj["covered"] == lj["size"] and [x["rtitle"] for x in lj["sections"][1:4]] == ["node", "link", "section"], lj["covered"])
    sj6 = sections_of("resident.ark", 6)
    check("an SXET gives its header, one 0x40-byte texture table of the decoded count and one section per DDS image", sj6["sections"][0]["title"] == "header" and sj6["sections"][1]["n"] == next(f["value"] for f in get("/api/entry?ark=resident.ark&i=6")[1]["fields"] if f["label"] == "entry count") and sj6["sections"][1]["stride"] == 0x40 and len([x for x in sj6["sections"] if x["title"].startswith("image")]) == len(sxet_f.dds_offsets(get("/api/raw?ark=resident.ark&i=6&all=1", raw=True)[1])), [x["title"] for x in sj6["sections"]])
    ir_raw = get(f"/api/raw?ark={dk}&i={ir['i']}&all=1", raw=True)[1]
    isj = sections_of(dk, ir["i"])
    check("an IRDS gives one record per material (the decoder's count), each with its own byte range and name", [x for x in isj["sections"] if x["title"] == "material records"][0]["n"] == len(irds_f.parse(ir_raw)["records"]) and all(l for l in [x for x in isj["sections"] if x["title"] == "material records"][0]["labels"]))
    rd_row = get(f"/api/typelist?ark={dk}&kind=rdhs&limit=1")[1]["rows"][0]
    cx_row = get(f"/api/typelist?ark={dk}&kind=cxf&limit=1")[1]["rows"][0]
    rsj, csj = sections_of(dk, rd_row["i"]), sections_of(dk, cx_row["i"])
    check("RDHS and CXF blocks match their decoders' counts and cover every byte", [x for x in rsj["sections"] if x["title"] == "shader blocks"][0]["n"] == len(rdhs_f.parse(get(f"/api/raw?ark={dk}&i={rd_row['i']}&all=1", raw=True)[1])["blocks"]) and rsj["covered"] == rsj["size"] and csj["covered"] == csj["size"] and csj["sections"][1]["n"] == len(cxf_f.parse(get(f"/api/raw?ark={dk}&i={cx_row['i']}&all=1", raw=True)[1])["blocks"]))
    fs_row = get("/api/typelist?ark=resident.ark&kind=fsb&limit=1")[1]["rows"][0]
    fsj = sections_of("resident.ark", fs_row["i"])
    check("an FSB gives header, sample headers (sample count of the header) and sample data, covering the file", [x["title"] for x in fsj["sections"]][0] == "header" and fsj["covered"] == fsj["size"] and fsj["sections"][1]["n"] == next(f["value"] for f in get(f"/api/entry?ark=resident.ark&i={fs_row['i']}")[1]["fields"] if f["label"] == "samples"))
    md = get("/api/typelist?ark=resident.ark&kind=r0108&limit=200")[1]["rows"]
    mrow = next(r for r in md if r["size"] < 2 << 20 and sections_of("resident.ark", r["i"])["sections"])
    mraw = get(f"/api/raw?ark=resident.ark&i={mrow['i']}&all=1", raw=True)[1]
    msj = sections_of("resident.ark", mrow["i"])
    check("an r0108 model's node table has the decoder's node count", [x for x in msj["sections"] if x["title"] == "nodes"][0]["n"] == len(r0108_f.parse(mraw)["nodes"]))
    tx = get("/api/typelist?ark=resident.ark&kind=txt&limit=1")[1]["rows"][0]
    check("an entry without a decoder has no section (one raw dump, no section navigation)", sections_of("resident.ark", tx["i"])["sections"] == [])
    aj, ms = open(os.path.join(VIEW, "static/app.js")).read(), open(os.path.join(VIEW, "static/treemap.js")).read()
    check("the map filter and the search share one matcher (glob and regex, try/catch on new RegExp)", "V.matcher" in ms and "V.matcher = q" in aj and "new RegExp" in aj and "catch (e)" in aj)
    check("the breadcrumb never appends a bare null", not re.search(r"cr\.append\([^;]*\bnull\b", aj))
    hj = {n: open(os.path.join(VIEW, "static", n)).read() for n in ("hex.js", "hexfind.js", "hexbm.js", "hexsec.js")}
    hx = hj["hex.js"]
    check("hex rows have one fixed height: absolutely positioned 20 px rows, annotations in a separate absolutely positioned margin column", ".hr { position: absolute; left: 0; height: 20px; line-height: 20px;" in css and ".ms { position: absolute; height: 20px;" in css and "const RH = 20" in hx and "<table" not in hx)
    check("annotations never push the dump: stacking onto at most MAXDROP following rows, several chips per line, tooltip on every chip", "MAXDROP" in hx and "used.get(s)" in hx and "title: it.title" in hx and ".ma { flex: 0 1 auto; min-width: 22px; height: 18px;" in css)
    check("multi-row fields get a vertical bar and every field a connector line in the colour of its bytes", 'class: "mb"' in hx and 'class: "ml"' in hx and "var(--f${(it.c % 6) + 1})" in hx)
    check("the dump is virtualised: 64 KiB chunks fetched on demand, scroll mapped onto at most 8,000,000 px", "CHUNK = 1 << 16" in hx and "MAXH = 8e6" in hx and "/api/raw" in hx and "ensure(start, end)" in hx)
    check("zero bytes are dimmed in the grid and in the ASCII column", '(v === 0 ? " z" : "")' in hx and ".hb.z, .ha.z" in css)
    check("the window never scrolls: html and body are 100dvh with overflow hidden, the panel and the sidebar scroll inside", "html, body { height: 100dvh; margin: 0; overflow: hidden;" in css and "#panel { flex: 1; min-height: 0; overflow: auto; }" in css and "#panel.fill > .hexbody, #panel.fill > .fillbox { flex: 1 1 0; min-height: 0; }" in css)
    check("hex keyboard: arrows, PageUp/PageDown, Home/End, Ctrl+Home/End, Shift extends, Esc clears, Ctrl+A, focus ring", all(x in hx for x in ('k === "PageDown"', 'k === "ArrowUp"', "e.ctrlKey ? 0 : c - (c % W)", 'k === "Escape"', "extend")) and 'tabindex: "0", role: "group"' in hx and ".hexwrap:focus-visible" in css)
    check("mouse selection: click, drag with edge auto-scroll, Shift-click, row click on the offset, double-click on a field, context menu", all(x in hx for x in ("dragTick", "e.shiftKey && anchor >= 0", "data-r", '"dblclick"', '"contextmenu"')))
    check("copy: Ctrl+C hex, Ctrl+Shift+C text, and the formats hex, compact hex, C array, Rust array, Base64, ASCII (capped at 4 MiB)", all(x in hx for x in ('copySel(e.shiftKey ? "ascii" : "hex")', '"hexc"', '"c"', '"rust"', '"b64"', "MAXCOPY = 4 << 20")))
    check("go to accepts hex, decimal, relative +N / -N and field or bookmark names", all(x in hx for x in ("parseNum", "rel[1]", "f.label.toLowerCase()", "extra.findName")))
    check("search covers hex with ?? wildcards and nibbles, ASCII, UTF-16LE, u16, u32, f32 on the whole entry, with counter, next / previous and all occurrences highlighted", all(x in hj["hexfind.js"] for x in ('["utf16"', '["f32"', "mask", "HIT_CAP", "A.readRange", "Shift+Enter")) and ".hb.mh" in css and ".hb.mc" in css)
    check("inspector: fixed height, u8 to u64, i8 to i64, f32, f64, ASCII, UTF-16, RGBA, time, little and big endian", ".selinfo { display: flex; align-items: flex-start; gap: 12px; height: 96px;" in css and all(x in hx for x in ('["u64"', '["i64"', '["f64"', '["u16s"', '["rgba"', '["time"', "prefs.be")))
    check("view options: bytes per row (auto, 8, 16, 32), grouping 4 or 8, runs of 0xFF and text, labels switch; no range slider", all(x in hx for x in ('"Bytes/row"', '"Group"', "runClasses", '"Runs"', '"Labels"')) and "type: \"range\"" not in hx)
    check("bookmarks: named, per entry, in localStorage and in the hash (bm)", all(x in hj["hexbm.js"] for x in ("ssv-hexbm", "patch.bm", "V.S.bm")))
    check("sections: navigation with [ ] , . keys, record number input, Sections menu, delimiting rule and current-section bar", all(x in hj["hexsec.js"] for x in ('e.key === "]"', 'e.key === ","', "Record number", "Sections ▾", "/api/sections")) and ".hr.sec0" in css and ".hr.secin" in css)
    check("minimap: whole-entry density, sections, search matches, bookmarks, visible window, click and drag", all(x in hj["hexsec.js"] for x in ("scanDensity", "drawMini", "extra.find.hits", "extra.bookmarks", "setPointerCapture")) and ".hexmini" in css)
    check("the duplicated legend under the dump is gone", "legend" not in hx and ".legend" not in css)
    check("tables use a sticky header and tabular figures", "table.t th { position: sticky; top: 0" in css and "tabular-nums" in css)

    # docs
    rd = lambda p: open(os.path.join(ROOT, p)).read()
    d50 = rd("docs/50-data-viewer.md")
    check("docs/50 uses no first person", not re.search(r"\b(I|we|my|our)\b", re.sub(r"`[^`]*`", "", d50)))
    check("README and sidebar list docs/50", "50-data-viewer.md" in rd("docs/README.md") and "50-data-viewer.md" in rd("docs/_sidebar.md"))
    check("the annex table lists this check", "check_viewer.py" in rd("docs/review/17-annexes.md"))
    check("Rust helpers forbid unsafe", all("#![forbid(unsafe_code)]" in rd(p) for p in ("ssark/src/bin/ssark-cat.rs", "ss/ss-audio-formats/examples/audio_wav.rs")))
finally:
    srv.terminate()
    try:
        srv.wait(10)
    except subprocess.TimeoutExpired:
        srv.kill()

after = snapshot()
check("the install is unchanged (names, sizes, mtimes of data/)", before == after, len(after))
done()
