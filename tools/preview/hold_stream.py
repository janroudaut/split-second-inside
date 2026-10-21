#!/usr/bin/env python3
"""Keep the *.stream.ark entries out of the upload for now: their raw bytes move to out/preview-held/, their entry JSON says so.
  python3 tools/preview/hold_stream.py          hold
  python3 tools/preview/hold_stream.py --undo   put them back (the entry JSON keeps the note until export_viewer.py --full is rerun)"""
import json
import os
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
VF = os.path.join(ROOT, "out", "preview", "viewer-full")
HELD = os.path.join(ROOT, "out", "preview-held", "viewer-full")
NOTE = "Not published yet: the .stream.ark archives are left out of this copy for now (entry info and cross-references are kept)."


def dirs(cat):
    base = os.path.join(VF, cat)
    for root, ds, _ in os.walk(base):
        for d in list(ds):
            if d.endswith(".stream.ark"):
                ds.remove(d)
                yield os.path.join(root, d)


def main():
    if "--undo" in sys.argv:
        for root, ds, _ in os.walk(os.path.join(HELD, "r")):
            for d in list(ds):
                if d.endswith(".stream.ark"):
                    ds.remove(d)
                    dst = os.path.join(VF, os.path.relpath(os.path.join(root, d), HELD))
                    os.makedirs(os.path.dirname(dst), exist_ok=True)
                    shutil.move(os.path.join(root, d), dst)
        return
    n = 0
    for e in dirs("d/e"):
        for f in os.listdir(e):
            p = os.path.join(e, f)
            j = json.load(open(p, encoding="utf-8"))
            ent = j.get("entry")
            if not ent or "static" not in ent:
                continue
            ent["static"]["rawlen"] = 0
            ent["static"].pop("tex_max", None)
            j.pop("tex", None)
            if NOTE not in ent["static"].setdefault("notes", []):
                ent["static"]["notes"].append(NOTE)
            json.dump(j, open(p, "w", encoding="utf-8"), separators=(",", ":"), ensure_ascii=False)
            n += 1
    for r in dirs("r"):
        dst = os.path.join(HELD, os.path.relpath(r, VF))
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.move(r, dst)
    print(f"{n} entry files patched, raw bytes moved to {HELD}")


main()
