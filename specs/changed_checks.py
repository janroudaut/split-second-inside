#!/usr/bin/env python3
"""Lists the spec checks affected by a set of changed paths.

  specs/changed_checks.py [REV_RANGE]     default: uncommitted changes plus HEAD~1..HEAD is NOT assumed; give a range like `abc123..HEAD`
  specs/changed_checks.py --paths a b c   explicit repo-relative paths
  specs/changed_checks.py --all           every check (what run.sh runs)

A check is affected when
  1. it is itself changed, or `common.py` changed (every check is affected);
  2. a changed path lies under a repo path its source mentions (`ss/ss-audio`, `tools/ai/`, `docs/42-audio.md`, `specs/data/x.tsv`, ...);
  3. it mentions a Rust crate (`ss-xxx`, `hkx`, `ssark`) that changed or that depends, through `path` dependencies, on a changed crate.
Paths under out/ and analysis/ count as data: a changed analysis file affects the checks that mention it by name.
The result is a superset heuristic: it can over-select, it must not miss a check that mentions what changed.
"""
import glob
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CHECKS = sorted(glob.glob(os.path.join(ROOT, "specs/checks/check_*.py")))
PATH_RE = re.compile(r"""(?<![\w./-])((?:ss|ssark|hkx|tools|docs|specs|analysis)/[\w./*-]+)""")
CRATE_RE = re.compile(r"""(?<![\w-])(ss-[a-z0-9-]+|hkx|ssark)(?![\w-])""")


def sh(*a):
    return subprocess.run(a, cwd=ROOT, capture_output=True, text=True).stdout.split("\n")


def changed_paths(arg):
    if arg:
        out = sh("git", "diff", "--name-only", arg)
    else:
        out = sh("git", "diff", "--name-only", "HEAD") + sh("git", "ls-files", "--others", "--exclude-standard")
    return sorted({p for p in out if p})


def crate_of(path):
    m = re.match(r"(ss/(ss-[a-z0-9-]+)|(hkx)|(ssark))/", path)
    return (m.group(2) or m.group(3) or m.group(4)) if m else None


def reverse_deps():
    """crate -> set of crates that depend on it by path, transitively closed."""
    deps = {}
    for toml in glob.glob(os.path.join(ROOT, "ss/*/Cargo.toml")) + [os.path.join(ROOT, p, "Cargo.toml") for p in ("hkx", "ssark")]:
        name = os.path.basename(os.path.dirname(toml))
        text = open(toml, encoding="utf-8").read()
        sect = re.split(r"^\[", text, flags=re.M)
        direct = set()
        for s in sect:
            if s.startswith(("dependencies", "dev-dependencies", "target")):
                direct |= set(re.findall(r"^(ss-[a-z0-9-]+|hkx|ssark)\s*=\s*\{[^}]*path", s, re.M))
        deps[name] = direct
    rev = {c: set() for c in deps}
    for c, ds in deps.items():
        for d in ds:
            rev.setdefault(d, set()).add(c)
    changed = True
    while changed:
        changed = False
        for c in list(rev):
            new = set(rev[c])
            for d in rev[c]:
                new |= rev.get(d, set())
            if new != rev[c]:
                rev[c], changed = new, True
    return rev


def affected(paths):
    if "specs/checks/common.py" in paths or "specs/run.sh" in paths:
        return [os.path.basename(c) for c in CHECKS]
    hit_crates = {crate_of(p) for p in paths} - {None}
    rev = reverse_deps()
    for c in list(hit_crates):
        hit_crates |= rev.get(c, set())
    out = []
    for c in CHECKS:
        name = os.path.basename(c)
        rel = os.path.relpath(c, ROOT)
        if rel in paths:
            out.append(name)
            continue
        src = open(c, encoding="utf-8").read()
        refs = {m.rstrip("/.,") for m in PATH_RE.findall(src)}
        crates = set(CRATE_RE.findall(src))
        if crates & hit_crates:
            out.append(name)
            continue
        for p in paths:
            if any(p == r or p.startswith(r.rstrip("*") if r.endswith("*") else r + "/") or (r.endswith("*") and p.startswith(r.split("*")[0])) for r in refs):
                out.append(name)
                break
    return out


def main():
    a = sys.argv[1:]
    if a[:1] == ["--all"]:
        print("\n".join(os.path.basename(c) for c in CHECKS))
        return
    paths = a[1:] if a[:1] == ["--paths"] else changed_paths(a[0] if a else "")
    print("\n".join(affected(paths)))
    print(f"# {len(paths)} changed paths", file=sys.stderr)


if __name__ == "__main__":
    main()
