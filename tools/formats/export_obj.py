"""Export an r0108 (internal or external stream) to OBJ; prints the numeric validation."""
import glob
import os
import sys
import numpy as np
import r0108
from fcommon import OUT
from link_streams import stream_stem


def load(path):
    """(data, parsed, stream); an external stream is looked up in the level .stream by the name rule."""
    d = open(path, 'rb').read()
    r = r0108.parse(d)
    s = r0108.stream_start(d, r)
    if s is not None:
        return d, r, d[s:]
    adir = os.path.basename(os.path.dirname(os.path.dirname(os.path.abspath(path))))
    stem = int(os.path.basename(path).split('.')[0], 16)
    bf = f'{OUT}/levels/{adir[:-len(".static")]}.stream/_unnamed/{stream_stem(stem):08x}.bin'
    return d, r, open(bf, 'rb').read()[12:]


def export(path, out):
    d, r, stream = load(path)
    ms = r0108.meshes(d, r, stream)
    lines, base, allp = [], 1, []
    for m in ms:
        used = m['used']
        remap = np.full(len(m['pos']), -1, dtype=np.int64)
        remap[used] = np.arange(len(used))
        p = m['pos'][used]
        allp.append(p)
        lines.append(f"g draw{m['draw']}_mat{m['material']:08x}")
        lines += [f'v {x:.4f} {y:.4f} {z:.4f}' for x, y, z in p]
        t = remap[m['tris']] + base
        lines += [f'f {a} {b} {c}' for a, b, c in t]
        base += len(used)
    open(out, 'w').write('\n'.join(lines) + '\n')
    p = np.concatenate(allp)
    root = r['bounds'][0] if r['bounds'] else None
    print(f'{path}: {len(ms)}/{len(r["draws"])} parties, {len(p)} sommets, {sum(len(m["tris"]) for m in ms)} triangles')
    print('  boîte maillage', p.min(0).round(2), p.max(0).round(2))
    if root:
        print('  boîte en-tête ', np.round(root['min'], 2), np.round(root['max'], 2))


if __name__ == '__main__':
    export(sys.argv[1], sys.argv[2])
