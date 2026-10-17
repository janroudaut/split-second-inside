#!/usr/bin/env bash
# usage: tools/ref/ref.sh <action> [-Name n] [-Steps "enter:1000,down"] [-Count n] [...]   (see ref.ps1)
# Output dir defaults to scratchpad/ref/ (git-ignored); one action per call, run the game sequentially with other GPU work.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
act="$1"; shift
out="${REF_OUT:-$root/scratchpad/ref}"; mkdir -p "$out"
exec powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w "$root/tools/ref/ref.ps1")" -Action "$act" -Out "$(wslpath -w "$out")" "$@" | tr -d '\r'
