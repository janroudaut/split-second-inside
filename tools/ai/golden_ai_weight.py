"""Golden vectors for the victim weight rule of the AI candidate evaluation `0x4360f0` (docs/46 section 5.12): after the estimator `0x448fe0` answered a zone and
its weight, the car counts as a victim when `weight / window >= clamp((window - 2) / 4, 0, 1) x 0.4` (constants `0xd0643c`, `0xd06438`, `0xd06434`). The
interpreter runs the instructions `0x4363ba` .. `0x43642c` (accept) / `0x4364a9` (reject) of the executable on the zone record and the weight.

    golden_ai_weight.py write   -> specs/data/ai-golden-victim-weight.tsv
    golden_ai_weight.py check   -> exit 1 when the file differs from what the interpreter produces now

Rows: `w <weight> <start> <end> => <accept>` (hex f32 bit patterns, accept 0 or 1).
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import emu as _emu  # noqa: E402
from emu import bits, f32  # noqa: E402

OUT = os.path.join(ROOT, "specs/data/ai-golden-victim-weight.tsv")
START, ACCEPT, REJECT = 0x4363BA, 0x43642C, 0x4364A9
CAND = 0x4D000000


def accept(e, w, start, end, idx):
    zb = CAND + 0x60 * idx
    e.wf(zb + 0x74, start)
    e.wf(zb + 0x78, end)
    sp = _emu.STACK_TOP - 0x400
    e.regs["esp"] = sp
    e.wf(sp + 0x1C, w)
    e.regs["eax"], e.regs["ebx"] = idx, CAND
    eip = START
    for _ in range(400):
        if eip in (ACCEPT, REJECT):
            return int(eip == ACCEPT)
        eip = e.step(e.decode(eip), eip)
    raise RuntimeError("no exit")


def build():
    r = random.Random(5)
    e = _emu.Emu()
    rows = []
    for _ in range(600):
        start = f32(r.choice([0.0, 0.5, 1.5, 3.0, 6.0]))
        end = f32(start + r.choice([0.25, 1.0, 2.0, 2.5, 4.0, 6.0, 9.0, 14.0]))
        win = f32(end - start)
        w = f32(r.choice([0.0, r.uniform(0, win), win * r.uniform(0.3, 0.5), win * 0.4, win]))
        got = accept(e, w, start, end, r.randrange(3))
        rows.append("w %08x %08x %08x => %d" % (bits(w), bits(start), bits(end), got))
    return "\n".join(rows) + "\n"


if __name__ == "__main__":
    data = build()
    if sys.argv[1:] == ["write"]:
        open(OUT, "w").write(data)
        print("wrote", OUT, len(data.splitlines()), "rows", data.count("=> 1"), "accepted")
    else:
        sys.exit(0 if open(OUT).read() == data else 1)
