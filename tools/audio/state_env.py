"""Emulator environment for the Tonic state engine (docs/42 section 8): the settings block of one player slot (`0xd8cd50 + 0x7c8 * slot`),
the parser `0x8560e0` and the callbacks of the six audio states, run on the bytes of the executable on disk. Never the game.

`slot_values()` runs the executable's own parser with the float-parameter lookup replaced by a dictionary, so the block of a real car is
built by the original code from the bundle files; `field_names()` runs it with sentinel values to name every word the parser writes.
"""
import os
import re
import struct
import sys
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from grain_env import GEmu  # noqa: E402
from emu import bits, f32, Halt  # noqa: E402
from disasm import cstr, load_cached  # noqa: E402

SLOT = 0xD8CD50
SLOT_SIZE = 0x7C8
OWNER = 0x40000000
MACHINE = OWNER + 0xA4
RNG_A = 0xD427DC
RNG_B = 0xD42120


class SEmu(GEmu):
    """Slot 0 of the settings block, the owner object (`0x8576e0`'s `this`), and the hooks every callback needs."""

    def __init__(self, params=None, seed=123456789):
        super().__init__()
        self.params = params or {}
        self.names = {}
        self.sentinel = None
        self.w32(OWNER + 0x18C, 0)
        self.install()
        for a in (RNG_A, RNG_B):
            self.w32(a, 0)

    def install(self):
        def get_float(x):
            name = self.read_cstr(x.arg(0))
            if self.sentinel is not None:
                self.names.setdefault(name, 1000 + len(self.names))
                v = float(self.names[name])
            else:
                v = float(self.params.get(name, 0.0))
            x.st.insert(0, f32(v))
        self.hook(0x8A8F20, get_float, pops=4)
        self.hook(0x8A8F50, lambda x: None, pops=8)

        def sprintf(x):
            buf, fmt, k = x.arg(0), self.read_cstr(x.arg(2)), 3
            out = ""
            for part in re.split(r"(%s|%d)", fmt):
                if part == "%s":
                    out += self.read_cstr(x.arg(k))
                    k += 1
                elif part == "%d":
                    out += str(struct.unpack("<i", struct.pack("<I", x.arg(k)))[0])
                    k += 1
                else:
                    out += part
            x.wb(buf, out.encode() + b"\0")
        self.hook(0x532610, sprintf, pops=0)

        def ftol(x):
            v = x.st.pop(0)
            x.regs["eax"] = int(v) & 0xFFFFFFFF
        self.hook(0x7567E0, ftol)

        def slot_index(x):
            x.st.insert(0, 0.0)
        self.hook(0x8AAED0, slot_index, pops=4)

    def read_cstr(self, a):
        out = bytearray()
        while len(out) < 200:
            b = self.rb(a + len(out), 1)[0]
            if b == 0:
                break
            out.append(b)
        return out.decode("latin1")

    def block(self, slot=0):
        return self.rb(SLOT + SLOT_SIZE * slot, SLOT_SIZE)

    def set_block(self, data, slot=0):
        self.wb(SLOT + SLOT_SIZE * slot, data)


def run_parser(e):
    e.call(0x8560E0, ecx=OWNER)
    return e


def field_names():
    """name of the parameter behind each word of the slot after the parser ran with sentinel values: {offset: name}"""
    e = SEmu()
    e.sentinel = True
    run_parser(e)
    inv = {v: k for k, v in e.names.items()}
    out = {}
    blk = e.block()
    for off in range(0, SLOT_SIZE, 4):
        v = struct.unpack_from("<f", blk, off)[0]
        if v == v and v in inv:
            out[off] = inv[v]
    return out, e


if __name__ == "__main__":
    out, e = field_names()
    print(len(e.names), "names,", len(out), "words named")
    for off in sorted(out):
        print("%03x %s" % (off, out[off]))


# ---------------------------------------------------------------- bundles of the resident archive
def bundle_params(car):
    """Float parameters of a car's `_StateEngine/<car>.xml` bundle, later files overriding earlier ones (the machine keeps one flat table)."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(HERE)), "specs", "checks"))
    from common import GAME, ROOT, hash_path, lzss  # noqa: F401
    here = os.path.join(os.path.dirname(os.path.dirname(HERE)))
    res = open(GAME + "/data/resident.ark", "rb").read()
    n = struct.unpack_from("<I", res, 8)[0]
    src = open(here + "/ssark/src/lib.rs").read()
    ts = int(re.search(r"TABLE_START: usize = (\w+)", src).group(1), 0)
    es = int(re.search(r"ENTRY_SIZE: usize = (\w+)", src).group(1), 0)
    tab = {}
    for i in range(n):
        f, o, s, z, h = struct.unpack_from("<5I", res, ts + i * es)
        tab[h] = (f, o, s, z)

    def read(path):
        f, o, s, z = tab[hash_path(path)]
        raw = res[o:o + s]
        return raw if f == 0 else lzss(raw[4:], struct.unpack_from("<I", raw)[0])
    root = ET.fromstring(read("audio/tonic/_stateengine/%s.xml" % car))
    files = [e.attrib["Filename"].replace("../", "audio/tonic/").lower() for e in root.iter() if "Filename" in e.attrib]
    params, used = {}, []
    for f in files:
        used.append(f)
        txt = re.sub(r"<!--.*?-->", "", read(f).decode("latin1"), flags=re.S)
        for name, val in re.findall(r'<(Setting\w+)\s+Value="([^"]*)"', txt):
            params[name] = float(val)
    return params, used


def slot_for(car):
    """The block of slot 0 after the executable's own parser read a car's bundle."""
    params, used = bundle_params(car)
    e = SEmu(params)
    run_parser(e)
    return e, params, used
