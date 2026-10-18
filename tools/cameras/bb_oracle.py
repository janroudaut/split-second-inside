"""Oracle for the bonnet and bumper cameras: runs the ORIGINAL constructors, reset (slot 3) and update (slot 5) on tools/vehicle/emu.py.

Memory: the camera object (built by the real class constructor; the base constructor 0xa52890 is replaced by its three stores),
the Tripod camera it writes, the data object (the real data constructor, then the entries of a `.params` text through
analysis/{bonnet,bumper}-camera-registry.tsv) and a cVehicleSubject (vtable 0xc5a15c) so the real getters run. The camera's
behaviour list is empty, the bumper's camera-collision sweep 0xa8d540 (Havok query, as 0xa87b90 for the chase camera) is a no-op, so the base update 0xa52430 that the reset runs 30 times (dt = 1/3 s) only calls the camera's own update.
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
KINDS = {
    "bonnet": dict(vt=0xC5B3DC, ctor=0xA919A0, reset=0xA92490, update=0xA92520, dctor=0xA90D40, reg=0xA8E220),
    "bumper": dict(vt=0xC5B1DC, ctor=0xA8CDD0, reset=0xA8D4C0, update=0xA8D9A0, dctor=0xA8C860, reg=0xA8AAC0),
}
FILES = {"bonnet": {"real": "5935e29d", "pert": "cf07854f"}, "bumper": {"real": "f219ddbb", "pert": "8c913269"}}
UNN = os.path.join(ROOT, "out/resident/_unnamed")


def registry(kind):
    with open(os.path.join(ROOT, "analysis/%s-camera-registry.tsv" % kind)) as f:
        return list(csv.DictReader(f, delimiter="\t"))


def parse_params(text):
    """{(group, leaf): value string} and, for curves, the companions {(group, leaf): {suffix: value}} of a `.params` text."""
    vals, comp, g = {}, {}, None
    for ln in text.splitlines():
        m = re.match(r"/\w+Cameras/[^/]+\.params/(.*):$", ln)
        if m:
            g = m.group(1)
            continue
        m = re.match(r"\t'(\d+);(.*?)' = (.*?)(?: \(\S+, \S+\))?;$", ln)
        if m and g is not None:
            vals[(g, m.group(2))] = m.group(3)
    for (g, leaf), v in vals.items():
        if v.startswith("["):
            comp[(g, leaf)] = {k[1][len(leaf) + 1:]: float(x) for k, x in vals.items() if k[0] == g and k[1].startswith(leaf + "_")}
    return vals, comp


def curve_xy(c):
    """(abscissa max, ordinate scale) from a curve's companions: the `...Scale` one is the ordinate scale, the other the abscissa max."""
    sc = [v for k, v in c.items() if k.endswith("Scale")]
    mx = [v for k, v in c.items() if not k.endswith("Scale")]
    return mx[0], sc[0]


def memcpy(e):
    sp = e.regs["esp"]
    d, s, n = e.r32(sp), e.r32(sp + 4), e.r32(sp + 8)
    e.wb(d, e.rb(s, n))
    e.regs["eax"] = d


class BB(Emu):
    def __init__(self, kind, params_text):
        super().__init__()
        self.kind = kind
        self.k = KINDS[kind]
        for a in (0x7D8120,):
            self.hook(a, lambda e: None, pops=0)
        self.hook(0x758980, lambda e: e.fpush(f32(math.asin(max(-1.0, min(1.0, e.fpop()))))), pops=0)
        self.hook(0x757E40, lambda e: e.fpush(f32(math.acos(max(-1.0, min(1.0, e.fpop()))))), pops=0)
        self.hook(0x7577C0, memcpy)
        self.build_data(params_text)
        self.build_camera()

    def build_data(self, text):
        e = self
        e.hook(0xA75720, lambda e: None, pops=4)
        e.hook(0xA8E220, lambda e: None, pops=4)
        e.hook(0xA8AAC0, lambda e: None, pops=4)
        e.wb(0xD9A1A0, b"\x01")
        e.call(self.k["dctor"], ecx=DATA, args=[DATA + 0x100000], limit=5_000_000)
        vals, comp = parse_params(text)
        for r in registry(self.kind):
            off = int(r["offset"], 16)
            key = (r["group"], r["leaf"])
            if key not in vals:
                continue
            v = vals[key].strip()
            if r["kind"] == "curve":
                xs = [float(x) for x in v.strip("[] ").split()]
                self.curve(DATA + off, xs, *curve_xy(comp[key]))
            elif r["kind"] == "bool":
                e.wb(DATA + off, bytes([v == "true"]))
            elif r["kind"] == "int":
                e.w32(DATA + off, int(float(v)) & 0xFFFFFFFF)
            else:
                e.wf(DATA + off, float(v))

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

    def build_camera(self):
        def base_ctor(e):
            sp = e.regs["esp"]
            this = e.regs["ecx"]
            e.w32(this + 4, e.r32(sp + 4))
            for o in range(0xAC, 0xC4, 4):
                e.w32(this + o, e.r32(sp + 8))
            e.regs["eax"] = this

        self.hook(0xA52890, base_ctor, pops=0xC)
        self.w32(SUBJ, SUBJ_VT)
        self.hook(0xAAA4F0, lambda e: None)
        self.hook(0xA8D540, lambda e: None, pops=0x14)
        self.hook(0xAAADC0, lambda e: None, pops=4)
        self.call(self.k["ctor"], ecx=CAM, args=[CAM + 0x1000, OUT, SUBJ], limit=2_000_000)
        self.w32(CAM + 0x12C, DATA)

    def reset(self, limit=20_000_000):
        self.call(self.k["reset"], ecx=CAM, limit=limit)

    def update(self, dt, limit=2_000_000):
        self.call(self.k["update"], ecx=CAM, args=[f32(dt)], limit=limit)

    def pose(self):
        o = OUT
        return [self.rf(o + 4 + 4 * i) for i in range(3)] + [self.rf(o + b + 4 * i) for b in (0x14, 0x24, 0x34) for i in range(3)] + [self.rf(o + 0x44), self.rf(o + 0x48)]
