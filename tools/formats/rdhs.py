"""RDHS: shader program descriptors (parameter schema, samplers, vertex inputs). parse() reads every byte (1274 files).

  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0x00 | "RDHS"                        |  magic
  +0x04 | 6                             |  version (read, not checked)
  +0x08 | nblocks                       |  u32
       +-------+-------+-------+-------+
        | str name                      |  block name, "0x..." / "1x..." .. "4x..." (variant digit)
        | "BRDH"                        |  header begin
        | 4 x group                     |  group: u32 n, u32 nvec, n x (u32 id, u32 count, str name)
        | 4 x sampler list              |  list: u32 n, n x (u32 slot, str name)
        | nin                           |  vertex input count
        | nin x input                   |  str name, u32 fmt, u32 usage (D3DDECLUSAGE), u32 index
        | "ERDH"                        |  header end
        | 2 x ("SRDS" 0 "ERDS")        |  sections, always empty in the corpus
       +-------+-------+-------+-------+
        | ... next block ...            |
        | "DNE\0"                       |  terminator
  Not interpreted: version value, group roles (inferred A/C = shared, B/D = per material), fmt codes.
"""
from fcommon import Reader, files
from irds import read_str


def read_params(r):
    n, nvec = r.u32(), r.u32()
    ents = []
    for _ in range(n):
        ident, cnt = r.u32(), r.u32()
        ents.append(dict(id=ident, count=cnt, name=read_str(r)))
    return dict(n=n, nvec=nvec, entries=ents)


def read_samplers(r):
    n = r.u32()
    ents = []
    for _ in range(n):
        slot = r.u32()
        ents.append(dict(slot=slot, name=read_str(r)))
    return ents


def read_block(r):
    b = dict(name=read_str(r))
    r.tag(b'BRDH')
    b['params'] = [read_params(r) for _ in range(4)]
    b['samplers'] = [read_samplers(r) for _ in range(4)]
    n = r.u32()
    b['inputs'] = []
    for _ in range(n):
        name = read_str(r)
        b['inputs'].append(dict(name=name, fmt=r.u32(), usage=r.u32(), index=r.u32()))
    r.tag(b'ERDH')
    b['sdrs'] = []
    for _ in range(2):
        r.tag(b'SRDS')
        b['sdrs'].append(r.u32())
        if b['sdrs'][-1]:
            raise ValueError(f'SRDS non vide {b["sdrs"][-1]} @{r.p:#x}')
        r.tag(b'ERDS')
    return b


def parse(data):
    r = Reader(data)
    r.tag(b'RDHS')
    ver, n = r.u32(), r.u32()
    blocks = [read_block(r) for _ in range(n)]
    r.tag(b'DNE\0')
    return dict(ver=ver, blocks=blocks, tail=data[r.p:])


def invariants(p):
    bad = 0
    for b in p['blocks']:
        bad += any(g['nvec'] != sum(e['count'] for e in g['entries']) for g in b['params'])
        bad += b['name'][1] != 'x'
    return bad


if __name__ == '__main__':
    ok = full = clean = nb = 0
    errs = {}
    fl = files('rdhs')
    for f in fl:
        try:
            p = parse(open(f, 'rb').read())
        except ValueError as e:
            errs.setdefault(str(e)[:40], []).append(f)
            continue
        ok += 1
        full += p['tail'] == b''
        clean += invariants(p) == 0
        nb += len(p['blocks'])
    print(f'analysés {ok}/{len(fl)}, octets tous consommés {full}, invariants respectés {clean}, blocs {nb}')
    for k, v in sorted(errs.items(), key=lambda x: -len(x[1]))[:15]:
        print(len(v), k, v[0])
