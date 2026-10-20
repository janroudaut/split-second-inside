"""J24 name rules: new derivation rules against the entries still anonymous after W3.

Writes analysis/ark-names-j24.tsv and analysis/ark-names-j24-stages.tsv. Merge: `python3 tools/names/merge_levels.py
analysis/ark-names-j24.tsv [--apply]`. A candidate is accepted only if its hash (lib.h) is the hash of an entry that is
still anonymous in analysis/ark-names.tsv, its sniffed type fits the extension (TYPE_OF), a `.params` payload starts with
`!directory` and a `.xml` payload with `<` (the checks of resolve.R.ok), and the level it names agrees with the archive.
The main texture set `vehicles/bodies/<car>/<car>.textures` counts as grade A whatever its row says: its stem is the instance of the
exe template `Vehicles/Bodies/%s/%s` for each of the 50 body directories. A rule derived from a resolved row inherits the weaker grade of its parent rows: a grade B parent caps the child at B,
because a child hit proves the parent's hash and not its spelling.
usage: python3 tools/names/j24.py [--write]
"""
import collections
import csv
import glob
import os
import re
import struct
import sys
from math import exp, factorial

import lib
from lib import out_glob
import numpy as np

ROOT = lib.ROOT
M = 0xFFFFFFFF
SHIFT = 0x9E3779B9
P31 = np.array([pow(31, i, 1 << 32) for i in range(512)], dtype=np.uint64)
LEVELS = ["airport_test_03", "docks", "downtown", "end_sequence", "graveyard", "nem_downtown", "nem_graveyard",
          "nem_storm", "nem_training", "nem_warehouse", "powerplant"]
TYPE_OF = {".model": {"r0108"}, ".shaderinst": {"irds"}, ".mcl": {"irds"}, ".shaders": {"rdhs"}, ".fxc": {"cxf"},
           ".textures": {"sxet"}, ".params": {"txt"}, ".xml": {"txt"}, ".seclusion": None, ".streamtex": {"bin"},
           ".parts": {"bin"}, ".deform": {"bin"}, ".phys": {"w57"}, ".rdata": {"bin"}, ".tex.crcs": {"bin"},
           ".model.stream": {"bin"}, ".low.textures": {"sxet"}, ".low.streamtex": {"bin"}, ".low.model": {"r0108"},
           ".low.fxc": {"cxf"}, ".low.shaders": {"rdhs"}, ".low.shaderinst": {"irds"}, ".stream": {"bin"}, ".bin": {"bin"}}
TYPED = {".model.stream", ".model", ".shaderinst", ".shaders", ".fxc", ".textures"}  # resolve.TYPED: an entry of unknown type never takes these
SNIFF = {".params": b"!directory", ".xml": b"<"}
RANK = {"A": 0, "B": 1, "C": 2}


def universe():
    """{hash: set(ark basename)} reading only the entry table of each archive (read-only)."""
    u = {}
    for p in glob.glob(lib.GAME + "/data/**/*.ark", recursive=True):
        with open(p, "rb") as f:
            n = struct.unpack_from("<I", f.read(24), 8)[0]
            f.seek(24)
            tab = f.read(20 * n)
        for i in range(n):
            _, _, st, _, hh = struct.unpack_from("<5I", tab, 20 * i)
            if st:
                u.setdefault(hh, set()).add(os.path.basename(p))
    return u


def worse(a, b):
    return a if RANK[a] >= RANK[b] else b


