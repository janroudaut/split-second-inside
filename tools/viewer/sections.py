"""Logical sections of a decoded entry, for the hex view. Built only from structures the format decoders of tools/formats read;
an entry without decoder (or one the decoder rejects) gets no section at all.

A section is {id, title, kind, off, len, n?, stride?, rtitle?, recs?, labels?, rfields?, children?}.
  - top-level sections never overlap and stay inside the entry; children stay inside their parent and never overlap;
  - n records of `stride` bytes start at off (uniform), or `recs` lists [off, len] (variable size, optional `labels`);
  - rfields describe the layout of one record: [rel offset, length, label, type] with type in u32 i32 f32 f32x3 f32x4 u32x4 u8.
Bytes in no section are not explained by any decoder (reported as uncovered)."""
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "formats"))
import cxf, irds, r0108, rdhs, sxet  # noqa: E402
from fcommon import Reader  # noqa: E402

U32 = lambda b, o: struct.unpack_from("<I", b, o)[0]

LIP_NODE = [(0, 16, "orientation quaternion", "f32x4"), (0x10, 12, "position", "f32x3"), (0x20, 16, "in-links", "u32x4"), (0x30, 16, "out-links", "u32x4"),
            (0x40, 4, "width", "f32"), (0x44, 2, "in / out link counts", "u8"), (0x48, 4, "own index", "u32")]
LIP_LINK = [(0, 4, "start node", "u32"), (4, 4, "end node", "u32"), (8, 16, "box min", "f32x4"), (0x18, 16, "box max", "f32x4"), (0x30, 16, "orientation", "f32x4"),
            (0x40, 16, "start plane", "f32x4"), (0x50, 16, "end plane", "f32x4"), (0x60, 16, "left plane", "f32x4"), (0x70, 16, "right plane", "f32x4"),
            (0xC0, 12, "left, right, centre length", "f32x3"), (0xCC, 4, "section", "u32"), (0xD0, 16, "previous links", "u32x4"), (0xE0, 16, "next links", "u32x4"),
            (0xF4, 4, "distance", "f32"), (0xF8, 4, "own index", "u32")]
LIP_SEC = [(0, 4, "first link", "u32"), (4, 4, "last link", "u32"), (8, 4, "length", "f32"), (0x10, 16, "previous sections", "u32x4"), (0x20, 16, "next sections", "u32x4"), (0x30, 4, "own index", "u32")]
SXET_REC = [(4, 4, "hash", "u32"), (0xC, 4, "format", "u32"), (0x10, 4, "faces", "u32"), (0x14, 4, "mips", "u32"), (0x18, 4, "width", "u32"), (0x1C, 4, "height", "u32")]
R_NODE = [(0x10, 12, "min", "f32x3"), (0x20, 12, "max", "f32x3"), (0x30, 12, "center", "f32x3"), (0x3C, 4, "radius", "f32"), (0x40, 4, "binding ptr", "u32")]


class Builder:
    def __init__(self, size):
        self.size, self.out = size, []

    def add(self, title, kind, off, ln, **kw):
        if ln > 0 and 0 <= off and off + ln <= self.size:
            self.out.append(dict(id=len(self.out), title=title, kind=kind, off=off, len=ln, **kw))

    def result(self):
        s = sorted(self.out, key=lambda x: x["off"])
        ok, end = [], 0
        for x in s:
            if x["off"] >= end:
                ok.append(x)
                end = x["off"] + x["len"]
        for k, x in enumerate(ok):
            x["id"] = k
        return ok


def lip(b):
    if len(b) < 0x24:
        return []
    ns, ls, cs, nes, les, ces, nn, nl, nc = struct.unpack_from("<9I", b)
    if (ns, ls, cs, nes, les, ces) != (0x50, 0x100, 0x34, 0x30, 8, 0x10) or 0x24 + nn * ns + nl * ls + nc * cs + nn * nes + nl * les + nc * ces != len(b):
        return []
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, 0x24)
    o = 0x24
    for title, rt, n, st, rf, kind in (("nodes", "node", nn, ns, LIP_NODE, "table"), ("links", "link", nl, ls, LIP_LINK, "table"), ("sections", "section", nc, cs, LIP_SEC, "table"),
                                       ("node extras", "node extra", nn, nes, None, "extra"), ("link extras", "link extra", nl, les, None, "extra"), ("section extras", "section extra", nc, ces, None, "extra")):
        bd.add(title, kind, o, n * st, n=n, stride=st, rtitle=rt, **({"rfields": rf} if rf else {}))
        o += n * st
    return bd.result()


def sxet_sections(b):
    p = sxet.parse(b)
    n = len(p["entries"])
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, 0x28)
    bd.add("texture table", "table", 0x28, 0x40 * n, n=n, stride=0x40, rtitle="texture", rfields=SXET_REC)
    for k, i in enumerate(p["images"]):
        lv = sxet.dds_levels(b, i)
        if lv:
            cc, levels, end, faces = lv
            w, h = levels[0][0], levels[0][1]
            bd.add(f"image {k}: {w}x{h} {cc.decode('latin1') or 'raw'}, {len(levels)} mips", "data", i, min(end, len(b)) - i)
    return bd.result()


def fsb(b):
    if b[:4] != b"FSB4" or len(b) < 0x30:
        return []
    n, hs, ds = struct.unpack_from("<3I", b, 4)
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, 0x30)
    bd.add(f"sample headers ({n} samples)", "table", 0x30, hs, n=n)
    bd.add("sample data", "data", 0x30 + hs, ds)
    return bd.result()


