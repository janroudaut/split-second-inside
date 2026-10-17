"""Code references to an address: refs.py 0xVA [...]  (every 4-byte occurrence of VA in .text/.rdata/.data)."""
import struct
import sys
from disasm import BASE, SECTIONS, load, f32, u32

if __name__ == "__main__":
    data = load()
    for arg in sys.argv[1:]:
        va = int(arg, 16)
        p = struct.pack("<I", va)
        out = []
        for name, rva, raw, size in SECTIONS:
            i = raw
            while True:
                i = data.find(p, i, raw + size)
                if i < 0:
                    break
                out.append((name, i + BASE))
                i += 1
        try:
            val = "f32=%g u32=0x%x" % (f32(data, va), u32(data, va))
        except ValueError:
            val = "bss"
        print("0x%x %s refs: %s" % (va, val, " ".join("%s:%x" % o for o in out)))
