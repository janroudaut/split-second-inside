"""Oracle for the chase camera: runs the ORIGINAL cChaseCamera::Update (0xa89240) and its helpers on the interpreter `tools/vehicle/emu.py`.

Memory: the camera object (`this`), the Tripod camera it writes, the cChaseCameraData block filled from a `.params` text through
analysis/chase-camera-registry.tsv, and a cVehicleSubject whose vtable is the executable's own (0xc5a15c), so the real getters run.
"""
import csv
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools/vehicle"))
import emu as _emu  # noqa: E402
from emu import Emu, bits, f32  # noqa: E402

_emu.ROUND_TRANSCENDENTALS = True  # the camera crates round every libm call to f32 (docs/review/06b section 4.1)

CAM = 0x40000000
OUT = 0x41000000
DATA = 0x42000000
SUBJ = 0x43000000
SUBJ_VT = 0xC5A15C
UPDATE = 0xA89240
RESET = 0xA87AD0
REGISTRY = os.path.join(ROOT, "analysis/chase-camera-registry.tsv")
CURVE_CAP = {"0x4c": 11}
RT = 0x45000000       # fake race table (stride 0xfa8 per car, car 0)
FAKE_IAT = 0x44440000
HEAP = 0x46000000
# Defaults of the cChaseCameraData fields past the registry (0xa859d0 stores, measured by check_chase_events.py)
HIDDEN = {0x674: 0.0, 0x678: 0.10000000149011612, 0x67C: 0.10000000149011612, 0x680: 0.30000001192092896,
          0x684: 0.949999988079071, 0x688: 0.03999999910593033}


def registry():
    with open(REGISTRY) as f:
        return list(csv.DictReader(f, delimiter="\t"))


def parse_params(text):
    """{(group, 'NNN;leaf'): value string} from a chase-camera .params text."""
    out, g = {}, None
    for ln in text.splitlines():
        m = re.match(r"/ChaseCameras/[^/]+\.params/(.*):$", ln)
        if m:
            g = m.group(1)
            continue
        m = re.match(r"\t'(\d+;.*?)' = (.*?)(?: \(\S+, \S+\))?;$", ln)
        if m and g is not None:
            out[(g, m.group(1))] = m.group(2)
    return out


class Chase(Emu):
    def __init__(self, params_text, collision=False, hidden=False, world=False):
        super().__init__()
        self.vals = parse_params(params_text)
        if not collision:
            self.vals[("CameraCollision", "000;Enabled")] = "false"
        self.fill_data()
        if hidden:
            for off, v in HIDDEN.items():
                self.wf(DATA + off, v)
        self.w32(CAM, 0xC5AE50)
        self.w32(CAM + 4, OUT)
        self.w32(CAM + 0x12C, DATA)
        self.w32(CAM + 0xAC, SUBJ)
        self.w32(SUBJ, SUBJ_VT)
        self.w32(OUT + 0x0, 0)
        if world:
            self.setup_world()
        elif not collision:
            self.hook(0xA87B90, lambda e: None, pops=0x14)
        self.hook(0x7D8120, lambda e: None, pops=0)
        self.hook(0x758980, lambda e: e.fpush(f32(math.asin(max(-1.0, min(1.0, e.fpop()))))), pops=0)
        self.hook(0x757E40, lambda e: e.fpush(f32(math.acos(max(-1.0, min(1.0, e.fpop()))))), pops=0)

    def setup_world(self):
        """Runs the camera collision 0xa87b90 itself: the Havok box cast 0x6305f0 returns the hits of `self.script` (one per cast, in
        order), the race table (0xd6a04c) holds the car's body box, the allocations of the shape are faked. `self.casts` logs the
        end points of every cast."""
        self.script, self.casts, self.cast_i = [], [], 0
        self.w32(0xD6A04C, RT)
        self.w32(SUBJ + 0x1E0, 0)
        self.w32(0xB9B170, FAKE_IAT)
        self.hook(FAKE_IAT, lambda e: None, pops=4)
        self.hook(0x65FD80, lambda e: e.regs.__setitem__("eax", HEAP), pops=8)
        self.hook(0x5F6360, lambda e: e.regs.__setitem__("eax", e.regs["ecx"]), pops=8)
        self.hook(0x6B5A20, lambda e: None, pops=0)
        self.hook(0x6300D0, lambda e: None, pops=4)
        self.hook(0x6305F0, self._cast, pops=0x10)

    def _cast(self, e):
        bp = e.regs["ebp"]
        va = [e.rf(bp + 8 + 4 * i) for i in range(3)]
        vb = [e.rf(bp + 0x20 + 4 * i) for i in range(3)]
        ba, bb = e.r32(bp + 0x18), e.r32(bp + 0x30)
        sa, sb = e.rf(bp + 0x1C), e.rf(bp + 0x34)
        p0 = [f32(va[i] + f32(e.rf(ba + 0x20 + 4 * i) * sa)) for i in range(3)]
        p1 = [f32(vb[i] + f32(e.rf(bb + 0x20 + 4 * i) * sb)) for i in range(3)]
        self.casts.append(p1 + p0)
        k = self.cast_i
        self.cast_i += 1
        r = self.script[k] if k < len(self.script) else None
        out = e.r32(e.regs["esp"] + 8)
        if r is not None:
            e.wf(out + 0x2C, r)
            e.w32(out + 0x30, 1)
            for i, v in enumerate((0.0, 1.0, 0.0)):
                e.wf(out + 0x20 + 4 * i, v)

    def fill_data(self):
        for r in registry():
            off = int(r["offset"], 16)
            key = (r["group"], r["idx"] + ";" + r["leaf"])
            v = self.vals[key].strip()
            if v.startswith("["):
                xs = [float(x) for x in v.strip("[] ").split()]
                pre = r["leaf"]
                mx = [float(self.vals[k]) for k in self.vals if k[0] == r["group"] and k[1].startswith(r["idx"] + ";" + pre + "_") and not k[1].endswith("Scale")]
                sc = [float(self.vals[k]) for k in self.vals if k[0] == r["group"] and k[1].startswith(r["idx"] + ";" + pre + "_") and k[1].endswith("Scale")]
                self.curve(DATA + off, xs, mx[0], sc[0])
            elif v in ("true", "false"):
                self.wb(DATA + off, bytes([v == "true"]))
            elif re.fullmatch(r"-?\d+", v):
                self.w32(DATA + off, int(v) & 0xFFFFFFFF)
            else:
                self.wf(DATA + off, float(v))

    def curve(self, addr, samples, xmax, scale):
        n = len(samples)
        self.w32(addr + 8, n)
        self.w32(addr + 0xC, addr + 0x20)
        for k, v in enumerate(samples):
            self.wf(addr + 0x20 + 4 * k, v)
        step = f32(xmax / (n - 1))
        self.wf(addr + 0x10, xmax)
        self.wf(addr + 0x14, step)
        self.wf(addr + 0x18, f32(1.0 / step))
        self.wf(addr + 0x1C, scale)
