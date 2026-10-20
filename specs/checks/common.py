"""Shared helpers for the spec checks: each check states a claim and measures it on the real data."""
import glob
import os
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GAME = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second"
SSARK = os.path.join(ROOT, "ssark/target/release/ssark")
OUT = os.path.join(ROOT, "out")
OUT_SKIP = tuple(os.path.join(OUT, d) for d in ("preview", "viewer"))  # static exports and viewer caches: copies of extracted files
_results = []


def check(claim, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + claim + (f"   [{detail}]" if detail else ""))
    _results.append(bool(ok))


def done():
    sys.exit(0 if all(_results) else 1)


def out_walk(top=OUT):
    """os.walk over extracted data, pruning out/preview and out/viewer."""
    for dp, dirs, fs in os.walk(top):
        dirs[:] = [d for d in dirs if os.path.join(dp, d) not in OUT_SKIP]
        yield dp, dirs, fs


def out_glob(pattern):
    """Recursive glob over extracted data, minus out/preview and out/viewer (pattern relative to out/ or absolute)."""
    if not os.path.isabs(pattern):
        pattern = os.path.join(OUT, pattern)
    return [f for f in glob.glob(pattern, recursive=True) if not f.startswith(tuple(s + os.sep for s in OUT_SKIP))]


def arks():
    return sorted(glob.glob(GAME + "/data/**/*.ark", recursive=True))


def u32s(buf, at, n):
    return struct.unpack_from(f"<{n}I", buf, at)


def hash_path(p):
    h = 0
    for c in p.encode():
        h = (h * 31 + c) & 0xFFFFFFFF
    return h


def lzss(src, size):
    """Okumura LZSS, 4096-byte ring zero-filled, write position starts at 4078."""
    ring, r, out, i = bytearray(4096), 4078, bytearray(), 0
    while i < len(src) and len(out) < size:
        flags = src[i]
        i += 1
        for b in range(8):
            if len(out) >= size or i >= len(src):
                break
            if flags >> b & 1:
                c = src[i]
                i += 1
                out.append(c)
                ring[r] = c
                r = (r + 1) & 4095
            else:
                if i + 1 >= len(src):
                    break
                pos, n = src[i] | (src[i + 1] & 0xF0) << 4, (src[i + 1] & 15) + 3
                i += 2
                for k in range(n):
                    c = ring[(pos + k) & 4095]
                    out.append(c)
                    ring[r] = c
                    r = (r + 1) & 4095
    return bytes(out)
