#!/usr/bin/env bash
# Rebuild the wasm port from the working tree and publish it on the VPN-only preview (without the full viewer copy).
#   tools/preview/publish_play.sh              always
#   tools/preview/publish_play.sh --if-changed only when ss/ or tools/web-test/ differ from the last published build
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
build="$root/scratchpad/web"
fp="$( (git -C "$root" rev-parse --short HEAD; git -C "$root" diff HEAD -- ss tools/web-test; git -C "$root" ls-files -o --exclude-standard ss tools/web-test | xargs -r -d '\n' -I{} sh -c 'echo {}; cat "$1" 2>/dev/null | head -c 100000' _ "{}") | sha256sum | cut -c1-16)"
if [[ "${1:-}" == "--if-changed" && -f "$root/out/preview/play/.fingerprint" && "$(cat "$root/out/preview/play/.fingerprint")" == "$fp" ]]; then
  echo "play: nothing new since the last published build"; exit 0
fi
"$root/tools/web-test/build-lap.sh" "$build"
"$root/tools/preview/stage_play.sh" "$build"
echo "$fp" > "$root/out/preview/play/.fingerprint"
REDUCED_VIEWER=1 python3 -I "$root/tools/preview/build_hub.py"
EXCLUDE_FULL=1 SITE_ONLY=1 "$root/tools/preview/deploy.sh"
echo "play: published $(cat "$root/out/preview/play/BUILD.txt")"
