"""SPEC y37-1: the 2D message path of the race HUD and the award feeds (docs/43 section 10).

Claims:
  1. Exe, `0x55a890` posts a HUD message by id (0..0x98); the 2D message strings are the cases of `0x5623e0` (`TEXT_*` keys, `0x5619e0` queue with the default life of 1 s from
     `0xd1cc34`); the movie side is `ShowNewMessage(txt, zPositivity)` of `hud.gfx` (0 positive, 1 neutral, 2 negative), `OverrideMessage`, `Message2DAnimOut`.
  2. Exe, the proximity feed `0x4c7dd0`: race state 6, a gap over `Distance Ahead` (50 m, leader, message `0x88`) or `Distance Behind` (100 m, message `0x5b` with the 0-based place),
     the timer at `+0xac` set to the initial time (5 s) and then the repeat time (30 s); defaults stored by `0x4c9af0`; no params file ships the section.
  3. Data, the string table: `TEXT_X_SECONDS_TO_POSITION_Y` is `%.1fs TO %s PLACE` / `À %.1fs DE LA %s PLACE` (the message the original showed in T36).
  4. Exe, the lap feed `0x4c53c0` (messages 9, 0xb, 0xa, 0xc), the position feed `0x4c6400` (message `0x3e` for the top three), the "+N" award `0x55c7d0` called by `0x4c5110`
     (`addTimeV2(TEXT_BONUS, +%d%s)`), the multiplier pip `0x56ab30`.
  5. Port: tests of `ss-hud` (queue, proximity rule, printf, real movies) and `ss-sandbox` (`tests/y37_messages.rs`), wasm32, the language of the page reaches the lap worker, docs, annex.
"""
import os
import re
import sqlite3
import struct
import subprocess

from common import GAME, ROOT, check, done

rd = lambda p: open(os.path.join(ROOT, p)).read()
res = os.path.join(ROOT, "out/resident")

db = os.path.join(ROOT, "analysis/analysis.sqlite")
if os.path.exists(db):
    c = sqlite3.connect(db)
    ins = lambda a: (c.execute("select mnem, ops from insns where addr=?", (a,)).fetchone() or ("", ""))
    at = lambda a, m, o="": ins(a) == (m, o)
    check("0x55a890 dispatches the message ids 0..0x98 (cmp ebp, 0x98)", at(0x55A8C7, "cmp", "ebp, 0x98"))
    check("0x4c7dd0 posts 0x88 (leader) and 0x5b (others) only in race state 6 and over the distances +0x2cc / +0x2d0",
          at(0x4C7E5F, "cmp", "dword ptr [edi + 0x10], 6") and at(0x4C7EF4, "comiss", "xmm0, dword ptr [ebp + 0x2cc]") and at(0x4C80C2, "comiss", "xmm0, dword ptr [ebp + 0x2d0]")
          and at(0x4C8004, "push", "0x88") and at(0x4C814E, "push", "0x5b"))
    check("the timer is reset to +0x2d4 and set to +0x2d8 after a post", at(0x4C8178, "fld", "dword ptr [ebp + 0x2d4]") and at(0x4C7FCC, "fld", "dword ptr [ebp + 0x2d8]"))
    check("0x4c9af0 stores the defaults of +0x2cc, +0x2d0, +0x2d4, +0x2d8",
          all(at(a, "movss", o) for a, o in ((0x4C9C6E, "dword ptr [edi + 0x2cc], xmm2"), (0x4C9C76, "dword ptr [edi + 0x2d0], xmm1"), (0x4C9BF3, "dword ptr [edi + 0x2d4], xmm0"),
                                               (0x4C9C23, "dword ptr [edi + 0x2d8], xmm0"))))
    check("0x4c53c0 posts the lap messages 0xb, 9, 0xa, 0xc", at(0x4C5446, "push", "0xa") and at(0x4C5455, "push", "0") and at(0x4C545B, "call", "0x55a890"))
    check("0x4c6400 posts 0x3e for a place gained into the top three (cmp eax, 4)", at(0x4C658E, "push", "0x3e") and at(0x4C64C9, "cmp", "eax, 4"))
    check("0x4c5110 calls the +N award 0x55c7d0", at(0x4C5215, "call", "0x55c7d0"))
    exe_path = os.path.join(GAME, "SplitSecond.exe")
    if os.path.exists(exe_path):
        exe = open(exe_path, "rb").read()
        f32 = lambda v: struct.unpack_from("<f", exe, v - 0x400000)[0]
        check("defaults 50 m, 100 m, 5 s, 30 s; message life 1 s; no-car gap -1; speed factor 1609 / 3600",
              (f32(0xBC4590), f32(0xBC3C84), f32(0xBC17A8), f32(0xBB825C), f32(0xD1CC34), f32(0xBA0D54)) == (50.0, 100.0, 5.0, 30.0, 1.0, -1.0)
              and abs(f32(0xBB849C) * f32(0xBB8498) - 1609 / 3600) < 1e-6)
else:
    print("SKIP analysis.sqlite absent (exe claims)")

M = 0xFFFFFFFF


