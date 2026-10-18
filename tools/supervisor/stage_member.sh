#!/usr/bin/env bash
# Usage: [DROP="crate:dep ..."] stage_member.sh <crate>... — stages ONLY the workspace member line and Cargo.lock package block of the given crates
# (HEAD version + those additions), leaving other agents' uncommitted edits to ss/Cargo.toml and ss/Cargo.lock in the working tree.
set -euo pipefail
cd "$(dirname "$0")/../.."
t=$(mktemp -d)
git show HEAD:ss/Cargo.toml > "$t/Cargo.toml"
git show HEAD:ss/Cargo.lock > "$t/Cargo.lock"
for c in "$@"; do
  grep -q "\"$c\"" "$t/Cargo.toml" || sed -i "/^members = /s/\]\$/, \"$c\"]/" "$t/Cargo.toml"
  python3 - "$c" "$t" <<'PY'
import os,re,sys
c,t=sys.argv[1:3]
lock=open("ss/Cargo.lock").read()
m=re.search(r'\[\[package\]\]\nname = "%s"\n.*?(?=\n\[\[package\]\]|\Z)'%re.escape(c),lock,re.S)
cur=open(t+"/Cargo.lock").read()
if m:
    blocks=re.split(r'\n(?=\[\[package\]\])',cur.rstrip("\n"))
    blocks=[b for b in blocks if 'name = "%s"\n'%c not in b.split("\n",2)[1]+"\n"]
    blk=m.group(0).rstrip("\n")
    for d in os.environ.get("DROP","").split():
        k,_,dep=d.partition(":")
        if k==c: blk=re.sub(r'\n "%s",'%re.escape(dep),"",blk)
    blocks.append(blk)
    head,rest=blocks[0],blocks[1:]
    rest.sort(key=lambda b:re.search(r'name = "([^"]+)"',b).group(1))
    open(t+"/Cargo.lock","w").write("\n\n".join(b.strip("\n") for b in [head]+rest)+"\n")
PY
done
for f in Cargo.toml Cargo.lock; do
  h=$(git hash-object -w "$t/$f")
  git update-index --cacheinfo 100644,"$h",ss/$f
done
rm -rf "$t"
