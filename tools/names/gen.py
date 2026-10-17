"""Candidate generators for archive paths. A hit is a candidate whose hash is in the archive tables; the stage reports
how many candidates were tried so that the expected number of chance hits (candidates x entries / 2^32) is known."""
import csv
import re

import lib

ARCH = re.compile(r"^[^|]*\|")
TYPED = {  # extension -> extracted type of the entries it names
    ".model.stream": {"bin"},
    ".model": {"r0108"},
    ".shaderinst": {"irds"},
    ".shaders": {"rdhs"},
    ".fxc": {"cxf"},
    ".textures": {"sxet"},
}
TYPED_ALL = set().union(*TYPED.values())


def compatible(path, types):
    """Typed resource extensions must match the sniffed type; any other extension must not be a typed one."""
    for ext, ts in TYPED.items():
        if path.endswith(ext):
            return bool(types & ts)
    return not (types and types <= TYPED_ALL)


def strip_archive(s):
    return ARCH.sub("", s) if "|" in s else s


def template_strings():
    rows = list(csv.reader(open(lib.ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]
    out = set()
    for r in rows:
        s = r[1]
        if len(s) > 200 or "\n" in s or "\r" in s:
            continue
        for part in s.split("|")[-1:]:
            out.add(part)
            for k in (1, 2):  # length-prefix debris glued in front by the string extractor
                if len(part) > 6 and not part[k - 1 : k].isalnum() or part[:k].isdigit():
                    out.add(part[k:])
    return out
