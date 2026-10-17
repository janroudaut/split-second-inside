"""CXF: shader library, one block per shader name; each block holds a vertex and a pixel stage (docs/33).

  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0x00 | "CXF\\0"                       |  magic
  +0x04 | 2                             |  version
  +0x08 | word2                         |  unknown (262 distinct values over 1,280 files)
  +0x0c | nblocks                       |
       +-------+-------+-------+-------+
        | str name                      |  "0x%08x"; first character = device variant digit 0..4
        | stage x 2                     |  vertex, pixel
        | ...                           |
        | "DNE\\0"                       |
       +-------+-------+-------+-------+
  stage : u32 nconst, nconst x (str name, u32 kind, u32 register, u32 count), u32 size, size bytes of D3D9 SM3 bytecode
          kind 2 = float4 constant, 3 = sampler. str = u32 length (NUL included), bytes, length % 4 zero bytes.
  The bytecode carries a CTAB (D3D9 constant table): ctab() reads it.
"""
import struct
from fcommon import Reader, files
from irds import read_str


def read_stage(r):
    n = r.u32()
    consts = [dict(name=read_str(r), kind=r.u32(), register=r.u32(), count=r.u32()) for _ in range(n)]
    size = r.u32()
    return dict(consts=consts, code=r.bytes(size))


def parse(data):
    r = Reader(data)
    r.tag(b'CXF\0')
    ver, word2, n = r.u32(), r.u32(), r.u32()
    if ver != 2:
        raise ValueError(f'version {ver}')
    blocks = [dict(name=read_str(r), vs=read_stage(r), ps=read_stage(r)) for _ in range(n)]
    r.tag(b'DNE\0')
    if not r.eof():
        raise ValueError('trailing bytes')
    return dict(word2=word2, blocks=blocks)


def ctab(code):
    """(name, register set, register index, register count) of the D3D9 constant table inside a bytecode, or []."""
    i = code.find(b'CTAB')
    if i < 0:
        return []
    ncon, cinfo = struct.unpack_from('<2I', code, i + 16)
    out = []
    for k in range(ncon):
        name_off, rset, ridx, rcnt = struct.unpack_from('<IHHH', code, i + 4 + cinfo + 20 * k)
        a = i + 4 + name_off
        out.append((code[a:code.index(b'\0', a)].decode('latin1'), rset, ridx, rcnt))
    return out


if __name__ == '__main__':
    fl = files('cxf')
    blocks = sum(len(parse(open(f, 'rb').read())['blocks']) for f in fl)
    print(f'{len(fl)} files, {blocks} blocks')
