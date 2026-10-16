"""Compare the union box of decoded meshes with the header bounding box, on every variant A r0108."""
import collections
import numpy as np
import r0108
from fcommon import files
from export_obj import load

c = collections.Counter()
errs = []
for f in files('r0108'):
    try:
        d, r, stream = load(f)
    except (ValueError, FileNotFoundError, OSError):
        c['non_chargé'] += 1
        continue
    if not r['bounds'] or not r['nodes']:
        c['sans_bornes'] += 1
        continue
    ms = r0108.meshes(d, r, stream)
    if not ms:
        c['sans_maillage'] += 1
        continue
    P = np.concatenate([m['pos'][m['used']] for m in ms])
    lo, hi = P.min(0), P.max(0)
    el = [e for e in r['bounds'] if e['n_rec'] > 0] or r['bounds']
    blo = np.min([e['min'] for e in el], 0)
    bhi = np.max([e['max'] for e in el], 0)
    diag = np.linalg.norm(bhi - blo)
    err = max(np.abs(lo - blo).max(), np.abs(hi - bhi).max())
    errs.append(err / (diag + 1e-9))
    c['comparés'] += 1
    c['écart<0.5%'] += err < 0.005 * diag + 0.1
    c['écart<5%'] += err < 0.05 * diag + 0.1
print(dict(c))
e = np.array(errs)
print('médiane écart relatif', float(np.median(e)), ' p95', float(np.percentile(e, 95)))
