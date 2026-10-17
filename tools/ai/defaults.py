"""Constructor 0x522990 of the difficulty block: field defaults, read by replaying its stores.

Handled instructions (the only ones the function uses on the block): `movss xmmN, ds:ADDR`, `xorps xmmN, xmmN`,
`movss [esi+OFF], xmmN`, `mov BYTE|DWORD PTR [esi+OFF], imm`. `esi` = block base (manager + 0x50).
"""
import re
import subprocess

from common_exe import EXE, f32

CTOR, SIZE = 0x522990, 1162


def replay():
    out = subprocess.run(["objdump", "-d", "-M", "intel", "--no-show-raw-insn", f"--start-address={CTOR:#x}",
                          f"--stop-address={CTOR + SIZE:#x}", EXE], capture_output=True, text=True, check=True).stdout
    xmm, mem = {}, {}
    for line in out.splitlines():
        m = re.match(r"\s*[0-9a-f]+:\t(.*)", line)
        if not m:
            continue
        t = re.sub(r"\s+", " ", m.group(1).strip())
        if (g := re.fullmatch(r"movss (xmm\d),DWORD PTR ds:0x([0-9a-f]+)", t)):
            xmm[g.group(1)] = f32(int(g.group(2), 16))
        elif (g := re.fullmatch(r"xorps (xmm\d),(xmm\d)", t)) and g.group(1) == g.group(2):
            xmm[g.group(1)] = 0.0
        elif (g := re.fullmatch(r"movss DWORD PTR \[esi(?:\+0x([0-9a-f]+))?\],(xmm\d)", t)):
            mem[int(g.group(1) or "0", 16)] = xmm[g.group(2)]
        elif (g := re.fullmatch(r"mov (?:BYTE|DWORD) PTR \[esi\+0x([0-9a-f]+)\],0x([0-9a-f]+)", t)):
            mem[int(g.group(1), 16)] = int(g.group(2), 16)
    return mem


if __name__ == "__main__":
    for k, v in sorted(replay().items()):
        print(hex(k), v)
