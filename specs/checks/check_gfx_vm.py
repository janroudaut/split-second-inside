"""SPEC gfx-vm-1: the ss-gfx-vm crate (ActionScript 1/2 VM for the 136 Scaleform movies) matches its inputs and its rules.

  - every opcode the 136 movies use (docs/28 section 2.2: 49 plus End) has a match arm in the interpreter and a unit test
  - the crate forbids unsafe, contains no `unsafe`, and its library code does no I/O (std::fs, std::io, std::env, std::net, std::process)
  - each golden scenario has its expected trace and the residual-diagnostics file exists
  - `_global.gfxVersion` is the string "2.2.64" the exe stores at 0xc40900, set by the code at 0x976830 (the VM defines it with gfxExtensions)
  - cargo test passes (unit tests, the 136 movies, the 252 typed command paths, golden traces) and the crate builds for wasm32-unknown-unknown
"""
import glob
import os
import re
import subprocess
import sys
import tempfile
import time

from common import ROOT, check, done

sys.path.insert(0, ROOT + "/tools/cameras")
import classes

CRATE = ROOT + "/ss/ss-gfx-vm"
SRC = {os.path.basename(f): open(f).read() for f in glob.glob(CRATE + "/src/*.rs")}
RESIDENT = ROOT + "/out/resident"

# opcode census from the movies (skipped when the extraction is absent)
used = {}
if os.path.isdir(RESIDENT):
    env0 = {**os.environ, "CARGO_BUILD_JOBS": "2"}
    r = subprocess.run(["cargo", "run", "-q", "-p", "ss-gfx-vm", "--example", "opcodes", "--", RESIDENT], cwd=ROOT + "/ss", capture_output=True, text=True, env=env0)
    for line in r.stdout.splitlines():
        code, name, n = line.split()
        used[int(code, 16)] = (name, int(n))
    check("the movies use 49 opcodes plus End", len(used) == 50 and 0 in used, str(len(used)) + " " + r.stderr[-200:])
else:
    print("note: out/resident absent, opcode census skipped")
    used = {c: (n, 0) for c, n in {0x06: "Play", 0x07: "Stop", 0x0b: "Subtract", 0x0c: "Multiply", 0x0d: "Divide", 0x12: "Not", 0x17: "Pop", 0x1c: "GetVariable",
            0x1d: "SetVariable", 0x23: "SetProperty", 0x26: "Trace", 0x34: "GetTime", 0x3a: "Delete", 0x3c: "DefineLocal", 0x3d: "CallFunction", 0x3e: "Return",
            0x3f: "Modulo", 0x40: "NewObject", 0x41: "DefineLocal2", 0x42: "InitArray", 0x43: "InitObject", 0x47: "Add2", 0x48: "Less2", 0x49: "Equals2",
            0x4b: "ToString", 0x4c: "PushDuplicate", 0x4e: "GetMember", 0x4f: "SetMember", 0x50: "Increment", 0x51: "Decrement", 0x52: "CallMethod",
            0x53: "NewMethod", 0x62: "BitXor", 0x63: "BitLShift", 0x66: "StrictEquals", 0x67: "Greater", 0x69: "Extends", 0x81: "GotoFrame", 0x83: "GetURL",
            0x87: "StoreRegister", 0x88: "ConstantPool", 0x8c: "GotoLabel", 0x8e: "DefineFunction2", 0x96: "Push", 0x99: "Jump", 0x9a: "GetURL2",
            0x9b: "DefineFunction", 0x9d: "If", 0x9f: "GotoFrame2", 0x00: "End"}.items()}

arms = set()
for m in re.finditer(r"^\s+((?:0x[0-9a-f]{2}(?: \| )?)+)(?: if [^=]+)? =>", SRC["interp.rs"], re.M):
    arms |= {int(x, 16) for x in re.findall(r"0x[0-9a-f]{2}", m.group(1))}
missing = sorted(hex(c) + " " + n for c, (n, _) in used.items() if c not in arms)
check("every opcode the movies use has a match arm in interp.rs", not missing, str(missing))

