"""Cross-references between entries: one in-memory graph built from the decoders of tools/formats/ (docs/17 § 6) and from names.

Read-only on the install; the graph is cached in out/viewer/refs-v1.json. Every edge is (src ark, src i, dst ark, dst i, rel, n, via):
`n` counts the underlying references folded into the edge, `via` is a short human label. Each relation also keeps resolved / unresolved counts."""
import collections
import json
import os
import re
import struct
import subprocess
import sys
import threading

import arkindex as ai

sys.path.insert(0, os.path.join(ai.ROOT, "tools", "formats"))
M = 1 << 32
REFS_VERSION = 1
SUFFIX_STREAM = ai.hash_path(".stream")
LIMIT = 300

# rel -> (label, basis, out kind, in kind)
RELS = {
    "irds-rdhs": ("shader program of the material", "IRDS record name = RDHS block name, same archive (docs/17 § 6.1)"),
    "irds-tex": ("texture of a sampler", "sampler texture hash = SXET table hash (docs/17 § 6.1)"),
    "r0108-irds": ("material of a model", "r0108 material key = IRDS record key (docs/17 § 6.1)"),
    "r0108-stream": ("vertex stream of a model", "hash(model) * 31^7 + hash('.stream') (docs/17 § 6.2)"),
    "rdhs-irds-name": ("material with the same base path", "hash * 31^3 + 0xfffd1f99 (docs/17 § 6.3)"),
    "irds-r0108-name": ("model with the same base path", "hash * 31^2 + 0x56313, powerplays (docs/17 § 6.3)"),
    "r0108-irds-name": ("material with the same base path", "hash * 31^5 + 0x39d5cd34, resident (docs/17 § 6.3)"),
    "rdhs-cxf": ("compiled shader of the program", "same block names in RDHS and CXF, same archive"),
    "tex-sibling": ("streamed texture pair", "<bank>.textures and <bank>.streamtex (resolved names)"),
    "fev-fsb": ("FMOD project and sound bank", "same path, .fev and .fsb (resolved names)"),
    "text-path": ("path cited in text", "quoted string, backslashes and case folded, hashed as a name"),
    "name-table": ("name from the archive name table", "grade T names come from the archive's first text entry"),
}


def level_of(ark):
    """Level archive of a .static / .stream archive, else the archive itself."""
    m = re.match(r"^(environments/levels)/([^/]+)/sectors/\2\.(static|stream)\.ark$", ark)
    return f"{m.group(1)}/{m.group(2)}.ark" if m else ark


def family(ark):
    """Archives sharing a level name: the level, its sectors and its powerplays (by file name only)."""
    m = re.match(r"^environments/levels/([^/]+?)(?:/sectors/[^/]+)?(?:\.(?:static|stream))?\.ark$", ark)
    base = m.group(1) if m else (re.sub(r"powerplays\.ark$", "", ark) if ark.endswith("powerplays.ark") else None)
    return base


