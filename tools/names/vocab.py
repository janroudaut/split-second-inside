"""Token vocabulary harvested from the extracted data and the executable strings (lower case)."""
import csv
import glob
import os
import re

from lib import ROOT

TEXT_EXT = {"txt", "xml", "params", "gfx", "tsv", "global_regs", "cxf", "irds", "rdhs", "sxet"}
_PAT = re.compile(rb"[A-Za-z][A-Za-z0-9_]{2,40}")


def from_files():
    tok = set()
    for p in glob.glob(ROOT + "/out/**/*", recursive=True):
        if not os.path.isfile(p) or p.rsplit(".", 1)[-1] in ("r0108", "bin") or os.path.getsize(p) > 20_000_000:
            continue
        tok.update(m.lower().decode() for m in _PAT.findall(open(p, "rb").read()))
    return tok


def from_strings():
    tok = set()
    for r in list(csv.reader(open(ROOT + "/analysis/strings.tsv"), delimiter="\t"))[1:]:
        tok.update(m.lower() for m in re.findall(r"[A-Za-z][A-Za-z0-9_]{2,40}", r[1]))
    return tok


def clean_tokens():
    """Identifiers of the executable strings and of the text assets (no binary payloads)."""
    tok = from_strings()
    for p in glob.glob(ROOT + "/out/**/*", recursive=True):
        ext = p.rsplit(".", 1)[-1]
        if not os.path.isfile(p) or ext in ("r0108", "bin", "sxet", "irds", "rdhs", "cxf", "w57") or os.path.getsize(p) > 30_000_000:
            continue
        b = open(p, "rb").read(4)
        if b in (b"FSB4", b"FEV1", b"DICT"):
            continue
        tok.update(m.lower().decode() for m in _PAT.findall(open(p, "rb").read()))
    return tok
