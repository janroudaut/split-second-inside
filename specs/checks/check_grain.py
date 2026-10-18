"""SPEC audio-3: the grain scheduler of the Tonic engine (docs/42 section 6.4 to 6.7, task W1).

  - the constants and structure the transcription relies on are in the executable: the generator (state 0xd47ae4 = 123456789,
    multiplier 0xd47ae8 = 31415821, mask 0x3fffffff), the 1/61 smoothing window (-30..+30 grains, 0x8a3d20), the job cap of 32 and the
    job stride 0x13c (0x8a2b50), the kind-name table, the call graph 0x8a1740 -> 0x8a2d70 -> 0x8a29f0 / 0x8a2b50
  - the Rust transcription (`ss-audio::grain`) equals the executable bit for bit: `tools/audio/golden_grain.py` runs `0x8a2d70` and
    `0x8a1740` on the executable's bytes (instruction interpreter, no process), the committed vectors are regenerated here and equal,
    and `cargo test` compares every field of 1,056 steps (scheduler: jobs, state, voices, generator; update: filters, mixes, idle layer,
    block length, pitch)
  - numeric analysis of an offline render of `supercar_04.tonic` (nothing is played): the block length follows the reciprocal-linear
    length law of 0x8a1740, the fundamental follows the rpm, the render is continuous (no click) and at the level of the recording
  - the car's bank is the `AudioFile` of the vehicle database, for every car, in both layouts; builds for wasm32 and Windows
"""
import os
import re
import struct
import subprocess
import sys
import wave

import numpy as np

from common import GAME, ROOT, check, done

EXE_PATH = GAME + "/SplitSecond.exe"
SS = ROOT + "/ss"
OUT = ROOT + "/out/tonic/grain"
BANK = ROOT + "/out/resident/_unnamed/3eee37cc.bin"
if not os.path.exists(EXE_PATH):
    print("SKIP game data absent")
    sys.exit(0)
exe = open(EXE_PATH, "rb").read()
sys.path.insert(0, ROOT + "/tools/vehicle")
import disasm as D  # noqa: E402


def at(va, fmt):
    return struct.unpack_from(fmt, exe, va - 0x400000)[0]


def text(a, n):
    return "\n".join("%x %s %s" % (i.address, i.mnemonic, i.op_str) for i in D.disasm(exe, a, a + n))


check("generator: state 123456789 at 0xd47ae4, multiplier 31415821 at 0xd47ae8, mask 2^30 at 0xbd335c, shift 15 at 0xbd3354",
      (at(0xD47AE4, "<I"), at(0xD47AE8, "<I"), at(0xBD335C, "<I"), at(0xBD3354, "<I")) == (123456789, 31415821, 1 << 30, 15))
consts = {0xC32794: 1 / 61, 0xBA0D5C: 0.1, 0xC3276C: 1.5, 0xBC1BBC: 10.0, 0xBA1C50: 0.9, 0xC322AC: 0.1, 0xC516D8: 1e-4, 0xBC07AC: 0.01, 0xBB3438: -4.0,
          0xBA0EC4: 0.5, 0xBA67FC: 1 / 3, 0xBC4E78: 2.0, 0xC323E8: -1 / 12, 0xC24C9C: 9999999.0}
check("float constants of the scheduler: 1/61, 0.1 (fade step, small mix), 1.5, 10, 0.9 (free jump above), 1e-4 (mix floor), 0.01 (idle layer), -4 (voice length), 1/3 (rpm filter), -1/12 (pitch)",
      all(abs(at(a, "<f") - v) <= abs(v) * 1e-6 for a, v in consts.items()), "")
check("pitch base is the double 2.0 at 0xbbb710", at(0xBBB710, "<d") == 2.0)
t = text(0x8A3D20, 634)
check("smoothing window of 0x8a3d20: starts at -30 (mov eax, 0xffffffe2) and the two loops stop at 0x1c and 0x1f, i.e. offsets -30..+30", "8a3dc9 mov eax, 0xffffffe2" in t and "cmp eax, 0x1b" in t and "cmp eax, 0x1e" in t)
t = text(0x8A2B50, 0x8A2D65 - 0x8A2B50)
check("job builder 0x8a2b50: refuses a full list (cmp [list+4], 0x20), copies 0x4f dwords (0x13c bytes) per job, gains at +0x10c / +0x110",
      "dword ptr [ecx + 4], 0x20" in t and "imul edi, edi, 0x13c" in t and "mov ecx, 0x4f" in t and "+ 0x10c]" in t and "+ 0x110]" in t)
