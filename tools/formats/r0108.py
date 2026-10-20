"""r0108: model (mesh split in parts). Documents what parse() reads: variant A on 11385 files, variant B (parse(d, True)) on 961.

  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0x00 | 0x00080001                    |  magic/version
  +0x04 | 0x10                          |  16 for variant A (other values = variant B, not parsed)
  +0x08 | 0 | 0                         |  not read
  +0x10 | 0 | 0                         |  not read
  +0x18 | ndecl                         |  vertex declaration count
  +0x1c | decl x ndecl                  |  u32 stride, u32 0, u32 n, n x (stream, offset, type, usage, index)
        | nnodes                        |
        | nnodes x u32 offset           |  node offsets, relative to root
        | ... padding, X hint ...       |  X = static length - 20 (internal stream) or - 8 (external), not used
       +-------+-------+-------+-------+
  root  | 4 x (u32 count, u32 ptr)      |  root = next multiple of 16 above the node table; ptr relative to root:
        |                               |  ptr 0x30 = bounds, 28-byte records = buffers, 16-byte [0,count,0,off] = draws
       +-------+-------+-------+-------+
  node  | 0x88888888 | 3 x 0            |  0x50 bytes per node
        | min (4 f32, w=1)              |
        | max (4 f32, w=1)              |
        | center xyz, radius (4 f32)    |
        | bind ptr | 3 x 0              |  -> [0, draw ptr, buffer ptr, 4]
       +-------+-------+-------+-------+
  draw  | 0 | count                     |  u64 as two LE words, high first; count = u16 indices
        | 0 | offset                    |  byte offset in the index buffer = offset / 4
  buf   | 0, offset, size, stride, nverts, 0, 0 |  28 bytes; stream-relative; lowest offset = index buffer size
  bound | nrec, recptr, 0, 0, sphere, min, max |  0x40 bytes
  rec   | eptr, 0, -1, count, 0,0,0, passkey, 0 |  36 bytes
  entry | 0, 0, node ptr, 0, decl, material key, 0, 0 |  32 bytes
       +-------+-------+-------+-------+
  stream| [1,0,0,P,0] footer then P bytes (internal)   or footer [1,1] (external, in a .bin: 12-byte header 0,size,0)
  Variant B (word1 != 0x10): the same body behind a prefix, parse_b_prefix():
       +-------+-------+-------+-------+
  +0x00 | 0x00080001 | W1 | W2 | 0x10   |  W1 = ptr + 36 G
  +0x10 | G | ptr                       |  ptr = 0x18 + 24 W2 - 8
  +0x18 | W2 x 24 B: decl, 0, element, 2, offset, 16   |  element 0 -> offset 0, other -> offset 8
        | G x 36 B: buffer, c, m, 3 x (size, offset)     |  sizes 16/8/8 x c*m bytes; float16 pos+normal, indices, weights
  W1+8  | ndecl, decls ... as variant A (parse reads from here) |
       +-------+-------+-------+-------+
  stream: the A buffers then the auxiliary streams; footer [1,0,0,P,0] ends exactly at the last auxiliary stream.
  Not interpreted: the 8-byte header words, X, zero words inside nodes/entries, descriptor tables (0x02000020 signature),
  vertex attributes other than POSITION.
"""
import struct, sys
from fcommon import files

MARK = 0x88888888


def u32(d, o):
    return struct.unpack_from('<I', d, o)[0]


def wsw64(d, o):
    """u64 stored as two little-endian u32 words, high word first."""
    hi, lo = struct.unpack_from('<2I', d, o)
    return hi << 32 | lo


def need(d, end, what):
    if end > len(d):
        raise ValueError(what)


