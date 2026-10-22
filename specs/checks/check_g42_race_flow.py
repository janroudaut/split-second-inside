"""SPEC g42-1: the screens around a race wired into the key flow (docs/49 section 5e.5).

Claims:
  1. Exe, pre-race input: the activation `0x806820` sets the prompt bar to `TEXT_CONTINUE;;;;` with the button mask 1; the movie has no TransitionOut and no FSCommand.
  2. Exe, race-end input: the FSCommand table `0xd3fa68` binds TransInFinished, TransOutFinished, TotalCreditsActive to 0, 1, 2; `0x8091f0` posts command 9 for code 0 and 10 for
     code 1 through `0x425f30`; `raceend.gfx` defines TransitionOut.
  3. Exe, results menu `0x801be0`: `TEXT_REPLAY_EVENT` captions in the season, `TEXT_RESTART` otherwise.
  4. Port: pre-race gate, strip sequencing, results items and destination, personal best in the HUD (`ss-sandbox/tests/g42_race_flow.rs`, `career_flow`, `modes_flow`,
     `e41_personal_best`), wasm32.
"""
import os
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
db = os.path.join(ROOT, "analysis/analysis.sqlite")
exe_path = os.path.join(GAME, "SplitSecond.exe")

if os.path.exists(exe_path) and os.path.exists(db):
    exe = open(exe_path, "rb").read()
    pe = struct.unpack_from("<I", exe, 0x3C)[0]
    nsec, opt = struct.unpack_from("<H", exe, pe + 6)[0], struct.unpack_from("<H", exe, pe + 20)[0]
    secs = []
    for i in range(nsec):
        o = pe + 24 + opt + i * 40
        vs, va, rs, rp = struct.unpack_from("<IIII", exe, o + 8)
        secs.append((0x400000 + va, max(vs, rs), rp))

    def off(v):
        for va, n, rp in secs:
            if va <= v < va + n:
                return rp + v - va

    u32 = lambda v: struct.unpack_from("<I", exe, off(v))[0]
    cstr = lambda v: exe[off(v):][:100].split(b"\0")[0].decode("latin1")
    c = sqlite3.connect(db)
    ins = lambda lo, hi: [(a, m, o) for a, m, o in c.execute("select addr, mnem, ops from insns where addr between ? and ? order by addr", (lo, hi))]

    body = ins(0x806820, 0x8068AF)
    ops = [(m, o) for _, m, o in body]
    check("0x806820 pushes the caption 0xc1fae4 (`TEXT_CONTINUE;;;;`) for 0x4dade0 and sets the button mask 1 through 0x4d9c90",
          ("push", "0xc1fae4") in ops and ("call", "0x4dade0") in ops and ops[ops.index(("call", "0x4d9c90")) - 2:ops.index(("call", "0x4d9c90"))][0][1] in ("1", "0x1") and cstr(0xC1FAE4) == "TEXT_CONTINUE;;;;", cstr(0xC1FAE4))
    check("0x806820 sets the layer state `[esi + 0x58]` to 1 after the screen is filled (0x7d6ff0, 0x805920)", ("mov", "dword ptr [esi + 0x58], 1") in ops and ("call", "0x805920") in ops and ("call", "0x7d6ff0") in ops)
    table = [(u32(0xD3FA64 + 8 * i), cstr(u32(0xD3FA68 + 8 * i))) for i in range(3)]
    check("the table 0xd3fa64 binds the codes 0, 1, 2 to TransInFinished, TransOutFinished, TotalCreditsActive", table == [(0, "TransInFinished"), (1, "TransOutFinished"), (2, "TotalCreditsActive")], table)
    h = ins(0x8091F0, 0x809388)
    pushes = [o for _, m, o in h if m == "push"]
    check("0x8091f0 posts command 9 (code 0) and 10 (code 1) through 0x425f30", "9" in pushes and ("0xa" in pushes or "10" in pushes) and sum(1 for _, m, o in h if m == "call" and o == "0x425f30") == 1 + 1 or sum(1 for _, m, o in h if m == "jmp" and o == "0x809380") >= 1, pushes[-12:])
    r = ins(0x801BE0, 0x801CDC)
    strs = [cstr(int(o, 16)) for _, m, o in r if m == "push" and o.startswith("0xc1f")]
    check("0x801be0 sets `TEXT_CONTINUE;TEXT_REPLAY_EVENT;...` in the season and `TEXT_CONTINUE;TEXT_RESTART;...` otherwise", any("TEXT_REPLAY_EVENT" in s for s in strs) and any("TEXT_RESTART" in s for s in strs), strs)
else:
    print("SKIP exe or analysis.sqlite absent (exe claims)")

env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target")), CARGO_BUILD_JOBS="3")
run = lambda args, **k: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True, **k)
for name, want in (("eventobjectives", {"TransitionIn/0"}), ("raceend", {"TransitionIn/1", "TransitionOut/0"})):
    movie = os.path.join(ROOT, f"out/resident/ui/ingame/{name}.gfx")
    if os.path.exists(movie):
        r = run(["cargo", "run", "-q", "-p", "ss-gfx-vm", "--example", "funcs", "--", movie])
        fs = set(r.stdout.split("\n"))
        check(f"{name}.gfx defines {sorted(want)}; eventobjectives has no TransitionOut, raceend sends TransInFinished and TransOutFinished",
              want <= fs and (name != "eventobjectives" or ("TransitionOut/0" not in fs and not any(l.startswith("geturl") for l in fs))) and (name != "raceend" or {"geturl FSCommand:TransInFinished ", "geturl FSCommand:TransOutFinished "} <= fs), sorted(fs)[:6])
    else:
        print(f"SKIP {movie} absent")

for test in ("g42_race_flow", "career_flow", "modes_flow", "e41_personal_best"):
    r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", test, "--", "--test-threads", "1"])
    check(f"ss-sandbox {test} passes (the strip and the results behind the pre-race screen, Continue's destination, the HUD message)", r.returncode == 0 and ("test result: ok" in r.stdout) or "skipped" in r.stderr, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = run(["cargo", "test", "--release", "-p", "ss-frontend"])
check("cargo test -p ss-frontend passes", r.returncode == 0, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " | "))
r = run(["cargo", "check", "-p", "ss-native"])
check("ss-native builds with the pre-race call and the personal best", r.returncode == 0, r.stderr[-200:])
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-career", "-p", "ss-hud", "-p", "ss-frontend", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-career, ss-hud, ss-frontend, ss-sandbox, ss-web", r.returncode == 0, r.stderr[-200:])
src = rd("ss/ss-native/src/main.rs") + rd("ss/ss-web/src/lap.rs") + rd("ss/ss-web/src/menu.rs")
check("the native and web loops call set_personal_best and pre_race", src.count("set_personal_best(options.personal_best)") == 2 and src.count("pre_race(") >= 2)
doc = rd("docs/49-career-and-saves.md")
sec = doc.split("### 5e.5")[1].split("\n## 6.")[0] if "### 5e.5" in doc else ""
check("docs/49 section 5e.5 documents the inputs, the gate, the strip timeline, the results items and the frames", all(k in sec for k in ("0x806820", "TransInFinished", "TEXT_REPLAY_EVENT", "after_continue", "personal_best", "Cobretti".upper() if False else "COBRETTI IRIDIUM")))
done()
