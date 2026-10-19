"""Golden vectors for the game's 3D voice (docs/42 section 9.3, task G23): the response curves `0xae2630` and the whole voice routine `0x8ba3b0`
(`cVoice3D::Calculate`) on fabricated voices, one listener and the listener configuration `0x8a60e0` fills from the tweak variables.
The volume the routine writes (`out+0`) is what `ss_audio::voice3d` has to equal. Never the game: the interpreter executes bytes of the file on disk.

Usage: golden_voice3d.py OUT.tsv. Every number is the bit pattern (hex) of an f32/u32.
Memory (arbitrary addresses): V voice (`this`), L listener (stride 0x5c), C listener configuration, O output.
Voice offsets (from the property table of `0x8b9a80`): +0x08 volume, +0x28 InnerRadius, +0x2c OuterRadius, +0x30 VolumeFalloffResponse (int), +0x38 / +0x3c
volume at the inner / outer radius, +0x40 / +0x44 omni at the radii, +0x74 position. Listener: +0 position, rows +0x10 / +0x20 / +0x30 right, up, forward.
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "vehicle"))
from dsp_env import DEmu as _DEmu  # noqa: E402
from emu import bits, f32  # noqa: E402

V, L, C, O = 0x40000000, 0x41000000, 0x42000000, 0x43000000
ACOS, POW = 0x757E40, 0x757BB0


class VEmu(_DEmu):
    """`wait`, the 80-bit load and the CRT calls the routine makes (pow, acos), the way golden_dsp.py hooks pow."""

    def step(self, i, eip):
        if i.mnemonic in ("wait", "fwait"):
            return eip + i.size
        if i.mnemonic == "fld" and i.operands[0].size == 10 and i.operands[0].type == 3:
            b = self.rb(self.ea(i.operands[0]), 10)
            m, se = int.from_bytes(b[:8], "little"), int.from_bytes(b[8:], "little")
            ex = se & 0x7FFF
            v = float("inf") if ex == 0x7FFF else 0.0 if ex == 0 and m == 0 else (-1.0 if se & 0x8000 else 1.0) * m * 2.0 ** (ex - 16383 - 63)
            self.fpush(v)
            return eip + i.size
        return super().step(i, eip)


def h(x):
    return "%08x" % (bits(x) if isinstance(x, float) else x & 0xFFFFFFFF)


def new_emu():
    e = VEmu()

    def pw(x):
        y, b = x.st.pop(0), x.st.pop(0)
        x.st.insert(0, f32(b ** y))

    def ac(x):
        x.st.insert(0, math.acos(max(-1.0, min(1.0, x.st.pop(0)))))

    e.hook(POW, pw)
    e.hook(ACOS, ac)
    return e


def curves():
    out = []
    for kind in (0, 1, 2, 3, 7):
        for x in (0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0, 0.3333333):
            e = new_emu()
            e.call(0xAE2630, args=[kind, bits(f32(x))])
            out.append("curve %d %s %s" % (kind, h(f32(x)), h(f32(e.st[0]))))
    return out


def voice_rows():
    out = []
    laws = [
        (5.0, 50.0, 1, 1.0, 0.0, 0.5, 0.0),  # the 22 AI engine events
        (5.0, 50.0, 0, 1.0, 0.0, 0.5, 0.0),
        (8.0, 120.0, 2, 0.8, 0.2, 0.0, 0.0),
        (150.0, 300.0, 0, 1.0, 0.0, 0.0, 0.0),  # the registered defaults
    ]
    for (inner, outer, resp, vin, vout, oin, oout) in laws:
        for d in (0.0, 0.0005, 2.5, 5.0, 7.5, 12.0, 20.0, 27.5, 31.0, 49.0, 50.0, 60.0, 130.0, 290.0, 400.0):
            for az in (0.0, 35.0, 52.0, 60.0, 69.0, 80.0, 120.0, 180.0):
                x, z = f32(d * math.sin(math.radians(az))), f32(d * math.cos(math.radians(az)))
                e = new_emu()
                e.wf(V + 0x08, 1.0)
                e.wf(V + 0x28, inner)
                e.wf(V + 0x2C, outer)
                e.w32(V + 0x30, resp)
                e.wf(V + 0x38, vin)
                e.wf(V + 0x3C, vout)
                e.wf(V + 0x40, oin)
                e.wf(V + 0x44, oout)
                e.wf(V + 0x6C, 1.0)
                e.wf(V + 0x74, x)
                e.wf(V + 0x7C, z)
                for r, row in enumerate([(1, 0, 0), (0, 1, 0), (0, 0, 1)]):
                    for k, v in enumerate(row):
                        e.wf(L + 0x10 + 0x10 * r + 4 * k, float(v))
                e.call(0x8A60E0, args=[C])
                e.w32(C + 0x54, 1)
                e.regs["esp"] = 0x7F000000
                e.call(0x8BA3B0, ecx=V, args=[1, L, 0xFFFFFFFF, C, O])
                out.append("voice %d %s %s %s %s %s %s %s %s %s | %s" % (resp, h(inner), h(outer), h(vin), h(vout), h(oin), h(oout), h(d), h(x), h(z), h(e.rf(O))))
    return out


def main():
    rows = curves() + voice_rows()
    open(sys.argv[1], "w").write("\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main()
