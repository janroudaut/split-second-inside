"""Stages that feed on what is already resolved: dirlists, sibling extensions, references inside resolved files."""
import glob
import os
import re

import lib
from lib import out_glob
from resolve import TEXT_EXT, TYPED, dirs_of


def audio_pool():
    """Identifier-like strings of the FMOD event/bank files (project and wave bank names)."""
    pool = set()
    for p in out_glob(lib.ROOT + "/out/**/_unnamed/*.txt"):
        b = open(p, "rb").read()
        if b[:4] in (b"FEV1", b"FSB4"):
            pool.update(m.lower().decode() for m in re.findall(rb"[A-Za-z][A-Za-z0-9_ ]{2,40}", b))
    return pool


def run(r, dirlist_names, dirtxt=None):
    if dirtxt:
        paths = []
        for k, v in dirtxt.items():
            base = lib.norm(k.replace("*.params", "").rstrip("*").rstrip("/"))
            paths += [base + "/" + lib.norm(n) for n in v if "." in n]
        r.stage("directory.txt listings", "auto", paths, len(paths), r.targets_for(".params"))
    dl = sorted({x.lower() for x in dirlist_names})
    pool = sorted(audio_pool() | set(dl))
    for ext in (".fev", ".fsb"):
        t = r.targets_for(ext)
        r.cross("audio banks flat " + ext, "auto", ["audio/"], pool, [ext], targets=t)
        r.cross("audio banks dir/name " + ext, "auto", ["audio/"], dl, ["/"], pool, [ext], targets=t)
        r.cross("audio banks name/dir " + ext, "auto", ["audio/"], pool, ["/"], dl, [ext], targets=t)

    exts = [""] + list(TYPED) + TEXT_EXT
    dirs = sorted(d for d in dirs_of(p for p, _, _ in r.found.values()) if d)
    names = sorted(dirlist_names | {n.replace("\\", "/") for n in dirlist_names})
    r.cross("dirlist names x dirs x ext", "auto", dirs, names, exts, targets=len(r.left()))

    for rnd in range(3):
        stems = sorted({p.split(".")[0] for p, _, _ in r.found.values() if "." in p.rsplit("/", 1)[-1]})
        before = len(r.found)
        sib = [e for e in exts if e]
        r.cross(f"sibling extensions r{rnd}", "auto", stems, sib, targets=len(r.left()))
        stems2 = sorted({p.rsplit(".", 1)[0] for p, _, _ in r.found.values() if "." in p.rsplit("/", 1)[-1]} - set(stems))
        r.cross(f"sibling extensions (dotted stem) r{rnd}", "auto", stems2, sib, targets=len(r.left()))
        if len(r.found) == before:
            break
