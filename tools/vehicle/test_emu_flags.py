"""Self-test of the integer flags of emu.py against the host CPU (x86-64): each instruction is encoded as a register form, run once by the
interpreter and once natively in a throw-away mmap stub, and the registers and the flags the manual defines are compared.

    test_emu_flags.py [cases per instruction]   -> exit 1 on a difference; prints "skipped" when the host is not x86-64 Linux
"""
import ctypes
import mmap
import os
import platform
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from emu import Emu, Halt  # noqa: E402

CF, PF, AF, ZF, SF, OF = 1, 4, 0x10, 0x40, 0x80, 0x800
ALL = CF | PF | AF | ZF | SF | OF
LOGIC = ALL & ~AF
EDGES = [0, 1, 2, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFE, 0xFFFFFFFF, 0x0F, 0x10, 0x1F, 0x20]

PRO = bytes.fromhex("41 89 c9  41 51 9d  89 f8  89 f1")       # mov r9d,ecx; push r9; popfq; mov eax,edi; mov ecx,esi  (edx = arg 3)
EPI = bytes.fromhex("9c 41 5a  41 89 00  41 89 50 04  41 89 48 08  45 89 50 0c  c3")  # pushfq; pop r10; store eax, edx, ecx, flags; ret


class Stub:
    def __init__(self):
        self.mem = mmap.mmap(-1, 4096, prot=mmap.PROT_READ | mmap.PROT_WRITE | mmap.PROT_EXEC)
        self.addr = ctypes.addressof(ctypes.c_char.from_buffer(self.mem))
        self.fn = ctypes.CFUNCTYPE(None, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p)(self.addr)
        self.out = ctypes.create_string_buffer(16)

    def run(self, code, a, b, hi, fl):
        self.mem[:len(PRO) + len(code) + len(EPI)] = PRO + code + EPI
        self.fn(a, b, hi, fl, ctypes.addressof(self.out))
        return struct.unpack("<IIII", self.out.raw)       # eax, edx, ecx, flags


def sized(opc8, opc, w, tail=b""):
    pre = b"\x66" if w == 16 else b""
    return pre + bytes([opc8 if w == 8 else opc]) + tail


def cases():
    """(name, mask, code bytes for one width, widths, kind) with kind: plain, shift (count in ecx), mul, div."""
    out = []
    for n, base in (("add", 0), ("or", 8), ("adc", 0x10), ("sbb", 0x18), ("and", 0x20), ("sub", 0x28), ("xor", 0x30), ("cmp", 0x38)):
        out.append((n, LOGIC if n in ("or", "and", "xor") else ALL, lambda w, b=base: sized(b, b + 1, w, b"\xc8"), (8, 16, 32), "plain"))
    out.append(("test", LOGIC, lambda w: sized(0x84, 0x85, w, b"\xc8"), (8, 16, 32), "plain"))
    for n, k in (("not", 2), ("neg", 3)):
        out.append((n, 0 if n == "not" else ALL, lambda w, k=k: sized(0xF6, 0xF7, w, bytes([0xC0 | k << 3])), (8, 16, 32), "plain"))
    out.append(("inc", ALL, lambda w: sized(0xFE, 0xFF, w, b"\xc0"), (8, 16, 32), "plain"))
    out.append(("dec", ALL, lambda w: sized(0xFE, 0xFF, w, b"\xc8"), (8, 16, 32), "plain"))
    for n, k in (("rol", 0), ("ror", 1), ("rcl", 2), ("rcr", 3), ("shl", 4), ("shr", 5), ("sar", 7)):
        out.append((n, ALL, lambda w, k=k: sized(0xD2, 0xD3, w, bytes([0xC0 | k << 3])), (8, 16, 32), "shift"))
        out.append((n + "1", ALL, lambda w, k=k: sized(0xD0, 0xD1, w, bytes([0xC0 | k << 3])), (8, 16, 32), "shift1"))
    out.append(("imul1", CF | OF, lambda w: sized(0xF6, 0xF7, w, b"\xe9"), (8, 16, 32), "mul"))
    out.append(("mul1", CF | OF, lambda w: sized(0xF6, 0xF7, w, b"\xe1"), (8, 16, 32), "mul"))
    out.append(("imul2", CF | OF, lambda w: (b"\x66" if w == 16 else b"") + b"\x0f\xaf\xc1", (16, 32), "mul2"))
    out.append(("imul3", CF | OF, lambda w: (b"\x66" if w == 16 else b"") + b"\x69\xc1" + struct.pack("<h" if w == 16 else "<i", -1234), (16, 32), "mul2"))
    out.append(("imul3b", CF | OF, lambda w: (b"\x66" if w == 16 else b"") + b"\x6b\xc1\xf3", (16, 32), "mul2"))
    out.append(("div", 0, lambda w: sized(0xF6, 0xF7, w, b"\xf1"), (8, 16, 32), "div"))
    out.append(("idiv", 0, lambda w: sized(0xF6, 0xF7, w, b"\xf9"), (8, 16, 32), "div"))
    for n, op in (("bt", 0xA3), ("bts", 0xAB), ("btr", 0xB3), ("btc", 0xBB)):
        out.append((n, CF, lambda w, op=op: (b"\x66" if w == 16 else b"") + bytes([0x0F, op, 0xC8]), (16, 32), "plain"))
    for n, cc in (("o", 0), ("no", 1), ("b", 2), ("ae", 3), ("e", 4), ("ne", 5), ("be", 6), ("a", 7), ("s", 8), ("ns", 9), ("p", 10), ("np", 11),
                  ("l", 12), ("ge", 13), ("le", 14), ("g", 15)):
        out.append(("cmov" + n, ALL, lambda w, cc=cc: bytes([0x0F, 0x40 + cc, 0xC1]), (32,), "plain"))
        out.append(("set" + n, ALL, lambda w, cc=cc: bytes([0x0F, 0x90 + cc, 0xC0]), (8,), "plain"))
    out.append(("lahf", ALL, lambda w: b"\x9f", (32,), "plain"))
    out.append(("sahf", ALL, lambda w: b"\x9e", (32,), "plain"))
    return out


