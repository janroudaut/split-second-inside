"""Archive index of the viewer: tables of the .ark files, name resolution, signature sniffing, field maps.

Read-only on the install. The sniffed index is cached in out/viewer/ (gitignored)."""
import json
import os
import struct
import subprocess
import threading
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GAME = os.environ.get("SS_GAME", "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second")
DATA = os.path.join(GAME, "data")
CACHE = os.path.join(ROOT, "out", "viewer")
SSARK_CAT = os.path.join(ROOT, "ssark", "target", "release", "ssark-cat")
NAMES_TSV = os.path.join(ROOT, "analysis", "ark-names.tsv")
INSTALL, SAVES = "@install", "@saves"
INDEX_VERSION = 3
GRADES = {"A": "exe string or rule", "B": "derived path", "C": "template", "L": "legacy table", "T": "archive name table"}


def hash_path(p):
    h = 0
    for c in p.encode("latin1", "replace"):
        h = (h * 31 + c) & 0xFFFFFFFF
    return h


def lzss_head(src, want):
    """First `want` bytes of an LZSS stream (4096 ring, write position 4078)."""
    ring = bytearray(4096)
    r, out, i = 4078, bytearray(), 0
    while i < len(src) and len(out) < want:
        f = src[i]
        i += 1
        for b in range(8):
            if len(out) >= want or i >= len(src):
                break
            if f >> b & 1:
                c = src[i]
                i += 1
                out.append(c)
                ring[r] = c
                r = (r + 1) & 4095
            else:
                if i + 1 >= len(src):
                    break
                p = src[i] | (src[i + 1] & 0xF0) << 4
                n = (src[i + 1] & 15) + 3
                i += 2
                for k in range(n):
                    c = ring[(p + k) & 4095]
                    out.append(c)
                    ring[r] = c
                    r = (r + 1) & 4095
    return bytes(out[:want])


def sniff(b, ext=""):
    """Kind of a payload from its first bytes; `ext` (name extension) disambiguates formats without a magic."""
    h4 = b[:4]
    if h4 == b"IRDS": return "irds"
    if h4 == b"RDHS": return "rdhs"
    if h4 == b"CXF\0": return "cxf"
    if h4 == b"SXET": return "sxet"
    if h4 == b"DDS ": return "dds"
    if h4[:3] == b"GFX" or h4[:3] == b"CFX": return "gfx"
    if h4 == b"\x57\xe0\xe0\x57": return "w57"
    if h4 == b"\x01\x00\x08\x00": return "r0108"
    if h4 == b"FSB4": return "fsb"
    if h4 == b"FEV1": return "fev"
    if h4[:3] == b"BIK": return "bik"
    if h4 == b"RIFF": return "riff"
    if h4 == b"OggS": return "ogg"
    if h4 == b"\x89PNG": return "png"
    if h4[:2] == b"MZ": return "exe"
    if len(b) >= 8 and b[4:8] == b"DDS ": return "streamtex"
    if len(b) >= 24 and struct.unpack_from("<6I", b) == (0x50, 0x100, 0x34, 0x30, 8, 0x10): return "lip"
    if len(b) >= 8 and b[:8] == b"\x08\0\0\0\0\0\0\0" and ext.startswith("tonic"): return "tonic"
    if len(b) >= 2 and b[0] == 0xFF and b[1] & 0xE0 == 0xE0 and ext in ("mp2", "mp3"): return "mp2"
    if b[:5] == b"<?xml" or (b[:1] == b"<" and ext in ("xml", "")): return "xml"
    if b and all(c in (9, 10, 13) or 32 <= c < 127 for c in b[:64]) and len(b) > 3: return "txt"
    return ext if ext in ("stream", "bin") else "bin"


def kind_preview(kind):
    return {"sxet": "texture", "dds": "texture", "streamtex": "texture", "r0108": "model", "fsb": "audio", "tonic": "audio",
            "mp2": "audio", "bik": "video", "lip": "lip", "xml": "text", "txt": "text", "sav": "sav"}.get(kind, "hex")


