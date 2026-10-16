"""IRDS: material instances (shader parameter values). Documents only what parse() reads (all of it, verified on 3899 files).

  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0x00 | "IRDS"                        |  magic
  +0x04 | 8                             |  constant (meaning unknown)
  +0x08 | "SSNI"                        |  records begin
  +0x0c | nrec                          |  u32 record count
       +-------+-------+-------+-------+
  +0x10 | key                           |  u32 record id (referenced by r0108 material keys)
        | str "unnamed"                 |  str = u32 len (NUL included), bytes, len%4 zero bytes
        | str "0x%08x"                  |  name of the RDHS block (shader program)
        | n0                            |  vertex-shader params
        | nvec0                         |  total vec4 count of group 0 (sum of param counts)
        | n0 x param                    |  param: str name, u32 2, u32 id, u32 count (1|2), 4*count f32
        | n1, nvec1, n1 x param         |  pixel-shader params, same layout
        | 0                             |  always 0 (read, checked by invariants())
        | nsamp                         |  sampler count
        | nsamp x sampler               |  str name, u32 3, u32 slot (10..15), u32 texture hash,
        |                               |  u32 8, 8 x (u32 state, u32 value)
       +-------+-------+-------+-------+
        | "ESNI"                        |  records end
        | "PAMS" ver=1 n [nsub]         |  optional SMAP: n x (u32 key, nsub x u32 variant key)
       +-------+-------+-------+-------+
  Not interpreted: the constant 8, the sampler state semantics (see doc 17), SMAP meaning (inferred).
"""
import struct, sys
from fcommon import Reader, files


def read_str(r):
    n = r.u32()
    if not 1 <= n <= 4096:
        raise ValueError(f'longueur de chaîne {n} @{r.p:#x}')
    b = r.bytes(n + n % 4)
    if b[n - 1] != 0 or any(b[n:]):
        raise ValueError(f'chaîne mal terminée @{r.p:#x}')
    return b[:n - 1].decode('latin-1')


def read_entry(r):
    name = read_str(r)
    typ = r.u32()
    if typ == 2:
        ident, count = r.u32(), r.u32()
        vals = tuple(r.f32() for _ in range(4 * count))
        return dict(name=name, type=2, id=ident, count=count, value=vals)
    if typ == 3:
        slot, tex, n = r.u32(), r.u32(), r.u32()
        states = [(r.u32(), r.u32()) for _ in range(n)]
        return dict(name=name, type=3, slot=slot, texture=tex, states=states)
    raise ValueError(f'type d\'entrée {typ} @{r.p:#x}')


def read_group(r):
    n, m = r.u32(), r.u32()
    return (n, m)


def read_record(r):
    rec = dict(key=r.u32(), cls=read_str(r), name=read_str(r))
    n, rec['g0n'] = r.u32(), r.u32()
    rec['g0'] = [read_entry(r) for _ in range(n)]
    n, rec['g1n'] = r.u32(), r.u32()
    rec['g1'] = [read_entry(r) for _ in range(n)]
    a, b = r.u32(), r.u32()
    rec['g2a'] = a
    rec['g2'] = [read_entry(r) for _ in range(b)]
    return rec


def parse(data):
    r = Reader(data)
    r.tag(b'IRDS')
    hdr = r.u32()
    r.tag(b'SSNI')
    n = r.u32()
    recs = [read_record(r) for _ in range(n)]
    r.tag(b'ESNI')
    smap = None
    if not r.eof():
        r.tag(b'PAMS')
        ver, n = r.u32(), r.u32()
        nsub = r.u32() if n else 0
        smap = dict(version=ver, nsub=nsub, entries=[(r.u32(), [r.u32() for _ in range(nsub)]) for _ in range(n)])
    return dict(hdr=hdr, records=recs, smap=smap, tail=data[r.p:])


def invariants(p):
    """Properties checked on every record (see doc 17); returns the number of deviations."""
    bad = 0
    for r in p['records']:
        bad += r['g0n'] != sum(e['count'] for e in r['g0'])
        bad += r['g1n'] != sum(e['count'] for e in r['g1'])
        bad += r['g2a'] != 0
        bad += any(len(e['states']) != 8 for e in r['g2'])
    return bad


if __name__ == '__main__':
    ok = full = clean = 0
    errs = {}
    fl = files('irds')
    for f in fl:
        try:
            p = parse(open(f, 'rb').read())
        except ValueError as e:
            errs.setdefault(str(e)[:50], []).append(f)
            continue
        ok += 1
        full += p['tail'] == b''
        clean += invariants(p) == 0
    print(f'analysés {ok}/{len(fl)}, octets tous consommés {full}, invariants respectés {clean}')
    for k, v in sorted(errs.items(), key=lambda x: -len(x[1]))[:15]:
        print(len(v), k, v[0])