def parse(d, variant_b=False):
    """Raises ValueError when the structure is not the expected one. Variant B: the declarations start at word1 + 8."""
    if len(d) < 0x30 or u32(d, 0) != 0x00080001:
        raise ValueError('magie')
    if u32(d, 4) != 0x10 and not variant_b:
        raise ValueError('variante B')
    body = 0x18 if u32(d, 4) == 0x10 else u32(d, 4) + 8
    need(d, body + 4, 'en-tete')
    n_decl = u32(d, body)
    p = body + 4
    decls = []
    for _ in range(n_decl):
        need(d, p + 12, 'decl')
        stride, zero, ne = struct.unpack_from('<3I', d, p)
        if zero or ne > 16:
            raise ValueError(f'decl @{p:#x}')
        need(d, p + 12 + 20 * ne, 'decl')
        els = [struct.unpack_from('<5I', d, p + 12 + 20 * i) for i in range(ne)]
        decls.append(dict(stride=stride, elements=els))
        p += 12 + 20 * ne
    need(d, p + 4, 'n_nodes')
    n_nodes = u32(d, p)
    need(d, p + 4 + 4 * n_nodes, 'table de noeuds')
    node_offs = struct.unpack_from(f'<{n_nodes}I', d, p + 4)
    root = ((p + 4 + 4 * n_nodes) | 0xF) + 1
    need(d, root + 32, 'racine')
    pairs = [struct.unpack_from('<2I', d, root + 8 * i) for i in range(4)]
    r = dict(decls=decls, root=root, pairs=pairs, decls_at=body + 4)

    nodes = []
    for o in node_offs:
        a = root + o
        need(d, a + 0x50, 'noeud')
        if u32(d, a) != MARK:
            raise ValueError(f'noeud @{a:#x}')
        v = struct.unpack_from('<12f', d, a + 0x10)
        nodes.append(dict(min=v[0:3], max=v[4:7], center=v[8:11], radius=v[11], bind=u32(d, a + 0x40)))
    r['nodes'] = nodes

    bounds = [pr for pr in pairs if pr[1] == 0x30 and pr[0] > 0]
    rest = [pr for pr in pairs if pr[0] > 0 and pr[1] != 0x30]
    sets = [pr for pr in rest if _sets_at(d, root + pr[1], pr[0])]
    draws = [pr for pr in rest if pr not in sets and _draws_at(d, root + pr[1], pr[0])]
    r['draws'], r['buffers'], r['bounds'], r['members'] = [], [], [], []
    r['draws_pair'] = draws[0] if draws else None
    r['sets_pair'] = sets[0] if sets else None
    if draws:
        n, ptr = draws[0]
        r['draws'] = [(u32(d, root + ptr + 16 * i + 4), u32(d, root + ptr + 16 * i + 12)) for i in range(n)]
    if sets:
        n, ptr = sets[0]
        r['buffers'] = [dict(offset=x[1], size=x[2], stride=x[3], count=x[4])
                        for x in (struct.unpack_from('<7I', d, root + ptr + 28 * i) for i in range(n))]
    for n_el, ptr in bounds[:1]:
        for k in range(n_el):
            a = root + ptr + 0x40 * k
            need(d, a + 0x40, 'bornes')
            n_rec, rec_ptr = struct.unpack_from('<2I', d, a)
            v = struct.unpack_from('<12f', d, a + 0x10)
            el = dict(n_rec=n_rec, sphere=v[0:4], min=v[4:7], max=v[8:11], records=[])
            need(d, root + rec_ptr + 36 * n_rec, 'records')
            for i in range(n_rec):
                q = root + rec_ptr + 36 * i
                eptr, z, m1, cnt = struct.unpack_from('<4I', d, q)
                key = u32(d, q + 28)
                if m1 != 0xFFFFFFFF:
                    raise ValueError(f'record @{q:#x}')
                need(d, root + eptr + 32 * cnt, 'membres')
                ents = []
                for j in range(cnt):
                    e = struct.unpack_from('<8I', d, root + eptr + 32 * j)
                    ents.append(dict(node=e[2], decl=e[4], material=e[5]))
                el['records'].append(dict(key=key, entries=ents))
                r['members'].append(dict(key=key, entries=ents, element=k))
            r['bounds'].append(el)
    r['node_offs'] = list(node_offs)
    resolve_bindings(d, r)
    return r


def parse_b_prefix(d):
    """Variant B prefix, see docs/17 section 5.1. Header words: 0x00080001, W1, W2, 0x10, G, ptr.
    W2 records of 24 B at 0x18: (decl, 0, element, 2, aux offset, 16); G groups of 36 B after them:
    (buffer, c, m, 3 x (size, offset)); W1 + 8 holds the declaration count (parse(d, True) reads on from there).
    The stream (footer [1,0,0,P,0]) ends exactly at the last group offset + size."""
    w1, w2, w3, g, ptr = struct.unpack_from('<5I', d, 4)
    if w3 != 0x10 or ptr != 0x18 + 24 * w2 - 8 or w1 != ptr + 36 * g:
        raise ValueError('prefix B')
    recs = [struct.unpack_from('<6I', d, 0x18 + 24 * i) for i in range(w2)]
    e = 0x18 + 24 * w2
    groups = [dict(zip(('buffer', 'c', 'm', 'size1', 'off1', 'size2', 'off2', 'size3', 'off3'),
                       struct.unpack_from('<9I', d, e + 36 * i))) for i in range(g)]
    return dict(records=recs, groups=groups, stream_start=len(d) - max(x['off3'] + x['size3'] for x in groups))


