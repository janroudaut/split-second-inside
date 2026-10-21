"""Camera yaw proxy: horizontal phase correlation of a skyline band between consecutive film frames.
Usage: yaw_proxy.py dir prefix log [y0 y1]  ->  TSV: t_s, dx_px (per frame), px_per_s, correlation peak (0.1 to 0.3 typical: noisy, smooth with a 3-frame median)."""
import sys, numpy as np
from PIL import Image
d, pre, log = sys.argv[1:4]; y0, y1 = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (60, 150)
t = [int(l.split('\t')[1]) for l in open(log) if l.split('\t')[0].isdigit() and len(l.split('\t')) == 3]
def ld(i): return np.asarray(Image.open(f"{d}/{pre}_{i:03d}.png").convert("L"), dtype=np.float32)[y0:y1]
def shift(a, b):
    w = np.outer(np.hanning(a.shape[0]), np.hanning(a.shape[1]))
    fa, fb = np.fft.fft2((a - a.mean()) * w), np.fft.fft2((b - b.mean()) * w)
    r = np.fft.ifft2(fa.conj() * fb / (np.abs(fa.conj() * fb) + 1e-6)).real
    y, x = np.unravel_index(r.argmax(), r.shape); pk = r.max()
    return (x if x <= a.shape[1] // 2 else x - a.shape[1]), pk
p = ld(0)
for i in range(1, len(t)):
    c = ld(i); dx, pk = shift(p, c); dt = (t[i] - t[i-1]) / 1000
    print(f"{t[i]/1000:.3f}\t{dx}\t{dx/dt:.1f}\t{pk:.2f}"); p = c
