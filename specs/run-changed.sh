#!/usr/bin/env bash
# Runs only the checks affected by what changed (see specs/changed_checks.py).
#   specs/run-changed.sh                  uncommitted changes plus untracked files
#   specs/run-changed.sh abc123..HEAD     a git range
# A full run (specs/run.sh or specs/run-par.sh) stays the milestone check; this one is for waves.
cd "$(dirname "$0")/.." || exit 1
list=$(python3 specs/changed_checks.py "$@") || exit 1
n=$(printf '%s\n' "$list" | sed '/^$/d' | wc -l)
echo "$n checks affected" >&2
[ "$n" -eq 0 ] && { echo "ALL SPECS PASS"; exit 0; }
printf '%s\n' "$list" | bash specs/run-par.sh -
