"""Layout of the SSAI difficulty block (registrar 0x522e20) read from the exe on disk.

Two registration shapes, both with `ebp` = block base (manager + 0x50):
  A  push NAME; call 0xaca570; ...; push <ptr>; push eax; call 0x487ae0 (float) | 0x487b40 (bool) | 0x488620 (curve)
  B  push <ptr>; push NAME; call 0x4195c0 (float with range)
<ptr> is a register loaded by `lea reg,[ebp+X]`, `push ebp` (X = 0) or `add ebp,X; push ebp`.
Loops (leaderboard multipliers, per-place distances) are described by LOOPS and verified against the disassembly.
"""
import re
import subprocess

from common_exe import EXE, cstr

REG = 0x522E20
SIZE = 5563
LOOPS = {
    "Powerplay chances multiplier when player is in the %i leaderboard position": (0x28, 8),
    "Player %2d Initial Distance": (0x174, 8),
    "Player %2d Final Distance": (0x194, 8),
}


def disasm():
    out = subprocess.run(["objdump", "-d", "-M", "intel", "--no-show-raw-insn", f"--start-address={REG:#x}",
                          f"--stop-address={REG + SIZE:#x}", EXE], capture_output=True, text=True, check=True).stdout
    ins = []
    for line in out.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t(.*)", line)
        if m and m.group(2).strip():
            ins.append((int(m.group(1), 16), re.sub(r"\s+", " ", m.group(2).strip())))
    return ins


def entries(ins=None):
    """[(name, offset or None for loops, callee, address of the typed call)]"""
    ins = ins or disasm()
    rows, regs, ebp_add, cur = [], {}, 0, None
    for k, (a, t) in enumerate(ins):
        m = re.fullmatch(r"lea (e..),\[ebp\+0x([0-9a-f]+)\]", t)
        if m:
            regs[m.group(1)] = int(m.group(2), 16) + ebp_add
        m = re.fullmatch(r"add ebp,0x([0-9a-f]+)", t)
        if m:
            ebp_add += int(m.group(1), 16)
        m = re.fullmatch(r"call 0x([0-9a-f]+)", t)
        if not m:
            continue
        c = int(m.group(1), 16)
        prev = [x[1] for x in ins[max(0, k - 3):k]]
        if c == 0xACA570:
            cur = None
            for x in reversed(ins[max(0, k - 8):k]):
                p = re.fullmatch(r"push 0x([0-9a-f]+)", x[1])
                if p and 0xB9B000 <= int(p.group(1), 16) < 0xCF5000:
                    cur = cstr(int(p.group(1), 16))
                    break
        elif c in (0x487AE0, 0x487B40, 0x488620) and cur is not None and cur not in LOOPS and len(prev) >= 2 and prev[-1] == "push eax":
            p = re.fullmatch(r"push (e..)", prev[-2])
            off = ebp_add if p and p.group(1) == "ebp" else regs.get(p.group(1)) if p else None
            rows.append((cur, off, hex(c), a))
            cur = None
        elif c == 0x4195C0:
            pushes = [x[1] for x in ins[max(0, k - 6):k] if x[1].startswith("push ")]
            n = re.fullmatch(r"push 0x([0-9a-f]+)", pushes[-1]) if pushes else None
            p = re.fullmatch(r"push (e..)", pushes[-2]) if len(pushes) > 1 else None
            if p and n:
                off = ebp_add if p.group(1) == "ebp" else regs.get(p.group(1))
                rows.append((cstr(int(n.group(1), 16)), off, hex(c), a))
    return rows


def resolved():
    """name -> list of offsets (loops expanded)."""
    out = {}
    for n, o, c, a in entries():
        if n in LOOPS:
            base, cnt = LOOPS[n]
            out[n] = [base + 4 * i for i in range(cnt)]
        else:
            out[n] = [o]
    return out


if __name__ == "__main__":
    for n, o, c, a in entries():
        print(f"{n}\t{o if o is None else hex(o)}\t{c}\t{a:#x}")
