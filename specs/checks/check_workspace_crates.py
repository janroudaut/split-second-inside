"""SPEC ws-1: every member of the ss/ workspace exists and has a row in the crate table of docs/18 section 2."""
import os
import re

from common import ROOT, check, done

members = re.findall(r'"([\w-]+)"', re.search(r"members\s*=\s*\[(.*?)\]", open(ROOT + "/ss/Cargo.toml").read(), re.S).group(1))
doc = open(ROOT + "/docs/18-rust-skeleton.md").read().split("## 2. Structure")[1].split("\n## ")[0]
rows = dict(re.findall(r"^\| `([\w-]+)` \| (.+) \|$", doc, re.M))
check(f"ss/Cargo.toml lists {len(members)} members, none twice", len(members) == len(set(members)) > 0, members)
check("every member has a Cargo.toml and a src/ directory", all(os.path.isfile(f"{ROOT}/ss/{m}/Cargo.toml") and os.path.isdir(f"{ROOT}/ss/{m}/src") for m in members))
check("docs/18 section 2 has a row with a role for every member", all(len(rows.get(m, "")) > 20 for m in members), [m for m in members if m not in rows])
check("docs/18 section 2 has no row for a crate outside the workspace", set(rows) <= set(members), sorted(set(rows) - set(members)))
done()