class Ctx:
    def __init__(self):
        self.u = universe()
        self.rows = list(csv.DictReader(open(ROOT + "/analysis/ark-names.tsv"), delimiter="\t"))
        self.named = {int(r["hash"], 16) for r in self.rows}
        self.anon = {h: a for h, a in self.u.items() if h not in self.named}
        self.pg = {r["path"]: ("B" if r["grade"] == "B" else "A") for r in self.rows if r["grade"] != "C"}
        for p in list(self.pg):
            if re.fullmatch(r"vehicles/bodies/([a-z_0-9]+)/\1\.textures", p):
                self.pg[p] = "A"
        self.t = lib.exts()
        self.file = {}
        for p in glob.glob(ROOT + "/out/*/_unnamed/*") + glob.glob(ROOT + "/out/levels/*/_unnamed/*"):
            self.file.setdefault(int(os.path.basename(p)[:8], 16), p)
        self.keys = np.array(sorted(self.anon), dtype=np.uint32)
        self.found = {}
        self.stages = {}
        self.parent_b = 0

    def fits(self, path, h):
        t = self.t.get(h, set())
        for e, ts in TYPE_OF.items():
            if path.endswith(e) and ts is not None and t and not (t & ts):
                return False
            if path.endswith(e) and e in TYPED and not (t & ts):
                return False
        for e, magic in SNIFF.items():
            if path.endswith(e) and h in self.file and not open(self.file[h], "rb").read(16).startswith(magic):
                return False
        return True

    def level_ok(self, path, h):
        lv = set(path.split("/")) & set(LEVELS)
        return all(a in ("resident.ark", "seclusion.ark") or any(l in a for l in lv) for a in self.anon[h]) if lv else True

    def take(self, path, h, method, stage, parent="A"):
        """record a hit; `parent` is the weakest grade among the rows the candidate was derived from."""
        if h in self.anon and h not in self.found and self.fits(path, h) and self.level_ok(path, h):
            self.found[h] = [path, method, parent, stage]
            self.pg[path] = parent
            if parent == "B":
                self.parent_b += 1
            return True
        return False

    def close(self, stage, cands, targets, bound=None, note=""):
        """grade the rule from its chance-hit bound; rows keep the weaker of the rule grade and their parent grade."""
        bound = cands * targets / 2**32 if bound is None else bound
        rg = "A" if bound < 0.05 else "B" if bound < 1 else "C"
        new = 0
        for h, v in self.found.items():
            if v[3] == stage:
                v[2] = worse(rg, v[2])
                new += 1
        self.stages[stage] = (rg, new, cands, bound, note)


def stem_ext(path):
    for e in (".model.stream", ".tex.crcs"):
        if path.endswith(e):
            return path[: -len(e)], e
    b = path.rsplit("/", 1)[-1]
    if "." in b:
        s, e = path.rsplit(".", 1)
        return s, "." + e
    return None


def typed_targets(ctx, ext):
    ts = TYPE_OF.get(ext)
    return sum(1 for h in ctx.anon if ts is None or not ctx.t.get(h) or ctx.t[h] & ts)


def best_by(pg, key):
    """{key(path): best grade among the paths with that key}."""
    out = {}
    for p, g in pg.items():
        k = key(p)
        if k is not None:
            out[k] = g if k not in out else (g if RANK[g] < RANK[out[k]] else out[k])
    return out


def try_all(ctx, cands, method, stage):
    """cands: iterable of (path, parent grade)."""
    for p, g in cands:
        h = lib.h(p)
        if h in ctx.anon:
            ctx.take(p, h, method, stage, g)


# ---- rules -------------------------------------------------------------------------------------------------------
SIBLING_EXTS = [".model", ".shaderinst", ".shaders", ".fxc", ".textures", ".mcl", ".streamtex", ".parts", ".phys", ".deform",
                ".rdata", ".tex.crcs", ".low.textures", ".low.streamtex", ".low.model", ".stream", ".bin", ".low.fxc",
                ".low.shaders", ".low.shaderinst", ".xml", ".params"]


def r_siblings(ctx):
    """stem of a resolved path x extension of the closed list SIBLING_EXTS (the per-extension typed target count bounds it)."""
    stems = best_by(ctx.pg, lambda p: stem_ext(p)[0] if stem_ext(p) else None)
    for e in SIBLING_EXTS:
        st = "sibling extension " + e
        try_all(ctx, [(s + e, g) for s, g in stems.items()], "J24 sibling extension %s of resolved stems" % e, st)
        ctx.close(st, len(stems), typed_targets(ctx, e))


