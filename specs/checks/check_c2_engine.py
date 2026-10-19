"""SPEC audio-4: the Tonic state engine, the post-sum DSP and the world sounds of the car (docs/42 sections 8.2 to 8.8, task C2).

  - the executable's own tables: the six state vtables point into the handlers 0x85d610..0x85f610, the per-frame update 0x8576e0 is slot 4
    of the cEngine vtable 0xc2a5c0, the literals of the message builder (200 mph, 2.2374146 mph per m/s) and of the DSP
  - the vectors of the DSP chain (`tools/audio/golden_dsp.py`, 352 rows) and of the state engine (`tools/audio/golden_state.py`: parser, 23
    callbacks, the machine over 800 frames, the whole frame 0x8576e0 over 400 frames) are regenerated from the executable's bytes and equal
    the committed files; `cargo test` replays them bit for bit in Rust
  - offline renders of a scripted drive of two cars through the state engine, the grains and the DSP (nothing is played), analysed here:
    level, rpm follows the speed with the gear sawtooth, the brightness follows the rpm, no click at the block joins, the gear one-shots
    fire exactly on the state transitions and each fired trigger starts one voice
  - the tyre function 0x8ceba0 equals the Rust transcription on 600 executable cases (tools/audio/golden_tyre.py)
  - offline renders of the world sounds (`ss-sandbox/tests/audio_world.rs`, out/audio-events): the 407 swoosh boxes of the nine level files and a
    car passing one at three speeds, the 37 menu events, a car-car contact against an opponent, the tyre loops of a slalom and an overturned
    opponent's crash and roll events
"""
import collections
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
OUT = ROOT + "/out/tonic/c2"
if not os.path.exists(EXE_PATH):
    print("SKIP game data absent")
    sys.exit(0)
exe = open(EXE_PATH, "rb").read()


def at(va, fmt):
    return struct.unpack_from(fmt, exe, va - 0x400000)[0]


VT = {"NormalDriving": 0xC29E78, "Skidding": 0xC29ED8, "RevLimiter": 0xC29EA8, "GearUpWobble": 0xC29F68, "GearChangeUp": 0xC29F08, "GearChangeDown": 0xC29F38}
STUBS = (0x56A680, 0x7ED780, 0x856FB0)
ptrs = {n: [at(v + 4 * k, "<I") for k in range(2, 8)] for n, v in VT.items()}
live = {n: [p for p in ps if p not in STUBS] for n, ps in ptrs.items()}
check("the six state vtables hold 21 handler slots (20 distinct functions, 0x85f110 is shared by the two shifts) inside 0x85d610..0x85f610; the rest are the shared no-op stubs",
      sum(len(v) for v in live.values()) == 21 and len({p for v in live.values() for p in v}) == 20 and all(0x85D610 <= p < 0x85F620 for v in live.values() for p in v), {n: [hex(p) for p in v] for n, v in live.items()})
check("cEngine@Car@Audio vtable 0xc2a5c0: slot 4 is 0x85bc60 (the wrapper of the per-frame update 0x8576e0)", at(0xC2A5C0 + 16, "<I") == 0x85BC60)
check("message builder 0x4bc300: 200 mph cap of the slowest wheel at 0xba62c0, 3.0 at 0xba3850; tyre function 0x8ceba0: mph per m/s 2.2374146 at 0xbb7cc4",
      (at(0xBA62C0, "<f"), at(0xBA3850, "<f")) == (200.0, 3.0) and abs(at(0xBB7CC4, "<f") - 2.2374146) < 1e-6)

# --- golden vectors -------------------------------------------------------------------------------------------------------------
os.makedirs(OUT, exist_ok=True)
for tool, golden, name in [("golden_dsp.py", "audio-dsp-golden.tsv", "DSP chain"), ("golden_state.py", "audio-state-golden.tsv", "state engine"), ("golden_tyre.py", "audio-tyre-golden.tsv", "tyre function")]:
    regen = OUT + "/regen_" + golden
    r = subprocess.run(["bash", "-c", f"cd {ROOT}/tools/audio && ulimit -v 4000000; timeout 1500 python3 {tool} {regen}"], capture_output=True, text=True)
    same = r.returncode == 0 and open(regen).read() == open(ROOT + "/specs/data/" + golden).read()
    check(f"tools/audio/{tool} regenerates the committed {name} vectors byte for byte from the executable", same, r.stderr[-200:])
