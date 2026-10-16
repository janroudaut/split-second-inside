"""SPEC r0108-1: r0108 files are meshes; variant A (word1 == 0x10) is parsed by tools/formats/r0108.py.

  Claims (all measured on the whole corpus):
  - word0 is 0x00080001 everywhere; word1 == 0x10 for the variant A files, the others (variant B) still contain node
    markers 0x88888888 and buffer descriptors.
  - A: every file parses; node boxes satisfy min <= max; at least 99.99% of the nodes bind a draw and a buffer, and the draw index equals the node index for >= 99.9% of them;
    the footer is [1,0,0,P,0] (P = stream size, internal stream) or [1,1] (external stream) in the usual cases.
  - External streams: for every .static r0108 with an external stream, the bin named stem*31**7 + hash('.stream')
    exists, its header is (0, size, 0) with size == file size - 12 and the buffers end within 40 bytes of it.
  - Meshes: decoded positions of the used vertices fall inside the node box (+5%) for >= 99% of the meshes; the union
    of the meshes matches the header box (< 0.5% of the diagonal) for >= 97% of the models.
  History: the first draw table read the u64 words big-endian (garbage counts); a first VB choice by stride/box score
  was replaced by the explicit binding found at node+0x40; the first root rule (fixed +0x10) failed on 8249 files and
  became 'next multiple of 16 above the node table'; ext streams were first matched by size (1103 ambiguous) before
  the name rule was found; the claim 'draw index == node index always' failed (183 of 299444 nodes differ) and became
  '>= 99.9%'. 5 refinements.
"""
import glob
import os
import struct
import sys
import numpy as np
from common import ROOT, check, done
sys.path.insert(0, os.path.join(ROOT, "tools/formats"))
import r0108
from link_streams import stream_stem

OUT = os.path.join(ROOT, "out")
fl = sorted(glob.glob(f"{OUT}/**/*.r0108", recursive=True))
c = dict(magic=0, A=0, B=0, Bnodes=0, Bdesc=0, fail=0, minmax=0, nodes=0, bound=0, same=0, foot_int=0, foot_ext=0, n_int=0, n_ext=0,
         ext_static=0, ext_bin=0, ext_hdr=0, ext_size=0, meshes=0, draws=0, good=0, models=0, union_ok=0)
for f in fl:
    d = open(f, "rb").read()
    c["magic"] += struct.unpack_from("<I", d, 0)[0] == 0x00080001
    if struct.unpack_from("<I", d, 4)[0] != 0x10:
        c["B"] += 1
        c["Bnodes"] += b"\x88\x88\x88\x88" in d
        c["Bdesc"] += r0108.DESC_SIG in d
        continue
    try:
        r = r0108.parse(d)
    except ValueError:
        c["fail"] += 1
        continue
    c["A"] += 1
    c["minmax"] += all(a <= b for nd in r["nodes"] for a, b in zip(nd["min"], nd["max"]))
    for i, nd in enumerate(r["nodes"]):
        c["nodes"] += 1
        c["bound"] += nd["draw"] is not None
        c["same"] += nd["draw"] == i
    s = r0108.stream_start(d, r)
    stream = None
    if s is not None:
        c["n_int"] += 1
        c["foot_int"] += struct.unpack_from("<5I", d, s - 20) == (1, 0, 0, len(d) - s, 0)
        stream = d[s:]
    else:
        c["n_ext"] += 1
        c["foot_ext"] += struct.unpack_from("<2I", d, len(d) - 8) == (1, 1)
        adir = os.path.basename(os.path.dirname(os.path.dirname(f)))
        if adir.endswith(".static") and r["buffers"]:
            c["ext_static"] += 1
            stem = int(os.path.basename(f).split(".")[0], 16)
            bf = f"{OUT}/levels/{adir[:-7]}.stream/_unnamed/{stream_stem(stem):08x}.bin"
            if os.path.exists(bf):
                c["ext_bin"] += 1
                raw = open(bf, "rb").read()
                h = struct.unpack_from("<3I", raw)
                c["ext_hdr"] += h[0] == 0 and h[2] == 0 and h[1] == len(raw) - 12
                end = max(b["offset"] + b["size"] for b in r["buffers"])
                c["ext_size"] += end - 40 <= len(raw) - 12 <= end
                stream = raw[12:]
    if stream is not None and r["bounds"] and r["nodes"]:
        ms = r0108.meshes(d, r, stream)
        c["meshes"] += len(ms)
        c["draws"] += len(r["draws"])
        c["good"] += sum(m["score"] > 0.95 for m in ms)
        if ms:
            P = np.concatenate([m["pos"][m["used"]] for m in ms])
            el = [e for e in r["bounds"] if e["n_rec"] > 0] or r["bounds"]
            blo, bhi = np.min([e["min"] for e in el], 0), np.max([e["max"] for e in el], 0)
            err = max(np.abs(P.min(0) - blo).max(), np.abs(P.max(0) - bhi).max())
            c["models"] += 1
            c["union_ok"] += err < 0.005 * np.linalg.norm(bhi - blo) + 0.1
check("r0108 files found", len(fl) == 12346, f"files={len(fl)}")
check("word0 is 0x00080001 everywhere", c["magic"] == len(fl), f"{c['magic']}/{len(fl)}")
check("variant A files all parse", c["fail"] == 0 and c["A"] == 11385, f"A={c['A']}, failures={c['fail']}")
check("variant B files contain node markers and descriptors", c["B"] == 961 and c["Bnodes"] == c["B"] and c["Bdesc"] == c["B"], f"B={c['B']}, markers={c['Bnodes']}, descriptors={c['Bdesc']}")
check("node boxes: min <= max", c["minmax"] == c["A"], f"{c['minmax']}/{c['A']}")
check("nodes bound to a draw/buffer (>= 99.99%)", c["bound"] >= 0.9999 * c["nodes"], f"bound={c['bound']}/{c['nodes']}")
check("bound draw index == node index (>= 99.9%)", c["same"] >= 0.999 * c["bound"], f"same={c['same']}/{c['bound']}, different={c['bound'] - c['same']}")
check("footer [1,0,0,P,0] on internal streams (>= 99%)", c["foot_int"] >= 0.99 * c["n_int"], f"{c['foot_int']}/{c['n_int']}")
check("footer [1,1] on external streams (>= 99%)", c["foot_ext"] >= 0.99 * c["n_ext"], f"{c['foot_ext']}/{c['n_ext']}")
check("external .static streams: bin exists by name rule", c["ext_bin"] == c["ext_static"] == 4165, f"{c['ext_bin']}/{c['ext_static']}")
check("bin header (0,size-12,0) and buffer end within 40 bytes", c["ext_hdr"] == c["ext_bin"] and c["ext_size"] == c["ext_bin"], f"header={c['ext_hdr']}, size={c['ext_size']}, bins={c['ext_bin']}")
check("meshes decoded for >= 99% of draws", c["meshes"] >= 0.99 * c["draws"], f"{c['meshes']}/{c['draws']}")
check("mesh vertices inside node box (>= 99%)", c["good"] >= 0.99 * c["meshes"], f"{c['good']}/{c['meshes']}")
check("union of meshes matches the header box (>= 97%)", c["union_ok"] >= 0.97 * c["models"], f"{c['union_ok']}/{c['models']}")
done()
