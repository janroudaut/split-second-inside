"""Read the original exe image by virtual address (read-only): from tools.ref.exe_read import rd, cstr."""
import json, os, struct
EXE = os.environ.get("SS_EXE", "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe")
_d = open(EXE, "rb").read()
_pe = struct.unpack_from("<I", _d, 0x3C)[0]
_n = struct.unpack_from("<H", _d, _pe + 6)[0]
_opt = struct.unpack_from("<H", _d, _pe + 20)[0]
_base = struct.unpack_from("<I", _d, _pe + 24 + 28)[0]
SECS = []
for _i in range(_n):
    _o = _pe + 24 + _opt + 40 * _i
    _vs, _va, _rs, _rp = struct.unpack_from("<IIII", _d, _o + 8)
    SECS.append((_va + _base, _vs, _rp, _rs))


def rd(a, n):
    for va, vs, rp, rs in SECS:
        if va <= a < va + vs:
            return _d[rp + a - va: rp + a - va + n]
    raise ValueError(hex(a))


def cstr(a, mx=80):
    return rd(a, mx).split(b"\0")[0].decode("latin1")


def u32(a):
    return struct.unpack("<I", rd(a, 4))[0]


def f32(a):
    return struct.unpack("<f", rd(a, 4))[0]
