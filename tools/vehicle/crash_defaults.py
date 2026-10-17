"""Default image of the crash-state object: the constructor 0x8d5500 run on the executable's bytes.

usage: crash_defaults.py > analysis/crash-state-defaults.tsv   (offset of each non-zero 32-bit word, value)
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from emu import Emu  # noqa: E402

OWN = 0x26000000
SIZE = 0x23D0


def image():
    e = Emu()
    e.call(0x8D5500, ecx=OWN)
    return e.rb(OWN, SIZE)


if __name__ == "__main__":
    print("offset\tvalue")
    for i, w in enumerate(struct.unpack("<%dI" % (SIZE // 4), image())):
        if w:
            print("0x%x\t0x%08x" % (4 * i, w))
