"""SPEC data-1: `.params` files are tweak-variable text with a fixed line grammar.

  lines: `!directory: /Path`, group headers `/Path/To/Group:` (or a file-style path without the leading slash, as
  in the camera data), assignments `<TAB>'name' = value (min, max);` (a name may be unquoted, a value may be a number,
  a boolean, a string, a `[ ... ]` array or EMPTY, the range is optional).
  Quoted names may contain escaped quotes (`'Don\\'t load'`); a lone TAB line also occurs (a value split over lines).
  History: the first grammar required a value and a leading slash (17009 of 492992 lines disproved both), then
  plain quoted names (49 more lines have escaped quotes), then indentation (one file uses 4 spaces), trailing TABs
  after `;` and group headers preceded by a TAB (14 more lines). 4 refinements, all found by this check.
"""
import os
import re
from common import ROOT, check, done, out_walk

KINDS = {
    "directory": re.compile(r"^!directory: /.*$"),
    "group": re.compile(r"^\t?[^\t:][^:]*:$"),
    "assign": re.compile(r"^(?:\t|    )('(?:[^'\\]|\\.)*'|[^\s=]+) = .*;\s*$"),
    "blank": re.compile(r"^\t?$"),
}
files = bad_lines = lines = 0
examples = []
for dp, _d, fs in out_walk(os.path.join(ROOT, "out")):
    for f in fs:
        p = os.path.join(dp, f)
        with open(p, "rb") as fh:
            if fh.read(11) != b"!directory:":
                continue
        files += 1
        for n, line in enumerate(open(p, encoding="latin1").read().split("\n")):
            lines += 1
            if not any(k.match(line) for k in KINDS.values()):
                bad_lines += 1
                if len(examples) < 3:
                    examples.append(f"{os.path.relpath(p, ROOT)}:{n + 1}: {line[:60]!r}")
check("params files found", files > 100, f"files={files}")
check("every line matches the grammar", bad_lines == 0, f"lines={lines}, non-conforming={bad_lines}, examples={examples}")
done()