CAR_FAMILIES = [("_mid", [".fxc", ".model", ".shaders", ".shaderinst"]), ("_xlow", [".fxc", ".model", ".shaders", ".shaderinst"]),
                ("_bodypaint", [".textures"]), ("_damagemap", [".textures"])]


def r_car_families(ctx):
    """vehicles/bodies/<car>/<car><suffix><ext>: suffixes found by the stem-difference test over the body directories; the
    LOD names XLow/Low/Mid/High are a string table of the exe (`%s/%s_%s`, file offset 0x7a5424) and `damageMap`, `bodyPaint`
    are exe format strings."""
    cars = sorted({p.split("/")[2] for p in ctx.pg if p.startswith("vehicles/bodies/") and p.count("/") >= 3})
    for suf, exts in CAR_FAMILIES:
        st = "car family " + suf
        try_all(ctx, [("vehicles/bodies/%s/%s%s%s" % (c, c, suf, e), "A") for c in cars for e in exts],
                "J24 car body family <car>%s.* (suffix common to 46-47 of the 50 body directories; spelling attested in the exe)" % suf, st)
        ctx.close(st, len(cars) * len(exts), typed_targets(ctx, exts[0]))


def r_dir_basenames(ctx):
    """directory of a resolved path x basename that repeats in >= 5 directories (chassisname.txt, surfacedamage.params...)."""
    base = collections.defaultdict(set)
    for p in ctx.pg:
        d, _, b = p.rpartition("/")
        if d:
            base[b].add(d)
    names = sorted(b for b, ds in base.items() if len(ds) >= 5 and "." in b)
    dirs = best_by(ctx.pg, lambda p: p.rpartition("/")[0] + "/" if "/" in p else None)
    st = "directory x repeated basename"
    try_all(ctx, [(d + b, g) for d, g in dirs.items() for b in names], "J24 resolved directory x file name repeated in >= 5 directories", st)
    ctx.close(st, len(dirs) * len(names), len(ctx.anon))


def r_level_prefix(ctx):
    """a resolved `environments/levels/<level>/X` is also tried as `X` (level archives) and a resolved `X` as
    `environments/levels/<level>/X` for the 11 levels (the same file is reached with and without the level folder)."""
    cands = {}
    for p, g in list(ctx.pg.items()):
        m = re.match(r"environments/levels/[a-z_0-9]+/(.*)", p)
        for c in [m.group(1)] if m else ["environments/levels/%s/%s" % (lv, p) for lv in LEVELS]:
            cands[c] = worse(g, cands[c]) if c in cands else g
    st = "level folder added or removed"
    try_all(ctx, sorted(cands.items()), "J24 resolved path with the environments/levels/<level>/ folder added or removed", st)
    ctx.close(st, len(cands), len(ctx.anon))


def r_seclusion(ctx):
    """exe `Seclusion(noassert)|Environments/Levels/%s/Subtracks/%s/%s_%s.seclusion` with level and subtrack letters."""
    st = "seclusion files"
    cands = [("environments/levels/%s/subtracks/%s/%s_%s.seclusion" % (lv, s, lv, s), "A") for lv in LEVELS for s in "abcdefgh"]
    try_all(ctx, cands, "J24 seclusion files environments/levels/<level>/subtracks/<k>/<level>_<k>.seclusion (exe format string `Seclusion(noassert)|Environments/Levels/%s/Subtracks/%s/%s_%s.seclusion`)", st)
    ctx.close(st, len(cands), 16)


