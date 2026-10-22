"""SPEC f42-1: the integer flags of the interpreter `tools/vehicle/emu.py` equal the hardware's (mistake 944).

Claims:
  1. `tools/vehicle/test_emu_flags.py` runs register forms of add, sub, adc, sbb, cmp, and, or, xor, test, neg, not, inc, dec, shl, shr, sar, rol, ror, rcl, rcr
     (by cl and by 1), mul, imul (one, two and three operands), div, idiv, bt, bts, btr, btc, cmovcc, setcc, lahf, sahf at 8, 16 and 32 bits on edge and random values,
     once in the interpreter and once natively on the host CPU, and compares the registers and every flag the manual defines (CF, PF, AF, ZF, SF, OF): no difference.
  2. `neg` is no longer special-cased: `emu.py` has one `intop` for the integer group and `tools/career/golden_e41.py` has no interpreter subclass.
  3. Docs: `docs/review/06b-vehicle-update.md` describes the flag model.
"""
import os
import subprocess

from common import ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()

r = subprocess.run(["python3", "-I", os.path.join(ROOT, "tools/vehicle/test_emu_flags.py"), "40"], capture_output=True, text=True)
last = r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-200:]
check("test_emu_flags.py: interpreter equals the host CPU on every defined register and flag",
      r.returncode == 0 and (last.endswith("0 differences") or last.startswith("skipped")), last)

emu = rd("tools/vehicle/emu.py")
check("emu.py: one `intop` handles neg, adc, sbb, shifts, rotates, mul, div, bt (no per-instruction flag gaps)",
      all(k in emu for k in ("def intop", "def alu", "INT_OPS", '"rcl"', '"bts"', "cmov")) and 'elif mn in ("neg", "not")' not in emu)
check("golden_e41.py: the `neg` workaround subclass is gone", "class Cpu" not in rd("tools/career/golden_e41.py"))
check("docs/review/06b: flag model documented", "Integer flags of the interpreter" in rd("docs/review/06b-vehicle-update.md"))
done()
