"""Print the named fields of one particle class record. usage: dump.py FILE KIND_STRIDE NAME [--all]"""
import csv, struct, sys, os
F = list(csv.DictReader(open(os.path.join(os.path.dirname(__file__), "..", "..", "analysis", "particle-fields.tsv")), delimiter="\t"))
def records(path, stride=896):
    d = open(path, "rb").read()
    n = struct.unpack_from("<I", d, 0x10)[0]
    for k in range(n):
        r = d[0x20 + stride * k: 0x20 + stride * (k + 1)]
        yield r[0x2C0:0x2E0].split(b"\0")[0].decode(), r
if __name__ == "__main__":
    path, stride, name = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    for nm, r in records(path, stride):
        if nm.lower() != name.lower():
            continue
        for f in F:
            o = int(f["offset"], 16)
            t = f["type"]
            if t == "float": v = struct.unpack_from("<f", r, o)[0]
            elif t == "bool": v = r[o]
            else: v = struct.unpack_from("<I", r, o)[0]
            if t == "enum": v = f["labels"].split("|")[v] if v < len(f["labels"].split("|")) else v
            if "--all" in sys.argv or v not in (0, 0.0, "off", "None", "point", False):
                print(f"{o:#05x} {f['name']:34s} {v}")
