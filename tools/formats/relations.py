"""Measure relations between IRDS, RDHS, SXET and r0108 (internal references and hashed file names)."""
import collections, glob, os, struct
from fcommon import OUT, files
import irds, rdhs, r0108

M = 1 << 32


def scope(f):
    return os.path.relpath(os.path.dirname(os.path.dirname(f)), OUT)


def family(a):
    b = a.split('/')[-1]
    if b == 'resident':
        return 'resident', 'resident'
    if b.endswith('powerplays'):
        return 'powerplays', b[:-10]
    if b.endswith('.static'):
        return 'static', b.split('__')[0]
    return 'niveau', b


def stems(d, ext):
    return {int(os.path.basename(f).split('.')[0], 16) for f in glob.glob(f'{OUT}/{d}/_unnamed/*.{ext}')}


def name_pairs(src, dst, k, c, dirs):
    """Files of `src` whose stem*31**k + c (mod 2**32) exists in `dst`, same archive."""
    tot = hit = 0
    for d in dirs:
        s, t = stems(d, src), stems(d, dst)
        tot += len(s)
        hit += len({(x * pow(31, k, M) + c) % M for x in s} & t)
    return hit, tot


def main():
    R = {}
    for f in files('rdhs'):
        for b in rdhs.parse(open(f, 'rb').read())['blocks']:
            R[(scope(f), b['name'])] = b
    tex = {}
    for f in files('sxet'):
        d = open(f, 'rb').read()
        for k in range(struct.unpack_from('<I', d, 0x10)[0]):
            o = 0x2C + 0x40 * k
            if o + 8 <= len(d) and struct.unpack_from('<I', d, o + 4)[0] == 0xFFFF:
                tex.setdefault(struct.unpack_from('<I', d, o)[0], set()).add(scope(f))
    c = collections.Counter()
    ikeys = collections.defaultdict(set)
    for f in files('irds'):
        a = scope(f)
        for rec in irds.parse(open(f, 'rb').read())['records']:
            ikeys[rec['key']].add(family(a))
            c['irds_records'] += 1
            b = R.get((a, rec['name']))
            c['irds->rdhs (même archive)'] += b is not None
            if b:
                s = lambda es: {(e['name'], e['id'], e['count']) for e in es}
                c['g0 == groupe B'] += s(rec['g0']) == s(b['params'][1]['entries'])
                c['g1 == groupe D'] += s(rec['g1']) == s(b['params'][3]['entries'])
                c['g2 == samplers S4'] += {(e['name'], e['slot']) for e in rec['g2']} == {(e['name'], e['slot']) for e in b['samplers'][3]}
            for e in rec['g2']:
                c['irds_textures'] += 1
                c['texture -> entrée SXET'] += e['texture'] in tex
                c['texture -> SXET (même archive)'] += scope(f) in tex.get(e['texture'], ())
    for f in files('r0108'):
        try:
            r = r0108.parse(open(f, 'rb').read())
        except ValueError:
            continue
        kind, lv = family(scope(f))
        for m in r['members']:
            for e in m['entries']:
                c[f'refs matériau ({kind})'] += 1
                s = ikeys.get(e['material'], set())
                c[f'  retrouvées dans un IRDS ({kind})'] += bool(s)
                c[f'  dans l\'archive du niveau/powerplays/resident ({kind})'] += any(k in ('niveau', 'powerplays', 'resident') and v == lv for k, v in s)
    levels = [f'levels/{x}' for x in os.listdir(f'{OUT}/levels') if os.path.isdir(f'{OUT}/levels/{x}/_unnamed') and not x.endswith(('.static', '.stream'))]
    pp = [a for a in os.listdir(OUT) if a.endswith('powerplays')]
    h, t = name_pairs('rdhs', 'irds', 3, 0xFFFD1F99, levels + ['resident'])
    c['nom: rdhs -> irds (niveaux+resident)'], c['  sur'] = h, t
    h, t = name_pairs('irds', 'r0108', 2, 0x56313, pp)
    c['nom: irds -> r0108 (powerplays)'], c['  sur '] = h, t
    h, t = name_pairs('r0108', 'irds', 5, 0x39D5CD34, ['resident'])
    c['nom: r0108 -> irds (resident)'], c['  sur  '] = h, t
    for k, v in c.items():
        print(f'{k}: {v}')


if __name__ == '__main__':
    main()
