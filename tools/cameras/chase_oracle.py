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
from emu import Emu, bits, f32  # noqa: E402

CAM = 0x40000000
OUT = 0x41000000
DATA = 0x42000000
SUBJ = 0x43000000
SUBJ_VT = 0xC5A15C
UPDATE = 0xA89240
RESET = 0xA87AD0
REGISTRY = os.path.join(ROOT, "analysis/chase-camera-registry.tsv")
CURVE_CAP = {"0x4c": 11}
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
    def __init__(self, params_text, collision=False, hidden=False):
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
        if not collision:
            self.hook(0xA87B90, lambda e: None, pops=0x14)
        self.hook(0x7D8120, lambda e: None, pops=0)
        self.hook(0x758980, lambda e: e.fpush(f32(math.asin(max(-1.0, min(1.0, e.fpop()))))), pops=0)
        self.hook(0x757E40, lambda e: e.fpush(f32(math.acos(max(-1.0, min(1.0, e.fpop()))))), pops=0)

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