calls = {tuple(l.split("\t")) for l in open(ROOT + "/analysis/calls.tsv").read().split("\n")[1:] if l}
check("call graph: 0x8a1740 calls 0x8a2d70, 0x8a1590 (rpm filter) and the pow at 0x757bb0; 0x8a2d70 calls 0x8a29f0 (nearest grain), 0x8a2b50 (jobs), 0x576500 and 0x576540 (generator)",
      all(c in calls for c in [("008a1740", "008a2d70"), ("008a1740", "008a1590"), ("008a1740", "00757bb0"), ("008a2d70", "008a29f0"), ("008a2d70", "008a2b50"), ("008a2d70", "00576500"), ("008a2d70", "00576540")]))
names = [exe[at(0xD47AF8 + 4 * k, "<I") - 0x400000:].split(b"\0")[0].decode() for k in range(8)]
check("the kind-name table at 0xd47af8: Accel, OverRun, UpGearExit, UpGearEngage, DownGearExit, DownGearEngage, Backfire, Pop",
      names == ["Accel", "OverRun", "UpGearExit", "UpGearEngage", "DownGearExit", "DownGearEngage", "Backfire", "Pop"], names)
dflt = text(0x89F880, 420)
check("0x89f880 initialises 10 one-shot trigger slots (0x30 bytes apart from +0x38): immediates 5, 2, 3, 4, 6, 7, 8, 9 and registers for the slots at +0x68 and +0x98 (kinds 0 and 1 by the decompiler): the kind index runs to 9",
      all(f"+ {o:#x}], {k}" in dflt for o, k in [(0x38, 5), (0xC8, 2), (0xF8, 3), (0x128, 4), (0x158, 6), (0x188, 7), (0x1B8, 8), (0x1E8, 9)])
      and re.search(r"\+ 0x68\], e[a-d]x", dflt) is not None and re.search(r"\+ 0x98\], e[a-d]x", dflt) is not None, "")

# --- the golden vectors --------------------------------------------------------------------------------------------------------
golden = ROOT + "/specs/data/audio-grain-golden.tsv"
rows = open(golden).read().split("\n")
steps = [r for r in rows if r.startswith("step ")]
check("committed vectors: 576 scheduler steps and 480 update steps, every field a hex bit pattern", len(steps) == 1056 and sum(r.startswith("sweep") for r in rows) == 24 and sum(r.startswith("engine") for r in rows) == 20, len(steps))
os.makedirs(OUT, exist_ok=True)
regen = OUT + "/golden_regen.tsv"
r = subprocess.run(["python3", ROOT + "/tools/audio/golden_grain.py", regen], capture_output=True, text=True)
check("tools/audio/golden_grain.py regenerates the committed file byte for byte from the executable", r.returncode == 0 and open(regen).read() == open(golden).read(), r.stderr[-200:])


def cargo(*a, **k):
    return subprocess.run(["cargo", *a], cwd=SS, capture_output=True, text=True, **k)


r = cargo("test", "-q", "-p", "ss-audio", "--lib", "grain")
check("cargo test grain: the scheduler and the engine update equal the 1,056 executable steps; unit tests of smoothing, forward play, jumps, idle layer, one-shot choice, tuning",
      r.returncode == 0 and "12 passed" in r.stdout, (r.stdout + r.stderr)[-300:])
r = cargo("test", "-q", "-p", "ss-audio-formats", "-p", "ss-audio")
check("ss-audio-formats and ss-audio tests pass", r.returncode == 0, (r.stdout + r.stderr)[-300:])
r = cargo("check", "-q", "-p", "ss-audio", "-p", "ss-sandbox", "-p", "ss-web", "--target", "wasm32-unknown-unknown")
check("ss-audio, ss-sandbox and ss-web (loader of the engine bank) build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:])
r = cargo("check", "-q", "-p", "ss-native", "--features", "audio", "--target", "x86_64-pc-windows-gnu", env={**os.environ, "CARGO_TARGET_DIR": ROOT + "/scratchpad/win/target"})
check("ss-native builds with the audio feature for Windows (the loader hands the bank to the director)", r.returncode == 0, r.stderr[-300:])

# --- numeric analysis of an offline render --------------------------------------------------------------------------------------
if not os.path.exists(BANK):
    print("SKIP render analysis: out/resident not extracted")
    done()
R = 44100
r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "tonic_check", "--", BANK, OUT)
check("tonic_check renders 11 steady rpm settings and a 12 s run", r.returncode == 0, r.stderr[-200:])


