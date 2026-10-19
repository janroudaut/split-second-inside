"""Reads a browser capture (<name>.samples.f32, <name>.marks.f32 from audio.js `upload`) and prints, per window, the engine fundamental
(smallest autocorrelation lag at 85 % of the best peak in 40..400 Hz), the spectral centroid, the rms and the rpm marks; then the correlations.
Usage: audio_analyze.py <dump-dir> <name> [rate=48000]"""
import sys
import numpy as np

d, name = sys.argv[1], sys.argv[2]
rate = int(sys.argv[3]) if len(sys.argv) > 3 else 48000
x = np.fromfile(f"{d}/{name}.samples.f32", dtype="<f4")
m = np.fromfile(f"{d}/{name}.marks.f32", dtype="<f4").reshape(-1, 5)
W = 8192
rows = []
for s in range(0, len(x) - W, W):
    w = x[s:s + W]
    rms = float(np.sqrt(np.mean(w * w)))
    if rms < 1e-4:
        continue
    f = np.fft.rfft(w * np.hanning(W))
    mag = np.abs(f)
    fr = np.fft.rfftfreq(W, 1 / rate)
    cen = float((mag * fr).sum() / mag.sum())
    ac = np.fft.irfft(np.abs(f) ** 2)[:W // 2]
    lo, hi = int(rate / 400), int(rate / 40)
    seg = ac[lo:hi]
    pk = seg.max()
    lag = lo + int(np.argmax(seg > 0.85 * pk))
    k = max(0, np.searchsorted(m[:, 0], s + W // 2) - 1)
    rows.append((s / rate, rms, rate / lag, cen, m[k, 1], m[k, 2], m[k, 3], m[k, 4]))
r = np.array(rows)
print("t_s   rms    f0_Hz  centroid  player_rpm  feed_rpm  mph  gas")
for t in r[::max(1, len(r) // 30)]:
    print(" ".join(f"{v:7.2f}" for v in t))
c = lambda a, b: float(np.corrcoef(r[:, a], r[:, b])[0, 1])
print(f"windows {len(r)}  peak {np.abs(x).max():.3f}  rms {np.sqrt((x*x).mean()):.3f}")
print(f"corr(player_rpm, f0) {c(4,2):.2f}  corr(player_rpm, centroid) {c(4,3):.2f}  corr(player_rpm, rms) {c(4,1):.2f}  corr(mph, centroid) {c(6,3):.2f}")
