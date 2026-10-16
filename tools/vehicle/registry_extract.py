"""Extracts the tweak-variable schema of the 18 vehicle registrars called by FUN_008da2e0 from SplitSecond.exe.

usage: registry_extract.py > analysis/vehicle-registry-all.tsv   (static analysis of the file on disk only)
Each registrar is a thiscall(this = sub-block, ctx) that, per setting, calls 829dc0(name) then 487ae0(ctx, &field, min, max)
(scalar), 488620 (curve) or 82a080 (vector); 829f30 / 52f4a0 open / close a group.
"""
import re
import struct
import subprocess

EXE = "/mnt/c/Program Files (x86)/Disney Interactive Studios/Split Second/SplitSecond.exe"
BASE = 0x400000
# registrar -> (name, size to disassemble, [(sub-block offset in the vehicle struct, extra arg)])
REGISTRARS = {
    0x8e6830: (878, [(0xAC, None)]), 0x8e5130: (5810, [(0xCC, None)]), 0x8e3bc0: (3780, [(0x48C, None)]),
    0x8e3340: (1072, [(0x7D8, None)]), 0x8e29b0: (2046, [(0x910, 0), (0xAE0, 1)]), 0x8e1ed0: (1912, [(0xCB0, None)]),
    0x8e0130: (5960, [(0xEA0, None)]), 0x8df100: (2920, [(0x1120, None)]), 0x8ded40: (408, [(0x1200, None)]),
    0x8de980: (904, [(0x1210, None)]), 0x8dde80: (2521, [(0x12A0, None)]), 0x8dda10: (576, [(0x1378, None)]),
    0x8dd790: (400, [(0x13C4, None)]), 0x8dd3a0: (943, [(0x13D4, None)]), 0x8dd220: (331, [(0x143C, None)]),
    0x8dd000: (481, [(0x1448, None)]), 0x8dc800: (1850, [(0x1490, None)]),
}
KNOWN = {0x829DC0, 0x829F30, 0x52F4A0, 0x487A00, 0x487AE0, 0x488620, 0x488820, 0x52F3D0, 0x52F410, 0x52FAC0, 0x5792B0, 0x5793C0, 0x438B60, 0x82A080}

_data = open(EXE, "rb").read()
_pe = struct.unpack_from("<I", _data, 0x3C)[0]
_nsec = struct.unpack_from("<H", _data, _pe + 6)[0]
_opt = struct.unpack_from("<H", _data, _pe + 20)[0]
_secs = []
for i in range(_nsec):
    o = _pe + 24 + _opt + 40 * i
    vsz, va, rsz, raw = struct.unpack_from("<IIII", _data, o + 8)
    _secs.append((BASE + va, max(vsz, rsz), raw))


def foff(va):
    for s, sz, raw in _secs:
        if s <= va < s + sz:
            return raw + va - s
    return None


def f32(va):
    o = foff(va)
    return struct.unpack_from("<f", _data, o)[0] if o is not None else None


def cstr(va):
    o = foff(va)
    if o is None or not (0xB00000 <= va < 0xD80000):
        return None
    e = _data.find(b"\0", o, o + 120)
    s = _data[o:e] if e >= 0 else b""
    if all(32 <= c < 127 for c in s):
        return s.decode()
    return None


def fmt(v):
    if isinstance(v, int) and v > 0xFFFF:
        v = struct.unpack("<f", struct.pack("<I", v))[0]
    if isinstance(v, float):
        return ("%.6g" % v)
    return "" if v is None else str(v)


def disasm(start, size):
    out = subprocess.run(["objdump", "-d", "-M", "intel", f"--start-address={start}", f"--stop-address={start + size}", EXE],
                         capture_output=True, text=True).stdout
    for ln in out.splitlines():
        p = ln.split("\t")
        if len(p) >= 3:
            yield p[2].strip()


def num(s):
    return int(s, 16) if s.startswith(("0x", "-0x")) else int(s)


