"""Golden vectors for the volume of an AI car's engine event (docs/42 section 9.4, task G23): the executable's own per-car controller `0x840160` run
on a fabricated car object and a stream of `UpdateCar` messages whose kind byte (`+4`) is 0 (an AI car). The callees that reach FMOD or other objects are
hooked: the clock (`0x405430`, which returns the frame time), the engine update `0x85bda0` (its volume argument is recorded) and the crash controller `0x83f030`.
`ss_audio::ai_engine::AiVoice` has to produce the recorded volumes bit for bit.

Usage: golden_ai_volume.py OUT.tsv. Row: `vol DT | MPH FLAG ... | VOLUME ...`, every number the bit pattern of an f32 (the flag is 0 or 1).
Never the game: the interpreter executes bytes of the file on disk.
"""
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from dsp_env import DEmu  # noqa: E402
from emu import bits, f32  # noqa: E402

CAR, MSG = 0x46000000, 0x47000000


def h(x):
    return "%08x" % bits(f32(x))


def run(dt, frames):
    e = DEmu()
    seen = []
    e.hook(0x40E3B0, lambda x: None, pops=0)
    e.hook(0x405430, lambda x: x.fpush(dt), pops=0)
    e.hook(0x85BDA0, lambda x: seen.append(x.rf(x.regs["esp"] + 4)), pops=12)
    e.hook(0x83F030, lambda x: None, pops=8)
    e.wf(CAR + 0x21C, 1.0)  # set by the car's start, 0x83f00f
    e.wf(CAR + 0x220, 1.0)
    e.wb(CAR + 0x20C, b"\x01")
    for mph, flag in frames:
        e.wb(MSG + 4, b"\x00")
        e.wb(MSG + 0x38, bytes([flag]))
        e.wf(MSG + 0x3C, 0.0)
        e.wf(MSG + 0x40, mph / 2.2374146 * 2.2374146)
        e.regs["esp"] = 0x7F000000
        e.call(0x840160, ecx=CAR, args=[MSG])
    return seen


def main():
    r = random.Random(5)
    rows = []
    for dt in (1 / 60, 1 / 30, 1 / 120, 0.0166667, 0.1):
        for pattern in range(8):
            frames, mph, flag = [], 0.0, 0
            for k in range(180):
                if k % 45 == 0:
                    mph = f32(r.choice([0.0, 6.0, 12.5, 24.0, 25.0, 60.0, 130.0, r.uniform(0, 80)]))
                    flag = 1 if (pattern % 3 == 2 and r.random() < 0.4) else 0
                frames.append((mph, flag))
            vols = run(f32(dt), frames)
            assert len(vols) == len(frames)
            rows.append("vol %s | %s | %s" % (h(dt), " ".join("%s:%d" % (h(m), f) for m, f in frames), " ".join(h(v) for v in vols)))
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
