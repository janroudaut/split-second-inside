"""Builds analysis/{bonnet,bumper}-camera-registry.tsv: every setting of cBonnetCameraData / cBumperCameraData with offset, kind and range.

usage: bb_registry.py [--check] [-v]

Source: the registrars (slot 5 of the data vtables 0xc5b3a8 / 0xc5b1ac: 0xa8e220 / 0xa8aac0) read from the executable on disk, plus the two
shared sub-registrars they call (VerticalFov 0xaaf800, SpeedShake 0xaaf3e0). The row extraction is the one of chase_registry.py, extended
with the integer registrar 0x422130 (name, ptr, min, max) and with the group path as the code builds it: 0x56e830 pushes a group name
(the first push is the root), 0x52f4a0 pops. The group of a row is that exact path; `idx` is the order number of the shipped file
entry with the same path and leaf ("-" when no shipped file carries it: the setting then keeps its constructor default,
analysis/*-camera-defaults.tsv). Ranges are the code's. A shipped entry the registrar never registers is dead data (the files of the game
come from several generations of the tool).
"""
import csv
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import chase_registry as C  # noqa: E402

ROOT = C.ROOT
UNN = os.path.join(ROOT, "out/resident/_unnamed")
CLASSES = {
    "bonnet": dict(main=(0xA8E220, 11040), files="5935e29d cf07854f 23cb8fd1".split()),
    "bumper": dict(main=(0xA8AAC0, 7581), files="4d5b883d f219ddbb 8c913269 b26cdc03 088c4cbd f03b272f".split()),
}
SUBS = {0xAAF800: (827, "ebp"), 0xAAF3E0: (1054, "edi")}
SUBKIND = {r["leaf"]: r["kind"] for r in csv.DictReader(open(os.path.join(ROOT, "analysis/chase-camera-registry.tsv")), delimiter="\t") if r["group"] in ("VerticalFov", "Shake/SpeedShake")}


def out_path(k):
    return os.path.join(ROOT, "analysis/%s-camera-registry.tsv" % k)


def file_idx(hashes):
    """{(group path, leaf): idx} over the shipped files of the class (companion entries of curves excluded)."""
    out = {}
    for h in hashes:
        g = None
        for ln in open(os.path.join(UNN, h + ".txt")).read().splitlines():
            m = re.match(r"/\w+Cameras/[^/]+\.params/(.*):$", ln)
            if m:
                g = m.group(1)
                continue
            m = re.match(r"\t'(\d+);(.*?)' = ", ln)
            if m:
                out.setdefault((g, m.group(2)), m.group(1))
    return out


def walk(ins, base, start_path=(), sub_ok=True):
    """[(group path, leaf, offset or None, kind, min, max)] in code order, plus [(sub address, this offset, group path)]."""
    leas = lambda win: [int(m.group(1), 16) for _, op, a in win if op == "lea" and (m := re.match(r"e\w\w, \[%s \+ (0x[0-9a-f]+)\]$" % base, a))]
    last, prev, depth, path, rows, subs = None, 0, 0, list(start_path), [], []
    for i, (va, op, a) in enumerate(ins):
        if op == "push" and a.startswith("0x") and 0xB00000 <= int(a, 16) < 0xD80000 and C.cstr(int(a, 16)):
            last = C.cstr(int(a, 16))
        if op != "call":
            continue
        if a == "0x56e830":
            depth += 1
            if depth > 1 or start_path:
                path.append(last)
        elif a in ("0x52f4a0", "0x422090"):
            if len(path) > len(start_path):
                path.pop()
            depth -= 1
        elif a in ("0x41f880", "0x4220d0"):
            if a == "0x41f880":
                j = i + 1
                while ins[j][2] not in C.REG and j < i + 60:
                    j += 1
                win, kind = ins[i + 1:j + 1], C.REG.get(ins[j][2])
                off = leas(win) or leas(ins[prev:i])[-1:]
                kind = "bool" if kind == "i" else kind
            else:
                win, kind = ins[prev:i + 1], "f"
                off = leas(win)[-1:]
            r = C.ranges(win)
            rows.append(("/".join(path), last, off[0] if off else None, kind, r.get("min"), r.get("max")))
        elif a == "0x422130":
            w = ins[max(0, i - 8):i]
            off = leas(w) + [int(m.group(1), 16) for _, o, x in w if o == "add" and (m := re.match(r"%s, (0x[0-9a-f]+)$" % base, x))]
            imm = [int(x, 0) for _, o, x in w if o == "push" and re.fullmatch(r"(0x[0-9a-f]+|\d+)", x) and int(x, 0) < 0x10000]
            rows.append(("/".join(path), last, off[-1] if off else None, "int", float(imm[-1]) if len(imm) > 1 else 1.0, float(imm[0])))
        elif int(a, 16) in SUBS if re.fullmatch(r"0x[0-9a-f]+", a) else False:
            subs.append((int(a, 16), leas(ins[max(0, i - 6):i])[-1], "/".join(path)))
        prev = i
    return rows, subs


def build(k):
    cfg = CLASSES[k]
    idx = file_idx(cfg["files"])
    ms, n = cfg["main"]
    rows, subs = walk(C.listing(ms, ms + n), "esi")
    for addr, base, grp in subs:
        size, reg = SUBS[addr]
        sub_rows, _ = walk(C.listing(addr, addr + size), reg)
        prev = None
        for _, leaf, off, kind, mn, mx in sub_rows:
            kind = SUBKIND.get(leaf, kind)
            o = base + off if off is not None else (prev[0] + (0x48 if prev[1] == "curve" else 4) if prev else base)
            prev = (o, kind)
            rows.append((grp, leaf, o, kind, mn, mx))
    out, prev = [], None
    for g, leaf, off, kind, mn, mx in rows:
        if off is None:
            off = prev + 4
        prev = off
        out.append((g, idx.get((g, leaf), "-"), leaf, off, "float" if kind == "f" else kind, mn, mx))
    out.sort(key=lambda r: r[3])
    return out


def text(rows):
    f = lambda v: "None" if v is None else "%.7g" % v
    out = ["group\tidx\tleaf\toffset\tkind\tmin\tmax"]
    for g, i, leaf, off, kind, mn, mx in rows:
        out.append("\t".join([g, i, leaf, "0x%x" % off, kind, f(mn) if kind not in ("curve", "bool") else "None", f(mx) if kind not in ("curve", "bool") else "None"]))
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    bad = False
    for k in CLASSES:
        rows = build(k)
        t = text(rows)
        if "-v" in sys.argv:
            print(k, "rows:", len(rows), "without a shipped entry:", [(r[0], r[2]) for r in rows if r[1] == "-"])
        if "--check" in sys.argv:
            if open(out_path(k)).read() != t:
                print(out_path(k), "differs from the extraction")
                bad = True
        else:
            open(out_path(k), "w").write(t)
    sys.exit(1 if bad else 0)
