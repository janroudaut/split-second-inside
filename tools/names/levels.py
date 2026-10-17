"""Names of level data recovered from the exe's format strings (docs/34 section 2): writes analysis/ark-names-levels.tsv.

Every row is accepted only because the hash of the candidate path equals the hash of an entry of the expected archive
and the entry content has the expected kind (grade A: one targeted rule, one hash). The table is separate from
`ark-names.tsv` on purpose: rows that contradict an existing row are listed on stderr and stay out of the file, the
supervisor decides on the merge.

usage: python3 tools/names/levels.py [--no-write]
"""
import collections
import csv
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "specs/checks"))
import levelark as la  # noqa: E402
from common import hash_path  # noqa: E402

L = la.LEVELS
SUBS = la.SUBS


def kind(b):
    if b[:4] == b"ENTS":
        return "ents"
    if b[:8] == bytes.fromhex("57e0e05710c0c010"):
        return "w57"
    if b[:4] == b"SXET":
        return "sxet"
    if b[:4] == b"IRDS":
        return "irds"
    if b[:4] == b"RDHS":
        return "rdhs"
    if b[:4] == b"CXF\0":
        return "cxf"
    if b[:4] == bytes.fromhex("01000800"):
        return "r0108"
    if all(c in (9, 10, 13) or 32 <= c < 127 for c in b[:16]):
        return "txt"
    return "bin"


RULES = [  # (rule, archive key, template, kinds accepted)
    ("sectorinfo", "main", "sectors/{l}.sectorinfo", {"bin"}),
    ("hkcoll", "main", "physics/{l}.hkcoll", {"w57"}),
    ("hkrbxs", "main", "physics/{l}.hkrbxs", {"w57"}),
    ("tl_hkcoll", "main", "subtracks/{s}/tl.hkcoll", {"w57"}),
    ("hkpps", "main", "subtracks/{s}/{l}.hkpps", {"w57"}),
    ("hkrbs", "main", "subtracks/{s}/{l}.hkrbs", {"w57"}),
    ("entities", "main", "subtracks/{s}/{l}.entities", {"ents"}),
    ("triggers", "main", "subtracks/{s}/{l}.triggers", {"txt"}),
    ("visibility", "main", "subtracks/{s}/sectorvisibility.xml", {"txt"}),
    ("tl_xml", "main", "subtracks/{s}/tl.xml", {"txt"}),
    ("track.lip", "main", "event/racing/tracklogic/{s}/track.lip", {"bin"}),
    ("track.linkorigins", "main", "event/racing/tracklogic/{s}/track.linkorigins", {"bin"}),
    ("track.checkpoints", "main", "event/racing/tracklogic/{s}/track.checkpoints", {"bin"}),
    ("track.logicinfo", "main", "event/racing/tracklogic/{s}/track.logicinfo", {"bin"}),
    ("track.nis", "main", "event/racing/tracklogic/{s}/track.nis", {"bin", "txt"}),
    ("lightrig", "main", "lightrigs/{r}/{r}.gbx", {"bin", "txt"}),
    ("fogboxes", "main", "params/fogboxes_{r}.params", {"txt"}),
    ("ambientlightboxes", "main", "params/ambientlightboxes_{r}.params", {"txt"}),
    ("pp_drawdists_sub", "main", "params/pp_drawdists_{l}_{s}.params", {"txt"}),
    ("powerplaydrawdists", "main", "params/powerplaydrawdists.params", {"txt"}),
    ("physicsobjectsdrawdistanceboxes", "main", "params/physicsobjectsdrawdistanceboxes.params", {"txt"}),
    ("highlighttags", "main", "{l}.highlighttags", {"txt"}),
    ("moving_assets", "main", "moving_assets.xml", {"txt"}),
    ("citylod", "main", "params/citylod.params", {"txt"}),
    ("pp_info", "pp", "environments/levels/{l}/{l}_powerplayinfo.dat", {"bin"}),
    ("pp_list", "pp", "environments/levels/{l}/subtracks/{s}/{l}.powerplays", {"txt"}),
    ("pp_collision_tl", "pp", "environments/levels/{l}/{l}_collision_tl.xml", {"txt"}),
    ("pp_moving_assets", "pp", "environments/levels/{l}/moving_assets.xml", {"txt"}),
]


