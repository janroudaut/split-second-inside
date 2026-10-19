"""Golden vectors for the AI engine picks (docs/42 section 9.2, task G23): the executable's own `0x7f30c0` (the audio preload of a race) run on a
fabricated vehicle table, with the callees that touch the engine hooked (the tonic-bank loader `0x83b540`, the project loader `0x7f2fa0`, the event-name
store `0x8359a0`, `sprintf`). The random generator, the table of 22 names, the probing and the comparison with the human cars' names are the
executable's. `ss_audio::ai_engine::pick_names` has to return the same events.

Usage: golden_ai_pick.py OUT.tsv. Run with `ulimit -v` and `timeout`. Row: `pick SEED HUMANS COUNT | NAMES`, HUMANS comma-separated (`-` none), the
names in the order of the AI cars' slots. Never the game: the interpreter executes bytes of the file on disk.
"""
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from dsp_env import DEmu  # noqa: E402

T, M = 0x44000000, 0x45000000
SEED_ADDR = 0xD3DB98


class PEmu(DEmu):
    def step(self, i, eip):
        if i.mnemonic in ("wait", "fwait"):
            return eip + i.size
        return super().step(i, eip)


def cstr(e, a):
    out = bytearray()
    while True:
        b = e.rb(a, 1)[0]
        if b == 0:
            return out.decode("latin1")
        out.append(b)
        a += 1


def run(seed, humans, ais):
    e = PEmu()
    log = {"tonic": [], "event": []}
    e.w32(SEED_ADDR, seed)
    entries = [(n, True) for n in humans] + [("AI%d" % k, False) for k in range(ais)]
    e.w32(M, len(entries))
    for i, (name, human) in enumerate(entries):
        base = M + 4 + 0x70 * i
        e.wb(base, name.encode() + b"\0")
        e.wb(base + 0x6C, bytes([1 if human else 0, 1]))
        e.w32(base + 0x68, i)
    for a, p in ((0x83B7F0, 0), (0xA0B200, 0), (0x836290, 8), (0xA0B2C0, 4), (0xA0B1C0, 12), (0xA0B250, 8), (0x7F2FA0, 8)):
        e.hook(a, lambda x: None, pops=p)
    e.hook(0x83B540, lambda x: log["tonic"].append(cstr(x, x.r32(x.regs["esp"]))), pops=12)

    def sprintf(x):
        sp = x.regs["esp"]
        dest, fmt = x.r32(sp), cstr(x, x.r32(sp + 8))
        args = [cstr(x, x.r32(sp + 12 + 4 * k)) for k in range(fmt.count("%s"))]
        x.wb(dest, (fmt % tuple(args)).encode() + b"\0")

    e.hook(0x532610, sprintf, pops=0)
    e.hook(0x8359A0, lambda x: log["event"].append((cstr(x, x.r32(x.regs["esp"])), x.r32(x.regs["esp"] + 4))), pops=8)
    e.regs["esp"] = 0x7F000000
    e.call(0x7F30C0, ecx=T, args=[M])
    assert log["tonic"] == list(humans), log
    assert [s for _, s in log["event"]] == list(range(len(humans), len(humans) + ais)), log
    return [n.split("/")[0] for n, _ in log["event"]]


def main():
    r = random.Random(23)
    rows = []
    seeds = [123456789, 1, 7, 42, 99999, 0x3FFFFFFF, 31415821, 2718281]
    seeds += [r.randrange(0, 1 << 30) for _ in range(12)]
    human_sets = [["Supercar_04"], ["Truck_06"], ["Muscle_25"], ["Hypercar_03"], ["Supercar_07", "Muscle_05"], ["Supercar_02"], ["Truck_09", "Truck_03"]]
    for k, seed in enumerate(seeds):
        for humans in human_sets[k % 3:] + human_sets[:k % 3]:
            for ais in (1, 3, 7) if len(humans) == 1 else (6,):
                names = run(seed, humans, ais)
                rows.append("pick %d %s %d | %s" % (seed, ",".join(humans), ais, ",".join(names)))
    rows.append("pick %d - %d | %s" % (123456789, 7, ",".join(run(123456789, [], 7))))
    rows.append("pick %d - %d | %s" % (5, 8, ",".join(run(5, [], 8))))
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