state_rows = open(ROOT + "/specs/data/audio-state-golden.tsv").read().split("\n")
check("state vectors: 3 parsed bundles, the 23 callbacks, 800 machine frames and 400 whole-frame updates",
      sum(r.startswith("base ") for r in state_rows) == 3 and sum(r.startswith("uframe ") for r in state_rows) == 400 and sum(r.startswith("frame ") for r in state_rows) == 800,
      (sum(r.startswith("base ") for r in state_rows), sum(r.startswith("uframe ") for r in state_rows), sum(r.startswith("frame ") for r in state_rows)))


def cargo(*a, **k):
    return subprocess.run(["cargo", a[0], "-j", "3", *a[1:]], cwd=SS, capture_output=True, text=True, **k)


r = cargo("test", "-q", "-p", "ss-audio", "--lib")
check("cargo test -p ss-audio: DSP biquads, saturator and chain, parser, callbacks, machine and frame equal the executable bit for bit", r.returncode == 0 and "0 failed" in r.stdout, (r.stdout + r.stderr)[-300:])
r = cargo("check", "-q", "-p", "ss-audio", "-p", "ss-sandbox", "-p", "ss-web", "--target", "wasm32-unknown-unknown")
check("ss-audio, ss-sandbox and ss-web build for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:])
src = "".join(open(ROOT + "/ss/ss-audio/src/" + p).read() for p in ["tonic_dsp.rs", "state/mod.rs", "state/update.rs", "state/machine.rs", "state/callbacks.rs", "state/slot.rs"])
check("the new modules keep forbid(unsafe_code) (crate attribute) and contain no unsafe block", "unsafe " not in src and "forbid(unsafe_code)" in open(ROOT + "/ss/ss-audio/src/lib.rs").read())

# --- offline renders -----------------------------------------------------------------------------------------------------------
if not os.path.isdir(GAME + "/data"):
    print("SKIP render analysis: game data absent")
    done()
r = cargo("test", "-q", "-p", "ss-sandbox", "--test", "audio_state")
check("ss-sandbox test audio_state renders the scripted drive of two cars (state engine, grains, DSP) to out/tonic/c2", r.returncode == 0 and os.path.exists(OUT + "/supercar_04.wav"), (r.stdout + r.stderr)[-300:])
R = 44100


def load(car, shots=False):
    tag = "_shots" if shots else ""
    w = wave.open(f"{OUT}/{car}{tag}.wav")
    x = np.frombuffer(w.readframes(w.getnframes()), "<i2") / 32768.0
    rows = [l.split("\t") for l in open(f"{OUT}/{car}{tag}.tsv").read().split("\n")[1:] if l]
    return x, rows


for car in ["supercar_04", "musclecar_12"]:
    x, rows = load(car)
    n = len(rows)
    rms, peak, clip = float(np.sqrt((x ** 2).mean())), float(abs(x).max()), float((abs(x) >= 0.999).mean())
    check(f"{car}: level of the render rms {rms:.3f} in 0.05..0.4, peak {peak:.2f}, clipped samples {clip * 100:.3f}% (< 0.1%)", 0.05 < rms < 0.4 and peak <= 1.0 and clip < 1e-3)
    check(f"{car}: {len(x)} samples = {n} frames of 735, all finite", len(x) == n * 735 and np.isfinite(x).all())
    speed = np.array([float(r[1]) for r in rows])
    rpm = np.array([float(r[5]) for r in rows])
    leg = slice(2 * 60 + 60, 16 * 60)
    c = float(np.corrcoef(speed[leg], rpm[leg])[0, 1])
    act = [r[6] for r in rows]
    ups = [i for i in range(1, n) if "GearChangeUp" in act[i] and "GearChangeUp" not in act[i - 1]]
    drops = [rpm[i - 5] - rpm[min(n - 1, i + 40)] for i in ups]
    check(f"{car}: at full throttle the rpm follows the speed (correlation {c:.2f} > 0.5) and falls after each of the {len(ups)} up-shifts (median drop {np.median(drops) if drops else 0:.2f})",
          c > 0.5 and len(ups) >= 1 and float(np.median(drops)) > 0.05)
    lift = slice(15 * 60 + 30, 18 * 60)
    check(f"{car}: the rpm falls when the throttle is released (speed 135 to 95 mph over 3 s): {rpm[15 * 60 + 30]:.2f} to {rpm[18 * 60 - 1]:.2f}", rpm[15 * 60 + 30] > rpm[18 * 60 - 1] + 0.05)
    cent, rr = [], []
    for s in range(0, n - 30, 15):
        y = x[s * 735:s * 735 + R // 2] * np.hanning(R // 2)
        S = abs(np.fft.rfft(y))
        f = np.fft.rfftfreq(len(y), 1 / R)
        cent.append((S * f).sum() / S.sum())
        rr.append(rpm[s:s + 30].mean())
    cc = float(np.corrcoef(cent, rr)[0, 1])
    check(f"{car}: the spectral centroid of the render follows the rpm (correlation {cc:.2f} > 0.6 over {len(cent)} half-second windows)", cc > 0.6)
    j = abs(np.diff(x))
    idx = np.arange(len(j))
    ratio = float(j[(idx + 1) % 735 == 0].mean() / j[(idx + 1) % 735 != 0].mean())
    check(f"{car}: continuity, mean step at the 735-sample joins over mean step inside the blocks {ratio:.3f} (0.9 to 1.1)", 0.9 < ratio < 1.1)

    ev = collections.defaultdict(set)
    for i, r_ in enumerate(rows):
        for k in r_[7].split(","):
            if k and k != "9":
                ev[k].add(i)
    ent_up = {i for i in range(1, n) if "GearChangeUp" in act[i] and "GearChangeUp" not in act[i - 1]}
    ext_up = {i for i in range(1, n) if "GearChangeUp" in act[i - 1] and "GearChangeUp" not in act[i]}
    ent_dn = {i for i in range(1, n) if "GearChangeDown" in act[i] and "GearChangeDown" not in act[i - 1]}
    ext_dn = {i for i in range(1, n) if "GearChangeDown" in act[i - 1] and "GearChangeDown" not in act[i]}
    check(f"{car}: UpGearExit (kind 0) fires on the {len(ent_up)} entries of GearChangeUp (+ pops), UpGearEngage (1) on its {len(ext_up)} exits, DownGearExit (2) on the {len(ent_dn)} entries of GearChangeDown, DownGearEngage (3) on its {len(ext_dn)} exits",
          ent_up <= ev["0"] and ext_up <= ev["1"] and ent_dn == ev["2"] and ext_dn == ev["3"] and len(ent_up) >= 1 and len(ent_dn) >= 1, (sorted(ev["0"])[:6], sorted(ent_up)[:6], sorted(ev["2"])[:6], sorted(ent_dn)[:6]))
    xs, rs = load(car, True)
    fired = sum(1 for r_ in rs if r_[7])
    started = sum(1 for r_ in rs if int(r_[8]) > 0)
    mism = sum(1 for r_ in rs if bool(r_[7]) != (int(r_[8]) > 0))
    check(f"{car}: each of the {fired} frames with a trigger starts voices ({started} frames did; {mism} differ, cap of 16 voices)", mism <= 0.02 * len(rs) and fired > 100)
    ratios = []
    for i in sorted(ent_dn | ent_up):
        a = np.sqrt((xs[(i - 1) * 735:i * 735] ** 2).mean())
        b = np.sqrt((xs[i * 735:(i + 3) * 735] ** 2).mean())
        ratios.append(b / max(a, 1e-6))
    med = float(np.median(ratios))
    check(f"{car}: the shots-only render (loops muted) rises at the gear events: median level ratio after/before {med:.2f} > 1.2 over {len(ratios)} events", med > 1.2)

# --- world sounds ----------------------------------------------------------------------------------------------------------------
r = cargo("test", "-q", "-p", "ss-sandbox", "--test", "audio_world")
check("ss-sandbox test audio_world: 407 swoosh boxes (152 light, 104 medium, 66 heavy, 58 sign, 24 gantry, 3 unusable), one start per approach at 15 / 30 / 45 m/s (velocity 0 / 0.28 / 0.97, the first plays nothing), 37 of 37 menu events start, the car-car contact, the tyre slalom and the rolling opponent",
      r.returncode == 0 and "5 passed" in r.stdout, (r.stdout + r.stderr)[-300:])
EV = ROOT + "/out/audio-events"


def log(name):
    rows = [l.split("\t") for l in open(f"{EV}/{name}.tsv").read().split("\n")[1:] if l]
    return rows


def wav_mono(name):
    w = wave.open(f"{EV}/{name}.wav")
    x = np.frombuffer(w.readframes(w.getnframes()), "<i2") / 32768.0
    return x.reshape(-1, 2).mean(1)


sw = [r for r in log("swooshes") if r[5] != "-"]
gains = collections.defaultdict(list)
for r in sw:
    gains[round(float(r[2]), 2)].append(float(r[3]))
ps = sorted(gains)
check(f"swooshes: the two audible passes (30 and 45 m/s) carry velocity {ps} and a louder recording for the faster pass (gains {[round(max(gains[p]), 3) for p in ps]})",
      len(ps) == 2 and ps[0] > 0.2 and ps[1] > 0.9 and max(gains[ps[1]]) >= max(gains[ps[0]]) and all(r[1].endswith("OVERHEAD_LIGHT") for r in sw))
x = wav_mono("swooshes")
ticks = sorted({int(r[0]) for r in sw})
rise = []
for t in ticks:
    a, b = x[max(0, t - 3) * 735:t * 735], x[t * 735:(t + 20) * 735]
    rise.append(np.sqrt((b ** 2).mean()) / max(np.sqrt((a ** 2).mean()), 1e-6))
check(f"swooshes: the render rises at each of the {len(ticks)} starts (level over the next 20 ticks / level over the 3 before: {', '.join('%.0f' % v for v in rise)})", len(ticks) == 2 and min(rise) > 5)

mn = [r for r in log("menu") if not r[1].endswith("#tick")]
names = {r[1] for r in mn}
xm = wav_mono("menu")
seg = [float(np.sqrt((xm[i * 20 * 735:(i + 1) * 20 * 735] ** 2).mean())) for i in range(37)]
check(f"menu: 37 events, each with at least one recording, all in Menu/ (Menu/Menu, HUD, Elimination, Loading_loop, Music...), every 0.27 s segment of the render audible (min rms {min(seg):.4f})",
      len(names) == 37 and all(n.startswith("Menu/") for n in names) and min(seg) > 1e-4, len(names))

ch = [r for r in log("carhit") if r[1] == "Collision/Generic/CarHit"]
size = float(ch[0][2])
check(f"car contact: one Collision/Generic/CarHit event of size {size:.2f} = closing speed x 0.018645 x 3.5, two layers ({', '.join(r[5] for r in ch)}), a single start for the whole overlap",
      len(ch) == 2 and all(r[1] == "Collision/Generic/CarHit" for r in ch) and 0.1 < size < 3.0)

ty = [[float(v) for v in l.split("\t")] for l in open(EV + "/tyres.tsv").read().split("\n")[1:] if l]
ty = np.array(ty)
xt = wav_mono("tyres")
fr = np.array([np.sqrt((xt[i * 735:(i + 1) * 735] ** 2).mean()) for i in range(len(ty))])
cs = float(np.corrcoef(ty[:, 4], fr)[0, 1])
cw = float(np.corrcoef(ty[:, 5], fr)[0, 1])
check(f"tyres: surfaces {sorted({int(v) for v in ty[:, 2]})} in 1..4, parameters in 0..1, the render follows the skid (corr {cs:.2f}) and the wheel spin (corr {cw:.2f}), all above 0.3",
      set(ty[:, 2]) <= {1.0, 2.0, 3.0, 4.0} and ty[:, 3:7].min() >= 0 and ty[:, 3:7].max() <= 1.0001 and cs > 0.3 and cw > 0.3)
tl = [r for r in log("tyre_events") if r[1].startswith("Surface/") and r[5] != "-"]
check(f"tyres: the Surface events of both sides play ({len(tl)} recordings logged over {len(ty)} ticks: {sorted({r[1].split('#')[0] for r in tl})})",
      {"Surface/Tarmac/Tyre_Left", "Surface/Tarmac/Tyre_Right"} <= {r[1].split("#")[0] for r in tl})

ai = log("aicar")
crash = [r for r in ai if r[1] == "GenericPowerPlays/AI_CAR/CRASH"]
roll = [r for r in ai if r[1].startswith("GenericPowerPlays/AI_CAR/ROLL#tick") and r[5] != "-"]
loud = sum(1 for r in roll if float(r[3]) > 0)
check(f"AI car: the overturned opponent starts AI_CAR/CRASH once ({len(crash)} start, tick {crash[0][0] if crash else '-'}) and the AI_CAR/ROLL loop follows with rollspeed ({len(roll)} ticks, {loud} with a non-zero gain, first at tick {roll[0][0] if roll else '-'})",
      len(crash) == 1 and len(roll) > 100 and loud > 100 and int(roll[0][0]) <= int(crash[0][0]) + 2)
done()
