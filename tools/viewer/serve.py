#!/usr/bin/env python3
"""Local read-only viewer for the binary data of Split/Second. `python3 tools/viewer/serve.py [--port N]`; binds 127.0.0.1 only."""
import base64
import collections
import fnmatch
import re
import time
import json
import os
import struct
import subprocess
import sys
import threading
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import arkindex as ai  # noqa: E402
import refs as refmod  # noqa: E402
import sections as SX  # noqa: E402

PORT = 8137
STATIC = os.path.join(HERE, "static")
AUDIO_WAV = os.path.join(ai.ROOT, "ss", "target", "release", "examples", "audio_wav")
BINK_YUV = os.path.join(ai.ROOT, "ss", "target", "release", "examples", "bink_yuv")
BINK_WAV = os.path.join(ai.ROOT, "ss", "target", "release", "examples", "movie_render")
MIME = {".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml"}
RAW_PAGE_MAX = 16 << 20
CACHE_BUDGET = 256 << 20

A = None
R = None
_lru, _lru_size, _lock = collections.OrderedDict(), 0, threading.Lock()
_tool_lock = threading.Lock()


class Err(Exception):
    def __init__(self, code, msg):
        super().__init__(msg)
        self.code, self.msg = code, msg


def need(cond, code, msg):
    if not cond:
        raise Err(code, msg)


# ---- entries: archive entries, loose install files and save files behind one interface -------------------------------

def loose_path(ark, i):
    lst = A.install if ark == ai.INSTALL else A.saves
    need(0 <= i < len(lst), 404, "no such file")
    p, size = lst[i]
    return (os.path.join(ai.GAME, p) if ark == ai.INSTALL else p), size, (p if ark == ai.INSTALL else os.path.basename(p))


def head_of(path, n=64):
    with open(path, "rb") as f:
        return f.read(n)


def loose_kind(name, path):
    ext = name.rsplit(".", 1)[-1].lower() if "." in name else ""
    if ext == "sav":
        return "sav"
    if ext == "cfg":
        return "cfg"
    if ext in ("ico", "bmp", "dll", "exe", "ovs", "ops", "chm", "bin"):
        return {"ico": "ico", "bmp": "bmp", "dll": "exe", "exe": "exe"}.get(ext, "bin")
    return ai.sniff(head_of(path), ext)


def entry_row(ark, i):
    if ark in (ai.INSTALL, ai.SAVES):
        p, size, name = loose_path(ark, i)
        return dict(i=i, hash=None, name=name, grade=None, kind=loose_kind(name, p), size=size, stored=size, method="file")
    need(ark in A.arks, 404, "no such archive")
    need(0 <= i < len(A.arks[ark]["table"]), 404, "no such entry")
    return A.row(ark, i)


def entry_bytes(ark, i):
    """Whole decoded entry (LRU-cached); loose files over 64 MB are refused, use ranges."""
    global _lru_size
    key = (ark, i)
    with _lock:
        if key in _lru:
            _lru.move_to_end(key)
            return _lru[key]
    if ark in (ai.INSTALL, ai.SAVES):
        p, size, _ = loose_path(ark, i)
        need(size <= 64 << 20, 413, "file too large to load whole; use ranges")
        with open(p, "rb") as f:
            b = f.read()
    else:
        b = A.read(ark, i)
    with _lock:
        _lru[key] = b
        _lru_size += len(b)
        while _lru_size > CACHE_BUDGET and len(_lru) > 1:
            _, old = _lru.popitem(last=False)
            _lru_size -= len(old)
    return b


def entry_range(ark, i, off, n):
    if ark in (ai.INSTALL, ai.SAVES):
        p, size, _ = loose_path(ark, i)
        with open(p, "rb") as f:
            f.seek(off)
            return f.read(n)
    return entry_bytes(ark, i)[off:off + n]


