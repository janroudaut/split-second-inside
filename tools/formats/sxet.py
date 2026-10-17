"""SXET: texture container. parse() reads the entry table; the DDS images are located by their magic.

  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0x00 | "SXET" | 0x0c | 0 | w3        |  w3 not interpreted
  +0x10 | n                              |  entry count
  +0x14 | 0x18 | 0 | 0 | 1 | w9 | 0     |  not interpreted
  +0x28 | entry x n, 0x40 bytes each     |
        |   +0 0 | +4 hash | +8 0x0000ffff | +0xc fmt (33 DXT1, 36 DXT4) | +0x10 faces (1; 6 for cube maps; 4..256 seen) | +0x14 mips | +0x18 width | +0x1c height | zeros
       +-------+-------+-------+-------+
  Embedded images: n DDS ("DDS ", header 124, DXT1/DXT4/uncompressed), entry j <-> image j when the counts agree.
  Streaming containers hold 2n entries for n images: entry 2j (small, embedded) and 2j+1 (large, in a .bin) share a hash.
"""
import struct
from fcommon import files

DDS_MAGIC = b'DDS \x7c\x00\x00\x00'
BLOCK = {b'DXT1': 8, b'DXT2': 16, b'DXT3': 16, b'DXT4': 16, b'DXT5': 16}


def parse(d):
    n, = struct.unpack_from('<I', d, 0x10)
    if d[:4] != b'SXET' or 0x28 + 0x40 * n > len(d):
        raise ValueError('sxet')
    ents = []
    for k in range(n):
        z, h, ff, fmt, one, mips, w, hh = struct.unpack_from('<8I', d, 0x28 + 0x40 * k)
        if z or ff != 0xFFFF:
            raise ValueError(f'entry {k}')
        ents.append(dict(hash=h, fmt=fmt, faces=one, mips=mips, width=w, height=hh))
    return dict(entries=ents, images=dds_offsets(d))


def dds_offsets(d):
    out, i = [], d.find(DDS_MAGIC)
    while i >= 0:
        out.append(i)
        i = d.find(DDS_MAGIC, i + 4)
    return out


def dds_levels(d, i):
    """(fourcc, [(w, h, offset, size) per mip of one face], end, faces) of the DDS at i; None for an unknown format.
    Uncompressed images (fourcc 0) use RGBBitCount / 8 bytes per pixel; cube maps (caps2 bit 0x200) store 6 faces."""
    h, w, mips = struct.unpack_from('<3I', d, i + 12)[0], struct.unpack_from('<I', d, i + 16)[0], struct.unpack_from('<I', d, i + 28)[0]
    cc = d[i + 84:i + 88]
    bits, caps2 = struct.unpack_from('<I', d, i + 88)[0], struct.unpack_from('<I', d, i + 112)[0]
    bs = BLOCK.get(cc)
    if not bs and not (cc == b'\0\0\0\0' and bits in (8, 16, 32)):
        return None
    o, lv, a, b = i + 128, [], w, h
    for _ in range(max(mips, 1)):
        s = max(1, (a + 3) // 4) * max(1, (b + 3) // 4) * bs if bs else a * b * bits // 8
        lv.append((a, b, o, s))
        o += s
        a, b = max(1, a // 2), max(1, b // 2)
    faces = 6 if caps2 & 0x200 else 1
    return cc, lv, i + 128 + faces * (o - i - 128), faces


if __name__ == '__main__':
    ok = n = 0
    for f in files('sxet'):
        d = open(f, 'rb').read()
        if len(d) < 0x40:
            continue
        p = parse(d)
        n += 1
        ok += len(p['images']) in (len(p['entries']), len(p['entries']) // 2)
    print('sxet', n, 'image count = n or n/2:', ok)