class Refs:
    def __init__(self, A):
        self.A = A
        self.edges = []
        self.out = collections.defaultdict(list)
        self.inn = collections.defaultdict(list)
        self.stats = {}
        self.ready = False
        self.error = None
        threading.Thread(target=self._run, daemon=True).start()

    # ---- cache -------------------------------------------------------------------------------------------------
    def _sig(self):
        return {r: [a["size"], a["mtime"]] for r, a in sorted(self.A.arks.items())}

    def _run(self):
        try:
            path = os.path.join(ai.CACHE, f"refs-v{REFS_VERSION}.json")
            sig = self._sig()
            c = None
            if os.path.exists(path):
                with open(path) as f:
                    c = json.load(f)
            if not c or c.get("sig") != sig:
                self.edges, self.stats = [], {}
                self._build()
                with open(path + ".tmp", "w") as f:
                    json.dump(dict(sig=sig, edges=self.edges, stats=self.stats), f)
                os.replace(path + ".tmp", path)
            else:
                self.edges, self.stats = [tuple(e) for e in c["edges"]], c["stats"]
            for e in self.edges:
                self.out[(e[0], e[1])].append(e)
                self.inn[(e[2], e[3])].append(e)
            self.ready = True
        except Exception as e:  # surfaced by /api/refs
            self.error = repr(e)

    # ---- build -------------------------------------------------------------------------------------------------
    def _stat(self, rel, ok, total=1):
        s = self.stats.setdefault(rel, [0, 0])
        s[0] += ok
        s[1] += total

    def _edge(self, acc, sa, si, da, di, rel, via=""):
        k = (sa, si, da, di, rel)
        if k in acc:
            acc[k][0] += 1
        else:
            acc[k] = [1, via]

    def _read_many(self, ark, idx):
        """Decoded bytes of entries `idx` of one archive, batched through ssark-cat."""
        path = self.A.arks[ark]["path"]
        for s in range(0, len(idx), 200):
            part = idx[s:s + 200]
            r = subprocess.run([ai.SSARK_CAT, path, *map(str, part)], capture_output=True, timeout=600, check=True).stdout
            o = 0
            for i in part:
                n = struct.unpack_from("<I", r, o)[0]
                yield i, r[o + 4:o + 4 + n]
                o += 4 + n

    def _build(self):
        import irds, r0108, rdhs
        A = self.A
        kinds = {r: a["kinds"] for r, a in A.arks.items()}
        acc = {}
        rdhs_blk, cxf_blk, irds_key, sxet_h = {}, {}, {}, {}
        irds_recs, r0108_mats, ext_models = {}, {}, {}
        from fcommon import Reader
        for ark, ks in kinds.items():
            idx = lambda k: [i for i, x in enumerate(ks) if x == k]
            rb = rdhs_blk.setdefault(ark, {})
            for i, b in self._read_many(ark, idx("rdhs")):
                try:
                    for blk in rdhs.parse(b)["blocks"]:
                        rb.setdefault(blk["name"], []).append(i)
                except ValueError:
                    pass
            cb = cxf_blk.setdefault(ark, {})
            for i, b in self._read_many(ark, idx("cxf")):
                try:
                    import cxf
                    for blk in cxf.parse(b)["blocks"]:
                        cb.setdefault(blk["name"], []).append(i)
                except ValueError:
                    pass
            ik = irds_key.setdefault(ark, {})
            for i, b in self._read_many(ark, idx("irds")):
                try:
                    recs = irds.parse(b)["records"]
                except ValueError:
                    continue
                irds_recs[(ark, i)] = [(r["key"], r["name"], [(e["name"], e["texture"]) for e in r["g2"]]) for r in recs]
                for r in recs:
                    ik.setdefault(r["key"], i)
            for i, b in self._read_many(ark, idx("sxet")):
                n = struct.unpack_from("<I", b, 0x10)[0] if len(b) > 0x14 else 0
                for k in range(min(n, 8192)):
                    o = 0x2C + 0x40 * k
                    if o + 8 <= len(b) and struct.unpack_from("<I", b, o + 4)[0] == 0xFFFF:
                        sxet_h.setdefault(struct.unpack_from("<I", b, o)[0], []).append((ark, i))
            mats = {}
            for i, b in self._read_many(ark, idx("r0108")):
                try:
                    try:
                        r = r0108.parse(b)
                        ext_models[(ark, i)] = r0108.stream_start(b, r) is None and bool(r["buffers"])
                    except ValueError as e:
                        if "variante B" not in str(e):
                            raise
                        r = r0108.parse(b, True)
                except (ValueError, struct.error, IndexError):
                    continue
                mats[i] = [e["material"] for m in r["members"] for e in m["entries"]]
            r0108_mats.update({(ark, i): v for i, v in mats.items()})

        def holders(table, ark, key):
            """Same archive, then its level archive, then resident."""
            for a in (ark, level_of(ark), "resident.ark"):
                v = table.get(a, {}).get(key)
                if v:
                    return a, v
            return None, None

        # IRDS -> RDHS, IRDS -> SXET
        for (ark, i), recs in irds_recs.items():
            for key, name, samplers in recs:
                v = rdhs_blk.get(ark, {}).get(name)
                self._stat("irds-rdhs", bool(v))
                if v:
                    self._edge(acc, ark, i, ark, v[0], "irds-rdhs", name)
                for sname, th in samplers:
                    hs = sxet_h.get(th)
                    pick = None
                    if hs:
                        pick = next((h for h in hs if h[0] == ark), None) or next((h for h in hs if h[0] in (level_of(ark), "resident.ark")), None) or hs[0]
                    self._stat("irds-tex", bool(pick))
                    if pick:
                        self._edge(acc, ark, i, pick[0], pick[1], "irds-tex", sname)
        # r0108 -> IRDS, r0108 -> stream
        streams = collections.defaultdict(list)
        for ark in kinds:
            if ark.endswith(".stream.ark") or ark == "resident.ark":
                for i, h in enumerate(A.arks[ark]["table"]):
                    streams[h[4]].append((ark, i))
        for (ark, i), ms in r0108_mats.items():
            for key in ms:
                a, v = holders(irds_key, ark, key)
                self._stat("r0108-irds", v is not None)
                if v is not None:
                    self._edge(acc, ark, i, a, v, "r0108-irds", f"{key:08x}")
            h = A.arks[ark]["table"][i][4]
            want = (h * pow(31, 7, M) + SUFFIX_STREAM) % M
            sarc = ark[:-len('.static.ark')] + '.stream.ark' if ark.endswith('.static.ark') else ark
            cand = [x for x in streams.get(want, ()) if x[0] == sarc]
            if cand:
                self._edge(acc, ark, i, cand[0][0], cand[0][1], "r0108-stream", "")
            if ext_models.get((ark, i)):
                self._stat("r0108-stream", bool(cand))
        # name-hash relations (docs/17 § 6.3)
        def pair(src, dst, k, c, archs, rel):
            for ark in archs:
                ks = kinds[ark]
                dsts = {}
                for j, x in enumerate(ks):
                    if x == dst:
                        dsts.setdefault(A.arks[ark]["table"][j][4], j)
                for i, x in enumerate(ks):
                    if x == src:
                        t = (A.arks[ark]["table"][i][4] * pow(31, k, M) + c) % M
                        self._stat(rel, t in dsts)
                        if t in dsts:
                            self._edge(acc, ark, i, ark, dsts[t], rel, "")
        lv = [a for a in kinds if re.match(r"^environments/levels/[^/]+\.ark$", a)] + ["resident.ark"]
        pair("rdhs", "irds", 3, 0xFFFD1F99, lv, "rdhs-irds-name")
        pair("irds", "r0108", 2, 0x56313, [a for a in kinds if a.endswith("powerplays.ark")], "irds-r0108-name")
        pair("r0108", "irds", 5, 0x39D5CD34, ["resident.ark"], "r0108-irds-name")
        # RDHS <-> CXF by block names
        for ark, rb in rdhs_blk.items():
            cb = cxf_blk.get(ark, {})
            done = set()
            for name, rs in rb.items():
                cs = cb.get(name)
                self._stat("rdhs-cxf", bool(cs))
                for r in rs[:1]:
                    for c in (cs or ())[:1]:
                        if (r, c) not in done:
                            done.add((r, c))
                            self._edge(acc, ark, r, ark, c, "rdhs-cxf", "")
        # names: textures pair, fev/fsb, name table
        for ark, a in A.arks.items():
            byname = {n[0]: i for i, n in a["name"].items()}
            for i, n in a["name"].items():
                p = n[0]
                if p.endswith(".textures"):
                    want = ai.hash_path(p[:-9] + ".streamtex")
                    j = next((j for r2, j in A.by_hash.get(want, ()) if r2 == ark), None)
                    self._stat("tex-sibling", j is not None)
                    if j is not None:
                        self._edge(acc, ark, i, ark, j, "tex-sibling", "")
                        self._edge(acc, ark, j, ark, i, "tex-sibling", "")
                if p.endswith(".fev"):
                    j = byname.get(p[:-4] + ".fsb")
                    self._stat("fev-fsb", j is not None)
                    if j is not None:
                        self._edge(acc, ark, i, ark, j, "fev-fsb", "")
                        self._edge(acc, ark, j, ark, i, "fev-fsb", "")
            t = [i for i, n in a["name"].items() if n[1] == "T"]
            if t:
                tbl = min((i for i in range(len(a["table"])) if a["table"][i][2] > 0), key=lambda i: a["table"][i][1])
                for i in t:
                    self._edge(acc, ark, i, ark, tbl, "name-table", "")
                self._stat("name-table", len(t), len(t))
        # paths cited in text
        self._text(acc, kinds)
        self.edges = [(k[0], k[1], k[2], k[3], k[4], v[0], v[1]) for k, v in acc.items()]

    def _text(self, acc, kinds):
        A = self.A
        exts = {n[0].rsplit(".", 1)[-1].lower() for a in A.arks.values() for n in a["name"].values() if "." in n[0]}
        exts = {e for e in exts if e.isalpha() and len(e) <= 10}
        by_hash = A.by_hash
        stems = collections.defaultdict(list)
        for r, a in A.arks.items():
            for i, n in a["name"].items():
                stems[n[0].lower().rsplit(".", 1)[0]].append((r, i))
        q = re.compile(r'"([^"\n]{3,260})"|\'([^\'\n]{3,260})\'')
        for ark, ks in kinds.items():
            idx = [i for i, x in enumerate(ks) if x in ("xml", "txt")]
            for i, b in self._read_many(ark, idx):
                txt = b.decode("latin1")
                cands = [m.group(1) or m.group(2) for m in q.finditer(txt)]
                if ks[i] == "txt" and "\n" in txt and len(txt) < 200000 and not txt.startswith("!"):
                    cands += [l.strip() for l in txt.splitlines() if 3 <= len(l.strip()) <= 260]
                for t in cands:
                    n = re.sub(r"^[a-z]:/.*?/resource/", "", t.strip().replace("\\", "/").lower())
                    ext = n.rsplit(".", 1)[-1] if "." in n else ""
                    if not re.fullmatch(r"[a-z0-9_\-./ ]+", n) or re.fullmatch(r"[-\d. ]+", n) or not ("/" in n or ext in exts):
                        continue
                    hits = by_hash.get(ai.hash_path(n))
                    hits = [h for h in hits or () if h != (ark, i) and h[1] in A.arks[h[0]]["name"]] or None
                    if not hits:
                        hits = [h for h in stems.get(n, ()) if h != (ark, i)] if not ext or ext not in exts else None
                    self._stat("text-path", bool(hits))
                    if hits:
                        h = next((x for x in hits if x[0] == ark), hits[0])
                        self._edge(acc, ark, i, h[0], h[1], "text-path", t.strip()[:80])

    # ---- query -------------------------------------------------------------------------------------------------
    def entry(self, ark, i):
        A = self.A

        def row(a, j, e, side):
            nm = A.arks[a]["name"].get(j)
            return dict(ark=a, i=j, name=nm[0] if nm else None, hash=f"{A.arks[a]['table'][j][4]:08x}", kind=A.arks[a]["kinds"][j],
                        rel=e[4], label=RELS[e[4]][0], n=e[5], via=e[6], side=side)

        def collect(lst, side, pick):
            seen = sorted(lst, key=lambda e: (e[4], -e[5]))
            return [row(*pick(e), e, side) for e in seen[:LIMIT]], len(seen)
        outs, no = collect(self.out.get((ark, i), ()), "out", lambda e: (e[2], e[3]))
        ins, ni = collect(self.inn.get((ark, i), ()), "in", lambda e: (e[0], e[1]))
        h = A.arks[ark]["table"][i][4]
        also = [dict(ark=a, i=j, name=(A.arks[a]["name"].get(j) or (None,))[0], kind=A.arks[a]["kinds"][j])
                for a, j in A.by_hash.get(h, ()) if (a, j) != (ark, i)]
        return dict(ready=True, out=outs, out_total=no, inn=ins, in_total=ni, also=also[:LIMIT], also_total=len(also))

    def summary(self):
        return dict(ready=self.ready, error=self.error, edges=len(self.edges),
                    relations=[dict(rel=k, label=RELS[k][0], basis=RELS[k][1], resolved=v[0], total=v[1]) for k, v in sorted(self.stats.items()) if k in RELS])
