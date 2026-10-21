#!/usr/bin/env python3
"""Closed-loop walk from a running original's intro to the race HUD (Saison path: Enter on every menu).

Usage: to_race.py [--launch]   -> one line per poll: seconds, detected screen, key sent. Leaves the game running (`ref.sh stop` after).
Each poll is a screenshot classified by screens.py; a key is sent only for a recognised screen, or for an unknown one in the intro (every
3rd poll). After the briefing no unknown poll sends a key: Enter during the start cinematic opens the pause menu."""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(__file__))
import screens

REF = os.path.join(os.path.dirname(__file__), "ref.sh")
OUT = os.path.join(screens.ROOT, "scratchpad", "ref")
ENTER = {"title", "main", "episode", "event", "vehicle", "brief"}


def ref(*a):
    return subprocess.run([REF, *a], capture_output=True, text=True).stdout


def main(timeout=240):
    if "--launch" in sys.argv:
        ref("launch")
        time.sleep(2)
    t0, post, unk, hud, last, held = time.time(), False, 0, 0, None, 0
    while time.time() - t0 < timeout:
        ref("shot", "-Name", "nav")
        scr, _ = screens.classify(os.path.join(OUT, "nav.png"))
        key = ""
        unk = unk + 1 if scr == "unknown" else 0
        hud = hud + 1 if scr == "hud" else 0
        held = held + 1 if scr == last else 0
        if hud >= 2:
            print(f"{time.time() - t0:6.1f} hud grid reached")
            return 0
        if scr == "main" and "--stop-at-main" in sys.argv:
            print(f"{time.time() - t0:6.1f} main menu reached")
            return 0
        if scr == "episode" and "--stop-at-episode" in sys.argv:
            print(f"{time.time() - t0:6.1f} episode screen reached")
            return 0
        if scr == "event" and "--stop-at-event" in sys.argv:
            print(f"{time.time() - t0:6.1f} event screen reached")
            return 0
        if scr == "brief" and "--stop-at-brief" in sys.argv:
            print(f"{time.time() - t0:6.1f} brief reached")
            return 0
        if scr in ENTER and (scr != last or held >= 6):
            key = "enter"
            post = post or scr == "brief"
        elif scr == "pause" and post and held % 3 == 0:
            key = "enter"
        elif scr == "unknown" and not post and unk % 3 == 0:
            key = "enter"
        if key:
            ref("keys", "-Steps", f"{key}:100:300")
        print(f"{time.time() - t0:6.1f} {scr} {key}", flush=True)
        last = scr
        time.sleep(0.7)
    print("timeout")
    return 1


sys.exit(main())
