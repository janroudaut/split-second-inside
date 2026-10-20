#!/usr/bin/env python3
"""Repeatable run of the original: launch, closed-loop walk to the first briefing page, second page, then one timestamped `film`.

Usage: go.py <name> [--schedule "ms:key:down|up|press[:hold]"...] [--count N] [--interval ms] [--scale d] [--region x,y,w,h] [--keep]
Film time 0 is the first grab; the Enter that leaves the second briefing page is scheduled at ENTER_MS. The game is always stopped at the end
(also on error) unless --keep. Frames and <name>.log (index, ms) go to scratchpad/P9c/<name>_NNN.png."""
import argparse
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
import screens

HERE = os.path.dirname(os.path.abspath(__file__))
REF = os.path.join(HERE, "ref.sh")
OUT = os.path.join(screens.ROOT, "scratchpad", "P9c")
ENTER_MS = 500


def ref(*a, out=None):
    env = dict(os.environ, REF_OUT=out) if out else os.environ
    return subprocess.run([REF, *a], capture_output=True, text=True, env=env).stdout


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("name")
    ap.add_argument("--schedule", default="")
    ap.add_argument("--count", type=int, default=300)
    ap.add_argument("--interval", type=int, default=200)
    ap.add_argument("--scale", type=int, default=8)
    ap.add_argument("--region", default="")
    ap.add_argument("--event", type=int, default=1, help="1-based event of episode 1 (only the unlocked ones of the save)")
    ap.add_argument("--pages", type=int, default=2, help="briefing pages before the film (1 when the mode tutorial page was already seen)")
    ap.add_argument("--quick", type=int, default=-1, help="Jeu rapide instead of the season: 0-based index in the level grid (0 downtown, 1 airport, 2 chantier)")
    ap.add_argument("--keep", action="store_true")
    a = ap.parse_args()
    os.makedirs(OUT, exist_ok=True)
    ref("stop")
    try:
        time.sleep(1)
        walk = lambda *f: subprocess.run([sys.executable, "-I", os.path.join(HERE, "to_race.py"), *f], capture_output=True, text=True).returncode
        if a.quick >= 0:
            if walk("--launch", "--stop-at-main"):
                print("main menu not reached")
                return 1
            time.sleep(2)
            ref("keys", "-Steps", "right:1500:300,enter:2500:300,enter:2500:300")
            for _ in range(a.quick):
                ref("keys", "-Steps", "right:1500:300")
            ref("keys", "-Steps", "enter:100:300")
        elif a.event > 1:
            if walk("--launch", "--stop-at-event"):
                print("event screen not reached")
                return 1
            time.sleep(2)
            for _ in range(a.event - 1):
                ref("keys", "-Steps", "right:1500:300")
        if walk("--stop-at-brief") if a.event > 1 or a.quick >= 0 else walk("--launch", "--stop-at-brief"):
            print("walk failed")
            return 1
        cls = "brief"
        if a.pages > 1:
            ref("keys", "-Steps", "enter:1500:300")
            cls = ""
        for _ in range(6 if a.pages > 1 else 0):
            ref("shot", "-Name", "brief2")
            cls, _ = screens.classify(os.path.join(screens.ROOT, "scratchpad", "ref", "brief2.png"))
            if cls == "brief":
                break
            time.sleep(1)
        if cls != "brief":
            print("second briefing page not seen:", cls)
            return 1
        sched = f"{ENTER_MS}:enter:press:300" + ("," + a.schedule if a.schedule else "")
        args = ["film", "-Name", a.name, "-Count", str(a.count), "-IntervalMs", str(a.interval), "-Scale", str(a.scale), "-Schedule", sched]
        if a.region:
            args += ["-Region", a.region]
        open(os.path.join(OUT, a.name + ".log"), "w").write(ref(*args, out=OUT))
        return 0
    finally:
        if not a.keep:
            ref("stop")


sys.exit(main())
