"""Format strings of the executable (archive|path with %s/%d slots) expanded with role vocabularies."""
import re

import lib
import vocab

TYPED_EXT = [".model.stream", ".model", ".shaderinst", ".shaders", ".fxc", ".textures"]
FMT = re.compile(r"(%[0-9.]*[sd])")


def numbers(spec):
    if spec.endswith("s"):
        return None
    w = re.search(r"[0-9]+", spec)
    width = int(w.group()) if w else 0
    n = 1000 if width >= 3 else 100
    return [str(i).zfill(width) for i in range(n)]


def role(pre, v):
    if pre.endswith("levels/"):
        return v["lev"]
    if pre.endswith("subtracks/"):
        return v["sub"]
    if pre.endswith("bodies/"):
        return v["veh"]
    return None


def expand(r, v, strs):
    tok = sorted(vocab.clean_tokens())
    small = sorted(set(v["lev"] + v["sub"] + v["veh"] + v["gm"] + v["rb"]))
    tmpl = set()
    for s in strs:
        s = s.split("|")[-1] if "|" in s else s
        s = s.replace("\\\\", "/").replace("\\", "/").lower()
        if FMT.search(s) and len(s) < 160 and "\n" not in s and re.fullmatch(r"[a-z0-9_./%\-]+", s):
            tmpl.add(s)
    done = 0
    for t in sorted(tmpl):
        segs = FMT.split(t)
        specs = segs[1::2]
        lits = segs[0::2]
        if not 1 <= len(specs) <= 4 or "/" not in t and not re.search(r"\.[a-z]+$", t):
            continue
        lists = []
        generic = 0
        for i, sp in enumerate(specs):
            nums = numbers(sp)
            if nums is not None:
                lists.append(nums)
                continue
            rl = role(lits[i], v)
            if rl is None:
                generic += 1
            lists.append(rl)
        for i, l in enumerate(lists):
            if l is None:
                lists[i] = tok if generic == 1 else small
        parts = []
        for i, l in enumerate(lists):
            parts += [[lits[i]], l]
        parts.append([lits[-1]])
        size = 1
        for p in parts:
            size *= len(p)
        if size > 4e8:
            continue
        ext = next((e for e in sorted(TYPED_EXT, key=len, reverse=True) if t.endswith(e)), "." + t.rsplit(".", 1)[-1] if "." in t.rsplit("/", 1)[-1] else "")
        r.cross("template " + t[:60], "auto", *parts, targets=r.targets_for(ext))
        done += 1