class Archives:
    def __init__(self):
        self.lock = threading.Lock()
        self.arks = {}       # id -> dict(path,size,entries[(flag,off,stored,size,hash,kind)],names{hash:(name,grade,group,method)})
        self.by_hash = {}    # hash -> [(ark id, index)]
        self.names = {}
        self.install, self.saves = [], []
        self._load()

    def _load_names(self):
        rows = {}
        with open(NAMES_TSV, encoding="utf-8") as f:
            next(f)
            for l in f:
                p = l.rstrip("\n").split("\t")
                if len(p) >= 7:
                    rows.setdefault(int(p[0], 16), []).append(dict(path=p[1], group=p[2], type=p[3], method=p[4], grade=p[5], archives=p[6].split(",")))
        return rows

    def _scan_files(self):
        self.install = []
        for dp, _, fs in os.walk(GAME):
            for fn in sorted(fs):
                if not fn.lower().endswith(".ark"):
                    p = os.path.join(dp, fn)
                    self.install.append((os.path.relpath(p, GAME).replace(os.sep, "/"), os.path.getsize(p)))
        self.install.sort()
        self.saves = []
        docs = os.environ.get("SS_SAVES") or self._saves_dir()
        if docs and os.path.isdir(docs):
            for fn in sorted(os.listdir(docs)):
                if fn.lower().endswith((".sav", ".cfg")):
                    self.saves.append((os.path.join(docs, fn), os.path.getsize(os.path.join(docs, fn))))

    @staticmethod
    def _saves_dir():
        base = "/mnt/c/Users"
        if os.path.isdir(base):
            for u in sorted(os.listdir(base)):
                for tail in ("Documents/Disney Interactive Studios/Split Second", "Documents/Split Second"):
                    p = os.path.join(base, u, tail)
                    if os.path.isdir(p):
                        return p
        return None

    def _read_table(self, path):
        with open(path, "rb") as f:
            head = f.read(12)
            if len(head) < 12 or struct.unpack_from("<I", head)[0] != 0x10000:
                return None
            n = struct.unpack_from("<I", head, 8)[0]
            f.seek(0x18)
            t = f.read(20 * n)
        return [struct.unpack_from("<5I", t, 20 * i) for i in range(n)]

    def _sniff_archive(self, path, table):
        order = sorted(range(len(table)), key=lambda i: table[i][1])
        kinds, real = [None] * len(table), [0] * len(table)
        names = self.names
        with open(path, "rb") as f:
            for i in order:
                flag, off, stored, size, h = table[i]
                if stored == 0:
                    kinds[i], real[i] = "empty", 0
                    continue
                f.seek(off)
                raw = f.read(min(stored, 96))
                if flag:
                    real[i] = struct.unpack_from("<I", raw)[0]
                    b = lzss_head(raw[4:], 64)
                else:
                    real[i], b = size, raw[:64]
                ext = ""
                for r in names.get(h, ()):
                    if os.path.basename(path) in r["archives"]:
                        ext = r["path"].rsplit(".", 1)[-1].lower()
                        break
                kinds[i] = sniff(b, ext)
        return kinds, real

    def _load(self):
        self.names = self._load_names()
        self._scan_files()
        paths = []
        for dp, _, fs in os.walk(DATA):
            paths += [os.path.join(dp, fn) for fn in fs if fn.lower().endswith(".ark")]
        paths.sort()
        os.makedirs(CACHE, exist_ok=True)
        cpath = os.path.join(CACHE, f"index-v{INDEX_VERSION}.json")
        cache = {}
        if os.path.exists(cpath):
            with open(cpath) as f:
                cache = json.load(f)
        todo = {}
        for p in paths:
            rel = os.path.relpath(p, DATA).replace(os.sep, "/")
            st = os.stat(p)
            c = cache.get(rel)
            if c and c["size"] == st.st_size and c["mtime"] == int(st.st_mtime):
                self.arks[rel] = dict(path=p, **c)
            else:
                todo[rel] = p
        def build(rel):
            p = todo[rel]
            t = self._read_table(p)
            if t is None:
                return rel, None
            kinds, real = self._sniff_archive(p, t)
            st = os.stat(p)
            return rel, dict(size=st.st_size, mtime=int(st.st_mtime), table=t, kinds=kinds, real=real)
        if todo:
            with ThreadPoolExecutor(4) as ex:
                for rel, c in ex.map(build, sorted(todo)):
                    if c:
                        self.arks[rel] = dict(path=todo[rel], **c)
                        cache[rel] = c
            with open(cpath + ".tmp", "w") as f:
                json.dump(cache, f)
            os.replace(cpath + ".tmp", cpath)
        for rel, a in self.arks.items():
            a["name"] = self._resolve(rel, a)
            for i, e in enumerate(a["table"]):
                self.by_hash.setdefault(e[4], []).append((rel, i))

    def _resolve(self, rel, a):
        base = os.path.basename(a["path"])
        out = {}
        for i, e in enumerate(a["table"]):
            for r in self.names.get(e[4], ()):
                if base in r["archives"]:
                    out[i] = (r["path"], r["grade"], r["group"], r["method"])
                    break
        t = a["table"]
        first = min((i for i in range(len(t)) if t[i][2] > 0), key=lambda i: t[i][1], default=None)
        if first is not None and a["kinds"][first] == "txt":
            txt = self.read(rel, first).decode("latin1", "replace").splitlines()
            by = {hash_path(l): l for l in txt if l}
            for i, e in enumerate(t):
                if i not in out and e[4] in by:
                    out[i] = (by[e[4]], "T", "", "name table")
        return out

    def ext_of(self, rel, i):
        n = self.arks[rel]["name"].get(i)
        return n[0].rsplit(".", 1)[-1].lower() if n and "." in n[0] else ""

    def read(self, rel, i):
        """Decoded bytes of an entry through ssark-cat (never the whole archive)."""
        r = subprocess.run([SSARK_CAT, self.arks[rel]["path"], str(i)], capture_output=True, timeout=120, check=True).stdout
        n = struct.unpack_from("<I", r)[0]
        return r[4:4 + n]

    def row(self, rel, i):
        a = self.arks[rel]
        flag, off, stored, size, h = a["table"][i]
        n = a["name"].get(i)
        return dict(i=i, hash=f"{h:08x}", name=n[0] if n else None, grade=n[1] if n else None, kind=a["kinds"][i],
                    size=a["real"][i], stored=stored, method="LZSS" if flag else "stored")