def entry_file(ark, i):
    """A real file path holding the entry (for the CLI decoders); archive entries are decoded into out/viewer/dec."""
    if ark in (ai.INSTALL, ai.SAVES):
        return loose_path(ark, i)[0]
    d = os.path.join(ai.CACHE, "dec")
    os.makedirs(d, exist_ok=True)
    p = os.path.join(d, f"{ark.replace('/', '_')}-{i}.bin")
    if not os.path.exists(p):
        with open(p + ".tmp", "wb") as f:
            f.write(entry_bytes(ark, i))
        os.replace(p + ".tmp", p)
    return p


def run(cmd, timeout=180):
    r = subprocess.run(cmd, capture_output=True, timeout=timeout)
    need(r.returncode == 0, 422, r.stderr.decode("utf-8", "replace").strip()[:300] or "decoder failed")
    return r.stdout


# ---- listings ------------------------------------------------------------------------------------------------------

def all_rows(ark):
    if ark == ai.INSTALL:
        return [(i, p) for i, (p, _) in enumerate(A.install)]
    if ark == ai.SAVES:
        return [(i, os.path.basename(p)) for i, (p, _) in enumerate(A.saves)]
    a = A.arks[ark]
    return [(i, a["name"].get(i, (None,))[0]) for i in range(len(a["table"]))]


_dirs = {}


def dir_index(ark):
    if ark not in _dirs:
        d = collections.defaultdict(lambda: [collections.Counter(), []])
        for i, n in all_rows(ark):
            parts = n.split("/") if n else ["_unnamed", "-"]
            for k in range(len(parts) - 1):
                d["/".join(parts[:k])][0][parts[k]] += 1
            d["/".join(parts[:-1])][1].append(i)
        _dirs[ark] = d
    return _dirs[ark]


_types = {}


def type_index(ark):
    """{kind: entry indices sorted like /api/ls}, built once per source."""
    if ark not in _types:
        a = A.arks.get(ark)
        by = collections.defaultdict(list)
        for i, n in all_rows(ark):
            hx = f"{a['table'][i][4]:08x}" if a else ""
            by[a["kinds"][i] if a else loose_kind(n, loose_path(ark, i)[0])].append((n is None, (n or hx).lower(), i))
        _types[ark] = {k: [i for _, _, i in sorted(v)] for k, v in by.items()}
    return _types[ark]


def api_types(q):
    ark = q["ark"]
    need(ark in A.arks or ark in (ai.INSTALL, ai.SAVES), 404, "no such archive")
    return [dict(kind=k, count=len(v), desc=KIND_DESC.get(k, "")) for k, v in sorted(type_index(ark).items(), key=lambda kv: (-len(kv[1]), kv[0]))]


