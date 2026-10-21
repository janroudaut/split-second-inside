#!/usr/bin/env python3
"""Zip the Windows ss-native build (tools/win-run.sh target dir, ss/scratchpad/win or scratchpad/win) with a README into out/preview/native/."""
import datetime
import os
import subprocess
import io
import tarfile
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CANDIDATES = [os.path.join(ROOT, d, "win/target/x86_64-pc-windows-gnu/release/ss-native.exe") for d in ("ss/scratchpad", "scratchpad")]
exe = max((c for c in CANDIDATES if os.path.exists(c)), key=os.path.getmtime)
head = subprocess.check_output(["git", "-C", ROOT, "rev-parse", "--short", "HEAD"], text=True).strip()
today = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")
README = r"""Split/Second port: native Windows test build (x86_64; Vulkan or DX12 through wgpu)
build HEAD + working tree, DATE UTC

INSTALL
  Copy ss-native.exe into the game folder, next to the "data" folder, for example
  C:\Program Files (x86)\Disney Interactive Studios\Split Second\
  The game files are only read, never modified. No game data is included here.

RUN
  Double-click ss-native.exe (front-end menu), or from a terminal in that folder:
    ss-native.exe --level downtown       first lap of a level: downtown, docks, airport_test_03, powerplant, graveyard
    ss-native.exe --level downtown --game-dir "D:\Games\Split Second"
                                         game folder elsewhere (default: the folder of the exe, then the current
                                         folder, then the SS_GAME_DIR variable)
    ss-native.exe --display-rate 144     target refresh rate (also: match, uncapped, original)
    ss-native.exe --adapter 1            pick a GPU by number (the list is printed at start)
  Keys: arrows or WASD, Space, R rewind, T respawn. Gamepads: XInput and DirectInput.

LOG (local test log)
  Each run writes ss-logs\ss-native-<time>.log next to the exe (the 20 latest are kept): version, OS, GPU
  and driver, display plan, level load time, one line per 30 s with the frame rate and the worst frame gap,
  errors and panics. It is a plain text file and is never sent anywhere: attach it by hand to a test report.
  The --game-dir value is replaced by <game folder>, but an error message can still contain a file path:
  read the file before sending it.
  Opt out: run with --no-log, or set SS_LOG=0.
""".replace("HEAD", head).replace("DATE", today)
os.makedirs(os.path.join(ROOT, "out/preview/native"), exist_ok=True)
with zipfile.ZipFile(os.path.join(ROOT, "out/preview/native/ss-native-win64.zip"), "w", zipfile.ZIP_DEFLATED) as z:
    z.write(exe, "ss-native.exe")
    z.writestr("README.txt", README.replace("\n", "\r\n"))
print(exe, os.path.getsize(os.path.join(ROOT, "out/preview/native/ss-native-win64.zip")) / 1e6, "MB")

README_LINUX = r"""Split/Second port: native TITLE test build (Vulkan or OpenGL ES through wgpu)
build HEAD + working tree, DATE UTC

INSTALL
  Copy ss-native next to the "data" folder of your copy of the game (the files are only read, never modified), or
  point to it with --game-dir. No game data is included here. Needs a Vulkan driver (or OpenGL ES), X11 or Wayland,
  libudev and libasound (ALSA; present on desktop distributions and Raspberry Pi OS, PipeWire and PulseAudio serve it too). Built against glibc 2.31 (Debian 11, Ubuntu 20.04 and newer,
  Raspberry Pi OS Bullseye and newer). Sound goes through ALSA (the default ALSA device must exist: on a desktop it does; in a minimal setup install libasound2-plugins or pipewire-alsa). Not heard on a real machine yet: please report.

RUN
  chmod +x ss-native
  ./ss-native                          front-end menu
  ./ss-native --level downtown         first lap of a level: downtown, docks, airport_test_03, powerplant, graveyard
  ./ss-native --game-dir /path/to/game game folder elsewhere (default: the folder of the executable, then the current
                                       folder, then the SS_GAME_DIR variable)
  ./ss-native --display-rate 144       target refresh rate (also: match, uncapped, original)
  ./ss-native --adapter 1              pick a GPU by number (the list is printed at start)
  Keys: arrows or WASD, Space, R rewind, T respawn.

LOG (local test log)
  Each run writes ss-logs/ss-native-<time>.log next to the executable (the 20 latest are kept): version, OS, GPU
  and driver, display plan, level load time, one line per 30 s with the frame rate and the worst frame gap,
  errors and panics. It is a plain text file and is never sent anywhere: attach it by hand to a test report, after
  reading it (an error message can contain a file path). Opt out: --no-log, or SS_LOG=0.
"""
TARGETS = (("x86_64-unknown-linux-gnu", "linux-amd64", "Linux amd64"), ("aarch64-unknown-linux-gnu", "linux-arm64", "Linux arm64 (64-bit Raspberry Pi OS, Pi 4 and 5)"))
for triple, tag, title in TARGETS:
    exe_l = os.path.join(ROOT, f"scratchpad/linux/target/{triple}/release/ss-native")
    if not os.path.exists(exe_l):
        continue
    readme = README_LINUX.replace("TITLE", title).replace("HEAD", head).replace("DATE", today).encode()
    out = os.path.join(ROOT, f"out/preview/native/ss-native-{tag}.tgz")
    with tarfile.open(out, "w:gz") as t:
        t.add(exe_l, f"ss-native-{tag}/ss-native", filter=lambda i: (setattr(i, "mode", 0o755), i)[1])
        i = tarfile.TarInfo(f"ss-native-{tag}/README.txt")
        i.size, i.mode = len(readme), 0o644
        t.addfile(i, io.BytesIO(readme))
    print(out, os.path.getsize(out) / 1e6, "MB")
