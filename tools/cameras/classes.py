"""Matches the Cameras/Data parameter signatures to the Tripod/Cameras *Data classes of SplitSecond.exe (static, from the file on disk).

A *Data vtable holds the tweak-variable setters (float, bool, string); each one forwards to a function comparing the
variable name with immediate string literals. The names reachable from the vtable slots (two call levels) are the class's parameters.
"""
import csv, collections, os, re, struct

ROOT = os.path.join(os.path.dirname(__file__), "..", "..")
EXE = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
# (va, size, raw offset, raw size) of .text, .rdata, .data
SECS = [(0x401000, 0x799F91, 0x1000, 0x79A000), (0xB9B000, 0x159837, 0x79B000, 0x15A000), (0xCF5000, 0xA793C, 0x8F5000, 0x70000)]
TEXT_END = 0x401000 + 0x799F91
# true/false: default literals; the other three: tokens of the shared curve reader (0x5792b0), not parameter names.
NOISE = {"true", "false", "Abscissa", "Curve", "Ordinate"}
IDENT = re.compile(rb"^[A-Za-z][A-Za-z0-9_.]{0,40}$")
_exe = None


def rd(va, n):
    global _exe
    _exe = _exe or open(EXE, "rb").read()
    for v, vs, rp, rs in SECS:
        if v <= va < v + min(vs, rs):
            return _exe[rp + va - v: rp + va - v + n]
    return b""


def u32(va):
    b = rd(va, 4)
    return struct.unpack("<I", b)[0] if len(b) == 4 else None


def tsv(name):
    return list(csv.reader(open(os.path.join(ROOT, "analysis", name)), delimiter="\t"))[1:]


def literal(va):
    if not 0xB9B000 <= va < 0xCF5000:
        return None
    s = rd(va, 48).split(b"\0")[0]
    return s.decode() if IDENT.match(s) else None


def literals(sizes, f):
    b = rd(f, min(sizes.get(f, 64), 600))
    out = set()
    for i in range(len(b) - 4):
        if b[i] == 0x68 or 0xB8 <= b[i] <= 0xBF or b[i] == 0xC7:
            s = literal(struct.unpack_from("<I", b, i + 1)[0])
            if s:
                out.add(s)
    return out


def class_table():
    """{class: (vtable, [slots], {parameter names})} for the *Data classes of the Tripod and Cameras namespaces."""
    sizes = {int(r[0], 16): int(r[2]) for r in tsv("functions.tsv") if re.fullmatch("[0-9a-f]+", r[0])}
    callees = collections.defaultdict(set)
    for r in tsv("calls.tsv"):
        if re.fullmatch("[0-9a-f]+", r[0]) and re.fullmatch("[0-9a-f]+", r[1]):
            callees[int(r[0], 16)].add(int(r[1], 16))

    def names(f, depth, seen):
        if f in seen:
            return set()
        seen.add(f)
        r = literals(sizes, f)
        if depth:
            for c in callees.get(f, ()):
                r |= names(c, depth - 1, seen)
        return r

    table = {}
    for l in open(os.path.join(ROOT, "analysis/rtti-all.txt")):
        p = l.split()
        m = re.match(r"\.\?AV(c\w+Data)@(Tripod|Cameras)@@", p[0]) if len(p) >= 4 else None
        if not m or m.group(1) in table:
            continue
        vt, slots = int(p[3], 16), []
        while (v := u32(vt + 4 * len(slots))) is not None and 0x401000 <= v < TEXT_END:
            slots.append(v)
        if slots:
            nm = set()
            for s in slots:
                nm |= names(s, 2, set())
            table[m.group(1)] = (vt, slots, nm - NOISE)
    return table


def match(signatures, table):
    """For each signature (set of names), the classes whose parameter set is exactly it."""
    return [sorted(c for c, (_, _, nm) in table.items() if nm == set(s)) for s in signatures]
