"""SPEC post-4: every number of docs/post-4-visualization.md is backed, and the rabbit-hole figures are recomputed from the built graph.

The relation-graph figures come from out/preview/docs/graph.json (build_hub.py); the viewer figures must be literals of docs/50, whose own
check (check_viewer.py) measures them; the offline size is read from out/preview/offline.json.
"""
import json
import re
from common import ROOT, check, done

post = open(ROOT + "/docs/post-4-visualization.md", encoding="utf-8").read()
src = "".join(open(f"{ROOT}/docs/{n}.md", encoding="utf-8").read() for n in ("50-data-viewer", "post-2-data", "post-3-method", "blog"))
try:
    g = json.load(open(ROOT + "/out/preview/docs/graph.json"))
    ctx = json.load(open(ROOT + "/out/preview/docs/graph-ctx.json"))
    off = json.load(open(ROOT + "/out/preview/offline.json"))
except OSError as e:
    g = ctx = off = None
    check("the preview is built (python3 tools/preview/build_hub.py)", False, e)

if g:
    computed = {
        "73": len(g["pages"]), "275": len(g["subjects"]), "1,374": len(g["edges"]),
        "1,231": sum(len(v) for s in ctx.values() for v in s.values()),
    }
    check("the graph figures quoted in the post equal the built graph", all(f"{n} " in post and int(n.replace(",", "")) == v for n, v in computed.items()), computed)
    mb = off["bytes"] / 1048576
    check("the offline copy is about 13 MB", 12 <= mb < 14 and "13 MB" in post, round(mb, 1))
    check("the panel keeps at most six subjects per note", "out.length === 6" in open(ROOT + "/tools/preview/assets/docs-trail.js", encoding="utf-8").read() and "at most six subjects" in post)

body = "\n".join(l for l in post.splitlines() if not l.startswith("#") and not l.startswith("*Part") and "lvl" not in l)
body = re.sub(r"\]\([^)]*\)|`[^`]*`|\*\*\[[a-z?]+\]\*\*", "", body)
FREE = {"2010", "1989", "1998", "20", "64", "13"}
nums = {n for n in re.findall(r"(?<![\w.])\d[\d,]*(?:\.\d+)?%?", body)} - FREE
known = set(computed) if g else set()
gaps = sorted(n for n in nums if n.rstrip("%") not in src and n.rstrip(",") not in src and n not in known and not re.fullmatch(r"[1-9]", n))
check("every other number of the post is a literal of note 50 or the posts", not gaps, gaps)
check("the viewer figures of note 50 that the post quotes are still there", all(x in src for x in ("5,501", "43,079 / 43,079", "317,251 / 317,767", "8,875 / 50,420", "31.8 MB", "20 px")))
for a in ("tools/preview/crawl_anchors.mjs", "docs/50-data-viewer.md", "docs/07-ghidra-confirms-lzss.md", "docs/03-names-and-hashes.md", "docs/02-ark-format.md"):
    import os
    check(f"{a} exists", os.path.exists(f"{ROOT}/{a}"))
done()