HELPERS = {"Push": r"\.(push|s|n)\(", "ConstantPool": r"\.pool\(", "StoreRegister": r"\.reg\(", "GotoLabel": r"\.label\(", "GetURL": r"\.geturl\(",
           "GotoFrame": r"\.goto_frame\(", "DefineFunction": r"\.func\(", "DefineFunction2": r"\.func2\(", "Trace": r"\.trace\(\)", "CallFunction": r"call_fn\(",
           "GetVariable": r"\.var\(", "GetMember": r"\.member\(", "SetVariable": r"\.set_var\(", "SetMember": r"\.set_member\(", "CallMethod": r"\.mcall\(",
           "End": r"do_action|script\("}
tests = SRC["tests.rs"]
untested = sorted(n for c, (n, _) in used.items() if f'"{n}"' not in tests and not re.search(HELPERS.get(n, "$^"), tests))
check("every opcode the movies use appears in a unit test of tests.rs", not untested, str(untested))

# rules
check("lib.rs forbids unsafe_code", "#![forbid(unsafe_code)]" in SRC["lib.rs"])
hits = [f for f, t in SRC.items() if re.search(r"\bunsafe\b", re.sub(r"forbid\(unsafe_code\)", "", t))]
check("no `unsafe` keyword in the crate sources", not hits, str(hits))
io = {f: re.findall(r"std::(?:fs|io|env|net|process)\b", t) for f, t in SRC.items() if f not in ("tests.rs", "asm.rs")}
check("library code does no I/O (std::fs, io, env, net, process)", not any(io.values()), str({k: v for k, v in io.items() if v}))

gold = CRATE + "/tests/golden"
scn = {os.path.basename(f)[:-4] for f in glob.glob(gold + "/*.scn")}
trace = {os.path.basename(f)[:-6] for f in glob.glob(gold + "/*.trace")}
check("each golden scenario has its trace (7 scenarios: HUD and front-end movies)", scn == trace and len(scn) == 7, f"{sorted(scn)} {sorted(trace ^ scn)}")
check("the residual-diagnostics file exists", os.path.exists(gold + "/residual.txt"))
if os.path.isdir(RESIDENT):
    movies = [open(f).readline().split()[1] for f in glob.glob(gold + "/*.scn")]
    check("every golden scenario names an existing movie", all(os.path.exists(f"{RESIDENT}/{m}") for m in movies), str(movies))

# the exe constant behind _global.gfxVersion
check('0xc408f4 is "gfxVersion" and 0xc40900 is "2.2.64"', classes.rd(0xC408F4, 11) == b"gfxVersion\0" and classes.rd(0xC40900, 7) == b"2.2.64\0")
check("function 0x976830 pushes both strings (push 0xc40900 at 0x9768a5, push 0xc408f4 at 0x9768ce)",
      classes.rd(0x9768A5, 5) == b"\x68\x00\x09\xc4\x00" and classes.rd(0x9768CE, 5) == b"\x68\xf4\x08\xc4\x00")
check("the crate defines the same string", 'GFX_VERSION: &str = "2.2.64"' in SRC["vm.rs"])

env = dict(os.environ)
env.setdefault("CARGO_BUILD_JOBS", "2")


def cargo(*args):
    """Runs cargo in the ss workspace; when another agent's unfinished crate breaks workspace loading, retries in an
    isolated workspace holding this crate and its path dependency."""
    for _ in range(3):
        r = subprocess.run(["cargo", *args], cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
        if "failed to load manifest" not in r.stderr:
            return r
        time.sleep(10)
    iso = tempfile.mkdtemp(prefix="ss-gfx-vm-iso-")
    open(iso + "/Cargo.toml", "w").write('[workspace]\nresolver = "3"\nmembers = ["ss-gfx-vm", "ss-gfx-formats"]\n[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n')
    for c in ("ss-gfx-vm", "ss-gfx-formats"):
        os.symlink(f"{ROOT}/ss/{c}", f"{iso}/{c}")
    print("note: ss workspace does not load, using an isolated workspace")
    return subprocess.run(["cargo", *args], cwd=iso, env=env, capture_output=True, text=True)


r = cargo("test", "-q", "-p", "ss-gfx-vm")
check("cargo test -p ss-gfx-vm passes", r.returncode == 0, (r.stdout + r.stderr)[-300:].replace("\n", " "))
r = cargo("check", "-q", "--target", "wasm32-unknown-unknown", "-p", "ss-gfx-vm")
check("ss-gfx-vm builds for wasm32-unknown-unknown", r.returncode == 0, r.stderr[-300:].replace("\n", " "))
done()
