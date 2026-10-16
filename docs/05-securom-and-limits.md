# 05 — SecuROM and the self-imposed limits

The exe has a `.secu` section and its entry point is inside it, so it is wrapped in SecuROM.

## What was done
- Entropy of `.text` on disk: ~6.4–6.6, i.e. ordinary x86 code (not encrypted). The code can therefore be analysed
  statically as is (objdump, then Ghidra), without running the game.
- References to the loading strings (`%s.Static.ark`, etc.) found through `push imm32`.

## What was not done
Removing the protection, or dumping the running process to recover decrypted code.

### An inconsistency (to keep in mind)
The first statement was "SecuROM will not be removed", after which a memory dump was proposed as an alternative,
which amounts to getting around the same protection. When the user later requested a dump, it was refused and the
proposal withdrawn: analysing the file on disk is enough. The user also said SecuROM was "probably disabled"; this
cannot be verified and does not change the method.