def api_typelist(q):
    """One page of the entries of a type inside one source; `upto=i` extends the page to the end of the one holding entry i."""
    ark, kind = q["ark"], q["kind"]
    need(ark in A.arks or ark in (ai.INSTALL, ai.SAVES), 404, "no such archive")
    ids = type_index(ark).get(kind, [])
    off, lim = int(q.get("offset", 0)), min(int(q.get("limit", 200)), 1000)
    if "upto" in q and int(q["upto"]) in ids:
        lim = max(lim, (ids.index(int(q["upto"])) // lim + 1) * lim - off)
    return dict(total=len(ids), offset=off, rows=[entry_row(ark, i) for i in ids[off:off + lim]])


def api_archives():
    out = []
    for rel, a in sorted(A.arks.items()):
        n = len(a["table"])
        out.append(dict(id=rel, size=a["size"], entries=n, named=len(a["name"]), empty=a["kinds"].count("empty"), fam=refmod.family(rel)))
    out.append(dict(id=ai.INSTALL, size=sum(s for _, s in A.install), entries=len(A.install), named=len(A.install), empty=0, label="Install files (non-archive)"))
    if A.saves:
        out.append(dict(id=ai.SAVES, size=sum(s for _, s in A.saves), entries=len(A.saves), named=len(A.saves), empty=0, label="Saves and settings (read only)"))
    return out


def api_ls(q):
    ark, d = q["ark"], q.get("dir", "")
    need(ark in A.arks or ark in (ai.INSTALL, ai.SAVES), 404, "no such archive")
    subs, files = dir_index(ark).get(d, [collections.Counter(), []])
    rows = sorted((entry_row(ark, i) for i in files), key=lambda r: (r["name"] is None, (r["name"] or r["hash"] or "").lower()))
    return dict(dirs=[dict(name=k, count=v) for k, v in sorted(subs.items())], files=rows[:2000], more=max(0, len(rows) - 2000))


def api_map(q):
    """Column arrays of one archive's table for the size map (offset, stored and decoded sizes, type, name, hash)."""
    ark = q["ark"]
    need(ark in A.arks, 404, "no such archive")
    a = A.arks[ark]
    kinds = sorted(set(a["kinds"]))
    kx = {k: j for j, k in enumerate(kinds)}
    n = len(a["table"])
    return dict(ark=ark, size=a["size"], n=n, kinds=kinds, kind=[kx[k] for k in a["kinds"]],
                off=[r[1] for r in a["table"]], stored=[r[2] for r in a["table"]], real=a["real"],
                name=[(a["name"].get(i) or ("",))[0] for i in range(n)], hash=[f"{r[4]:08x}" for r in a["table"]])


MAX_PATTERN = 120
NESTED_QUANT = re.compile(r"\([^)]*[+*][^)]*\)\s*[+*{]|\([^)]*\{\d*,\d*\}[^)]*\)\s*[+*{]")
SEARCH_BUDGET_S = 20.0


def make_matcher(s):
    """Substring by default, glob when the text holds * or ? (whole name or hash), regex for /pattern/ (case-insensitive) or /pattern/c.
    Python's `re` has no timeout: patterns over 120 characters or with a quantified group that itself holds a quantifier are refused, the
    names scanned are at most a few hundred characters, and a whole search is bounded in time."""
    need(len(s) <= MAX_PATTERN, 400, f"pattern too long (max {MAX_PATTERN} characters)")
    m = re.fullmatch(r"/(.+)/(c?)", s)
    try:
        if m:
            need(not NESTED_QUANT.search(m.group(1)), 400, "pattern refused: a quantified group that contains a quantifier can backtrack without bound")
            rx = re.compile(m.group(1), 0 if m.group(2) else re.I)
            return lambda t: rx.search(t) is not None
    except re.error as e:
        raise Err(400, f"invalid regular expression: {e}")
    if "*" in s or "?" in s:
        rx = re.compile(fnmatch.translate(s), re.I | re.S)
        return lambda t: rx.match(t) is not None
    low = s.lower()
    return lambda t: low in t.lower()


def api_search(q):
    s = q.get("q", "").strip()
    kind, anon, grade, limit, off = q.get("kind", ""), q.get("anon") == "1", q.get("grade", ""), min(int(q.get("limit", 200)), 1000), int(q.get("offset", 0))
    match = make_matcher(s) if s else None
    deadline = time.monotonic() + SEARCH_BUDGET_S
    arks = [q["ark"]] if q.get("ark") else sorted(A.arks) + [ai.INSTALL]
    hits, total = [], 0
    for ark in arks:
        if ark not in A.arks and ark not in (ai.INSTALL, ai.SAVES):
            continue
        need(time.monotonic() < deadline, 400, "search too slow: narrow it down")
        a = A.arks.get(ark)
        for i, n in all_rows(ark):
            if anon and n:
                continue
            if a:
                if kind and a["kinds"][i] != kind:
                    continue
                nm = a["name"].get(i)
                if grade and (not nm or nm[1] != grade):
                    continue
                hx = f"{a['table'][i][4]:08x}"
            else:
                if kind and loose_kind(n, loose_path(ark, i)[0]) != kind:
                    continue
                if grade or anon:
                    continue
                hx = ""
            if match and not ((n and match(n)) or (hx and match(hx))):
                continue
            total += 1
            if total > off and len(hits) < limit:
                hits.append(dict(ark=ark, **entry_row(ark, i)))
    return dict(total=total, hits=hits)


KIND_DESC = {
    "r0108": "3D model: meshes, vertex and index buffers", "streamtex": "streamed texture (mip chain)", "stream": "level data: sector layout, triggers, placement",
    "irds": "material instance: shader parameter values", "bin": "unrecognised binary", "txt": "plain text", "xml": "XML configuration or database",
    "rdhs": "shader program schema: parameters, samplers", "cxf": "compiled shader (D3D9 vs_3_0 / ps_3_0)", "sxet": "texture (DDS-like image with mips)",
    "w57": "Havok packfile: collision, MOPP bytecode", "gfx": "Scaleform GFX user-interface movie", "fev": "FMOD event project", "tonic": "engine sound bank (Tonic)",
    "fsb": "FMOD sound bank (audio samples)", "empty": "zero-size entry", "lip": "AI track geometry: lane nodes, links, sections", "bik": "Bink video"}


def api_kinds():
    c = collections.Counter(k for a in A.arks.values() for k in a["kinds"])
    return [dict(kind=k, count=v, desc=KIND_DESC.get(k, "")) for k, v in c.most_common()]


def api_entry(q):
    ark, i = q["ark"], int(q["i"])
    r = entry_row(ark, i)
    out = dict(ark=ark, **r)
    kind = r["kind"]
    out["preview"] = "text" if kind == "cfg" else ai.kind_preview(kind)
    if ark in A.arks:
        a = A.arks[ark]
        fl, off, stored, size, h = a["table"][i]
        out["offset_in_archive"] = off
        out["header_size"] = size
        n = a["name"].get(i)
        if n:
            out["group"], out["name_method"] = n[2], n[3]
            out["grade_text"] = ai.GRADES.get(n[1], "")
        out["also"] = [dict(ark=r2, i=j, name=A.arks[r2]["name"].get(j, (None,))[0]) for r2, j in A.by_hash.get(h, ()) if (r2, j) != (ark, i)][:20]
    if r["size"] and r["size"] <= 4 << 20 or ark in A.arks and r["size"] <= 64 << 20:
        try:
            b = entry_bytes(ark, i)
        except Err:
            b = b""
        out["fields"] = ai.fields(kind, b[:4096] if len(b) > 4096 and kind != "sxet" else b[:1 << 16])
        out["groups"] = ai.field_groups(kind, b[:1 << 16])
        for f in out["fields"]:
            if ark in A.arks and "hash" in f["label"] and isinstance(f["value"], int):
                t = [x for x in A.by_hash.get(f["value"], ()) if x != (ark, i)]
                if t:
                    f["link"] = dict(ark=t[0][0], i=t[0][1], n=len(t))
        if r["name"] is None and ark in A.arks:
            out["suggestions"] = ai.suggestions(A, ark, i, kind, b[:4096])
    return out


def api_refs(q):
    ark, i = q["ark"], int(q["i"])
    need(ark in A.arks, 404, "no such archive")
    need(0 <= i < len(A.arks[ark]["table"]), 404, "no such entry")
    if not R.ready:
        return dict(ready=False, error=R.error)
    return R.entry(ark, i)


def api_kindarks(q):
    """Archives holding a type, with the count in each."""
    k = q["kind"]
    rows = [dict(id=rel, count=a["kinds"].count(k), size=a["size"]) for rel, a in sorted(A.arks.items())]
    return [r for r in rows if r["count"]]


def api_refsum(q):
    return R.summary()


def api_hash(q):
    """Entries whose table hash equals `h` (8 hex digits)."""
    h = int(q["h"], 16)
    return [dict(ark=a, i=j, name=(A.arks[a]["name"].get(j) or (None,))[0], kind=A.arks[a]["kinds"][j]) for a, j in A.by_hash.get(h, ())][:200]


def api_raw(q, h):
    ark, i = q["ark"], int(q["i"])
    r = entry_row(ark, i)
    off, n = int(q.get("off", 0)), int(q.get("len", 4096))
    if q.get("all") == "1":
        n = r["size"]
    else:
        need(off >= 0 and 0 <= n <= RAW_PAGE_MAX, 400, "bad range")
    return entry_range(ark, i, off, n)


_sec_cache = {}


def api_sections(q):
    ark, i = q["ark"], int(q["i"])
    r = entry_row(ark, i)
    key = (ark, i)
    if key not in _sec_cache:
        sec = []
        if 0 < r["size"] <= 64 << 20 and r["kind"] in SX.BUILDERS and (ark in A.arks or r["size"] <= 64 << 20):
            sec = SX.sections(r["kind"], entry_bytes(ark, i))
        if len(_sec_cache) > 2000:
            _sec_cache.clear()
        _sec_cache[key] = dict(size=r["size"], sections=sec, covered=sum(x["len"] for x in sec))
    return _sec_cache[key]


def api_text(q):
    ark, i = q["ark"], int(q["i"])
    b = entry_range(ark, i, 0, 512 << 10)
    return dict(text=b.decode("utf-8", "replace") if b[:3] != b"\xef\xbb\xbf" else b[3:].decode("utf-8", "replace"), truncated=entry_row(ark, i)["size"] > len(b))


# ---- textures -------------------------------------------------------------------------------------------------------

def dds_len(b, o):
    h, w = struct.unpack_from("<II", b, o + 12)
    mips = max(struct.unpack_from("<I", b, o + 28)[0], 1)
    pf_flags = struct.unpack_from("<I", b, o + 80)[0]
    cc = b[o + 84:o + 88]
    bpp = struct.unpack_from("<I", b, o + 88)[0]
    caps2 = struct.unpack_from("<I", b, o + 112)[0]
    faces = 6 if caps2 & 0x200 else 1
    blk = {b"DXT1": 8}.get(cc, 16 if cc in (b"DXT2", b"DXT3", b"DXT4", b"DXT5") else 0)
    tot, a, c = 0, w, h
    for _ in range(mips):
        tot += (max(1, (a + 3) // 4) * max(1, (c + 3) // 4) * blk) if blk else a * c * max(bpp, 8) // 8
        a, c = max(1, a // 2), max(1, c // 2)
    return 128 + tot * faces, w, h, cc.decode("latin1") if pf_flags & 4 else f"RGB{bpp}", mips, faces


def api_tex(q):
    ark, i = q["ark"], int(q["i"])
    b = entry_bytes(ark, i)
    kind = entry_row(ark, i)["kind"]
    imgs, entries, sibling = [], [], None
    if kind == "streamtex":
        o = 0
        while o + 4 + 128 <= len(b):
            sz = struct.unpack_from("<I", b, o)[0]
            if b[o + 4:o + 8] != b"DDS " or o + 4 + sz > len(b):
                break
            ln, w, h, fmt, mips, faces = dds_len(b, o + 4)
            imgs.append(dict(off=o + 4, len=sz, w=w, h=h, fmt=fmt, mips=mips, faces=faces))
            o += 4 + sz
    else:
        if kind == "sxet":
            n = struct.unpack_from("<I", b, 0x10)[0]
            for k in range(min(n, 4096)):
                z, hh, ff, fmt, one, mips, w, h = struct.unpack_from("<8I", b, 0x28 + 0x40 * k)
                entries.append(dict(hash=f"{hh:08x}", fmt=fmt, faces=one, mips=mips, w=w, h=h))
        o = b.find(b"DDS \x7c\x00\x00\x00")
        while o >= 0:
            ln, w, h, fmt, mips, faces = dds_len(b, o)
            imgs.append(dict(off=o, len=min(ln, len(b) - o), w=w, h=h, fmt=fmt, mips=mips, faces=faces))
            o = b.find(b"DDS \x7c\x00\x00\x00", o + max(ln, 4))
    nm = A.arks[ark]["name"].get(i) if ark in A.arks else None
    if nm and not imgs or kind == "sxet" and nm and nm[0].endswith(".textures"):
        sib = nm[0][:-len(".textures")] + ".streamtex"
        for j, n in A.arks[ark]["name"].items():
            if n[0] == sib:
                sibling = dict(ark=ark, i=j, name=sib)
    if kind == "streamtex" and nm:
        sib = nm[0][:-len(".streamtex")] + ".textures"
        for j, n in A.arks[ark]["name"].items():
            if n[0] == sib:
                sibling = dict(ark=ark, i=j, name=sib)
                sb = entry_bytes(ark, j)
                m = struct.unpack_from("<I", sb, 0x10)[0]
                ents = [struct.unpack_from("<8I", sb, 0x28 + 0x40 * k) for k in range(m)]
                if m == 2 * len(imgs):
                    for k, im in enumerate(imgs):
                        e = ents[2 * k + 1]
                        if (e[6], e[7]) == (im["w"], im["h"]):
                            im["label"] = f"{e[1]:08x}"
    return dict(images=imgs, entries=entries, sibling=sibling)


# ---- models ---------------------------------------------------------------------------------------------------------

def api_mesh(q):
    ark, i = q["ark"], int(q["i"])
    try:
        import numpy as np
        sys.path.insert(0, os.path.join(ai.ROOT, "tools", "formats"))
        import r0108
        from link_streams import stream_stem
    except ImportError as e:
        raise Err(501, f"model preview needs numpy and tools/formats ({e})")
    d = entry_bytes(ark, i)
    try:
        r = r0108.parse(d)
    except Exception as e:
        raise Err(422, "r0108 variant B (half-float vertices): the layout is documented but the reference parser used here only draws variant A" if "variante B" in str(e) else f"r0108 not parsed: {e}")
    s = r0108.stream_start(d, r)
    source = "internal stream"
    if s is not None:
        stream = d[s:]
    else:
        h = A.arks[ark]["table"][i][4]
        want = stream_stem(h)
        found = [(r2, j) for r2, j in A.by_hash.get(want, ()) if r2.endswith(".stream.ark") or r2 == ark]
        need(found, 404, "external stream not found in the archives")
        stream = entry_bytes(*found[0])[12:]
        source = f"stream entry {found[0][0]} #{found[0][1]}"
    ms = r0108.meshes(d, r, stream)
    need(ms, 422, "no mesh decoded")
    out, lo, hi = [], None, None
    for m in ms:
        used = m["used"]
        remap = np.full(len(m["pos"]), -1, dtype=np.int64)
        remap[used] = np.arange(len(used))
        p = np.ascontiguousarray(m["pos"][used], dtype="<f4")
        t = np.ascontiguousarray(remap[m["tris"]], dtype="<u4")
        lo = p.min(0) if lo is None else np.minimum(lo, p.min(0))
        hi = p.max(0) if hi is None else np.maximum(hi, p.max(0))
        out.append(dict(draw=int(m["draw"]), material=f"{m['material']:08x}", verts=len(p), tris=len(t),
                        pos=base64.b64encode(p.tobytes()).decode(), idx=base64.b64encode(t.tobytes()).decode()))
    return dict(meshes=out, min=[float(x) for x in lo], max=[float(x) for x in hi], source=source, draws=len(r["draws"]))


# ---- audio ----------------------------------------------------------------------------------------------------------

def api_audio(q):
    ark, i = q["ark"], int(q["i"])
    kind = entry_row(ark, i)["kind"]
    need(os.path.exists(AUDIO_WAV), 501, "audio_wav example not built (cargo build --release -p ss-audio-formats --example audio_wav in ss/)")
    if kind == "mp2":
        return dict(sounds=[dict(id="0", name="Layer II stream", rate=None, channels=None, length=None)])
    need(kind in ("fsb", "tonic"), 400, "not an audio bank")
    out = run([AUDIO_WAV, kind, entry_file(ark, i), "list"]).decode("utf-8", "replace")
    snd = []
    for l in out.splitlines():
        p = l.split("\t")
        snd.append(dict(id=p[0], name=p[1], rate=int(p[2]), channels=int(p[3]), length=int(p[4]), codec=p[6] if len(p) > 6 else None))
    return dict(sounds=snd)


def api_wav(q):
    ark, i, sid = q["ark"], int(q["i"]), q.get("id", "0")
    need(sid.isalnum(), 400, "bad id")
    kind = entry_row(ark, i)["kind"]
    cmd = [AUDIO_WAV, "mp2", entry_file(ark, i)] if kind == "mp2" else [AUDIO_WAV, kind, entry_file(ark, i), "wav", sid]
    return run(cmd)


# ---- video ----------------------------------------------------------------------------------------------------------

def bink_info(ark, i):
    h = entry_range(ark, i, 0, 44)
    need(h[:3] == b"BIK", 422, "not a Bink file")
    frames, _, _, w, hh, fn, fd, flags, n = struct.unpack_from("<9I", h, 8)
    need(n <= 32, 422, "implausible track count")
    t = entry_range(ark, i, 0x2c, 12 * n)
    tracks = [dict(rate=struct.unpack_from("<H", t, 4 * n + 4 * k)[0], stereo=bool(struct.unpack_from("<H", t, 4 * n + 4 * k + 2)[0] & 0x2000),
                   id=struct.unpack_from("<I", t, 8 * n + 4 * k)[0]) for k in range(n)]
    return dict(frames=frames, w=w, h=hh, fps=fn / fd if fd else 0, rev=chr(h[3]), tracks=tracks)


def api_video(q):
    ark, i = q["ark"], int(q["i"])
    info = bink_info(ark, i)
    info["decodable"] = min(info["frames"], int(q.get("max", 120)))
    return info


def yuv_path(ark, i, n):
    d = os.path.join(ai.CACHE, "yuv")
    os.makedirs(d, exist_ok=True)
    p = os.path.join(d, f"{ark.replace('/', '_')}-{i}-{n}.yuv")
    if not os.path.exists(p):
        need(os.path.exists(BINK_YUV), 501, "bink_yuv example not built")
        with _tool_lock:
            if not os.path.exists(p):
                run([BINK_YUV, entry_file(ark, i), p + ".tmp", str(n)], timeout=600)
                os.replace(p + ".tmp", p)
    return p


def api_frames(q):
    ark, i = q["ark"], int(q["i"])
    info = bink_info(ark, i)
    n = min(info["frames"], int(q.get("max", 120)))
    p = yuv_path(ark, i, n)
    fs = info["w"] * info["h"] + 2 * (info["w"] // 2) * (info["h"] // 2)
    a, c = int(q.get("start", 0)), int(q.get("count", 1))
    need(0 <= a < n, 400, "frame out of range")
    with open(p, "rb") as f:
        f.seek(a * fs)
        return f.read(fs * min(c, n - a))


# ---- lanes and saves ------------------------------------------------------------------------------------------------

def api_lip(q):
    ark, i = q["ark"], int(q["i"])
    b = entry_bytes(ark, i)
    need(len(b) >= 36, 422, "short file")
    ns, ls, cs, nes, les, ces, nn, nl, nc = struct.unpack_from("<9I", b)
    need(ns == 0x50 and ls == 0x100, 422, "unexpected record sizes")
    nodes = [struct.unpack_from("<3f", b, 0x24 + k * ns + 0x10) for k in range(nn)]
    wid = [struct.unpack_from("<f", b, 0x24 + k * ns + 0x40)[0] for k in range(nn)]
    lo = 0x24 + nn * ns
    links = [struct.unpack_from("<2I", b, lo + k * ls) for k in range(nl)]
    sec = [struct.unpack_from("<2I", b, lo + nl * ls + k * cs) for k in range(nc)]
    return dict(nodes=[[round(v, 2) for v in p] for p in nodes], width=[round(w, 2) for w in wid], links=links, sections=sec)


def api_sav(q):
    ark, i = q["ark"], int(q["i"])
    raw = entry_bytes(ark, i)
    sys.path.insert(0, os.path.join(ai.ROOT, "tools", "career"))
def api_binkwav(q):
    """WAV of one audio track of a Bink file, decoded whole by the Rust decoder (cached)."""
    ark, i, t = q["ark"], int(q["i"]), int(q.get("track", 0))
    info = bink_info(ark, i)
    need(0 <= t < len(info["tracks"]), 400, "no such track")
    d = os.path.join(ai.CACHE, "binkwav")
    os.makedirs(d, exist_ok=True)
    p = os.path.join(d, f"{ark.replace('/', '_')}-{i}-{t}.wav")
    if not os.path.exists(p):
        need(os.path.exists(BINK_WAV), 501, "movie_render example not built")
        with _tool_lock:
            if not os.path.exists(p):
                run([BINK_WAV, entry_file(ark, i), str(t), str(info["tracks"][t]["rate"]), p + ".tmp"], timeout=600)
                os.replace(p + ".tmp", p)
    with open(p, "rb") as f:
        return f.read()


    import save
    kind = entry_row(ark, i)["kind"]
    plain = save.scramble(raw) if kind == "sav" else raw
    try:
        names = save.dictionary()
    except OSError:
        names = {}
    ev = save.parse(plain)
    root = dict(name="(root)", fields=[], children=[], opaque=0)
    stack, unnamed = [root], 0
    for e in ev:
        if e[0] == "B":
            nm = names.get(e[1], f"?{e[1]:08x}")
            node = dict(name=nm, fields=[], children=[], opaque=0)
            stack[-1]["children"].append(node)
            stack.append(node)
        elif e[0] == "E":
            if len(stack) > 1:
                stack.pop()
        else:
            fl, rest = save.leaf(e[1], names, stack[-1]["name"])
            for n, v in fl:
                if "pass" in n.lower():
                    v = "(hidden)"
                stack[-1]["fields"].append([n, v])
            stack[-1]["opaque"] += len(rest)
    return dict(tree=root, size=len(raw), named=sum(1 for _ in names))


ROUTES = {"/api/archives": lambda q: api_archives(), "/api/ls": api_ls, "/api/search": api_search, "/api/types": api_types, "/api/typelist": api_typelist, "/api/map": api_map, "/api/kinds": lambda q: api_kinds(),
          "/api/entry": api_entry, "/api/text": api_text, "/api/tex": api_tex, "/api/mesh": api_mesh, "/api/audio": api_audio,
          "/api/video": api_video, "/api/refs": api_refs, "/api/refsum": api_refsum, "/api/kindarks": api_kindarks, "/api/hash": api_hash, "/api/lip": api_lip, "/api/sections": api_sections, "/api/sav": api_sav}
BINARY = {"/api/raw": (api_raw, "application/octet-stream"), "/api/wav": (api_wav, "audio/wav"), "/api/frames": (api_frames, "application/octet-stream"), "/api/binkwav": (api_binkwav, "audio/wav")}
CSP = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src blob:; connect-src 'self'"


class Handler(BaseHTTPRequestHandler):
    server_version = "ssviewer"

    def log_message(self, *a):
        pass

    def send(self, code, body, ctype, extra=None):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", CSP)
        self.send_header("X-Content-Type-Options", "nosniff")
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        host = self.headers.get("Host", "")
        if host.split(":")[0] not in ("127.0.0.1", "localhost"):
            return self.send(403, b"forbidden host", "text/plain")
        u = urllib.parse.urlparse(self.path)
        q = {k: v[0] for k, v in urllib.parse.parse_qs(u.query).items()}
        try:
            if u.path in ROUTES:
                return self.send(200, json.dumps(ROUTES[u.path](q)).encode(), "application/json")
            if u.path in BINARY:
                fn, ct = BINARY[u.path]
                body = fn(q) if fn is not api_raw else fn(q, self)
                return self.send(200, body, ct)
            name = "index.html" if u.path == "/" else u.path.lstrip("/")
            p = os.path.normpath(os.path.join(STATIC, name))
            if p.startswith(STATIC + os.sep) and os.path.isfile(p):
                with open(p, "rb") as f:
                    return self.send(200, f.read(), MIME.get(os.path.splitext(p)[1], "application/octet-stream"))
            self.send(404, b"not found", "text/plain")
        except Err as e:
            self.send(e.code, json.dumps(dict(error=e.msg)).encode(), "application/json")
        except subprocess.TimeoutExpired:
            self.send(504, json.dumps(dict(error="decoder timed out")).encode(), "application/json")
        except (KeyError, ValueError, IndexError, struct.error) as e:
            self.send(400, json.dumps(dict(error=f"bad request: {e!r}")).encode(), "application/json")
        except (BrokenPipeError, ConnectionResetError):
            pass


def main():
    global A, R
    port = int(sys.argv[sys.argv.index("--port") + 1]) if "--port" in sys.argv else PORT
    A = ai.Archives()
    R = refmod.Refs(A)
    srv = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    print(f"viewer on http://127.0.0.1:{srv.server_address[1]}/  ({len(A.arks)} archives)", flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