def r0108_sections(b):
    r = r0108.parse(b)
    root, d = r["root"], b
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, r["decls_at"])
    p = r["decls_at"]
    dl = []
    for dec in r["decls"]:
        ln = 12 + 20 * len(dec["elements"])
        dl.append([p, ln])
        p += ln
    bd.add("vertex declarations", "table", r["decls_at"], p - r["decls_at"], n=len(dl), rtitle="declaration", recs=dl)
    bd.add("node offset table", "table", p, root - p)
    bd.add("root pairs", "hdr", root, 32)
    offs = r["node_offs"]
    if offs and offs == sorted(offs) and all(offs[k + 1] - offs[k] == 0x50 for k in range(len(offs) - 1)):
        bd.add("nodes", "table", root + offs[0], 0x50 * len(offs), n=len(offs), stride=0x50, rtitle="node", rfields=R_NODE)
    else:
        for k, o in enumerate(offs):
            bd.add(f"node {k}", "table", root + o, 0x50)
    bs = sorted(root + nd["bind"] for nd in r["nodes"])
    if bs and all(bs[k + 1] - bs[k] == 16 for k in range(len(bs) - 1)):
        bd.add("node bindings", "table", bs[0], 16 * len(bs), n=len(bs), stride=16, rtitle="binding")
    if r["draws"]:
        ptr = r["draws_pair"][1]
        bd.add("draws", "table", root + ptr, 16 * len(r["draws"]), n=len(r["draws"]), stride=16, rtitle="draw")
    if r["buffers"]:
        ptr = r["sets_pair"][1]
        bd.add("buffer descriptors", "table", root + ptr, 28 * len(r["buffers"]), n=len(r["buffers"]), stride=28, rtitle="buffer")
    for n_el, ptr in [pr for pr in r["pairs"] if pr[1] == 0x30 and pr[0] > 0][:1]:
        bd.add("bounds", "table", root + ptr, 0x40 * n_el, n=n_el, stride=0x40, rtitle="bound")
        for k in range(n_el):
            n_rec, rec_ptr = struct.unpack_from("<2I", d, root + ptr + 0x40 * k)
            bd.add(f"material records {k}", "table", root + rec_ptr, 36 * n_rec, n=n_rec, stride=36, rtitle="record")
            for i in range(n_rec):
                eptr, _, _, cnt = struct.unpack_from("<4I", d, root + rec_ptr + 36 * i)
                bd.add(f"record {i} entries", "table", root + eptr, 32 * cnt, n=cnt, stride=32, rtitle="entry")
    s = r0108.stream_start(b, r)
    if s is not None and s < len(b):
        kids = []
        for k, bf in enumerate(r["buffers"]):
            if s + bf["offset"] + bf["size"] <= len(b):
                kids.append(dict(id=k, title=f"buffer {k}: {bf['count']} x {bf['stride']} B", kind="data", off=s + bf["offset"], len=bf["size"]))
        kids.sort(key=lambda x: x["off"])
        okk, e = [], s
        for x in kids:
            if x["off"] >= e:
                okk.append(x)
                e = x["off"] + x["len"]
        bd.add("internal stream", "data", s, len(b) - s, **({"children": okk} if okk else {}))
    return bd.result()


def records(b, rd, n, one):
    out, lab = [], []
    for _ in range(n):
        p = rd.p
        lab.append(one(rd))
        out.append([p, rd.p - p])
    return out, lab


def irds_sections(b):
    rd = Reader(b)
    rd.tag(b"IRDS")
    rd.u32()
    rd.tag(b"SSNI")
    n = rd.u32()
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, 0x10)
    first = rd.p
    recs, lab = records(b, rd, n, lambda r: irds.read_record(r)["name"])
    bd.add("material records", "table", first, rd.p - first, n=n, rtitle="material", recs=recs, labels=lab)
    rd.tag(b"ESNI")
    if not rd.eof():
        bd.add("sampler map (ESNI, PAMS)", "table", rd.p - 4, len(b) - rd.p + 4)
    else:
        bd.add("end tag", "hdr", rd.p - 4, 4)
    return bd.result()


def rdhs_sections(b):
    rd = Reader(b)
    rd.tag(b"RDHS")
    rd.u32()
    n = rd.u32()
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, 12)
    first = rd.p
    recs, lab = records(b, rd, n, lambda r: rdhs.read_block(r)["name"])
    bd.add("shader blocks", "table", first, rd.p - first, n=n, rtitle="block", recs=recs, labels=lab)
    rd.tag(b"DNE\0")
    bd.add("terminator", "hdr", rd.p - 4, 4)
    return bd.result()


def cxf_sections(b):
    rd = Reader(b)
    rd.tag(b"CXF\0")
    rd.u32(), rd.u32()
    n = rd.u32()
    bd = Builder(len(b))
    bd.add("header", "hdr", 0, 16)
    first = rd.p

    def blk(r):
        name = irds.read_str(r)
        cxf.read_stage(r)
        cxf.read_stage(r)
        return name

    recs, lab = records(b, rd, n, blk)
    bd.add("shader blocks (vertex + pixel stage)", "table", first, rd.p - first, n=n, rtitle="block", recs=recs, labels=lab)
    rd.tag(b"DNE\0")
    bd.add("terminator", "hdr", rd.p - 4, 4)
    return bd.result()


BUILDERS = {"lip": lip, "sxet": sxet_sections, "fsb": fsb, "r0108": r0108_sections, "irds": irds_sections, "rdhs": rdhs_sections, "cxf": cxf_sections}


def sections(kind, b):
    fn = BUILDERS.get(kind)
    if not fn:
        return []
    try:
        s = fn(b)
    except (ValueError, struct.error, IndexError, KeyError):
        return []
    for x in s:
        if "recs" in x and len(x["recs"]) > 20000:
            x["recs"], x["labels"] = x["recs"][:20000], x.get("labels", [])[:20000]
    return s
