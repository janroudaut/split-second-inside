#!/usr/bin/env bash
# Builds ss-native for Windows (x86_64-pc-windows-gnu, needs gcc-mingw-w64-x86-64 and the rustup target) and runs it through WSL interop.
# Usage: tools/win-run.sh [frames] [ss-native args...]   e.g. tools/win-run.sh 600 --display-rate 144
# Set SS_FEATURES=audio to build the cpal audio backend (docs/42 sections 5.4, 11); SS_AUDIO_CAPTURE=<file.wav> also writes what the callback handed to the device (+ .events.tsv, .mix.tsv).
# First-lap slice: SS_GAME_DIR=<game folder> tools/win-run.sh 0 --level downtown [--png N --out "$(wslpath -w <dir>)"]; SS_GAME_DIR is translated to a Windows path.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/scratchpad/win/target" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" WSLENV=SS_FRAMES:SS_SPIN_MS:SS_ADAPTER:SS_FX:SS_FX_DEMO:SS_MB:SS_DOF:SS_ORBIT:SS_GAME_DIR/p:SS_AI_ENGINES:SS_AUDIO_CAPTURE/p:SS_CONFIG/p:SS_REST:SS_AUDIO_OFF:SS_AUDIO_LIMITER
(cd ss && cargo build -q -p ss-native --release --target x86_64-pc-windows-gnu ${SS_FEATURES:+--features "$SS_FEATURES"})
exe=scratchpad/win/ss-native.exe
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/ss-native.exe" "$exe"
frames="${1:-120}"; shift || true
SS_FRAMES="$frames" "$exe" "$@"
