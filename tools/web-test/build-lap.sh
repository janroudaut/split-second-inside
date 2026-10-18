#!/usr/bin/env bash
# Builds ss-web (release, wasm32), binds it with the local wasm-bindgen CLI and stages the pages in scratchpad/web.
# Usage: tools/web-test/build-lap.sh [out-dir]    then: python3 -m http.server 8765 --bind 127.0.0.1 -d <out-dir>
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="${1:-$root/scratchpad/web}"
cli="$root/ss/.tools/bin/wasm-bindgen"
[ -x "$cli" ] || { echo "wasm-bindgen CLI missing: $cli (cargo install wasm-bindgen-cli --version 0.2.129 --root $root/ss/.tools)" >&2; exit 1; }
(cd "$root/ss" && CARGO_TARGET_DIR="$out/target" cargo build -q -p ss-web --target wasm32-unknown-unknown --release)
"$cli" --target web --out-dir "$out/pkg" "$out/target/wasm32-unknown-unknown/release/ss_web.wasm"
cp "$root"/tools/web-test/{index,loop,touch,lap,audio}.html "$root/tools/web-test/lap-worker.js" "$root/tools/web-test/audio.js" "$out/"
ls -l "$out/pkg/ss_web_bg.wasm"
