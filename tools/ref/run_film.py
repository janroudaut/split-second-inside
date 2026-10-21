#!/usr/bin/env python3
"""Launch the original muted (per-process audio session, mute.ps1), walk to the race (Enter until the screen leaves 'brief': the page count varies between runs), then one film.
Usage: run_film.py name [--event N | --quick N] --count N --interval ms --scale d --schedule "ms:key:down|up|press,..." (film time, ms from the first grab).
The game is stopped in finally; the live save is copied to scratchpad/W35 before and after (the game rewrites byte 2910 on every walk)."""
import argparse, os, shutil, subprocess, sys, threading, time
sys.path.insert(0, "/home/jroudaut/projects/split-second/tools/ref")
import screens
R = screens.ROOT; REF = R + "/tools/ref/ref.sh"; HERE = os.path.dirname(os.path.abspath(__file__))
import glob
SAV = glob.glob("/mnt/c/Users/*/Documents/Disney Interactive Studios/Split Second/_4a616e.sav")[0]
MUTE = subprocess.check_output(["wslpath", "-w", HERE + "/mute.ps1"], text=True).strip()
ap = argparse.ArgumentParser(); ap.add_argument("name"); ap.add_argument("--count", type=int, default=300); ap.add_argument("--interval", type=int, default=200)
ap.add_argument("--scale", type=int, default=8); ap.add_argument("--schedule", default=""); ap.add_argument("--region", default=""); ap.add_argument("--event", type=int, default=1); ap.add_argument("--quick", type=int, default=-1); ap.add_argument("--episode", type=int, default=0); a = ap.parse_args()
OUT = R + "/scratchpad/W35/film"; BK = R + "/scratchpad/W35"; os.makedirs(OUT, exist_ok=True)
def ref(*x, out=None):
    env = dict(os.environ, REF_OUT=out) if out else os.environ
    return subprocess.run([REF, *x], capture_output=True, text=True, env=env).stdout
os.makedirs(OUT, exist_ok=True); shutil.copy(SAV, f"{BK}/{a.name}_save_before.sav"); stop = False
def muter():
    while not stop:
        subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", MUTE, "-Mode", "mute"], capture_output=True); time.sleep(1)
try:
    ref("stop"); time.sleep(1); ref("launch"); threading.Thread(target=muter, daemon=True).start(); time.sleep(2)
    walk = lambda *f: subprocess.run([sys.executable, "-I", R + "/tools/ref/to_race.py", *f], capture_output=True, text=True).returncode
    if a.quick >= 0:
        if walk("--stop-at-main"): sys.exit("main not reached")
        time.sleep(2); ref("keys", "-Steps", "right:1500:300,enter:2500:300,enter:2500:300")
        for _ in range(a.quick): ref("keys", "-Steps", "right:1500:300")
        ref("keys", "-Steps", "enter:100:300")
        if walk("--stop-at-brief"): sys.exit("walk failed")
    elif a.event > 1 or a.episode > 0:
        if a.episode > 0:
            if walk("--stop-at-episode"): sys.exit("episode not reached")
            time.sleep(2)
            for _ in range(a.episode): ref("keys", "-Steps", "right:1500:300")
        if walk("--stop-at-event"): sys.exit("event not reached")
        time.sleep(2)
        for _ in range(a.event - 1): ref("keys", "-Steps", "right:1500:300")
        if walk("--stop-at-brief"): sys.exit("walk failed")
    elif walk("--stop-at-brief"): sys.exit("walk failed")
    t_enter = None
    for k in range(5):
        ref("keys", "-Steps", "enter:100:300"); t_enter = time.time(); time.sleep(1.2)
        ref("shot", "-Name", "w35b"); c, s = screens.classify(R + "/scratchpad/ref/w35b.png"); print("enter", k, "->", c, flush=True); shutil.copy(R + "/scratchpad/ref/w35b.png", f"{BK}/{a.name}_brief{k}.png")
        if c != "brief": break
        time.sleep(1.5)
    else: sys.exit("still on briefing")
    args = ["film", "-Name", a.name, "-Count", str(a.count), "-IntervalMs", str(a.interval), "-Scale", str(a.scale)] + (["-Schedule", a.schedule] if a.schedule else []) + (["-Region", a.region] if a.region else [])
    t_film = time.time(); print("enter->film start s", round(t_film - t_enter, 2), flush=True)
    open(f"{OUT}/{a.name}.log", "w").write(ref(*args, out=OUT))
finally:
    stop = True; ref("stop"); shutil.copy(SAV, f"{BK}/{a.name}_save_after.sav"); print("done", flush=True)