def rigs():
    res = la.Ark(la.DATA + "/resident.ark")
    t = res.get("environments/subtracklightrigs.txt").decode()
    return sorted({ln.split(":")[2].strip().lower() for ln in t.splitlines() if ln.count(":") == 2})


def main():
    old = {}
    with open(ROOT + "/analysis/ark-names.tsv") as f:
        for r in csv.DictReader(f, delimiter="\t"):
            old.setdefault(int(r["hash"], 16), []).append(r)
    arks = {l: la.level_arks(l) for l in L}
    rows = {}  # (hash, archive file name) -> row
    for rule, arch, tmpl, kinds in RULES:
        for l in L:
            for s in (SUBS if "{s}" in tmpl else [""]):
                for r in (rigs() if "{r}" in tmpl else [""]):
                    p = tmpl.format(l=l, s=s, r=r)
                    ark = arks[l][arch]
                    if not ark.has(p):
                        continue
                    b = ark.get(p)
                    k = kind(b)
                    if k not in kinds:
                        print(f"REJECT kind {p} {k}", file=sys.stderr)
                        continue
                    if arch == "pp":
                        names = [os.path.basename(a.path) for a in ark.arks if hash_path(p) in a.entries]
                        group = "powerplays"
                    else:
                        names = [f"{l}.ark"]
                        group = "level"
                    rows[(hash_path(p), p)] = (hash_path(p), p, group, k, "level rule " + rule, "A", ",".join(names))
    # streamed textures: <level>.streamtex.NNN in the stream archives
    for l in L:
        st = arks[l]["stream"]
        i = 0
        while st.has(f"{l}.streamtex.{i:03d}"):
            p = f"{l}.streamtex.{i:03d}"
            rows[(hash_path(p), p)] = (hash_path(p), p, "stream", "bin", "level rule streamtex", "A", f"{l}.stream.ark")
            i += 1
    # timelines named by the powerplay definitions
    pp = la.powerplays()
    seen = set()
    for l in L:
        for s in SUBS:
            d = pp.get(f"environments/levels/{l}/subtracks/{s}/{l}.powerplays")
            if not d:
                continue
            for m in re.finditer(rb'<Timeline name="([^"]+)"', d):
                p = m.group(1).decode().replace("\\", "/").lower()
                if p in seen:
                    continue
                seen.add(p)
                if pp.has(p):
                    names = [os.path.basename(a.path) for a in pp.arks if hash_path(p) in a.entries]
                    rows[(hash_path(p), p)] = (hash_path(p), p, "powerplays", "txt", "level rule timeline name in .powerplays", "A", ",".join(names))
    out = []
    stats = collections.Counter()
    for (h, p), row in sorted(rows.items(), key=lambda kv: (kv[0][0], kv[0][1])):
        prev = old.get(h)
        if prev is None:
            stats["new"] += 1
            out.append(row)
        elif any(r["path"] == p for r in prev):
            stats["already_known"] += 1
        else:
            stats["conflict"] += 1
            print(f"CONFLICT {h:08x} new={p} existing={[r['path'] + ' (' + r['grade'] + ')' for r in prev]}", file=sys.stderr)
    print(dict(stats), file=sys.stderr)
    if "--no-write" not in sys.argv:
        with open(ROOT + "/analysis/ark-names-levels.tsv", "w") as f:
            f.write("hash\tpath\tgroup\ttype\tmethod\tgrade\tarchives\n")
            for h, p, g, k, m, gr, a in out:
                f.write(f"{h:08x}\t{p}\t{g}\t{k}\t{m}\t{gr}\t{a}\n")
        print(f"wrote {len(out)} rows", file=sys.stderr)


if __name__ == "__main__":
    main()
