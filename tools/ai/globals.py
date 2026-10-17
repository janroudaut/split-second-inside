"""Static-init tweak registrations `push &global; push &name; call 0x487ae0 (float) | 0x487b40 (bool) | 0x487a.. (int)` in the SSAI data range."""
import re
import subprocess

from common_exe import EXE, cstr, f32, u32

import sys
LO, HI = (int(sys.argv[1], 16), int(sys.argv[2], 16)) if len(sys.argv) > 2 else (0xD16E00, 0xD17A00)


def scan():
    out = subprocess.run(["objdump", "-d", "-M", "intel", "--no-show-raw-insn", "--start-address=0xb60000", "--stop-address=0xb9b000", EXE],
                         capture_output=True, text=True, check=True).stdout
    ins = []
    for line in out.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t(.*)", line)
        if m and m.group(2).strip():
            ins.append((int(m.group(1), 16), re.sub(r"\s+", " ", m.group(2).strip())))
    rows = []
    for i in range(len(ins) - 2):
        a, b, c = ins[i][1], ins[i + 1][1], ins[i + 2][1]
        m1, m2, m3 = re.fullmatch(r"push 0x([0-9a-f]+)", a), re.fullmatch(r"push 0x([0-9a-f]+)", b), re.fullmatch(r"call 0x([0-9a-f]+)", c)
        if m1 and m2 and m3:
            g, n, f = int(m1.group(1), 16), int(m2.group(1), 16), int(m3.group(1), 16)
            if LO <= g < HI and 0xB9B000 <= n < 0xCF5000:
                rows.append((g, cstr(n), f, ins[i][0]))
    return rows


if __name__ == "__main__":
    for g, n, f, at in scan():
        print(f"{g:#x}\t{n}\t{f:#x}\t{u32(g):#x}\t{f32(g):.6g}\t{at:#x}")