FIELD_TYPES = ("u32", "u16", "u8", "f32", "magic4", "offset", "size", "flags", "hash", "str")


def fields(kind, b):
    """Decoded header fields of a known format: dicts (off, len, label, value, t); `t` is the declared type in FIELD_TYPES, never guessed
    from the value. f32 fields also carry `raw`, the 32-bit pattern."""
    f = []
    def u(o, label, n=4, t=None):
        if o + n <= len(b):
            f.append((o, n, label, int.from_bytes(b[o:o + n], "little"), t or ("hash" if "hash" in label else "size" if label.endswith("size") or label.endswith("size - 8") or label == "largest frame" else {1: "u8", 2: "u16"}.get(n, "u32"))))
    def fl(o, label):
        if o + 4 <= len(b):
            f.append((o, 4, label, round(struct.unpack_from("<f", b, o)[0], 5), "f32"))
    if kind == "sxet":
        f.append((0, 4, "magic", "SXET", "magic4"))
        u(0x10, "entry count")
        n = min(struct.unpack_from("<I", b, 0x10)[0], 64) if len(b) > 0x14 else 0
        for k in range(n):
            o = 0x28 + 0x40 * k
            for d, lab in ((4, "hash"), (0xC, "format"), (0x10, "faces"), (0x14, "mips"), (0x18, "width"), (0x1C, "height")):
                u(o + d, f"tex[{k}] {lab}")
    elif kind == "dds":
        f.append((0, 4, "magic", "DDS ", "magic4"))
        for o, lab in ((12, "height"), (16, "width"), (28, "mips")):
            u(o, lab)
        if len(b) >= 88:
            f.append((84, 4, "fourcc", b[84:88].decode("latin1"), "magic4"))
    elif kind == "streamtex":
        u(0, "image size")
        for o, lab in ((16, "height"), (20, "width")):
            u(o, lab)
    elif kind == "fsb":
        f.append((0, 4, "magic", "FSB4", "magic4"))
        for o, lab in ((4, "samples"), (8, "sample headers size"), (12, "data size"), (16, "version"), (20, "mode")):
            u(o, lab, t="flags" if lab == "mode" else None)
    elif kind == "tonic":
        for o, lab in ((0, "version"), (8, "sweeps"), (12, "one-shots"), (16, "loops"), (20, "sample rate")):
            u(o, lab)
    elif kind == "lip":
        for k, lab in enumerate(("node size", "link size", "section size", "node extra size", "link extra size", "section extra size", "nodes", "links", "sections")):
            u(4 * k, lab)
    elif kind == "r0108":
        u(0, "magic/version", t="flags")
        u(4, "variant word (0x10 = A)", t="flags")
        u(0x18, "declarations")
    elif kind == "w57":
        f.append((0, 8, "magic", "57e0e057 10c0c010", "str"))
        u(8, "user tag")
        u(12, "version")
    elif kind == "bik":
        f.append((0, 4, "magic", b[:4].decode("latin1"), "magic4"))
        for o, lab in ((4, "size - 8"), (8, "frames"), (12, "largest frame"), (20, "width"), (24, "height"), (28, "fps numerator"), (32, "fps denominator"), (36, "video flags")):
            u(o, lab, t="flags" if lab == "video flags" else None)
    elif kind in ("irds", "rdhs", "cxf"):
        f.append((0, 4, "magic", kind.upper(), "magic4"))
        u(4, "word 1")
        u(8, "word 2")
    out = [dict(off=o, len=n, label=l, value=v, t=t) for o, n, l, v, t in f]
    for x in out:
        if x["t"] == "f32":
            x["raw"] = struct.unpack_from("<I", b, x["off"])[0]
    return out


