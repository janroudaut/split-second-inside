#!/usr/bin/env python3
"""Static export of the data viewer (tier B) into out/preview/viewer/, served by any static server with Range support.

  python3 tools/preview/export_viewer.py --spike 40        # sample 40 entries per type, print the extrapolated size
  python3 tools/preview/export_viewer.py [--only ARK ...]  # full export (--workers N, default 4)

Layout (every URL relative, so the viewer can be mounted under any path):
  index.html, *.js, style.css, static-mode.js   the viewer itself, unchanged except for the adapter script
  d/index.json                                  sources, types, cross-reference summary
  d/rows/<ark>.json                             column arrays of one source: listings, type lists, search and size map are computed from it
  d/e/<ark>/<i>.json                            entry info, sections, refs and the small previews (text, texture list, lanes)
  d/m|a|v/<ark>/<i>.json, d/w/<ark>/<i>-<id>.wav, d/f/<ark>/<i>.yuv   model, sound list and excerpts, video info and frames
  r/<ark>/<i>.bin                               decoded bytes, whole for small types, first HEAD bytes otherwise
  t/<ark>/<i>.bin                               DDS images of a texture entry, mips above TEX_MAX dropped
"""
import argparse
import collections
import json
import multiprocessing
import os
import random
import shutil
import struct
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools", "viewer"))
import arkindex as ai  # noqa: E402
import refs as refmod  # noqa: E402
import serve as S  # noqa: E402

OUT = os.path.join(ROOT, "out", "preview", "viewer")
WORK = os.path.join(ROOT, "out", "preview", "_work")

FULL = {"txt", "xml", "irds", "rdhs", "cxf", "gfx", "lip", "fev", "bin", "w57", "empty", "cfg", "ini"}
FULL_MAX = {"cxf": 256 << 10, "w57": 512 << 10, "bin": 512 << 10}
FULL_MAX_DEFAULT = 8 << 20
HEAD = {"stream": 16 << 10, "r0108": 24 << 10, "sxet": 8 << 10, "streamtex": 4 << 10, "tonic": 8 << 10, "fsb": 8 << 10}
HEAD_DEFAULT = 64 << 10
TEX_MAX = 128
TEX_IMAGES = 6
AUDIO_SECS = 3
AUDIO_SOUNDS = 24
VIDEO_FRAMES = 12
VIDEO_WIDTH = 320
TRI_BUDGET = 3000
FULL_MODE = False
VIDEO_FRAMES_FULL = 240
PREVIEWS = ("text", "texture", "lip", "model", "audio", "video")


def jdump(o):
    return json.dumps(o, separators=(",", ":"), ensure_ascii=False).encode()


def put(out, cat, ark, name, data):
    p = os.path.join(out, *cat.split("/"), *ark.split("/"), name)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "wb") as f:
        f.write(data)
    return len(data)


def raw_limit(kind, size):
    if FULL_MODE:
        return size
    if kind in FULL and size <= FULL_MAX.get(kind, FULL_MAX_DEFAULT):
        return size
    return min(size, HEAD.get(kind, HEAD_DEFAULT))


# ---- textures: keep the DDS images, drop the mips above TEX_MAX -------------------------------------------------------

