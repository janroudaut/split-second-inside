"""Collects the counters of the native runs (`<name>.log`) and their offline analysis (`<name>.wav`) into analysis/l25-native-audio.tsv (docs/42 section 11).

usage: l25_collect.py <dir> name...   (the files are written by `SS_AUDIO_CAPTURE=<dir>/<name>.wav tools/win-run.sh ...` and its stdout in `<name>.log`)
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(__file__))
import numpy as np
from l25_analyze import analyse, db, lines, rms

COLS = ["scenario", "seconds", "callbacks", "frames_over_clock", "mix_us_mean", "mix_us_max", "mix_ms_p99", "deadline_misses", "late_callbacks", "stream_errors", "gap_ms_max",
        "latency_ms_mean", "latency_ms_max", "peak_pre_clamp", "samples_cut", "capture_full_scale_samples", "rms_db_active_mean", "rms_db_active_max", "dc_offset", "events", "near_line_ratio_median", "near_line_error_pct"]


def row(d, name):
    log = open(f"{d}/{name}.log", errors="replace").read()
    g = lambda pat: re.search(pat, log)
    cb = g(r"audio: (\d+) callbacks, \d+ frames in ([\d.]+) s .*= ([\d.]+)\)")
    mix = g(r"mean ([\d.]+) us, max ([\d.]+) us; deadline misses (\d+); longest gap between callbacks ([\d.]+) ms; stream errors (\d+)")
    pk = g(r"peak before the final clamp ([\d.]+), samples cut by it (\d+); .*late callbacks \(gap over twice the block\) (\d+); driver latency mean ([\d.]+) ms, max ([\d.]+) ms")
    out, s, rate, eng = analyse(f"{d}/{name}.wav")
    r = np.array(lines(s, rate, eng))
    near = (round(float(np.median(r[:, 5])), 1), round(float(np.median(np.abs(r[:, 4] - r[:, 2]) / r[:, 2]) * 100), 1)) if len(r) > 4 and "atest" not in name else ("", "")
    return [name.removeprefix("f_"), cb[2], cb[1], cb[3], mix[1], mix[2], out["mix_ms"]["p99"], mix[3], pk[3], mix[5], mix[4], pk[4], pk[5], pk[1], pk[2], out["samples_at_full_scale"],
            out["rms_db_active_mean"], out["rms_db_active_max"], round(out["dc_offset"], 4), len(out["events"]), *near]


if __name__ == "__main__":
    d, names = sys.argv[1], sys.argv[2:]
    rows = ["\t".join(COLS)] + ["\t".join(str(x) for x in row(d, n)) for n in names]
    open(os.path.join(os.path.dirname(__file__), "../../analysis/l25-native-audio.tsv"), "w").write("\n".join(rows) + "\n")
    print("\n".join(rows))
