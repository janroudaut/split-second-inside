#!/usr/bin/env bash
# Builds ss-native for Windows (x86_64-pc-windows-gnu, needs gcc-mingw-w64-x86-64 and the rustup target) and runs it through WSL interop.
# Usage: tools/win-run.sh [frames] [ss-native args...]   e.g. tools/win-run.sh 600 --display-rate 144
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/scratchpad/win/target" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" WSLENV=SS_FRAMES:SS_SPIN_MS:SS_ADAPTER
(cd ss && cargo build -q -p ss-native --release --target x86_64-pc-windows-gnu)
exe=scratchpad/win/ss-native.exe
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/ss-native.exe" "$exe"
frames="${1:-120}"; shift || true
SS_FRAMES="$frames" "$exe" "$@"
