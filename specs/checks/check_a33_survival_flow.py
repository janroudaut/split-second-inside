"""SPEC a33-1: a Survival (Nemesis) event from the season menu to the results screen (docs/51 section 6.14, docs/49 section 5d).

Claims:
  1. Exe, HUD countdown feed `0x4c5110`: taken when `[HUD config + 0x95]` (`Is Timer Using Countdown`, key stored by the registrar `0x7cdd20`) is set and the countdown output is
     enabled; label `TEXT_COUNTDOWN`, minutes and milliseconds off, `ceil(remaining)` posted as message 2 only while above 0; the "+N" award call `0x55c7d0` when the value rises in state 6.
  2. Exe, scores: `0x4c61f0` feeds `cScoring + 0x14` to `0x560970` on the element stored at `+0x100` (built by `0x560810`, command `SetSecondaryScore`: the Opponent Score element);
     message `0x30` sets the Score (`+0xfc`) and Large Score (`+0x124`, built by `0x56ae50`, command `SetLargeScore`) elements; message `0x73` of `0x4c43f0` is `TEXT_OVERTAKE` to the
     action element (`+0xe8`).
  3. Exe, `0x802870` writes `0x5f5e100 - T` when `[esi + 0x2c] == 1` and the integer score otherwise.
  4. Exe, `Trucks Overtaken Score` and `Final Countdown` are only referenced by the debug function `0x42e0f0`.
  5. Data, `gamemodehuds/nemesis.params`: Chase enables Action, Large Score, Multiplier, Opponent Score and Position, not Lives, Lap, Score or Timer; countdown timer, power bar off;
     no section enables the Lives element (the 0-based overlay episodes are locked by check_n32_survival.py).
  6. Port: the points path of `finish_race` (board score, rows, `points_mode`), the convoy fix, the Survival feeds of the HUD, the menu walk to a Survival event, the run to the sudden-death
     wreck, the results screen with the points column, the offscreen HUD frames, wasm32, the docs and the annex.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

exe_path = os.path.join(GAME, "SplitSecond.exe")
db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(exe_path):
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

    cstr = lambda v: exe[off(v):][:80].split(b"\0")[0].decode("latin1")
    check("the strings the feeds push: TEXT_COUNTDOWN 0xbb8354, TEXT_OVERTAKE 0xbce690, SetLargeScore 0xbd1a38, SetSecondaryScore 0xbcf854, Is Timer Using Countdown 0xc1a204",
          [cstr(a) for a in (0xBB8354, 0xBCE690, 0xBD1A38, 0xBCF854, 0xC1A204)] == ["TEXT_COUNTDOWN", "TEXT_OVERTAKE", "SetLargeScore", "SetSecondaryScore", "Is Timer Using Countdown"])
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x4c5110: flag +0x95 through 0x7cdc20, label TEXT_COUNTDOWN, minutes and milliseconds off, ceil, skipped when not above 0, message 2; the registrar stores the key at +0x95",
          at(0x4C5151, "call", "0x7cdc20") and at(0x7CDC20, "mov", "al, byte ptr [ecx + 0x95]") and at(0x7CDF66, "push", "0xc1a204") and at(0x7CDF6F, "lea", "esi, [edi + 0x95]")
          and at(0x4C5162, "cmp", "byte ptr [edi + 4], bl") and at(0x4C51A2, "push", "0xbb8354") and at(0x4C5184, "call", "0x55c420") and at(0x4C5194, "call", "0x55c480")
          and at(0x4C51B5, "call", "0x7569b0") and at(0x4C51C1, "fldz") and at(0x4C51C9, "jbe", "0x4c532a") and at(0x4C51D6, "push", "2") and at(0x4C51DA, "call", "0x55a890"))
    check("0x4c5110: the award call 0x55c7d0 fires when remaining > previous and the state word is 6", at(0x4C51EE, "cmp", "dword ptr [ebp + 0x10], 6") and at(0x4C5215, "call", "0x55c7d0"))
    check("0x4c61f0 feeds the Opponent Score element: the element at +0x100 is built by 0x560810 (command SetSecondaryScore); 0x560970 is its setter; message 0x31 reaches it too",
          at(0x4C620E, "call", "0x4c5070") and at(0x4C623C, "mov", "ecx, dword ptr [edx + 0x100]") and at(0x4C6243, "call", "0x560970") and at(0x5653B2, "mov", "dword ptr [esi + 0x100], eax")
          and at(0x5608E0, "mov", "dword ptr [eax + 0x74], 0xbcf854") and at(0x559D69, "mov", "ecx, dword ptr [ecx + 0x100]") and at(0x559D70, "call", "0x560970"))
    check("message 0x30: 0x56af60 on the Score element (+0xfc) and the Large Score element (+0x124, built by 0x56ae50 with SetLargeScore)",
          at(0x559D2B, "mov", "ecx, dword ptr [edx + 0xfc]") and at(0x559D31, "call", "0x56af60") and at(0x559D3E, "mov", "ecx, dword ptr [ecx + 0x124]") and at(0x559D45, "call", "0x56af60")
          and at(0x565550, "mov", "dword ptr [esi + 0x124], eax") and at(0x56AEE6, "mov", "dword ptr [eax + 0x74], 0xbd1a38") and at(0x56AE52, "mov", "dword ptr [eax], 0xbd1a4c"))
    check("0x4c43f0: with the Nemesis flag +0x438 the overtake message 0x73 goes to the action element with TEXT_OVERTAKE (0x55a00c) through 0x55f1c0",
          at(0x4C45EB, "cmp", "byte ptr [ecx + 0x438], 0") and at(0x4C4719, "push", "0x73") and at(0x55A005, "mov", "ecx, dword ptr [ecx + 0xe8]") and at(0x55A00C, "push", "0xbce690") and at(0x55A014, "call", "0x55f1c0"))
    check("0x802870: [esi+0x2c] == 1 writes 0x5f5e100 - T (0x4296a0); otherwise the integer at [[rec+0x328]+0x24]+0xc sign-extended (cdq)",
          at(0x8029EB, "cmp", "dword ptr [esi + 0x2c], 1") and at(0x802A07, "call", "0x4296a0") and at(0x802A0E, "mov", "eax, 0x5f5e100") and at(0x802A13, "sub", "eax, ecx")
          and at(0x802AAA, "mov", "edx, eax") and at(0x802ABB, "mov", "eax, dword ptr [eax + 0xc]") and at(0x802ABE, "cdq"))
    refs = lambda s: sorted({r[0] for r in c.execute("select printf('%x', (select max(addr) from functions where addr<=x.src)) from xrefs x where x.dst=?", (s,))})
    check("'Trucks Overtaken Score' (0xba6f98) and 'Final Countdown' (0xba6fb0) are used by the debug function 0x42e0f0 only", refs(0xBA6F98) == ["42e0f0"] and refs(0xBA6FB0) == ["42e0f0"], (refs(0xBA6F98), refs(0xBA6FB0)))
else:
    print("SKIP analysis.sqlite absent (exe claims)")


def sections(name):
    t = open(os.path.join(res, f"gamemodehuds/{name}.params")).read()
    return {sec.split(":")[0].split("/")[-1]: {k: v for k, v in re.findall(r"'([^']+)' = ([-\w.]+)", sec)} for sec in re.split(r"\n(?=/RaceSetupHUD/)", t)[1:]}


if os.path.exists(os.path.join(res, "gamemodehuds/nemesis.params")):
    N = sections("nemesis")
    on = [k[7:-8] for k, v in N["Chase"].items() if k.startswith("Enable ") and v == "true"]
    check("nemesis.params Chase enables Action, Large Score, Multiplier, Opponent Score and Position; countdown timer; power bar off", on == ["Action", "Large Score", "Multiplier", "Opponent Score", "Position"]
          and N["Chase"]["Is Timer Using Countdown"] == "true" and N["Chase"]["Power Bar Turned On"] == "false", on)
    check("no section of nemesis.params enables the Lives element", all(v.get("Enable Lives Element") == "false" for v in N.values()))
    check("Chase positions: Large Score (0.2687499, 0.440625), Position (0.0968749, 0.5117188), Action (0.25, 0.553906)",
          [float(N["Chase"][k]) for k in ("Large Score Element X", "Large Score Element Y", "Position Element X", "Position Element Y", "Action Element X", "Action Element Y")] == [0.2687499, 0.440625, 0.0968749, 0.5117188, 0.25, 0.553906])
else:
    print("SKIP out/resident gamemodehuds absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(ROOT, "ss/target"), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-career", "-p", "ss-modes", "-p", "ss-hud", "-p", "ss-frontend", "--", "--nocapture"])
check("cargo test -p ss-career -p ss-modes -p ss-hud -p ss-frontend: points board, convoy fix, Survival HUD feeds, results",
      r.returncode == 0 and "a_points_mode_writes_the_score_not_the_time_and_keeps_every_racer_s_score ... ok" in r.stdout and "a_stopped_player_gains_nothing_when_the_convoy_laps_it ... ok" in r.stdout
      and "the_survival_countdown_shows_whole_seconds_while_above_zero_and_the_score_and_overtake_message_draw ... ok" in r.stdout, (r.stdout[-200:] + r.stderr[-200:]).replace("\n", " "))
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "modes_flow", "--", "--nocapture", "--test-threads=1"])
check("menu -> Survival event -> sim -> sudden-death wreck -> results with points on the real data; the Elimination and Time Trial flows still pass",
      r.returncode == 0 and (re.search(r"[4-9] passed; 0 failed", r.stdout) or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG modes_flow.survival" in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "survival", "--", "--nocapture", "--test-threads=1"])
check("the N32 trial on nem_downtown and the offscreen Survival HUD frames", r.returncode == 0 and (re.search(r"[4-9] passed; 0 failed", r.stdout) or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG survival" in l], sep="\n")
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-career", "-p", "ss-modes", "-p", "ss-hud", "-p", "ss-frontend", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-career, ss-modes, ss-hud, ss-frontend, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
src = "".join(rd(f"ss/{p}") for p in ("ss-sandbox/src/survival.rs", "ss-sandbox/src/mode.rs", "ss-sandbox/src/hud.rs"))
check("the new sources do no I/O and the crates forbid unsafe code", "std::fs" not in src and "std::net" not in src and all("#![forbid(unsafe_code)]" in rd(f"ss/{c}/src/lib.rs") for c in ("ss-modes", "ss-sandbox", "ss-hud", "ss-career")))
doc = rd("docs/51-game-modes.md")
check("docs/51 has section 6.14 with the feeds, the selector and the measurements", all(s in doc for s in ("### 6.14", "0x4c5110", "0x802870", "0x4c43f0", "check_a33_survival_flow.py", "Opponent Score")))
check("docs/49 mentions the points selector", "check_a33" not in rd("docs/49-career-and-saves.md") and "docs/51 section 6.14" in rd("docs/49-career-and-saves.md"))
check("annex row", "check_a33_survival_flow.py" in rd("docs/review/17-annexes.md"))
done()
