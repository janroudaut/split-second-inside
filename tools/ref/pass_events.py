"""Scene events of a film of an idle car: frames where the mean absolute difference jumps after a quiet stretch (an AI car passing, a respot, a cut).
Usage: pass_events.py dir prefix log  ->  t_s:diff list."""
import sys, numpy as np
from PIL import Image
d, pre, log = sys.argv[1:4]
t = [int(l.split('\t')[1]) / 1000 for l in open(log) if l.split('\t')[0].isdigit() and len(l.split('\t')) == 3]
f = lambda i: f"{d}/{pre}_{i:03d}.png"
A = np.stack([np.asarray(Image.open(f(i)).convert('L'), dtype=np.float32) for i in range(len(t))])
df = np.abs(np.diff(A, axis=0)).mean(axis=(1, 2))
ev = []; quiet = 0
for i, v in enumerate(df):
    if v > 3 and quiet >= 8: ev.append((t[i + 1], round(float(v), 1)))
    quiet = quiet + 1 if v < 1.5 else 0
print(' '.join(f"{a:.1f}:{b}" for a, b in ev))
