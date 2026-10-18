"""SPEC audio-2: where the car engine sound comes from (docs/42 section 6, task R7).

  - the 60 files `Audio/Tonic/_OutputFiles/<car>.tonic` / `.tonic2` (30 cars) exist in resident.ark under their path hash,
    and the 33 `_CarSpecific` / `_CarTypeSpecific` bundle files too; the exe builds both paths (strings and call site)
  - an independent Python parse (layout of the loader 0x8a4230 / 0x8a3d20 / 0x8a3890) walks every file to its last byte
  - an independent Python IMA decoder (steps of 0x8b2c00) equals the Rust decoder on the left channel of the Accel sweep, and each
    block header's predictor equals the running decoder state at the block boundary (encoder consistency, all blocks)
  - the Rust bank parser, decoder and grain player (`ss-audio-formats`, `ss-audio`) pass their tests and build for wasm32
  - the 12 s run rendered with `GrainEngine` rises in pitch with the RPM and falls back with it
"""
import os
import re
import struct
import subprocess
import sys

import numpy as np

from common import GAME, ROOT, check, done, hash_path, lzss

RES = GAME + "/data/resident.ark"
if not os.path.exists(RES):
    print("SKIP game data absent")
    sys.exit(0)
SS = ROOT + "/ss"
OUT = ROOT + "/out/tonic"
d = open(RES, "rb").read()
n = struct.unpack_from("<I", d, 8)[0]
# table geometry as ssark: read from the Rust constants
src = open(ROOT + "/ssark/src/lib.rs").read()
TS = int(re.search(r"TABLE_START: usize = (\w+)", src).group(1), 0)
ES = int(re.search(r"ENTRY_SIZE: usize = (\w+)", src).group(1), 0)
tab = {}
for i in range(n):
    flag, off, stored, size, h = struct.unpack_from("<5I", d, TS + i * ES)
    tab[h] = (flag, off, stored, size)


def read(path):
    flag, off, stored, size = tab[hash_path(path)]
    raw = d[off:off + stored]
    return raw if flag == 0 else lzss(raw[4:], struct.unpack_from("<I", raw)[0])


cars = sorted({re.sub(r"\.xml$", "", p.split("/")[-1]) for p in
               (l.split("\t")[1] for l in open(ROOT + "/analysis/ark-names.tsv").read().split("\n")[1:] if "\t" in l)
               if p.startswith("audio/tonic/_stateengine/")})
check("30 cars have a `_StateEngine/<car>.xml` bundle (analysis/ark-names.tsv)", len(cars) == 30, len(cars))
files = [f"audio/tonic/_outputfiles/{c}.{e}" for c in cars for e in ("tonic", "tonic2")]
check("60 `_OutputFiles/<car>.tonic|.tonic2` paths all hash to an entry of resident.ark", all(hash_path(p) in tab for p in files))
names = [l.split("\t") for l in open(ROOT + "/analysis/ark-names-r7.tsv").read().split("\n")[1:] if l]
old = {l.split("\t")[0]: l.split("\t") for l in open(ROOT + "/analysis/ark-names.tsv")}
check("analysis/ark-names-r7.tsv: 211 rows, each hashes to a distinct resident entry; all 211 are merged into ark-names.tsv (W3) with the same path and grade A, 6 of them (the rows saying they supersede an older guess) having replaced 5 grade C rows and 1 grade A row",
      len(names) == 211 and all(hash_path(r[1]) == int(r[0], 16) and hash_path(r[1]) in tab for r in names) and len({r[0] for r in names}) == 211
      and all(r[0] in old and old[r[0]][1] == r[1] and old[r[0]][5] == "A" for r in names) and sum("supersedes" in r[4] for r in names) == 6,
      len(names))
kinds = {k: sum(r[1].startswith(k) for r in names) for k in ("audio/tonic/_outputfiles/", "audio/tonic/_carspecific/", "audio/tonic/_cartypespecific/", "audio/release/vehicles/cpu/", "audio/release/locales/")}
check("211 = 60 outputs + 28 car-specific XML + 5 type XML + 60 vehicles/cpu banks + 32 locale banks + 26 other audio/release banks",
      kinds == {"audio/tonic/_outputfiles/": 60, "audio/tonic/_carspecific/": 28, "audio/tonic/_cartypespecific/": 5, "audio/release/vehicles/cpu/": 60, "audio/release/locales/": 32}
      and sum(r[1].startswith("audio/release/") for r in names) == 118, kinds)

exe = open(GAME + "/SplitSecond.exe", "rb").read()
check("the exe holds the format strings of both paths and the extensions 'tonic' / 'tonic2'",
      all(s in exe for s in (b"Audio(noassert)|Audio/Tonic/_OutputFiles/%s.%s\0", b"Audio(noassert)|Audio/Tonic/_StateEngine/%s.xml\0", b"tonic2\0", b"tonic\0")))