def aux_streams(d, pb, group):
    """Auxiliary streams of a group as float16 arrays: (pos+normal (n, 8), 4 x f16 (n, 4), 4 x f16 (n, 4))."""
    import numpy as np
    st = d[pb['stream_start']:]
    f = lambda o, sz, w: np.frombuffer(st[o:o + sz], dtype='<f2').reshape(-1, w)
    return (f(group['off1'], group['size1'], 8), f(group['off2'], group['size2'], 4), f(group['off3'], group['size3'], 4))


def resolve_bindings(d, r):
    """Each node points (+0x40) to [0, draw ptr, vertex buffer ptr, 4]."""
    root = r['root']
    dptr = r['draws_pair'][1] if r['draws_pair'] else None
    bptr = r['sets_pair'][1] if r['sets_pair'] else None
    for nd in r['nodes']:
        nd['draw'] = nd['buffer'] = None
        a = root + nd['bind']
        if dptr is None or bptr is None or a + 16 > len(d):
            continue
        z, dp, bp, four = struct.unpack_from('<4I', d, a)
        if z == 0 and four == 4 and (dp - dptr) % 16 == 0 and (bp - bptr) % 28 == 0:
            i, j = (dp - dptr) // 16, (bp - bptr) // 28
            if 0 <= i < len(r['draws']) and 0 <= j < len(r['buffers']):
                nd['draw'], nd['buffer'] = i, j


def _sets_at(d, a, n):
    if a + 28 * n > len(d):
        return False
    for i in range(n):
        z, off, size, stride, cnt, z1, z2 = struct.unpack_from('<7I', d, a + 28 * i)
        if z or z1 or z2 or stride % 4 or not 4 <= stride <= 256 or not stride * cnt <= size < stride * cnt + 16:
            return False
    return True


def _draws_at(d, a, n):
    if a + 16 * n > len(d):
        return False
    return all(u32(d, a + 16 * i) == 0 and u32(d, a + 16 * i + 8) == 0 for i in range(n))


def stream_start(d, r):
    """Stream start in a self-contained file: the u32 at S-8 equals len(d)-S; None when the stream is external."""
    bufs = r['buffers']
    if not bufs:
        return None
    end = max(b['offset'] + b['size'] for b in bufs)
    for k in range(-40, 41):
        s = len(d) - (end + k)
        if s >= 8 and u32(d, s - 8) == len(d) - s:
            return s
    return None


def decode_positions(vb, decl):
    """float32 (n,3) positions from the declaration's POSITION element (usage 0)."""
    import numpy as np
    for stream, off, typ, usage, idx in decl['elements']:
        if usage != 0 or idx != 0:
            continue
        if typ == 2:
            return np.ascontiguousarray(vb[:, off:off + 12]).view('<f4').astype(np.float32)
        if typ == 16:
            return np.ascontiguousarray(vb[:, off:off + 6]).view('<f2').astype(np.float32)
        raise ValueError(f'type de position {typ}')
    raise ValueError('pas de position')


def _inbox(pos, node):
    import numpy as np
    lo, hi = np.array(node['min']), np.array(node['max'])
    pad = 0.05 * (hi - lo) + 0.05
    return float(((pos >= lo - pad) & (pos <= hi + pad)).all(1).mean())


def wide_indices(st, first, cnt):
    """Indices of a wide draw as u16 (values below 65,536); empty when the bytes are missing or a value is larger."""
    import numpy as np
    raw = st[first * 2:first * 2 + cnt * 4].tobytes()
    if len(raw) != cnt * 4:
        return np.zeros(0, '<u2')
    w = np.frombuffer(raw, dtype='<u4')
    return w.astype('<u2') if w.max() <= 0xFFFF else np.zeros(0, '<u2')