CAM_SUFFIXES = ["", "_p", "_p2", "_p3", "_p4", "_1", "_2", "_3", "_4", "_b", "_b2", "_c", "_d", "_a", "_a_p", "_b_p", "_2_p", "_3_p",
                "_p_b", "_p_a", "2", "3", "4", "_t", "_l"]


def header_leaf_is(ctx, h, stem):
    """the last segment of the `!directory:` header of the payload equals the file stem (ignoring case); True when no payload."""
    if h not in ctx.file:
        return True
    first = open(ctx.file[h], "rb").read(300).split(b"\n")[0].decode("latin1").strip()
    return first.startswith("!directory:") and first.rsplit("/", 1)[-1].lower() == stem


def r_takedown_cams(ctx):
    """level archive `cameras/takedownsequences/<powerplay>[suffix].params`; powerplay names of the same level."""
    pp = collections.defaultdict(dict)
    for p, g in ctx.pg.items():
        m = re.match(r"powerplays/animations/([a-z_0-9]+)/(?:generic/)?([^/]+)/", p)
        if not m:
            m = re.match(r"environments/levels/([a-z_0-9]+)/cameras/(?:takedownsequences/)?([a-z0-9_]+)\.params$", p)
        if m and m.group(2) not in ("pre", "post", "generic"):
            old = pp[m.group(1)].get(m.group(2))
            pp[m.group(1)][m.group(2)] = g if old is None or RANK[g] < RANK[old] else old
    st = "level takedown camera files"
    cands = tg = 0
    for lv in LEVELS:
        tg = max(tg, sum(1 for h, a in ctx.anon.items() if lv + ".ark" in a and "txt" in ctx.t.get(h, {"txt"})))
        for b, g in sorted(pp[lv].items()):
            for s in CAM_SUFFIXES:
                p = "cameras/takedownsequences/%s%s.params" % (b, s)
                cands += 1
                h = lib.h(p)
                if h in ctx.anon and lv + ".ark" in ctx.anon[h] and header_leaf_is(ctx, h, b + s):
                    ctx.take(p, h, "J24 level cameras/takedownsequences/<powerplay of the level>[suffix].params", st, g)
    ctx.close(st, cands, tg)


SHORT = {"airport_test_03": ["airport_test_03", "airport", "airport_test"], "end_sequence": ["end_sequence", "endsequence"]}
TODS = ["midday", "sunrise", "sunset", "twilight", "nighttime", "night", "dawn", "dusk", "day", "evening", "morning", "afternoon",
        "overcast", "noon", "storm", "rain", "default", "a", "b", "c", "d"]
PARAM_PREFIXES = ["ambientlightboxes", "fogboxes", "postprocess", "ppd", "pp_drawdists", "lightrigdefaults", "lightrig", "drawdists", "citylod"]
PARAM_SUFFIXES = [""] + ["_%02d" % i for i in range(2, 10)] + ["_b", "_c", "_d", "_v01", "_v02", "_v03", "_a", "_01"]


def r_params_families(ctx):
    """level archive `params/<prefix>[_<level>]_<time of day>[_nn|_b|_vnn].params` (exe `Params/AmbientLightBoxes_%s`, `FogBoxes_%s`,
    `PP_DrawDists_%s_%s`); the level token must belong to the archive's level."""
    st = "level params families"
    cands = 0
    for lv in LEVELS:
        arkh = {h for h, a in ctx.anon.items() if lv + ".ark" in a}
        for pre in PARAM_PREFIXES:
            for lt in [""] + SHORT.get(lv, [lv]):
                for tod in TODS:
                    for suf in PARAM_SUFFIXES:
                        p = "params/%s%s_%s%s.params" % (pre, "_" + lt if lt else "", tod, suf)
                        cands += 1
                        h = lib.h(p)
                        if h in arkh:
                            ctx.take(p, h, "J24 level params/<prefix>[_<level>]_<time of day>[_nn].params", st)
    ctx.close(st, cands, 200)


