#!/usr/bin/env bash
# Runs every spec check and the Rust test suites; prints a summary and fails if anything fails.
set -u
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=3
fail=0
run() { printf '\n### %s\n' "$1"; shift; if "$@"; then echo "=> OK"; else echo "=> FAILED"; fail=1; fi; }
(cd ssark && nice cargo build --release -q 2>&1 | tail -3)
for c in specs/checks/check_*.py; do run "$(basename "$c")" nice python3 "$c"; done
run "wasm32 builds (ssark, hkx, every ss member but ss-native)" bash -c '(cd ssark && nice cargo check -q --lib --target wasm32-unknown-unknown) && (cd hkx && nice cargo check -q --lib --target wasm32-unknown-unknown) && cd ss && pkgs=$(grep -oP "\"ss-[a-z0-9-]+\"" Cargo.toml | tr -d \" | grep -vx ss-native | sed "s/^/-p /") && CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target} nice cargo check -q --target wasm32-unknown-unknown $pkgs'
run "hkx tests"        bash -c 'cd hkx && nice cargo test -q 2>&1 | grep -E "test result|error" | head -5; test ${PIPESTATUS[0]} -eq 0'
run "ss-engine and ss-pad tests"  bash -c 'cd ss && CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target} nice cargo test -q -p ss-engine -p ss-pad 2>&1 | grep -E "test result|error" | head -3; test ${PIPESTATUS[0]} -eq 0'
run "ss-audio-formats, ss-gfx-formats, ss-gfx-vm, ss-ai tests (no check runs them)"  bash -c 'cd ss && CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/target} nice cargo test -q -p ss-audio-formats -p ss-gfx-formats -p ss-gfx-vm -p ss-ai 2>&1 | grep -E "test result|error" | head -8; test ${PIPESTATUS[0]} -eq 0'
echo; [ $fail -eq 0 ] && echo "ALL SPECS PASS" || echo "SOME SPECS FAIL"
exit $fail
