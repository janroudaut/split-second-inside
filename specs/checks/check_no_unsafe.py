"""SPEC rust-1: no `unsafe` in our own Rust code (we target wasm and cannot afford it).

  - every crate root carries `#![forbid(unsafe_code)]`
  - no `unsafe` keyword appears in our sources
  - negative test: an `unsafe` block injected in a scratch copy of a crate makes the build fail
  Dependencies (wgpu, winit, ...) contain unsafe code of their own; this check only covers our crates.
"""
import os
import re
import shutil
import subprocess
import tempfile
from common import ROOT, check, done

roots = [
    "ssark/src/lib.rs", "ssark/src/bin/ssark.rs", "hkx/src/lib.rs", "hkx/src/main.rs",
    "ss/ss-engine/src/lib.rs", "ss/ss-render/src/lib.rs", "ss/ss-native/src/main.rs", "ss/ss-web/src/lib.rs",
]
missing = [r for r in roots if "#![forbid(unsafe_code)]" not in open(os.path.join(ROOT, r)).read()]
check(f"all {len(roots)} crate roots forbid unsafe_code", not missing, f"missing={missing}")

hits = []
for top in ("ssark/src", "hkx/src", "hkx/tests", "ss/ss-engine/src", "ss/ss-render/src", "ss/ss-native/src", "ss/ss-web/src"):
    for dp, _d, fs in os.walk(os.path.join(ROOT, top)):
        for f in fs:
            if f.endswith(".rs"):
                for n, line in enumerate(open(os.path.join(dp, f)), 1):
                    code = line.split("//")[0]
                    if re.search(r"\bunsafe\b", code) and "forbid(unsafe_code)" not in code:
                        hits.append(f"{f}:{n}")
check("no `unsafe` keyword in our sources", not hits, f"hits={hits[:5]}")

scratch = tempfile.mkdtemp(prefix="spec-unsafe-", dir=os.path.join(ROOT, "analysis"))
try:
    shutil.copytree(os.path.join(ROOT, "ssark"), os.path.join(scratch, "ssark"), ignore=shutil.ignore_patterns("target"))
    with open(os.path.join(scratch, "ssark/src/lib.rs"), "a") as f:
        f.write("\npub fn injected() { unsafe { } }\n")
    r = subprocess.run(["cargo", "check", "--lib", "-j", "3"], cwd=os.path.join(scratch, "ssark"), capture_output=True, text=True,
                       env={**os.environ, "CARGO_TARGET_DIR": os.path.join(scratch, "target")})
    check("negative test: an injected `unsafe` block fails the build", r.returncode != 0 and "unsafe" in r.stderr, f"exit={r.returncode}")
finally:
    shutil.rmtree(scratch, ignore_errors=True)
done()