def interp(code, a, b, hi, fl):
    e = Emu()
    e.regs.update(eax=a, ecx=b, edx=hi)
    e.cf, e.pf, e.af, e.zf, e.sf, e.of = fl & 1, fl >> 2 & 1, fl >> 4 & 1, fl >> 6 & 1, fl >> 7 & 1, fl >> 11 & 1
    e.wb(0x10000000, code + b"\xc3")
    e.call(0x10000000)
    return e.regs["eax"], e.regs["edx"], e.regs["ecx"], e.eflags()


def main(n):
    if platform.machine() != "x86_64" or sys.platform != "linux":
        print("skipped: host is not x86-64 Linux")
        return 0
    rng = random.Random(42)
    stub = Stub()
    bad = tested = 0
    for name, mask, enc, widths, kind in cases():
        for w in widths:
            code = enc(w)
            for t in range(n):
                m = (1 << w) - 1
                pick = lambda: rng.choice(EDGES) if rng.random() < 0.5 else rng.getrandbits(32)
                a, b, hi = pick(), pick(), pick()
                fl = rng.choice([0, ALL, 2]) if t % 3 == 0 else rng.getrandbits(32) & ALL
                if kind in ("shift", "shift1"):
                    b = rng.choice([0, 1, 2, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, rng.getrandbits(8)]) if t % 2 else b & 0xFF
                    cnt = 1 if kind == "shift1" else b & 31
                    msk = mask if cnt == 0 else mask & ~AF
                    if cnt != 1:
                        msk &= ~OF
                    if cnt == 0:
                        msk = ALL
                    if name.startswith(("rol", "ror", "rcl", "rcr")) and cnt:
                        msk &= CF | OF
                    elif cnt > w and name[:3] in ("shl", "shr"):
                        msk &= ~CF
                elif kind == "div":
                    d = b & m
                    if d == 0:
                        continue
                    if w == 8:
                        num = a & 0xFFFF
                    else:
                        num = ((hi & m) << w) | (a & m)
                    sg = lambda v, k: v - (1 << k) if v >> (k - 1) else v
                    q = abs(sg(num, 2 * w)) // abs(sg(d, w)) if name == "idiv" else num // d
                    if (name == "idiv" and q >= 1 << (w - 1) + 0) or (name == "div" and q > m):
                        if not (name == "idiv" and q == 1 << (w - 1) and (sg(num, 2 * w) < 0) != (sg(d, w) < 0)):
                            continue
                    msk = 0
                else:
                    msk = mask
                if name in ("bt", "bts", "btr", "btc"):
                    b &= 0xFFFF if w == 16 else 0xFFFFFFFF
                hw = stub.run(code, a, b, hi, fl)
                try:
                    sw = interp(code, a, b, hi, fl)
                except Halt as ex:
                    print("HALT", name, w, ex)
                    bad += 1
                    continue
                tested += 1
                regs_ok = hw[:3] == sw[:3]
                fl_ok = (hw[3] ^ sw[3]) & (msk if msk else 0) == 0
                if name in ("lahf",):
                    fl_ok = True
                if name == "sahf":
                    fl_ok = (hw[3] ^ sw[3]) & ALL == 0
                if name == "not":
                    fl_ok = (hw[3] ^ sw[3]) & ALL == 0
                if kind == "div":
                    fl_ok = True
                if not (regs_ok and fl_ok):
                    bad += 1
                    if bad < 25:
                        print("DIFF %s/%d a=%#x b=%#x hi=%#x fl=%#x: hw eax=%#x edx=%#x fl=%#x, emu eax=%#x edx=%#x fl=%#x mask=%#x" % (
                            name, w, a, b, hi, fl, hw[0], hw[1], hw[3] & ALL, sw[0], sw[1], sw[3] & ALL, msk))
    print("%d cases, %d differences" % (tested, bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(int(sys.argv[1]) if len(sys.argv) > 1 else 60))
