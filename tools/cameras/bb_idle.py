"""Shows that the helpers the bonnet and bumper ports leave out change nothing in the scenarios: while one of them runs, no byte of the
camera object, the output camera or the data object changes (writes to its own stack frame are not looked at).

    bb_idle.py [bonnet|bumper]   -> per helper: calls, bytes changed
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import bb_golden as BG  # noqa: E402
import bb_oracle as B  # noqa: E402

# the helpers the ports do not contain: bump springs 0xaac610, collision shakes 0xaacde0 / 0xaac9c0, powerplay 0xaae270 / 0xaadef0,
# nemesis shake 0xaada70
IDLE = {0xAAC610: "bump springs", 0xAACDE0: "collision shake", 0xAAC9C0: "collision bump", 0xAAE270: "powerplay shake",
        0xAADEF0: "powerplay focal shake", 0xAADA70: "nemesis shake"}
WATCH = ((B.CAM, B.CAM + 0x2C0), (B.OUT, B.OUT + 0x80), (B.DATA, B.DATA + 0x600))


class Watch(B.BB):
    cur = None

    def __init__(self, *a, **k):
        self.calls = {}
        self.changed = {}
        super().__init__(*a, **k)
        self.trace = self._trace

    def _trace(self, em, i):
        if self.cur and i.address == self.cur[0] and self.regs["esp"] == self.cur[1]:
            self.cur = None
        if i.mnemonic == "call" and not self.cur:
            try:
                t = int(i.op_str, 16)
            except ValueError:
                return
            if t in IDLE:
                self.cur = (i.address + i.size, self.regs["esp"], t)
                self.calls[t] = self.calls.get(t, 0) + 1

    def wb(self, a, data):
        if self.cur and any(lo <= a < hi for lo, hi in WATCH) and bytes(data) != self.rb(a, len(data)):
            self.changed[self.cur[2]] = self.changed.get(self.cur[2], 0) + 1
        super().wb(a, data)


def report(kind, scen="jump", frames=140):
    fr = BG.scenarios(kind)[scen]
    e = Watch(kind, open(B.UNN + "/" + B.FILES[kind]["real"] + ".txt").read())
    BG.put(e, fr[0][1])
    e.reset()
    for dt, f in fr[:frames]:
        BG.put(e, f)
        e.update(dt)
    return {IDLE[t]: (e.calls[t], e.changed.get(t, 0)) for t in e.calls}


if __name__ == "__main__":
    for k in sys.argv[1:] or ("bonnet", "bumper"):
        print(k, report(k))
