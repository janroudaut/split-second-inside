import glob, os, struct

OUT = os.path.join(os.path.dirname(__file__), '..', '..', 'out')
OUT = os.path.normpath(OUT)


def files(ext):
    return sorted(glob.glob(os.path.join(OUT, '**', '*.' + ext), recursive=True))


class Reader:
    def __init__(self, data, pos=0):
        self.d, self.p = data, pos

    def u32(self):
        v, = struct.unpack_from('<I', self.d, self.p)
        self.p += 4
        return v

    def f32(self):
        v, = struct.unpack_from('<f', self.d, self.p)
        self.p += 4
        return v

    def tag(self, t):
        if self.d[self.p:self.p + len(t)] != t:
            raise ValueError(f'tag {t!r} attendu @{self.p:#x}, vu {self.d[self.p:self.p+4]!r}')
        self.p += len(t)

    def bytes(self, n):
        if self.p + n > len(self.d):
            raise ValueError(f'lecture hors fichier @{self.p:#x}+{n}')
        b = self.d[self.p:self.p + n]
        self.p += n
        return b

    def eof(self):
        return self.p >= len(self.d)


def crc_name(s):
    """Engine string hash (exe 0xa37720): CRC-32, init 0xffffffff, no final xor, no case folding."""
    import zlib
    return zlib.crc32(s if isinstance(s, bytes) else s.encode()) ^ 0xFFFFFFFF