TEXT_EXT = {"txt", "xml", "params", "gfx", "lip", "csv", "tsv", "json", "dct", "deform", "entities", "triggers", "highlighttags",
            "gbx", "lights", "names", "dirlist", "hk", "powerplays", ""}
PKG_EXTS = [".model", ".shaderinst", ".shaders", ".fxc", ".textures", ".mcl", ".tex.crcs", ".streamtex", ".low.textures"]
_TOK = []


def text_tokens():
    """lower-cased [a-z0-9_] tokens seen at least twice in the extracted text files (named files and `_unnamed` ones) of the
    resident, seclusion, level and powerplay folders; out/preview and the stream folders are never read."""
    if _TOK:
        return _TOK
    rx = re.compile(r"[A-Za-z0-9_\-.]{2,80}")
    tok = collections.Counter()
    bases = ["out/resident", "out/seclusion"]
    bases += ["out/levels/" + d for d in sorted(os.listdir(ROOT + "/out/levels")) if "__" not in d]
    bases += ["out/" + d for d in sorted(os.listdir(ROOT + "/out")) if d.endswith("powerplays")]
    for base in bases:
        for dp, _, fn in os.walk(os.path.join(ROOT, base)):
            for f in fn:
                ext = f.rsplit(".", 1)[-1] if "." in f else ""
                p = os.path.join(dp, f)
                if ext not in TEXT_EXT or os.path.getsize(p) > 5_000_000:
                    continue
                for t in rx.findall(open(p, "rb").read().decode("latin1")):
                    t = t.strip(".-").lower()
                    for u in [t] + re.split(r"[.\-]", t):
                        if len(u) >= 2 and re.fullmatch(r"[a-z0-9_]+", u):
                            tok[u] += 1
    _TOK.extend(sorted(t for t, c in tok.items() if c >= 2))
    return _TOK


def readable_token(t):
    return len(t) >= 3 and re.search("[aeiou]", t) is not None and not re.fullmatch(r"[0-9a-f]{6,}", t) and not re.fullmatch(r"[0-9_]+", t)


def shape_hits(keys, toks, dirs, hs, ls, eh, el, shift=0):
    """{(dir, token): [(path, hash)]} for the candidates dir + token + package extension that hash into `keys` (+ shift)."""
    hits = {}
    for d in dirs:
        base = (lib.h(d) * P31[ls] + hs) & M
        v = ((base[:, None] * P31[el][None, :] + eh[None, :]) & M).astype(np.uint32).reshape(-1)
        i = np.searchsorted(keys, v)
        i[i >= len(keys)] = 0
        for k in np.nonzero(keys[i] == v)[0]:
            t, e = divmod(int(k), len(PKG_EXTS))
            hits.setdefault((d, toks[t]), []).append((d + toks[t] + PKG_EXTS[e], int(v[k]) if not shift else (int(v[k]) - shift) & M))
    return hits


def accepted(hits):
    """the two acceptance shapes: >= 10 stems hit in one directory, or one token hits in >= 3 directories."""
    per_dir = collections.Counter(d for d, _ in hits)
    per_tok = collections.defaultdict(set)
    for d, t in hits:
        per_tok[t].add(d)
    out = {}
    for (d, t), lst in hits.items():
        if per_dir[d] >= 10:
            out[(d, t)] = ("10 or more stems hit in the directory", lst)
        elif len(per_tok[t]) >= 3:
            out[(d, t)] = ("the same token hits in 3 or more directories", lst)
    return out


