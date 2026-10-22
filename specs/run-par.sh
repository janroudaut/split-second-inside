#!/usr/bin/env bash
# Runs spec checks, the ones that do not call cargo in parallel (PAR, default 6), then the cargo ones and the whole-.ark readers (names*, ark_decode, formats_*; ENOMEM in parallel) one at a time.
#   specs/run-par.sh                      every check
#   specs/run-par.sh check_a.py check_b.py
#   specs/changed_checks.py REV..HEAD | specs/run-par.sh -    names on stdin
# Output is printed in alphabetical order; the last line is ALL SPECS PASS or SOME SPECS FAIL. The Rust suites and the wasm32 build of run.sh are not part of it.
set -u
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=3
PAR=${PAR:-6}
if [ "${1:-}" = "-" ]; then mapfile -t names < <(grep -v '^#' | sed '/^$/d'); elif [ $# -gt 0 ]; then names=("$@"); else names=($(cd specs/checks && ls check_*.py)); fi
dir=$(mktemp -d "${TMPDIR:-$PWD/out}/run-par.XXXXXX")
trap 'rm -rf "$dir"' EXIT
par=(); seq=()
for n in "${names[@]}"; do if grep -q cargo "specs/checks/$n" || [[ $n == check_names*.py || $n == check_ark_decode.py || $n == check_formats_*.py ]]; then seq+=("$n"); else par+=("$n"); fi; done
runone() { if nice python3 "specs/checks/$1" > "$2/$1.log" 2>&1; then echo ok > "$2/$1.rc"; else echo failed > "$2/$1.rc"; fi; }
export -f runone
(cd ssark && nice cargo build --release -q 2>&1 | tail -3)
[ ${#par[@]} -gt 0 ] && printf '%s\n' "${par[@]}" | xargs -P "$PAR" -I{} bash -c 'runone {} '"$dir"
for n in "${seq[@]}"; do runone "$n" "$dir"; done
fail=0
for n in $(printf '%s\n' "${names[@]}" | sort); do
  printf '\n### %s\n' "$n"; cat "$dir/$n.log"
  if [ "$(cat "$dir/$n.rc")" = ok ]; then echo "=> OK"; else echo "=> FAILED"; fail=1; fi
done
echo; [ $fail -eq 0 ] && echo "ALL SPECS PASS" || echo "SOME SPECS FAIL"
exit $fail
