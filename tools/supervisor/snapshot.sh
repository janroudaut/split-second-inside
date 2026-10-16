#!/usr/bin/env bash
# Local safety-net snapshot: usage snapshot.sh "<message>" [path...]; commits the given paths, or everything not ignored. Never pushes; refuses large files (game data).
set -euo pipefail
cd "$(dirname "$0")/../.."
if [ "$#" -gt 1 ]; then git add -A -- "${@:2}"; else git add -A; fi
big=$(git diff --cached --name-only -z | xargs -0 -r du -k 2>/dev/null | awk '$1 > 5120 {print $2}' || true)
if [ -n "$big" ]; then
  echo "REFUSED: staged files over 5 MB (game data?):"; echo "$big"
  git reset -q
  exit 1
fi
if git diff --cached --quiet; then echo "nothing to commit"; exit 0; fi
git commit -q -F - <<MSG
${1:-snapshot}

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_014wJ5PSJtMZPGdKTYQzJvNc
MSG
git log --oneline -1
