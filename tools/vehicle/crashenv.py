"""Memory environment for the crash-state machine: the owner image (constructor defaults + Generic.params), the state
object, the context record, the contact event, and the scripted world queries."""
import csv
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from emu import bits, f32  # noqa: E402
from vmem import BODY, VEH, Env  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(HERE))
OWN = 0x26000000
ST = 0x28000000
CTXA = 0x29000000
EVA = 0x2A000000
PHANTOM = 0x2B000000
RNG = 0xD48974
GENERIC = os.path.join(ROOT, "out/resident/_unnamed/59d7379a.txt")
OWNER_SIZE = 0x23D0


def read_registry():
    return list(csv.DictReader(open(os.path.join(ROOT, "analysis/crash-state-registry.tsv")), delimiter="\t"))


def read_defaults():
    return {int(r["offset"], 16): int(r["value"], 16) for r in csv.DictReader(open(os.path.join(ROOT, "analysis/crash-state-defaults.tsv")), delimiter="\t")}


def parse_generic(path=GENERIC):
    vals, group = {}, None
    for line in open(path, encoding="latin1"):
        line = line.rstrip("\n")
        if line.startswith("/"):
            group = line[:-1].split("/Vehicles/CrashState/Config/Generic/", 1)[1]
            continue
        m = re.match(r"^\t'?([^'=]+?)'? = (true|false|-?[\d.e+-]+)", line)
        if m and group is not None:
            v = m.group(2)
            vals[(group, m.group(1).strip())] = 1.0 if v == "true" else 0.0 if v == "false" else float(v)
    return vals


def owner_bytes():
    """The 0x23d0-byte image the loader leaves: constructor defaults overridden by every registered setting of the file."""
    img = bytearray(OWNER_SIZE)
    for off, w in read_defaults().items():
        struct.pack_into("<I", img, off, w)
    vals = parse_generic()
    for r in read_registry():
        v = vals[(r["group"], r["name"])]
        off = int(r["offset"], 16)
        if r["kind"] == "f":
            struct.pack_into("<f", img, off, v)
        elif r["kind"] == "b":
            img[off] = int(v != 0)
        else:
            struct.pack_into("<i", img, off, int(v))
    return bytes(img)


class CrashEnv(Env):
    def __init__(self, st=ST):
        super().__init__()
        self.st = st
        self.wb(OWN, owner_bytes())
        self.w32(st, OWN)
        self.w32(st + 0x88, PHANTOM)
        self.w32(RNG, 0x075BCD15)
        self.w32(RNG + 4, 0x01DF5E0D)
        self.aabb = None
        self.rays = []
        self.script = []
        self.hook(0x6300D0, self._aabb, pops=4)
        self.hook(0x6302C0, self._cast, pops=8)
        self.hook(0x531570, lambda e: setattr_eax(e, 0xFFFFFFFF), pops=4)

    def _aabb(self, e):
        a = e.r32(e.regs["esp"])
        self.aabb = [e.rf(a + 4 * k) for k in range(8)]

    def _cast(self, e):
        inp, out = e.r32(e.regs["esp"]), e.r32(e.regs["esp"] + 4)
        frm = [e.rf(inp + 4 * k) for k in range(4)]
        to = [e.rf(inp + 0x10 + 4 * k) for k in range(4)]
        hit, normal = self.script[len(self.rays)] if len(self.rays) < len(self.script) else (False, [0.0, 0.0, 0.0])
        self.rays.append((frm, to))
        e.w32(inp + 0xF0, 0x1234 if hit else 0)
        for k in range(3):
            e.wf(out + 4 * k, normal[k])


def setattr_eax(e, v):
    e.regs["eax"] = v


def hexf(v):
    return "%08x" % (bits(v) if isinstance(v, float) else v & 0xFFFFFFFF)
