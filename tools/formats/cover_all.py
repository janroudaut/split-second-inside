"""Measure r0108.parse byte coverage over the whole corpus (variant A)."""
import collections
import numpy as np
from fcommon import files
import r0108

tot = np.zeros(5, dtype=np.int64)
nf = nfull = n64 = nB = 0
unk = []
for f in files('r0108'):
    d = open(f, 'rb').read()
    try:
        r = r0108.parse(d)
    except ValueError:
        nB += 1
        continue
    m = r0108.coverage(d, r)
    b = np.bincount(m, minlength=5)
    tot += b
    nf += 1
    nfull += b[0] == 0
    n64 += b[0] <= 64
    unk.append(int(b[0]))
names = ['inconnu', 'décodé', 'flux interne', 'descripteur reconnu', 'zéros']
print('fichiers variante A', nf, ' hors variante A', nB)
print('octets', int(tot.sum()), {n: int(v) for n, v in zip(names, tot)})
print('fichiers sans octet inconnu', nfull, ' <=64 octets inconnus', n64, ' médiane inconnus', int(np.median(unk)))