def run(start, size, loop_i=None, skip=()):
    base = ctx = None
    regoff, regval, xmm, stores, gstack = {}, {}, {}, {}, []
    tmp9 = set()
    last_str = cur = None
    cand = None
    st = None
    cols, events = [], []
    imm_str = None
    regesp, lastp = {}, None
    prev_cols = []
    delta, pending, fr = 0, 0, {}

    def path():
        return "/".join(map(str, gstack))

    for ins in disasm(start, size):
        m = re.match(r"(\w+)\s*(.*)", ins)
        if m is None:
            continue
        op, a = m.group(1), m.group(2)
        if ctx is None and op == "mov" and (mm := re.match(r"(e\w\w),DWORD PTR \[(?:ebp\+0x8|esp\+0x[0-9a-f]+)\]$", a)):
            ctx = mm.group(1)
            continue
        if base is None and op == "mov" and (mm := re.match(r"(e\w\w),ecx$", a)):
            base = mm.group(1)
            regoff[base] = 0
            continue
        if op == "lea":
            mm = re.match(r"(e\w\w),\[(e\w\w)(?:\+(e\w\w)\*(\d))?\+(0x[0-9a-f]+)\]$", a)
            m9 = re.match(r"(e\w\w),\[edi\+edi\*8\]$", a)
            me = re.match(r"(e\w\w),\[esp(?:\+(0x[0-9a-f]+))?\]$", a)
            if me:
                regesp[me.group(1)] = int(me.group(2) or "0", 16) - delta
            elif (mq := re.match(r"(e\w\w),", a)):
                regesp.pop(mq.group(1), None)
            if m9:
                tmp9.add(m9.group(1))
            elif mm:
                dst, src, idx, sc, disp = mm.groups()
                d = int(disp, 16)
                if idx == "edi" and loop_i is not None:
                    regoff[dst] = d + loop_i * int(sc)
                elif idx in tmp9 and loop_i is not None:
                    regoff[dst] = d + loop_i * 72
                elif src == "esp" or src == ctx:
                    regoff.pop(dst, None)
                elif idx is None:
                    regoff[dst] = (regoff[src] if src in regoff else 0) + d
                else:
                    regoff.pop(dst, None)
            elif (mm := re.match(r"(e\w\w),", a)):
                regoff.pop(mm.group(1), None)
        elif op == "mov" and (mm := re.match(r"(e\w\w),(.*)", a)):
            dst, src = mm.groups()
            regesp.pop(dst, None)
            if src == base:
                regoff[dst] = 0
            elif src == "edi" and loop_i is not None:
                regoff[dst] = loop_i
            elif re.match(r"DWORD PTR \[esp\+0x[0-9a-f]+\]$", src) and dst != ctx:
                regoff[dst] = 0
            elif dst != base:
                regoff.pop(dst, None)
            if re.match(r"(0x[0-9a-f]+|\d+)$", src):
                regval[dst] = num(src)
            else:
                regval.pop(dst, None)
        elif op == "mov" and (mm := re.match(r"DWORD PTR \[esp(?:\+(0x[0-9a-f]+))?\],(.*)$", a)):
            k = int(mm.group(1) or "0", 16)
            v = mm.group(2)
            stores[k] = fr[k - delta] = num(v) if re.match(r"(0x[0-9a-f]+|-?\d+)$", v) else regval.get(v)
        elif op == "add" and (mm := re.match(r"(e\w\w),(0x[0-9a-f]+)$", a)) and mm.group(1) in regoff:
            regoff[mm.group(1)] += int(mm.group(2), 16)
        elif op == "shl" and (mm := re.match(r"(e\w\w),(0x[0-9a-f]+|\d+)$", a)) and mm.group(1) in regoff:
            regoff[mm.group(1)] <<= num(mm.group(2))
        elif op == "push":
            delta += 4
            pending += 1
            imm_str = None
            if a.startswith("0x") or a.isdigit():
                v = num(a)
                if v not in skip and (s_ := cstr(v)) is not None:
                    last_str = imm_str = s_
            elif a in regoff:
                cand = regoff[a]
            if a in regesp:
                lastp = regesp[a]
        elif op == "pop":
            delta -= 4
        elif op in ("sub", "add") and (mm := re.match(r"esp,(0x[0-9a-f]+)$", a)):
            delta += int(mm.group(1), 16) * (1 if op == "sub" else -1)
            if op == "sub" and a == "esp,0x8":
                stores = {}
        elif op == "xorps":
            xmm[a.split(",")[0]] = 0.0
        elif op in ("movss", "movaps") and (mm := re.match(r"(xmm\d),DWORD PTR ds:(0x[0-9a-f]+)$", a)):
            xmm[mm.group(1)] = f32(int(mm.group(2), 16))
        elif op in ("movss", "movaps") and (mm := re.match(r"(xmm\d),(xmm\d)$", a)):
            xmm[mm.group(1)] = xmm.get(mm.group(2))
        elif op == "movss" and (mm := re.match(r"DWORD PTR \[esp(?:\+(0x[0-9a-f]+))?\],(xmm\d)$", a)):
            k = int(mm.group(1) or "0", 16)
            stores[k] = fr[k - delta] = xmm.get(mm.group(2))
        elif op == "fld" and (mm := re.match(r"DWORD PTR ds:(0x[0-9a-f]+)$", a)):
            st = f32(int(mm.group(1), 16))
        elif op == "fld1":
            st = 1.0
        elif op == "fldz":
            st = 0.0
        elif op == "fstp" and (mm := re.match(r"DWORD PTR \[esp(?:\+(0x[0-9a-f]+))?\]$", a)):
            k = int(mm.group(1) or "0", 16)
            stores[k] = fr[k - delta] = st
        elif op == "call":
            t = int(a, 16)
            if t not in (0x487A00, 0x487AE0, 0x488620, 0x488820, 0x438B60):
                delta -= 4 * pending
            pending = 0
            if t == 0x829F30:
                gstack.append(last_str)
            elif t == 0x52F4A0:
                if gstack:
                    gstack.pop()
            elif t == 0x829DC0:
                cur = last_str
                cand = None
            elif t == 0x52F3D0:
                cols.append(last_str)
            elif t == 0x487AE0:
                events.append(("float", path(), cur, cand, stores.get(0), stores.get(4), ""))
            elif t == 0x488620:
                v = [fr.get(lastp + 4 * i) for i in range(7)] if lastp is not None else [None] * 7
                cols = cols[-3:] + prev_cols[len(cols[-3:]):]
                prev_cols = cols
                ex = "cols=" + "|".join(map(str, cols)) + " v=" + ",".join(fmt(x) for x in v)
                events.append(("curve", path(), cur, cand, "", "", ex))
                cols, stores = [], {}
            elif t == 0x82A080:
                events.append(("vec3", path(), imm_str, cand, stores.get(0), stores.get(4), ""))
            elif t == 0x487B40:
                events.append(("bool", path(), cur, cand, "", "", ""))
    return events


def run_all(reg, size):
    if reg == 0x8E1ED0:
        out = run(reg, size, loop_i=0, skip=(0xC3A4BC,))
        out += [e for e in run(reg, size, loop_i=1, skip=(0xC3A4C8,)) if e[1].endswith("RearAxle")]
        return out
    return run(reg, size)


def table():
    yield "registrar\tvehicle_offset\tgroup\tname\tkind\tfield_offset\tmin\tmax\textra"
    for reg, (size, bases) in REGISTRARS.items():
        for vbase, arg in bases:
            skip = () if arg is None else ((0xC3A660,) if arg == 0 else (0xC3A654,))
            ev = run_all(reg, size) if reg == 0x8E1ED0 else run(reg, size, skip=skip)
            for kind, grp, name, off, lo, hi, extra in ev:
                if grp.endswith("/_"):
                    extra = "x12 materials, stride 8"
                yield "\t".join([f"{reg:#x}", f"{vbase:#x}" + ("" if arg is None else f"#{arg}"), grp, "" if name is None else str(name),
                                 kind, "" if off is None else f"{off:#x}", fmt(lo), fmt(hi), extra])


def main():
    print("\n".join(table()))


if __name__ == "__main__":
    main()
