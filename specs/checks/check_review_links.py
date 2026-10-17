"""SPEC review-1: the review chapters (docs/review/*.md) are consistent with each other and their links resolve.

Measured on the text and on analysis/calls.tsv:
  - every relative markdown link points to an existing file, and every #fragment to a heading of that file
  - every check_*.py named in a chapter exists; every check in specs/checks is listed in chapter 17
  - every chapter file is in the foreword map; the plan table has no unfinished chapter
  - the cross-chapter corrections of the editorial pass (zones of chapters 10 and 11 point to chapter 14;
    chapter 3 answers its open question on 0x410380)
"""
import glob
import os
import re

from common import ROOT, check, done

REV = os.path.join(ROOT, "docs/review")
CHECKS = os.path.join(ROOT, "specs/checks")
files = sorted(glob.glob(REV + "/*.md"))


def read(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def prose(text):
    return re.sub(r"^```.*?^```", "", text, flags=re.S | re.M)


def slug(h):
    h = re.sub(r"[`*]|\[([^\]]*)\]\([^)]*\)", r"\1", h).strip().lower()
    return re.sub(r"[^\w\- ]", "", h).replace(" ", "-")


def anchors(path):
    return {slug(m.group(2)) for m in re.finditer(r"^(#{1,6})\s+(.*)$", prose(read(path)), re.M)}


bad_files, bad_frag, n_links = [], [], 0
for p in files:
    for m in re.finditer(r"\]\(([^)\s]+)\)", prose(read(p))):
        t = m.group(1)
        if re.match(r"[a-z]+:", t):
            continue
        n_links += 1
        path, _, frag = t.partition("#")
        tgt = os.path.normpath(os.path.join(os.path.dirname(p), path)) if path else p
        if not os.path.exists(tgt):
            bad_files.append((os.path.basename(p), t))
        elif frag and tgt.endswith(".md") and frag.lower() not in anchors(tgt):
            bad_frag.append((os.path.basename(p), t))
check(f"all {n_links} relative links of docs/review resolve to a file", not bad_files, bad_files[:8])
check("all #fragments match a heading of the target", not bad_frag, bad_frag[:8])

named = set()
for p in files:
    named |= set(re.findall(r"check_[a-z0-9_]+\.py", read(p)))
missing = sorted(c for c in named if not os.path.exists(os.path.join(CHECKS, c)))
check(f"the {len(named)} checks named in the chapters exist", not missing, missing)

annex = read(os.path.join(REV, "17-annexes.md"))
unlisted = sorted(os.path.basename(c) for c in glob.glob(CHECKS + "/check_*.py") if os.path.basename(c) not in annex)
check("every check of specs/checks is listed in chapter 17", not unlisted, unlisted)

chapters = [os.path.basename(p) for p in files if re.match(r"\d\d-", os.path.basename(p)) and not p.endswith(("00-plan.md", "00-foreword.md"))]
fore, plan = read(os.path.join(REV, "00-foreword.md")), read(os.path.join(REV, "00-plan.md"))
check("every chapter file is linked from the foreword map", all(c in fore for c in chapters), [c for c in chapters if c not in fore])
check("the plan table has 18 chapter rows and none is still 'to investigate', 'ready' or 'partial'",
      len(re.findall(r"^\| \d+ \|", plan, re.M)) == 18 and not re.search(r"\| (to investigate|ready|partial) \|\s*$", plan, re.M))

c10, c11, c3 = (read(os.path.join(REV, n)) for n in ("10-interface.md", "11-network.md", "03-main-loop.md"))
check("chapter 10 qualifies its 66 % as the superseded wide zone and points to chapter 14",
      "(14-middleware.md" in c10 and "superseded" in c10.lower())
check("chapter 11 qualifies its four zones as overlapping, points to chapter 14, and gives the disjoint 790,187 bytes (476,415 Quazal + zlib, 313,772 studio)",
      "(14-middleware.md" in c11 and "overlap" in c11.lower() and "790,187" in c11 and 476415 + 313772 == 790187
      and "855,740 bytes = 10.7 % of `.text`**" not in c11)

edges = {tuple(l.split()) for l in read(os.path.join(ROOT, "analysis/calls.tsv")).splitlines()[1:] if l}
check("0x410380 (message pump) calls 0x40d920 (DirectInput Poll + GetDeviceState)", ("00410380", "0040d920") in edges)
check("chapter 3 strikes its open question on 0x410380 and says where the answer is",
      re.search(r"~~\*\*The content of `0x410380`\*\*[^\n]*~~ — answered", c3) is not None)
done()
