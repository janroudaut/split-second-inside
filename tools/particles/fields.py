"""Extract the particle class field table from the decompiled visitors of the exe (Ghidra output of DecompileList.java).
usage: fields.py DECOMPILED.c OUT.tsv   (functions 0xaeb670 base 0x10, 0xaeb090 base 0x2e0, 0xaed6b0 base 0x200)
Columns: struct_offset, name, type (float|bool|int|enum), min, max, enum labels."""
import re, struct, sys, os
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "ref"))
from exe_read import rd, cstr, u32, f32

BASES = {"00aeb670": 0x10, "00aeb090": 0x2E0, "00aed6b0": 0x200}


def num(tok):
    tok = tok.strip()
    m = re.fullmatch(r"_?DAT_([0-9a-f]{8})", tok)
    if m:
        return f32(int(m.group(1), 16))
    if tok.startswith("0x"):
        return struct.unpack("<f", struct.pack("<I", int(tok, 16)))[0]
    return float(tok)


def pidx(ref):
    k = re.search(r"param_3\[([^\]]+)\]", ref)
    if k:
        return idx(k.group(1))
    if "*param_3" in ref:
        return 0
    raise ValueError(ref)


def idx(tok):
    tok = tok.strip()
    return int(tok, 16) if tok.startswith("0x") else int(tok)


def enum_labels(sym):
    a = int(sym[-8:], 16)
    out = []
    for i in range(40):
        p = u32(a + 4 * i)
        if not (0xB9B000 <= p < 0xCF5000):
            break
        s = cstr(p)
        if not s or not s.isprintable():
            break
        out.append(s)
    return out


def name_of(tok):
    tok = tok.strip()
    if tok.startswith('"'):
        return tok.strip('"')
    return cstr(int(re.search(r"([0-9a-f]{8})$", tok).group(1), 16))


def main(src, dst):
    text = open(src).read()
    rows = []
    for part in re.split(r"// ==== ", text)[1:]:
        m = re.match(r"FUN_([0-9a-f]{8})", part)
        base = BASES.get(m.group(1)) if m else None
        if base is None:
            continue
        body = re.sub(r"\s+", " ", part)
        for c in re.finditer(r"\(\*\*\(code \*\*\)\(\*param_1 \+ (0x[0-9a-f]+)\)\) ?\(param_2, ?([^,]+),(.*?)\) ?;", body):
            slot, nm, rest = c.group(1), c.group(2), c.group(3)
            args = [a.strip() for a in re.split(r",(?![^\[]*\])", rest)]
            if slot == "0x24":
                lo, hi, ref = num(args[0]), num(args[1]), args[2]
                rows.append((base + 4 * pidx(ref), name_of(nm), "float", lo, hi, ""))
            elif slot == "0x10":
                k = re.search(r"param_3 \+ ([0-9a-fx]+)", args[0])
                rows.append((base + 4 * (idx(k.group(1)) if k else 0), name_of(nm), "bool", 0, 1, ""))
            elif slot == "0x20":
                rows.append((base + 4 * pidx(args[0]), name_of(nm), "float", "", "", ""))
        for c in re.finditer(r"FUN_00aef890\(param_1, ?param_2, ?([^,]+), ?([^,]+), ?&(\w+)\)", body):
            ref = c.group(2)
            off = base + 4 * pidx(ref)
            rows.append((off, name_of(c.group(1)), "enum", "", "", "|".join(enum_labels(c.group(3)))))
    rows.sort()
    with open(dst, "w") as f:
        f.write("offset\tname\ttype\tmin\tmax\tlabels\n")
        for r in rows:
            f.write(f"0x{r[0]:03x}\t{r[1]}\t{r[2]}\t{r[3]}\t{r[4]}\t{r[5]}\n")
    print(len(rows), "fields")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