def field_groups(kind, b):
    """Repeated records the decoder really walks: [(off, len, title)]. Only SXET texture records (0x40 bytes each, `fields` caps them at 64)."""
    if kind != "sxet" or len(b) <= 0x14:
        return []
    n = min(struct.unpack_from("<I", b, 0x10)[0], 64)
    return [dict(off=0x28 + 0x40 * k, len=0x40, title=f"texture record {k} of {n}") for k in range(n) if 0x28 + 0x40 * (k + 1) <= len(b)]


def suggestions(A, rel, i, kind, b):
    """Hints for an entry with no resolved name."""
    s = []
    a = A.arks[rel]
    h = a["table"][i][4]
    s.append(f"Signature: {kind}" + (" (no magic; judged from layout)" if kind in ("lip", "tonic", "streamtex") else ""))
    for r2, j in A.by_hash.get(h, ()):
        if (r2, j) != (rel, i) and j in A.arks[r2]["name"]:
            s.append(f"Same hash is named in {r2}: {A.arks[r2]['name'][j][0]}")
    for d in (-1, 1):
        j = i + d
        if 0 <= j < len(a["table"]) and j in a["name"]:
            s.append(f"Neighbour #{j} in table order: {a['name'][j][0]}")
    if kind == "streamtex":
        s.append("u32 size | DDS blocks: the pixel half of a doubled .textures bank; its name is <bank>.streamtex")
    if kind == "bin" and rel.endswith(".stream.ark"):
        s.append("Model stream: 12-byte header (0, size, 0) then vertex and index buffers; the name is hash(<model path> + '.stream')")
    if kind == "xml":
        import re
        m = re.search(rb"<([A-Za-z_][\w.]*)", b)
        s.append(f"XML root element: {m.group(1).decode() if m else '?'}")
    if kind == "txt" and b[:1] == b"!":
        s.append("Tweak-variable dump ('!directory: ...')")
    if kind == "bin" and len(b) >= 8:
        s.append(f"First words: {b[:4].hex()} {b[4:8].hex()}")
    return s
