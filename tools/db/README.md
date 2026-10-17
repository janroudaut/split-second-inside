# analysis.sqlite

Derived, git-ignored database for fast static-analysis queries. The TSV files in `analysis/` stay the versioned source of truth.

Build (a few minutes): `python3 tools/db/build.py` writes `analysis/analysis.sqlite` (about 135 MB).

| Table | Contents |
|---|---|
| `functions(addr, name, size, calls_to)` | `analysis/functions.tsv` |
| `calls(src, dst, ext)` | `analysis/calls.tsv`; `ext` holds the `EXTERNAL:` targets (then `dst` is NULL) |
| `strings(addr, value, ref_functions)` | `analysis/strings.tsv` |
| `insns(addr, size, mnem, ops)` | linear disassembly of the whole `.text` (capstone); data embedded in code decodes as noise |
| `xrefs(src, kind, dst)` | `call`, `jmp`, `jcc` (relative targets), `imm` (immediate operand inside the image), `mem` (absolute displacement operand) |

Examples: `python3 tools/q.py xrefs 0x4b2670`, `python3 tools/q.py sql "select printf('%x',src) from xrefs where dst=0xd646b4 and kind='mem'"`.

Limits: it finds references written as operands. A pointer stored in `.rdata` or `.data` (vtable slot, function table) is not an xref here; search the raw sections for those. An absence in `xrefs` is a strong hint, not a proof (computed addresses, tails outside `.text`).
