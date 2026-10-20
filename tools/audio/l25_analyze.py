"""Offline analysis of a native audio capture (docs/42 section 11, task L25).

usage: l25_analyze.py <capture.wav> [--json out.json]
Reads the float WAV written by `SS_AUDIO_CAPTURE` and its `.events.tsv` / `.mix.tsv`; prints RMS per second, full-scale runs, the mix time per block, the
energy step at each logged event and the dominant low-frequency line against the logged rpm.
"""
import json
import struct
import sys

import numpy as np


def read_wav(path):
    b = open(path, "rb").read()
    assert b[:4] == b"RIFF" and struct.unpack_from("<H", b, 20)[0] == 3, "float WAV expected"
    rate = struct.unpack_from("<I", b, 24)[0]
    return rate, np.frombuffer(b, dtype="<f4", offset=44).reshape(-1, 2)


def db(x):
    return 20 * np.log10(max(x, 1e-9))


def rms(x):
    return float(np.sqrt(np.mean(np.square(x)))) if len(x) else 0.0


def analyse(path):
    stem = path[:-4]
    rate, s = read_wav(path)
    mono = s.mean(axis=1)
    out = {"rate": rate, "seconds": len(s) / rate}
    sec = []
    for k in range(int(len(s) / rate)):
        seg = s[k * rate : (k + 1) * rate]
        sec.append((k, db(rms(seg)), float(np.abs(seg).max())))
    out["rms_db_per_second"] = [round(float(r), 1) for _, r, _ in sec]
    active = [r for _, r, _ in sec if r > -80]
    out["rms_db_active_mean"] = round(float(np.mean(active)), 1) if active else None
    out["rms_db_active_max"] = round(max(active), 1) if active else None
    out["peak"] = float(np.abs(s).max())
    full = np.abs(s) >= 0.99999
    out["samples_at_full_scale"] = int(full.sum())
    idx = np.flatnonzero(full.any(axis=1))
    runs = np.split(idx, np.flatnonzero(np.diff(idx) > 1) + 1) if len(idx) else []
    out["full_scale_runs"] = len(runs)
    out["longest_full_scale_run_frames"] = max((len(r) for r in runs), default=0)
    out["full_scale_seconds"] = sorted({int(r[0] / rate) for r in runs})
    out["dc_offset"] = float(s.mean())
    d = np.abs(np.diff(mono))
    out["max_step"] = float(d.max()) if len(d) else 0.0
    try:
        mix = np.array([int(x) for x in open(stem + ".mix.tsv").read().split()], dtype=float) / 1000
        out["mix_ms"] = {"n": len(mix), "mean": round(mix.mean(), 3), "p99": round(float(np.percentile(mix, 99)), 3), "max": round(mix.max(), 3), "block_ms_nominal": 10.0}
    except OSError:
        pass
    ev = []
    try:
        for line in open(stem + ".events.tsv"):
            t, kind, *rest = line.rstrip("\n").split("\t")
            ev.append((float(t), kind, rest))
    except OSError:
        pass
    steps = []
    for t, kind, rest in ev:
        if kind in ("impact", "menu"):
            a, b = int(t * rate), int((t + 0.5) * rate)
            pre = rms(s[max(0, a - rate // 2) : a])
            post = rms(s[a:b])
            steps.append({"t": round(t, 3), "kind": kind, "what": " ".join(rest), "pre_db": round(db(pre), 1), "post_db": round(db(post), 1), "step_db": round(db(post) - db(pre), 1), "peak": round(float(np.abs(s[a:b]).max()), 3)})
    out["events"] = steps
    eng = [(t, {kv.split("=")[0]: float(kv.split("=")[1]) for kv in rest if "=" in kv}) for t, kind, rest in ev if kind == "engine"]
    return out, s, rate, eng


def lines(s, rate, eng, lo=100.0, hi=400.0):
    """Windows of 1 s where the player's rpm unit `prpm` (0..1, read back from the grain source) stays within 0.03: the strongest spectral line in [lo, hi] Hz, the line
    expected from docs/42 section 6.9 (49 Hz at idle to 234 Hz at the limiter, linear in `prpm`) and the ratio of the strongest line within 8 % of it to the median level."""
    mono = s.mean(axis=1)
    t = np.array([e[0] for e in eng])
    p = np.array([e[1].get("prpm", -1.0) for e in eng])
    rows = []
    for t0 in np.arange(1.0, t[-1] - 1.0 if len(t) else 0, 0.5):
        m = (t >= t0) & (t < t0 + 1.0)
        if m.sum() < 8 or p[m].min() < 0 or p[m].max() - p[m].min() > 0.03:
            continue
        w = mono[int(t0 * rate) : int((t0 + 1) * rate)]
        if len(w) < rate or rms(w) < 1e-4:
            continue
        sp = np.abs(np.fft.rfft(w * np.hanning(len(w))))
        f = np.fft.rfftfreq(len(w), 1 / rate)
        band = (f >= lo) & (f <= hi)
        exp = 49.0 + (234.0 - 49.0) * float(p[m].mean())
        near = (f > exp * 0.92) & (f < exp * 1.08)
        rows.append([round(t0, 1), round(float(p[m].mean()), 3), round(exp, 1), round(float(f[band][np.argmax(sp[band])]), 1), round(float(f[near][np.argmax(sp[near])]), 1), round(float(sp[near].max() / np.median(sp[(f > 30) & (f < 400)])), 1)])
    return rows


if __name__ == "__main__":
    out, s, rate, eng = analyse(sys.argv[1])
    out["lines"] = lines(s, rate, eng)
    if len(out["lines"]) > 4:
        r = np.array(out["lines"])
        out["near_line_ratio_median"] = round(float(np.median(r[:, 5])), 1)
        out["near_line_vs_expected_median_error_pct"] = round(float(np.median(np.abs(r[:, 4] - r[:, 2]) / r[:, 2]) * 100), 1)
        out["peak_vs_prpm_corr"] = round(float(np.corrcoef(r[:, 1], r[:, 3])[0, 1]), 3)
    if "--json" in sys.argv:
        json.dump(out, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1)
    print(json.dumps({k: v for k, v in out.items() if k not in ("lines", "rms_db_per_second")}, indent=1))
    print("rms dB per second:", out["rms_db_per_second"])
    print("lines (t, prpm, expected Hz, strongest 100-400 Hz, strongest near expected, ratio):")
    [print(" ", r) for r in out["lines"]]
