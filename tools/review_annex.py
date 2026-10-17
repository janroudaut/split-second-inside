#!/usr/bin/env python3
"""Prints the mistakes index of docs/review/17-annexes.md: log entries grouped by the families of specs/mistake_families.tsv."""
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FAMILIES = {
    "F1": "Format or model hypothesis too narrow",
    "F2": "Absence taken for proof",
    "F3": "Wrong place, wrong shape, wrong reading",
    "F4": "Claim stronger than its check or evidence",
    "F5": "Numbers carried without recounting",
    "F6": "Tooling, environment and process",
}


def titles():
    log = open(ROOT + "/docs/mistakes.md").read()
    out = {}
    for m in re.finditer(r"^(\d+)\. \*\*(.*?)\*\*", log, re.M | re.S):
        t = " ".join(m.group(2).split()).rstrip(":")
        out[int(m.group(1))] = t if len(t) <= 96 else t[:93].rsplit(" ", 1)[0] + "..."
    return out


def main():
    fam = [l.split("\t") for l in open(ROOT + "/specs/mistake_families.tsv").read().split("\n")[1:] if l]
    t = titles()
    for f, name in FAMILIES.items():
        ns = [int(n) for n, g in fam if g == f]
        print(f"### {f} — {name} ({len(ns)})\n")
        for n in ns:
            print(f"- {n}. {t[n]}")
        print()


if __name__ == "__main__":
    main()