def wav(p):
    w = wave.open(p)
    return np.frombuffer(w.readframes(w.getnframes()), "<i2").astype(float) / 32768


blocks = [l.split("\t") for l in open(OUT + "/blocks.tsv").read().split("\n")[1:] if l]
b = open(BANK, "rb").read()
u = lambda o: struct.unpack_from("<I", b, o)[0]
p, sweeps = 0x1C, []
for _ in range(u(8)):
    ng, ch, kind = u(p), u(p + 4), u(p + 8)
    p += 12
    gr = []
    for _ in range(ng):
        m = u(p)
        p += 4
        its = []
        for _ in range(m):
            ns, ln = u(p), u(p + 4)
            its.append((ns, p + 20, ln))
            p += 20 + ln
        gr.append(its)
    sweeps.append((kind, gr))
acc = sweeps[0][1]
lens = [g[0][0] for g in acc]
n = len(lens)
sm = [sum(lens[min(max(i + o, 0), n - 1)] for o in range(-30, 31)) / 61 for i in range(n)]
small, large = min(lens[0], lens[-1]), max(lens[0], lens[-1])
STEP = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767]
IDX = [-1, -1, -1, -1, 2, 4, 6, 8]


def ima(item):
    ns, off, ln = item
    out, i, pr = [], 0, 0
    for k in range(ns):
        if k % 56 == 0:
            i, pr = struct.unpack_from(">Hh", b, off + k // 56 * 32)
        by = b[off + k // 56 * 32 + 4 + k % 56 // 2]
        nb = by & 15 if k % 2 == 0 else by >> 4
        s = STEP[i]
        v = (s >> 3) + (s >> 2) * (nb & 1) + (s >> 1) * (nb >> 1 & 1) + s * (nb >> 2 & 1)
        pr = max(-32768, min(32767, pr + (-v if nb & 8 else v)))
        i = max(0, min(88, i + IDX[nb & 7]))
        out.append(pr)
    return np.array(out, float) / 32768


def f0(s):
    """Smallest lag whose normalised autocorrelation reaches 85 % of the best peak between 25 and 900 Hz."""
    s = s - s.mean()
    f = np.fft.rfft(s, 2 * len(s))
    ac = np.fft.irfft(f * np.conj(f))[:len(s)]
    ac /= ac[0]
    lo, hi = R // 900, R // 25
    seg = ac[lo:hi]
    pk = [i for i in range(1, len(seg) - 1) if seg[i] > seg[i - 1] and seg[i] >= seg[i + 1] and seg[i] > 0.2]
    m = max(seg[i] for i in pk)
    first = [i for i in pk if seg[i] >= 0.85 * m][0]
    return R / (lo + first), ac


def lag_corr(ac, f):
    return float(ac[int(round(R / f))])


want, got, rate_b, ratios, refs = [], [], [], [], []
for k in range(11):
    rpm = k / 10
    inv = (1 / large - 1 / small) * (1 - rpm) + 1 / small
    target = min(1 / inv, large)
    L = float(np.median([int(r[3]) for r in blocks if r[0] == "steady" and int(r[1]) == k]))
    x = wav(f"{OUT}/steady_{k}.wav")[2 * R:2 * R + 40000]
    fr, ac = f0(x[:30000])
    want.append(target)
    got.append(L)
    rate_b.append(R / L)
    ratios.append((fr / (R / L), lag_corr(ac, 4 * R / L)))
    g = int(np.argmin([abs(s - target) for s in sm]))
    ref = np.concatenate([ima(acc[j][0]) + ima(acc[j][1]) for j in range(g, min(g + 8, n))]) * 0.4
    refs.append((g, f0(ref[:30000])[0] / (R / lens[g]), fr))
print("target length", [round(v) for v in want])
print("block median ", [round(v) for v in got])
print("f0 / block rate, corr at 4x", [(round(a, 2), round(c, 2)) for a, c in ratios])
print("reference grain, f0/(R/len), render f0", [(g, round(a, 2), round(f, 1)) for g, a, f in refs])
check("block length (output samples per update) equals the reciprocal-linear target of 0x8a1740 within 4 % at the 11 rpm settings (the block is the raw length of the grain chosen by its smoothed length) (754..3624 samples, f = (1/largest - 1/smallest)(1 - rpm) + 1/smallest)",
      all(abs(g / w - 1) < 0.04 for g, w in zip(got, want)), f"max {max(abs(g / w - 1) for g, w in zip(got, want)):.3f}")
check("block rate rises strictly with the rpm, 4.5 to 5 times from rpm 0 to 1 (12.2 to 58.4 per second)", all(a < c for a, c in zip(rate_b, rate_b[1:])) and 4.5 < rate_b[-1] / rate_b[0] < 5.0, [round(v, 1) for v in rate_b])
check("fundamental (autocorrelation, 25..900 Hz) is 4 x the block rate within 2 % at 9 of the 11 settings, 1 x at the others, and the 4 x periodicity is present at all (normalised correlation >= 0.5)",
      sum(abs(r[0] / 4 - 1) < 0.02 for r in ratios) >= 9 and all(abs(r[0] / 4 - 1) < 0.02 or abs(r[0] - 1) < 0.02 for r in ratios) and all(r[1] >= 0.5 for r in ratios), ratios)
check("the recording itself has f0 = 4 x (rate / grain length) at the grain matching each setting (the grains hold 4 firing events), and the render's f0 equals the recording's within 3 % where f0 is read at 4 x",
      all(abs(a - 4) < 0.2 for g, a, f in refs) and all(abs(f / (4 * R / lens[g]) - 1) < 0.03 or abs(f / (R / lens[g]) - 1) < 0.03 for g, a, f in refs), refs)
x = wav(OUT + "/run.wav")
d = np.abs(np.diff(x))
bl = [(int(r[2]), int(r[3])) for r in blocks if r[0] == "run"]
rat = np.array([abs(x[s] - x[s - 1]) / np.sqrt(np.mean(d[s - 300:s + 300] ** 2)) for s, _ in bl[1:] if 300 < s < len(x) - 300])
y = np.concatenate([ima(g[0]) for g in acc])
dy = np.abs(np.diff(y))
print("boundary jump / local rms: median %.2f p99 %.2f max %.2f; run max/rms %.1f; recording max/rms %.1f" % (np.median(rat), np.percentile(rat, 99), rat.max(), d.max() / np.sqrt(np.mean(d ** 2)), dy.max() / np.sqrt(np.mean(dy ** 2))))
check("continuity over the 12 s run (%d block boundaries, rpm rising then falling, load 1 then 0): jump at a boundary / local rms of the sample difference has median < 1 and p99 < 4.5" % len(rat),
      np.median(rat) < 1.0 and np.percentile(rat, 99) < 4.5, f"median {np.median(rat):.2f} p99 {np.percentile(rat, 99):.2f} max {rat.max():.2f}")
check("no click: the largest sample difference of the run is below 10 x the rms of the differences, and below the recording's own (20)",
      d.max() / np.sqrt(np.mean(d ** 2)) < 10 and d.max() / np.sqrt(np.mean(d ** 2)) < dy.max() / np.sqrt(np.mean(dy ** 2)), f"{d.max() / np.sqrt(np.mean(d ** 2)):.1f} vs {dy.max() / np.sqrt(np.mean(dy ** 2)):.1f}")
check("level: peak below full scale and rms 0.05..0.5 over the run (tuning master 0.4)", 0.2 < np.abs(x).max() < 1.0 and 0.05 < x.std() < 0.5, f"peak {np.abs(x).max():.3f} rms {x.std():.3f}")
check("the run falls back: the median block rate of the last second (rpm 0.3, load 0) is under 0.6 of seconds 7..8 (rpm 0.9 to 1.0), and above the steady rpm 0.2 rate",
      np.median([R / l for s, l in bl if 11 * R < s < 12 * R]) < 0.6 * np.median([R / l for s, l in bl if 7 * R < s < 8 * R]) and np.median([R / l for s, l in bl if 11 * R < s < 12 * R]) > rate_b[2], "")
done()
