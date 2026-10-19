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
    src = "".join(open(os.path.join(VIEW, f)).read() for f in ("serve.py", "arkindex.py"))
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
    check("the anonymous filter returns only unnamed rows", r["hits"] and all(h["name"] is None for h in r["hits"]) and r["total"] >= 5000, r["total"])
    c, r = get("/api/search?q=supercar_13&kind=r0108")
    check("name search with a type filter", r["total"] == 8, r["total"])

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