def level_sizes(w, h, mips, cc, bpp):
    blk = {b"DXT1": 8}.get(cc, 16 if cc in (b"DXT2", b"DXT3", b"DXT4", b"DXT5") else 0)
    s = []
    for _ in range(mips):
        s.append(max(1, (w + 3) // 4) * max(1, (h + 3) // 4) * blk if blk else w * h * max(bpp, 8) // 8)
        w, h = max(1, w // 2), max(1, h // 2)
    return s


def dds_shrink(d):
    """(bytes, w, h, mips) of a DDS image reduced to about TEX_MAX pixels, or None when it cannot be reduced and stays large.
    Drops the top mips; a large image without mips is box-filtered when uncompressed (8, 24 or 32 bpp)."""
    import numpy as np
    try:
        h, w = struct.unpack_from("<2I", d, 12)
        mips = max(struct.unpack_from("<I", d, 28)[0], 1)
        pf, cc, bpp, caps2 = struct.unpack_from("<I", d, 80)[0], d[84:88], struct.unpack_from("<I", d, 88)[0], struct.unpack_from("<I", d, 112)[0]
        dxt = bool(pf & 4)
        sz = level_sizes(w, h, mips, cc if dxt else b"", bpp)
        faces = 6 if caps2 & 0x200 else 1
        if 128 + sum(sz) * faces > len(d):
            return None
        k = 0
        while max(w >> k, h >> k) > TEX_MAX and k < mips - 1:
            k += 1
        nw, nh = max(1, w >> k), max(1, h >> k)
        out = bytearray(d[:128])
        if max(nw, nh) > TEX_MAX and not dxt and bpp in (8, 24, 32):
            f = 1
            while max(nw, nh) // f > TEX_MAX and f < min(nw, nh):
                f *= 2
            c = bpp // 8
            body = bytearray()
            for fc in range(faces):
                o = 128 + fc * sum(sz) + sum(sz[:k])
                a = np.frombuffer(d, np.uint8, nw * nh * c, o).reshape(nh, nw, c)[:nh // f * f, :nw // f * f]
                body += a.reshape(nh // f, f, nw // f, f, c).mean((1, 3)).astype(np.uint8).tobytes()
            struct.pack_into("<IIII", out, 12, nh // f, nw // f, nw // f * c, 0)
            struct.pack_into("<I", out, 28, 1)
            return bytes(out + body), nw // f, nh // f, 1
        if max(nw, nh) > TEX_MAX and sum(sz[k:]) * faces > 64 << 10:
            return None
        if k == 0:
            return d[:128 + sum(sz) * faces], w, h, mips
        struct.pack_into("<IIII", out, 12, nh, nw, sz[k], 0)
        struct.pack_into("<I", out, 28, mips - k)
        for f in range(faces):
            o = 128 + f * sum(sz) + sum(sz[:k])
            out += d[o:o + sum(sz[k:])]
        return bytes(out), nw, nh, mips - k
    except (struct.error, IndexError, ValueError):
        return None


def shrink_tex(data, tex):
    if FULL_MODE:
        return b"", dict(tex, omitted=0)
    blob, imgs = bytearray(), []
    for im in tex["images"]:
        if len(imgs) == TEX_IMAGES:
            break
        r = dds_shrink(data[im["off"]:im["off"] + im["len"]])
        if r:
            nd, w, h, mips = r
            imgs.append(dict(im, off=len(blob), len=len(nd), w=w, h=h, mips=mips))
            blob += nd
    return bytes(blob), dict(tex, images=imgs, omitted=len(tex["images"]) - len(imgs))


# ---- audio and video --------------------------------------------------------------------------------------------------

def wav_excerpt(b, secs):
    """(wav, changed): first `secs` seconds of a 16-bit PCM WAV, downmixed to mono."""
    import numpy as np
    ch, rate = struct.unpack_from("<H", b, 22)[0], struct.unpack_from("<I", b, 24)[0]
    pcm = np.frombuffer(b, "<i2", offset=44).reshape(-1, ch)
    cut = len(pcm) > int(secs * rate)
    pcm = pcm[:int(secs * rate)].astype(np.int32).mean(1).astype("<i2").tobytes()
    hdr = b"RIFF" + struct.pack("<I", 36 + len(pcm)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16) + b"data" + struct.pack("<I", len(pcm))
    return hdr + pcm, cut or ch > 1


def export_audio(out, ark, i, tally):
    a = S.api_audio(dict(ark=ark, i=i))
    sounds = a["sounds"] if FULL_MODE else a["sounds"][:AUDIO_SOUNDS]
    for k, s in enumerate(sounds):
        try:
            wav = S.api_wav(dict(ark=ark, i=i, id=s["id"]))
            changed = False
            if not FULL_MODE:
                wav, changed = wav_excerpt(wav, AUDIO_SECS)
        except S.Err as e:
            s["error"] = e.msg
            continue
        if changed:
            s["name"] += f" [excerpt: first {AUDIO_SECS} s, mono]"
        tally["w"] += put(out, "d/w", ark, f"{i}-{s['id']}.wav", wav)
    return dict(a, sounds=sounds, omitted=max(0, len(a["sounds"]) - len(sounds)))


def export_video(out, ark, i, tally):
    import numpy as np
    v = S.api_video(dict(ark=ark, i=i, max=VIDEO_FRAMES_FULL if FULL_MODE else VIDEO_FRAMES))
    n, W, H = v["decodable"], v["w"], v["h"]
    f = 1
    while W // f > VIDEO_WIDTH:
        f *= 2
    w4, h4 = W // (2 * f) * (2 * f), H // (2 * f) * (2 * f)
    p = S.yuv_path(ark, i, n)
    fs = W * H + 2 * (W // 2) * (H // 2)
    with open(p, "rb") as fh:
        raw = fh.read(fs * n)
    os.remove(p)
    n = len(raw) // fs
    frames = []
    for k in range(n):
        o = k * fs
        pl = lambda off, w, h: np.frombuffer(raw, np.uint8, w * h, off).reshape(h, w)
        y = pl(o, W, H)[:h4:f, :w4:f]
        u = pl(o + W * H, W // 2, H // 2)[:h4 // 2:f, :w4 // 2:f]
        vv = pl(o + W * H + (W // 2) * (H // 2), W // 2, H // 2)[:h4 // 2:f, :w4 // 2:f]
        frames.append(y.tobytes() + u.tobytes() + vv.tobytes())
    tally["f"] += put(out, "d/f", ark, f"{i}.yuv", b"".join(frames))
    return dict(v, w=w4 // f, h=h4 // f, decodable=n, scaled_from=[W, H], total_frames=v["frames"])


# ---- models: int16 positions, uint16 indices, vertex-clustered down to TRI_BUDGET triangles ---------------------------

def cluster(pos, idx, target):
    """Merge the vertices of a regular grid, the finest one that keeps at most `target` triangles."""
    import numpy as np
    lo, ext = pos.min(0), max(float((pos.max(0) - pos.min(0)).max()), 1e-9)
    best, a, b = None, 2, 2048
    while a <= b:
        g = (a + b) // 2
        c = np.minimum(((pos - lo) / ext * g).astype(np.int64), g - 1)
        _, inv = np.unique((c[:, 0] * g + c[:, 1]) * g + c[:, 2], return_inverse=True)
        t = inv[idx]
        keep = (t[:, 0] != t[:, 1]) & (t[:, 1] != t[:, 2]) & (t[:, 0] != t[:, 2])
        if keep.sum() <= target or best is None:
            best = (inv, t[keep])
        if keep.sum() <= target:
            a = g + 1
        else:
            b = g - 1
    inv, t = best
    n, cnt = inv.max() + 1, np.bincount(inv)
    p = np.stack([np.bincount(inv, weights=pos[:, k], minlength=n) / cnt for k in range(3)], 1).astype("<f4")
    used, t2 = np.unique(t, return_inverse=True)
    return p[used], t2.reshape(-1, 3)


def export_mesh(out, ark, i, tally):
    import base64
    import numpy as np
    m = S.api_mesh(dict(ark=ark, i=i))
    lo, hi = np.nan_to_num(np.array(m["min"]), nan=0, posinf=0, neginf=0), np.nan_to_num(np.array(m["max"]), nan=0, posinf=0, neginf=0)
    span = np.maximum(hi - lo, 1e-9)
    total = sum(x["tris"] for x in m["meshes"])
    blob, parts, kept = bytearray(), [], 0
    for x in m["meshes"]:
        pos = np.nan_to_num(np.frombuffer(base64.b64decode(x["pos"]), "<f4").reshape(-1, 3), nan=0, posinf=0, neginf=0)
        idx = np.frombuffer(base64.b64decode(x["idx"]), "<u4").reshape(-1, 3)
        budget = max(100, TRI_BUDGET * x["tris"] // max(total, 1))
        if FULL_MODE:
            pq, iq = np.ascontiguousarray(pos, "<f4").tobytes(), np.ascontiguousarray(idx, "<u4").tobytes()
        else:
            if len(idx) > budget:
                pos, idx = cluster(pos, idx, budget)
            pq = np.round((pos - lo) / span * 65535).astype("<u2").tobytes()
            iq = idx.astype("<u2").tobytes()
        parts.append(dict(draw=x["draw"], material=x["material"], verts=len(pos), tris=len(idx), pq=[len(blob), len(pq)], iq=[len(blob) + len(pq), len(iq)]))
        blob += pq + iq
        kept += len(idx)
    tally["m"] += put(out, "d/m", ark, f"{i}.bin", bytes(blob))
    note = f" · simplified for this preview: {kept:,} of {total:,} triangles" if kept < total else ""
    return dict(m, fmt="f32" if FULL_MODE else "q16", meshes=parts, min=lo.tolist(), max=hi.tolist(), source=m["source"] + note)


# ---- one entry --------------------------------------------------------------------------------------------------------

def guard(e, key, fn):
    try:
        e[key] = fn()
    except S.Err as x:
        e[key] = dict(error=x.msg)
    except Exception as x:  # one broken entry must not stop the export; the viewer shows the message
        e[key] = dict(error=f"export failed: {x!r}"[:300])


def export_entry(out, ark, i):
    tally = collections.Counter()
    row = S.entry_row(ark, i)
    kind, size = row["kind"], row["size"]
    q = dict(ark=ark, i=i)
    e = {}
    guard(e, "entry", lambda: S.api_entry(q))
    ent = e["entry"] if "error" not in e["entry"] else row
    prev = ent.get("preview") or ai.kind_preview(kind)
    guard(e, "sections", lambda: S.api_sections(q))
    if ark in S.A.arks:
        guard(e, "refs", lambda: S.api_refs(q))
    lim = raw_limit(kind, size)
    ent["static"] = dict(rawlen=lim, notes=[])
    try:
        data = S.entry_bytes(ark, i)
    except S.Err:
        data = None
    tally["r"] += put(out, "r", ark, f"{i}.bin", data[:lim] if data is not None else S.entry_range(ark, i, 0, lim))
    if prev == "lip":
        guard(e, "lip", lambda: S.api_lip(q))
    elif prev == "texture" and data is not None:
        def tex():
            t = S.api_tex(q)
            blob, t2 = shrink_tex(data, t)
            if not FULL_MODE:
                tally["t"] += put(out, "t", ark, f"{i}.bin", blob)
            if not FULL_MODE:
                ent["static"].update(tex_max=TEX_MAX, tex_omitted=t2["omitted"])
            return t2
        guard(e, "tex", tex)
    elif prev == "model":
        m = {}
        guard(m, "m", lambda: export_mesh(out, ark, i, tally))
        tally["m"] += put(out, "d/m", ark, f"{i}.json", jdump(m["m"]))
    elif prev == "audio":
        m = {}
        guard(m, "a", lambda: export_audio(out, ark, i, tally))
        tally["a"] += put(out, "d/a", ark, f"{i}.json", jdump(m["a"]))
    elif prev == "video":
        m = {}
        guard(m, "v", lambda: export_video(out, ark, i, tally))
        v = m.get("v") or {}
        if FULL_MODE and "scaled_from" in v:
            W, H = v["scaled_from"]
            ent["static"]["notes"].append(f"Video frames below are re-sampled for the browser: {v['w']}x{v['h']} (original {W}x{H}), "
                                          f"first {v['decodable']} of {v['total_frames']} frames. The original Bink file is complete in the raw view / download.")
        tally["v"] += put(out, "d/v", ark, f"{i}.json", jdump(m["v"]))
    tally["e"] += put(out, "d/e", ark, f"{i}.json", jdump(e))
    return kind, tally


# ---- per-source columns and the global index --------------------------------------------------------------------------

def rows_of(ark):
    if ark == ai.INSTALL:
        rs = [S.entry_row(ark, i) for i in range(len(S.A.install))]
        kinds = sorted({r["kind"] for r in rs})
        return dict(ark=ark, n=len(rs), kinds=kinds, kind=[kinds.index(r["kind"]) for r in rs], off=[0] * len(rs), stored=[r["stored"] for r in rs],
                    real=[r["size"] for r in rs], name=[r["name"] for r in rs], hash=[""] * len(rs), grade=[""] * len(rs), flag=[2] * len(rs))
    a = S.A.arks[ark]
    m = S.api_map(dict(ark=ark))
    nm = a["name"]
    return dict(m, grade=[(nm.get(i) or ("", ""))[1] for i in range(m["n"])], flag=[r[0] for r in a["table"]])


def write_index(out):
    arks = [a for a in S.api_archives() if a["id"] != ai.SAVES]
    for a in arks:
        p = os.path.join(out, "d", "rows", *a["id"].split("/"))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p + ".json", "wb") as f:
            f.write(jdump(rows_of(a["id"])))
    ka = {k["kind"]: S.api_kindarks(dict(kind=k["kind"])) for k in S.api_kinds()}
    with open(os.path.join(out, "d", "index.json"), "wb") as f:
        f.write(jdump(dict(archives=arks, kinds=S.api_kinds(), kindarks=ka, refsum=S.R.summary(), kinddesc=S.KIND_DESC, full=FULL_MODE)))


def copy_viewer(out):
    for f in os.listdir(S.STATIC):
        shutil.copy2(os.path.join(S.STATIC, f), os.path.join(out, f))
    shutil.copy2(os.path.join(HERE, "static-mode.js"), os.path.join(out, "static-mode.js"))
    p = os.path.join(out, "index.html")
    html = open(p, encoding="utf-8").read()
    html = html.replace('<script src="boot.js">', '<script src="static-mode.js"></script>\n<script src="boot.js">')
    open(p, "w", encoding="utf-8").write(html)


# ---- driver -----------------------------------------------------------------------------------------------------------

def init():
    os.nice(19)
    if S.A is None:
        S.A = ai.Archives()
        S.R = refmod.Refs(S.A)
        while not S.R.ready:
            if S.R.error:
                sys.exit("refs: " + S.R.error)
            time.sleep(0.5)
        os.makedirs(WORK, exist_ok=True)
        ai.CACHE = WORK


def work(task):
    out, ark, lo, hi = task
    t, errs = collections.defaultdict(collections.Counter), 0
    for i in range(lo, hi):
        kind, tally = export_entry(out, ark, i)
        t[kind].update(tally)
        t[kind]["n"] += 1
    return {k: dict(v) for k, v in t.items()}


def n_entries(ark):
    return len(S.A.install) if ark == ai.INSTALL else len(S.A.arks[ark]["table"])


def merge(into, part):
    for k, v in part.items():
        into.setdefault(k, collections.Counter()).update(v)


def spike(n, seed=1):
    """Export a random sample of each type into a scratch folder and extrapolate the byte counts to the whole population.
    The raw bytes (r) are computed exactly from the sizes, everything else is the sample mean times the population."""
    out = os.path.join(ROOT, "out", "preview", "_spike")
    shutil.rmtree(out, ignore_errors=True)
    pop = collections.defaultdict(list)
    for ark in sorted(S.A.arks) + [ai.INSTALL]:
        for i in range(n_entries(ark)):
            r = S.entry_row(ark, i)
            pop[r["kind"]].append((ark, i, r["size"]))
    rnd, res, cats, t0 = random.Random(seed), {}, "r e t m a w v f".split(), time.time()
    for kind, lst in sorted(pop.items()):
        sample = rnd.sample(lst, min(n, len(lst)))
        t = collections.Counter()
        for ark, i, _ in sample:
            t.update(export_entry(out, ark, i)[1])
        t["r"] = sum(raw_limit(kind, sz) for _, _, sz in lst) * len(sample) / len(lst)
        res[kind] = (len(lst), len(sample), t)
    tot = collections.Counter()
    print(f"{'type':10}{'pop':>6}{'smp':>5}" + "".join(f"{c:>9}" for c in cats) + f"{'total MB':>10}")
    for kind, (npop, ns, t) in sorted(res.items(), key=lambda kv: -kv[1][0]):
        ext = {c: t[c] * npop / ns for c in cats}
        tot.update(ext)
        print(f"{kind:10}{npop:6}{ns:5}" + "".join(f"{ext[c] / 1e6:9.1f}" for c in cats) + f"{sum(ext.values()) / 1e6:10.1f}")
    print(f"{'ALL (MB)':21}" + "".join(f"{tot[c] / 1e6:9.1f}" for c in cats) + f"{sum(tot.values()) / 1e6:10.1f}")
    files = sum(len(fs) for _, _, fs in os.walk(out))
    print(f"{files} files in the sample ({time.time() - t0:.0f} s); columns: r raw, e entry json, t textures, m models, a sound lists, w wav, v video info, f frames")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=OUT)
    ap.add_argument("--only", nargs="*")
    ap.add_argument("--spike", type=int)
    ap.add_argument("--full", action="store_true", help="originals wherever feasible (see FULL_MODE), default out/preview-full/viewer")
    ap.add_argument("--workers", type=int, default=4)
    a = ap.parse_args()
    global FULL_MODE
    FULL_MODE = a.full
    if a.full and a.out == OUT:
        a.out = os.path.join(ROOT, "out", "preview-full", "viewer")
    init()
    if a.spike:
        return spike(a.spike)
    out = a.out
    os.makedirs(out, exist_ok=True)
    copy_viewer(out)
    arks = a.only or (sorted(S.A.arks) + [ai.INSTALL])
    tasks = [(out, ark, lo, min(lo + 400, n_entries(ark))) for ark in arks for lo in range(0, n_entries(ark), 400)]
    tot, done = {}, 0
    with multiprocessing.get_context("fork").Pool(a.workers) as pool:
        for part in pool.imap_unordered(work, tasks):
            merge(tot, part)
            done += 1
            if done % 20 == 0:
                print(f"{done}/{len(tasks)} chunks", flush=True)
    write_index(out)
    shutil.rmtree(WORK, ignore_errors=True)
    json.dump({k: dict(v) for k, v in tot.items()}, open(os.path.join(out, "d", "tally.json"), "w"), indent=1)
    print("done", out)


if __name__ == "__main__":
    main()