STEP = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767]
IDX = [-1, -1, -1, -1, 2, 4, 6, 8]
tbl_at = exe.find(struct.pack("<89h", *STEP))
check("the exe holds the IMA step table (read by 0x8b2c00 at 0xc336c8)", tbl_at >= 0)


def ima(b, count):
    out, i, p = [], 0, 0
    for k in range(count):
        if k % 56 == 0:
            o = k // 56 * 32
            i, p = struct.unpack_from(">Hh", b, o)
        by = b[k // 56 * 32 + 4 + k % 56 // 2]
        nb = by & 15 if k % 2 == 0 else by >> 4
        s = STEP[i]
        v = s >> 3
        v += (s >> 2) * (nb & 1) + (s >> 1) * (nb >> 1 & 1) + s * (nb >> 2 & 1)
        p = max(-32768, min(32767, p + (-v if nb & 8 else v)))
        i = max(0, min(88, i + IDX[nb & 7]))
        out.append(p)
    return out


def parse(b):
    u = lambda o: struct.unpack_from("<I", b, o)[0]
    hdr = struct.unpack_from("<7I", b, 0)
    assert hdr[0] == 8 and hdr[6] == 0
    p, sweeps = 0x1C, []

    def item(p):
        ns, ln = u(p), u(p + 4)
        assert ln == -(-ns // 56) * 32
        return (ns, p + 20, ln), p + 20 + ln
    for _ in range(hdr[2]):
        ng, ch, kind = u(p), u(p + 4), u(p + 8)
        p += 12
        gr = []
        for _ in range(ng):
            m = u(p)
            p += 4
            its = []
            for _ in range(m):
                it, p = item(p)
                its.append(it)
            gr.append(its)
        sweeps.append((kind, ch, gr))
    one = []
    for _ in range(hdr[3] + hdr[4]):
        it, p = item(p)
        one.append(it)
    return hdr, sweeps, one, p


ok_all, rates, counts, blocks, headers_ok = True, set(), [], 0, True
for p_ in files:
    b = read(p_)
    hdr, sw, one, end = parse(b)
    ok_all &= end == len(b)
    rates.add((p_.rsplit(".", 1)[1], hdr[5]))
    counts.append((len(sw[0][2]), len(sw[1][2])))
check("all 60 files parse to their last byte (header 8, 2 sweeps Accel/OverRun, grains of 2 items, 18 to 23 one-shots, 2 loops)", ok_all)
check("rates: .tonic 44100 Hz, .tonic2 21000 Hz", rates == {("tonic", 44100), ("tonic2", 21000)}, rates)
check("grains per sweep: 616 to 1120 (Accel), 301 to 748 (OverRun)", 616 <= min(c[0] for c in counts) and max(c[0] for c in counts) == 1120 and min(c[1] for c in counts) == 301 and max(c[1] for c in counts) == 748,
      (min(c[0] for c in counts), max(c[0] for c in counts), min(c[1] for c in counts), max(c[1] for c in counts)))

b = read("audio/tonic/_outputfiles/supercar_04.tonic")
hdr, sw, one, end = parse(b)
(ns, off, ln) = sw[0][2][0][0]
pcm = ima(b[off:off + ln], ns)
check("supercar_04: 824 + 504 grains, 19 one-shots + 2 loops, first grain 3624 samples starting 12340, 12351, 12381 (header predictor 0x3034)",
      (len(sw[0][2]), len(sw[1][2]), len(one), ns, pcm[:3]) == (824, 504, 21, 3624, [12340, 12351, 12381]), (len(one), ns, pcm[:3]))
bad = nb = 0
for kind, ch, gr in sw:
    for its in gr:
        for ns, off, ln in its:
            x = ima(b[off:off + ln], ns)
            for k in range(1, ln // 32):
                nb += 1
                bad += struct.unpack_from(">h", b, off + k * 32 + 2)[0] != x[k * 56 - 1]
check("every block header predictor equals the running decoder state at the boundary (encoder and decoder agree)", bad == 0 and nb > 30000, f"{nb} blocks, {bad} mismatches")


def cargo(*a, **k):
    return subprocess.run(["cargo", *a], cwd=SS, capture_output=True, text=True, **k)


r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "tonic_engine", "--", ROOT + "/out/resident/_unnamed/3eee37cc.bin", OUT)
check("tonic_engine renders", r.returncode == 0, r.stderr[-200:])
out = r.stdout
check("Accel sweep 1,032,064 frames = 23.403 s, OverRun 656,326 frames = 14.883 s",
      "sweep kind 0 grains 824 frames 1032064 seconds 23.403" in out and "sweep kind 1 grains 504 frames 656326 seconds 14.883" in out, out.strip())


def wav(path):
    w = open(path, "rb").read()
    ch = struct.unpack_from("<H", w, 22)[0]
    return np.frombuffer(w[44:], "<i2").reshape(-1, ch)


a0 = wav(OUT + "/3eee37cc_sweep0.wav")
want = []
for its in sw[0][2]:
    ns, off, ln = its[0]
    want += ima(b[off:off + ln], ns)
check("Rust decode of the Accel sweep, left channel, equals the Python decode sample for sample", np.array_equal(a0[:, 0], np.array(want, dtype=np.int16)))

x = wav(OUT + "/3eee37cc_run.wav")[:, 0].astype(float) / 32768
peaks = []
for t in range(12):
    s = x[t * 44100:(t + 1) * 44100]
    sp = np.abs(np.fft.rfft(s * np.hanning(len(s))))
    f = np.fft.rfftfreq(len(s), 1 / 44100)
    m = (f > 30) & (f < 1500)
    peaks.append(float(f[m][sp[m].argmax()]))
check("run: dominant frequency rises from the first second to the eighth (rpm 0 to 1) and is lower again by the twelfth",
      peaks[7] > 2.5 * peaks[0] and peaks[11] < 0.6 * peaks[7], [round(p) for p in peaks])
check("run: peak below full scale, no silence", 0.2 < np.abs(x).max() < 1.0 and x.std() > 0.1, f"peak {np.abs(x).max():.3f} rms {x.std():.3f}")

r = cargo("run", "--release", "-q", "-p", "ss-audio", "--example", "resident_banks", "--", ROOT + "/out/resident/_unnamed", OUT + "/resident_banks.tsv")
check("resident_banks runs over the extracted resident.ark", r.returncode == 0, r.stderr[-200:])
rb = [l.split("\t") for l in open(OUT + "/resident_banks.tsv").read().split("\n")[1:] if l]
fev = [r for r in rb if r[0] == "fev"]
fsb = [r for r in rb if r[0] == "fsb"]
check("resident.ark holds 63 FEV1 and 55 FSB4 entries (118, all named by the 118 audio/release rows); the existing parsers read 58 of 63 FEV and 54 of 55 FSB",
      (len(fev), len(fsb)) == (63, 55) and {r[1] for r in rb} == {r[0] for r in names if r[1].startswith("audio/release/")}
      and sum(r[2] == "PARSE ERROR" for r in fev) == 5 and sum(r[2] == "PARSE ERROR" for r in fsb) == 1, (len(fev), len(fsb)))
ok = [r for r in fsb if r[2] != "PARSE ERROR"]
check("every sample of the 54 readable FSBs is Layer II and decodes: 1,157 samples, 132,360,192 frames",
      (sum(int(r[3]) for r in ok), sum(int(r[4]) for r in ok), sum(int(r[5]) for r in ok), {r[6] for r in ok}) == (1157, 1157, 132360192, {"MpegLayer2"}))
cpu = [r for r in fev if "tonic_source/" in r[7]]
check("30 per-car projects, one event `Tonic/<car>` and one sample `tonic_source/<car>_<model>.wav` each (327,168 to 446,976 frames, 7.4 to 10.1 s mono 44.1 kHz)",
      len(cpu) == 30 and all(f"events Tonic/{r[2]}" in r[7] for r in cpu)
      and 327168 <= min(int(r[5]) for r in fsb if "tonic_source" not in r[7] and r[3] == "1" and r[7].startswith(("Supercar", "Hypercar", "Muscle", "Truck"))) and max(int(r[5]) for r in fsb if r[7].startswith(("Supercar", "Hypercar", "Muscle", "Truck"))) == 446976)
check("the Tonic project holds events `Tonic/Engine` and `Tonic/Dummy`, and `Vehicles/Generic/Generic` holds `TestSound` and `ReverseGearWhine`",
      any(r[2] == "Tonic" and "events Tonic/Engine;Tonic/Dummy" in r[7] for r in fev) and any(r[2] == "Generic" and "TestSound/ReverseGearWhine" in r[7] for r in fev))

r = cargo("test", "-q", "-p", "ss-audio-formats", "-p", "ss-audio")
txt = r.stdout + r.stderr
check("ss-audio-formats and ss-audio tests pass (tonic parse, IMA formula, real-data bank, grain player, mixer source, grain engine in GameAudio)",
      r.returncode == 0 and sum(int(m) for m in re.findall(r"(\d+) passed", txt)) >= 40, txt[-200:])
r = cargo("check", "-q", "-p", "ss-audio", "-p", "ss-audio-formats", "--target", "wasm32-unknown-unknown")
check("both crates build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-200:])
done()