def r_text_stems(ctx):
    """token of the text files x directory holding a resolved package x package extension, accepted in two shapes; the same
    sweep against the entry hashes shifted by 0x9e3779b9 measures the false hits of each shape (W3 decoy)."""
    toks = [t for t in text_tokens() if readable_token(t)]
    dg = best_by(ctx.pg, lambda p: p.rsplit("/", 1)[0] + "/" if p.endswith(tuple(PKG_EXTS)) and "/" in p else None)
    dirs = sorted(dg)
    hs = np.array([lib.h(t) for t in toks], dtype=np.uint64)
    ls = np.array([len(t) for t in toks])
    eh = np.array([lib.h(e) for e in PKG_EXTS], dtype=np.uint64)
    el = np.array([len(e) for e in PKG_EXTS])
    real = accepted(shape_hits(ctx.keys, toks, dirs, hs, ls, eh, el))
    shifted = np.array(sorted((int(k) + SHIFT) & M for k in ctx.keys), dtype=np.uint32)
    decoy = accepted(shape_hits(shifted, toks, dirs, hs, ls, eh, el, SHIFT))
    cands = len(toks) * len(dirs) * len(PKG_EXTS)
    lam = len(toks) * len(PKG_EXTS) * len(ctx.anon) / 2**32
    p10 = 1 - sum(exp(-lam) * lam**i / factorial(i) for i in range(10))
    lt = len(dirs) * len(PKG_EXTS) * len(ctx.anon) / 2**32
    p3 = 1 - sum(exp(-lt) * lt**i / factorial(i) for i in range(3))
    for shape, bound in (("10 or more stems hit in the directory", p10 * len(dirs)), ("the same token hits in 3 or more directories", p3 * len(toks))):
        st = "text tokens as package stems (%s)" % shape
        for (d, t), (why, lst) in real.items():
            if why == shape:
                for p, h in lst:
                    ctx.take(p, h, "J24 text-file token as package stem (%s)" % shape, st, dg[d])
        nd = sum(len(lst) for (why, lst) in decoy.values() if why == shape)
        ctx.close(st, cands, 0, bound=bound, note="decoy run (entry hashes shifted by 0x9e3779b9): %d false rows" % nd)


RULES = [r_car_families, r_seclusion, r_takedown_cams, r_params_families, r_dir_basenames, r_text_stems, r_siblings, r_level_prefix]


def main():
    ctx = Ctx()
    print("anonymous", len(ctx.anon), file=sys.stderr)
    for r in RULES:
        r(ctx)
    for r in (r_dir_basenames, r_level_prefix, r_siblings):
        before = len(ctx.found)
        r(ctx)
        if len(ctx.found) == before:
            break
    return ctx


def write(ctx):
    out = ["hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives"]
    for h in sorted(ctx.found):
        p, m, g, st = ctx.found[h]
        if g == "C":
            continue
        arks = sorted(ctx.anon[h])
        t = ",".join(sorted(ctx.t.get(h, {"?"})))
        if g == "B":
            m += " [grade B: %s]" % ("rule bound" if ctx.stages[st][0] == "B" else "grade B parent row")
        out.append("\t".join([f"{h:08x}", p, lib.group(arks[0]), t, m, g, ",".join(arks)]))
    open(ROOT + "/analysis/ark-names-j24.tsv", "w").write("\n".join(out) + "\n")
    cnt = collections.Counter(v[3] for v in ctx.found.values() if v[2] != "C")
    with open(ROOT + "/analysis/ark-names-j24-stages.tsv", "w") as f:
        f.write("stage\tgrade\tnew\tcandidates\tchance_hits_bound\tnote\n")
        for n, (g, _, c, b, note) in ctx.stages.items():
            f.write(f"{n}\t{g}\t{cnt[n]}\t{c}\t{b:.6g}\t{note}\n")


if __name__ == "__main__":
    ctx = main()
    g = collections.Counter(v[2] for v in ctx.found.values())
    print("found", len(ctx.found), dict(g), "rows with a grade B parent", ctx.parent_b, file=sys.stderr)
    for n, (rg, _, c, b, note) in ctx.stages.items():
        print(rg, sum(1 for v in ctx.found.values() if v[3] == n), c, "%.3g" % b, n, note, file=sys.stderr)
    if "--write" in sys.argv:
        write(ctx)
