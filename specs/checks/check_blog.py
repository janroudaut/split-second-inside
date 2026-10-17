"""SPEC blog-1: every number quoted in docs/blog.md is backed by a check.

Each paragraph that cites `check_*.py` files must find each of its numbers as a literal in those files; the numbers of
the paragraphs that cite none are measured here. This is a literal match (a number that merely appears in a check is
accepted), so the per-figure checks remain the evidence; the pins below close the gaps.
"""
import glob
import json
import os
import re
from common import GAME, ROOT, arks, check, done


def numbers(para):
    para = re.sub(r"\]\([^)]*\)|`[^`]*`", "", para)
    return re.findall(r"(?<![\w.])\d[\d,]*(?:\.\d+)?", para)


blog = open(ROOT + "/docs/blog.md", encoding="utf-8").read()
paras = re.split(r"\n\s*\n", blog)
PINNED = {"16.0", "2,791"}  # measured below, not literal in the cited checks
gaps = []
for para in paras:
    cks = re.findall(r"`(check_\w+\.py)`", para)
    if not cks:
        continue
    for c in cks:
        if not os.path.exists(f"{ROOT}/specs/checks/{c}"):
            gaps.append((c, "missing file"))
    src = "".join(open(f"{ROOT}/specs/checks/{c}", encoding="utf-8").read() for c in cks if os.path.exists(f"{ROOT}/specs/checks/{c}"))
    gaps += [(para[:40], n) for n in numbers(para) if n not in PINNED and n.rstrip(",") not in src and n.replace(",", "") not in src]
check("every number of a paragraph citing checks appears in those checks", not gaps, gaps)

check("42 archives", len(arks()) == 42, len(arks()))
exe = os.path.getsize(GAME + "/SplitSecond.exe")
check("the 14 MB SplitSecond.exe (14,004,224 bytes)", exe == 14004224 and round(exe / 1e6) == 14, exe)
c17 = open(ROOT + "/specs/checks/check_chapters_0_15_16_17.py", encoding="utf-8").read()
check("1,271 shaders (CXF files), 931 the early note", "CXF count: 1,271" in c17 and "still say 931" in c17)
d = json.load(open(ROOT + "/analysis/camera-knowledge.json"))
check("2,791 camera data sections (check_camera_dataset.py recounts them)", d["sections"] == 2791 and "len(ids) == d[\"sections\"]" in open(ROOT + "/specs/checks/check_camera_dataset.py").read())
g = glob.glob(ROOT + "/out/**/ArtificialGravity.params", recursive=True) or glob.glob(ROOT + "/out/**/artificialgravity.params", recursive=True)
check("the shipped ArtificialGravity.params sets Gravity = 16.0", bool(g) and re.search(r"Gravity\D*16\.0", open(g[0], errors="replace").read()), g)
check("the blog quotes no mistake count (it was 165 and stale)", "165" not in blog)
done()
