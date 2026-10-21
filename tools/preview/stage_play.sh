#!/usr/bin/env bash
# Stage a wasm build of ss-web (tools/web-test/build-lap.sh <dir>) as out/preview/play/. Usage: stage_play.sh <build-dir>
set -euo pipefail
src="${1:?build dir from build-lap.sh}"; root="$(cd "$(dirname "$0")/../.." && pwd)"; dst="$root/out/preview/play"
rm -rf "$dst"; mkdir -p "$dst/pkg"
cp "$src/pkg/ss_web.js" "$src/pkg/ss_web_bg.wasm" "$dst/pkg/"
cp "$src/lap.html" "$dst/index.html"; cp "$src/lap-worker.js" "$src/audio.js" "$dst/"
echo "built $(date -u +%FT%TZ) from $(git -C "$root" rev-parse --short HEAD) + working tree" > "$dst/BUILD.txt"