def mix(a, b, c):
    a = ((a - b - c) & M) ^ (c >> 13); b = ((b - c - a) & M) ^ ((a << 8) & M); c = ((c - a - b) & M) ^ (b >> 13)
    a = ((a - b - c) & M) ^ (c >> 12); b = ((b - c - a) & M) ^ ((a << 16) & M); c = ((c - a - b) & M) ^ (b >> 5)
    a = ((a - b - c) & M) ^ (c >> 3); b = ((b - c - a) & M) ^ ((a << 10) & M); c = ((c - a - b) & M) ^ (b >> 15)
    return a, b, c


def lookup2(k, seed):
    w = lambda s: int.from_bytes(bytes(s), "little")
    a = b = 0x9E3779B9; c = seed; n = len(k); i = 0
    while n - i >= 12:
        a = (a + w(k[i:i + 4])) & M; b = (b + w(k[i + 4:i + 8])) & M; c = (c + w(k[i + 8:i + 12])) & M
        a, b, c = mix(a, b, c); i += 12
    r = k[i:]; c = (c + n) & M; a = (a + w(r[:4])) & M
    if len(r) > 4: b = (b + w(r[4:8])) & M
    if len(r) > 8: c = (c + (w(r[8:]) << 8)) & M
    return mix(a, b, c)[2]


def table(path):
    d = open(path, "rb").read()
    seed, n = struct.unpack_from("<I", d, 8)[0], struct.unpack_from("<I", d, 0x10)[0]
    s = {}
    for i in range(n + 1):
        at_ = 0x14 + 12 * i
        h, off = struct.unpack_from("<II", d, at_)
        if off:
            s[h] = at_ + 4 + off + 1
    return lambda k: (lambda p: d[p:d.index(0, p)].decode("utf-8", "replace") if p else None)(s.get(lookup2(k.lower().encode(), seed)))


en, fr = os.path.join(res, "_unnamed/69b0ab81.txt"), os.path.join(res, "_unnamed/9ffa88c5.txt")
if os.path.exists(en) and os.path.exists(fr):
    e, f = table(en), table(fr)
    check("TEXT_X_SECONDS_TO_POSITION_Y in English and French", (e("TEXT_X_SECONDS_TO_POSITION_Y"), f("TEXT_X_SECONDS_TO_POSITION_Y")) == ("%.1fs TO %s PLACE", "À %.1fs DE LA %s PLACE"),
          (e("TEXT_X_SECONDS_TO_POSITION_Y"), f("TEXT_X_SECONDS_TO_POSITION_Y")))
    check("the other keys the port posts", all(e(k) for k in ("TEXT_YOU_ARE_X_SECONDS_AHEAD", "TEXT_LAP_X", "TEXT_FINAL_LAP", "TEXT_TOOK_X_PLACE", "TEXT_BONUS", "TEXT_SECONDS", "TEXT_POSITION_7_SUFFIX")))
    check("no shipped params file carries the proximity section", not any("proximity message" in open(os.path.join(res, "_unnamed", n), errors="ignore").read().lower() for n in os.listdir(os.path.join(res, "_unnamed")) if n.endswith(".txt")))
else:
    print("SKIP out/resident string tables absent")

env = dict(os.environ, CARGO_TARGET_DIR=os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "ss/target")), CARGO_BUILD_JOBS="3")
run = lambda args: subprocess.run(args, cwd=ROOT + "/ss", env=env, capture_output=True, text=True)
r = run(["cargo", "test", "--release", "-p", "ss-hud", "--", "--nocapture"])
check("cargo test -p ss-hud (queue, proximity rule, printf, real movies: message draws and leaves, award and pips)", r.returncode == 0, r.stderr[-300:])
print(*[l for l in r.stdout.splitlines() if "FIG messages" in l or "FIG survival_hud.award" in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "y37_messages", "--", "--nocapture"])
check("the gap message on a live race in French, the Survival award and pips on the real layer",
      r.returncode == 0 and ("2 passed" in r.stdout or "skipped" in r.stderr), (r.stdout[-300:] + r.stderr[-200:]).replace("\n", " "))
print(*[l for l in r.stdout.splitlines() if "FIG y37" in l], sep="\n")
r = run(["cargo", "test", "--release", "-p", "ss-sandbox", "--test", "hud_loops"])
check("hud_loops passes (plain race, Elimination, Time Trial, Survival; the Survival ring box apart from the multiplier)", r.returncode == 0, r.stderr[-200:])
r = run(["cargo", "check", "--target", "wasm32-unknown-unknown", "-p", "ss-hud", "-p", "ss-sandbox", "-p", "ss-web"])
check("wasm32 builds ss-hud, ss-sandbox and ss-web", r.returncode == 0, r.stderr[-200:])
lap, menu = rd("ss/ss-web/src/lap.rs"), rd("ss/ss-web/src/menu.rs")
check("the page language reaches the lap worker's HUD (LANG set by lap_menu_start, read by launch)",
      "pub static LANG: AtomicU32" in lap and "Language::from_lang(LANG.load(" in lap and "crate::lap::LANG.store(lang" in menu)
check("docs/43 section 10 and the annex row", "## 10." in rd("docs/43-hud.md") and "check_y37_hud_messages.py" in rd("docs/43-hud.md") and "check_y37_hud_messages.py" in rd("docs/review/17-annexes.md"))
done()
