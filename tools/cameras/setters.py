"""Parameter-to-offset map of a tweak-variable setter (a string literal passed to the name comparator, then the next store)."""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import capstone  # noqa: E402
import classes  # noqa: E402

cs = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def code(a, size=0x300):
    return [(i.address, i.mnemonic, i.op_str) for i in cs.disasm(classes.rd(a, size), a)]


def setter_offsets(a, size=0x300):
    out, last = {}, None
    for _, mn, op in code(a, size):
        m = re.match(r"(0x[0-9a-f]+)$", op) if mn == "push" else None
        if m:
            s = classes.literal(int(m.group(1), 16))
            if s:
                last = s
        st = re.match(r"(?:dword|byte) ptr \[e[a-z]{2} \+ (0x[0-9a-f]+)\], (?:xmm\d|e[a-z]{2}|[a-d]l)$", op) if mn in ("mov", "movss") else None
        if st and last:
            out.setdefault(last, int(st.group(1), 16))
            last = None
    return out


if __name__ == "__main__":
    for x in sys.argv[1:]:
        print(x, {k: hex(v) for k, v in setter_offsets(int(x, 16)).items()})
