"""Collects the limiter-off / limiter-on native runs (docs/42 section 12, task U29) into analysis/u29-audio-limiter.tsv.

usage: u29_collect.py <dir> name...   (`<dir>/off_<name>.{wav,log}` and `<dir>/on_<name>.{wav,log}`, written by SS_AUDIO_CAPTURE=... tools/win-run.sh with and without SS_AUDIO_LIMITER=1)
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import numpy as np
from l25_analyze import analyse, db, rms

COLS = ["scenario", "limiter", "seconds", "peak_pre_limiter", "samples_over_1_pre_limiter", "capture_peak", "capture_full_scale_samples", "rms_db_active_mean", "rms_db_active_max", "dc_offset",
        "max_sample_step", "lim_frames", "lim_reduced_pct", "lim_max_db", "lim_mean_db", "mix_us_mean", "mix_us_max", "deadline_misses", "late_callbacks", "stream_errors"]


def row(d, mode, name):
    log = open(f"{d}/{mode}_{name}.log", errors="replace").read()
    out, s, rate, _ = analyse(f"{d}/{mode}_{name}.wav")
    pk = re.search(r"peak before the final clamp ([\d.]+), samples cut by it (\d+); .*late callbacks \(gap over twice the block\) (\d+)", log)
    mix = re.search(r"mean ([\d.]+) us, max ([\d.]+) us; deadline misses (\d+);.*stream errors (\d+)", log)
    lim = re.search(r"limiter (\d+) frames, (\d+) reduced; gain reduction max ([\d.]+) dB, mean ([\d.]+) dB", log)
    lf, lr, lmax, lmean = (int(lim[1]), round(100 * int(lim[2]) / max(int(lim[1]), 1), 2), lim[3], lim[4]) if lim else ("", "", "", "")
    return [name, mode, round(out["seconds"], 1), pk[1], pk[2], round(out["peak"], 4), out["samples_at_full_scale"], out["rms_db_active_mean"], out["rms_db_active_max"], round(out["dc_offset"], 4),
            round(out["max_step"], 3), lf, lr, lmax, lmean, mix[1], mix[2], mix[3], pk[3], mix[4]]


if __name__ == "__main__":
    d, names = sys.argv[1], sys.argv[2:]
    rows = ["\t".join(COLS)] + ["\t".join(str(x) for x in row(d, m, n)) for n in names for m in ("off", "on")]
    open(os.path.join(os.path.dirname(__file__), "../../analysis/u29-audio-limiter.tsv"), "w").write("\n".join(rows) + "\n")
    print("\n".join(rows))
