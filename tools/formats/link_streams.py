"""Link each .static r0108 to its .stream .bin: bin name = hash(path + '.stream'), hash = h*31+c, i.e.
stem_bin = stem_static * 31**7 + hash('.stream') mod 2**32. Geometry validation is independent of the name rule.

  .bin file (as read here)
  byte   0       1       2       3
       +-------+-------+-------+-------+
  +0x00 | 0                             |  checked
  +0x04 | payload size                  |  checked == file size - 12
  +0x08 | 0                             |  checked
  +0x0c | payload                       |  index buffer then vertex buffers, laid out by the r0108 buffer records
       +-------+-------+-------+-------+
"""
import collections, glob, json, os, struct, sys
import numpy as np
from fcommon import OUT
import r0108

M = 1 << 32
SUFFIX = 0x4C33F52E  # hash('.stream')


def stream_stem(stem):
    return (stem * pow(31, 7, M) + SUFFIX) % M


def main(out_json):
    res, st = [], collections.Counter()
    jobs = [(d, os.path.basename(d)[:-len('.static')], f"{OUT}/levels/{os.path.basename(d)[:-len('.static')]}.stream")
            for d in sorted(glob.glob(f'{OUT}/levels/*__sectors__*.static'))]
    jobs.append((f'{OUT}/resident', 'resident', f'{OUT}/resident'))
    for sdir, level, bdir in jobs:
        bins = {int(os.path.basename(f).split('.')[0], 16): f for f in glob.glob(f'{bdir}/_unnamed/*.bin')}
        used = set()
        for f in sorted(glob.glob(sdir + '/_unnamed/*.r0108')):
            d = open(f, 'rb').read()
            stem = int(os.path.basename(f).split('.')[0], 16)
            bf = bins.get(stream_stem(stem))
            try:
                r = r0108.parse(d)
            except ValueError:
                st['variante_B'] += 1
                if bf:
                    st['B_avec_bin'] += 1
                    used.add(bf)
                continue
            internal = r0108.stream_start(d, r) is not None
            kind = 'interne' if internal else 'externe'
            st[kind] += 1
            if bf:
                used.add(bf)
                st[kind + '_avec_bin'] += 1
            if internal or not bf:
                if not internal and r['buffers']:
                    st['externe_sans_bin'] += 1
                continue
            raw = open(bf, 'rb').read()
            h = struct.unpack_from('<3I', raw)
            payload = raw[12:]
            end = max(b['offset'] + b['size'] for b in r['buffers']) if r['buffers'] else 0
            st['taille_flux_ok'] += (h[1] == len(payload) and end - 40 <= len(payload) <= end)
            ms = r0108.meshes(d, r, payload)
            good = sum(m['score'] > 0.95 for m in ms)
            st['maillages'] += len(ms)
            st['maillages_valides'] += good
            st['fichiers_valides>80%'] += bool(r['draws']) and good / len(r['draws']) > 0.8
            res.append(dict(r0108=os.path.relpath(f, OUT), bin=os.path.relpath(bf, OUT), draws=len(r['draws']), meshes=len(ms), valid=int(good)))
        st['bins_total'] += len(bins)
        st['bins_sans_r0108'] += len(set(bins.values()) - used)
    json.dump(res, open(out_json, 'w'), indent=0)
    for k, v in sorted(st.items()):
        print(k, v)


if __name__ == '__main__':
    main(sys.argv[1])