def meshes(d, r, stream):
    """One mesh per node: draw indices, vertices of the buffer named by the node binding.
    `score` (share of used vertices inside the node box) is an independent validation."""
    import numpy as np
    bufs = r['buffers']
    st = np.frombuffer(stream, dtype='u1')
    ib = np.frombuffer(st[:min(b['offset'] for b in bufs) // 2 * 2].tobytes(), dtype='<u2')
    nidx = {o: i for i, o in enumerate(r['node_offs'])}
    info = {}
    for m in r['members']:
        for e in m['entries']:
            info.setdefault(nidx.get(e['node']), []).append((e['decl'], e['material'], m['key']))
    out = []
    for i, nd in enumerate(r['nodes']):
        if nd['draw'] is None or i not in info:
            continue
        cnt, off = r['draws'][nd['draw']]
        b = bufs[nd['buffer']]
        pick = next((x for x in info[i] if r['decls'][x[0]]['stride'] == b['stride']), None)
        if pick is None:
            continue
        decl_i, mat, pas = pick
        decl = r['decls'][decl_i]
        sl = wide_indices(st, off // 8, cnt) if off % 8 == 2 else ib[off // 8: off // 8 + cnt]
        if off % 8 not in (0, 2) or cnt % 3 or cnt == 0 or len(sl) != cnt or sl.max() >= b['count'] \
                or b['stride'] != decl['stride'] or b['offset'] + b['count'] * b['stride'] > len(st):
            continue
        vb = st[b['offset']:b['offset'] + b['count'] * b['stride']].reshape(b['count'], b['stride'])
        pos = decode_positions(vb, decl)
        used = np.unique(sl)
        out.append(dict(draw=nd['draw'], node=i, material=mat, passkey=pas, decl=decl_i, buffer=nd['buffer'],
                        score=_inbox(pos[used], nd), pos=pos, vb=vb, tris=sl.reshape(-1, 3), used=used))
    return out


def spans(d, r):
    """[start, end) intervals decoded by parse()."""
    root = r['root']
    sp = [(0, r['decls_at'])]
    p = r['decls_at']
    for dec in r['decls']:
        sp.append((p, p + 12 + 20 * len(dec['elements'])))
        p += 12 + 20 * len(dec['elements'])
    sp.append((p, root + 32))
    sp += [(root + o, root + o + 0x50) for o in r['node_offs']]
    sp += [(root + nd['bind'], root + nd['bind'] + 16) for nd in r['nodes']]
    if r['draws']:
        ptr = r['draws_pair'][1]
        sp.append((root + ptr, root + ptr + 16 * len(r['draws'])))
    if r['buffers']:
        ptr = r['sets_pair'][1]
        sp.append((root + ptr, root + ptr + 28 * len(r['buffers'])))
    for n_el, ptr in [pr for pr in r['pairs'] if pr[1] == 0x30 and pr[0] > 0][:1]:
        sp.append((root + ptr, root + ptr + 0x40 * n_el))
        for k in range(n_el):
            n_rec, rec_ptr = struct.unpack_from('<2I', d, root + ptr + 0x40 * k)
            sp.append((root + rec_ptr, root + rec_ptr + 36 * n_rec))
            for i in range(n_rec):
                eptr, _, _, cnt = struct.unpack_from('<4I', d, root + rec_ptr + 36 * i)
                sp.append((root + eptr, root + eptr + 32 * cnt))
    return sp


DESC_SIG = struct.pack('<2I', 0x02000020, 0x01000000)

UNKNOWN, DECODED, STREAM, DESCRIPTOR, ZERO = range(5)


def coverage(d, r):
    """Byte map: 0 unknown, 1 decoded, 2 internal stream, 3 buffer descriptor (recognised, not decoded), 4 zeros."""
    import numpy as np
    m = np.zeros(len(d), dtype=np.uint8)
    for a, b in spans(d, r):
        m[a:min(b, len(d))] = DECODED
    s = stream_start(d, r)
    end = len(d) if s is None else s
    i = d.find(DESC_SIG)
    while i >= 0 and i + 32 <= len(d):
        if u32(d, i + 20) == 0xFFFF:
            m[i:i + 32] = np.maximum(m[i:i + 32], DESCRIPTOR) if not (m[i:i + 32] == DECODED).any() else m[i:i + 32]
        i = d.find(DESC_SIG, i + 4)
    arr = np.frombuffer(d, dtype=np.uint8)
    zero = (arr == 0)
    # unexplained zero runs of >= 8 bytes
    i = 0
    while i < end:
        if m[i] == UNKNOWN and zero[i]:
            j = i
            while j < end and m[j] == UNKNOWN and zero[j]:
                j += 1
            if j - i >= 8:
                m[i:j] = ZERO
            i = j
        else:
            i += 1
    if s is not None:
        if tuple(struct.unpack_from('<5I', d, s - 20)) == (1, 0, 0, len(d) - s, 0):
            m[s - 20:s] = DECODED
        m[s:] = STREAM
    elif struct.unpack_from('<2I', d, len(d) - 8) == (1, 1):
        m[len(d) - 8:] = DECODED
    return m


if __name__ == '__main__':
    ok = b = 0
    errs = {}
    for f in files('r0108'):
        d = open(f, 'rb').read()
        try:
            parse(d)
            ok += 1
        except ValueError as e:
            if str(e) == 'variante B':
                b += 1
            else:
                errs.setdefault(str(e)[:10], []).append(f)
    print('A ok', ok, 'B', b, 'A échec', sum(map(len, errs.values())))
    for k, v in errs.items():
        print(len(v), k, v[0])
