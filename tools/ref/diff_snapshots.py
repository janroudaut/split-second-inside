#!/usr/bin/env python3
"""Diff two `ref.sh snapshot` TSVs (path, size, mtime, atime): files created, removed, or whose size/mtime changed.

Usage: diff_snapshots.py before.tsv after.tsv [substring ...]   (substrings filter out noise paths)"""
import sys


def load(p):
    d = {}
    for l in open(p, encoding="utf-8", errors="replace"):
        f = l.rstrip("\n").split("\t")
        if len(f) >= 4:
            d[f[0]] = f[1:]
    return d


a, b = load(sys.argv[1]), load(sys.argv[2])
skip = sys.argv[3:]
for k in sorted(set(a) | set(b)):
    if any(s in k for s in skip) or a.get(k, [])[:2] == b.get(k, [])[:2]:
        continue
    print("NEW " if k not in a else "GONE" if k not in b else "MOD ", k, *(b.get(k) or a[k])[:2])
