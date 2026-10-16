#!/usr/bin/env bash
# Validates every ```mermaid block of the given .md files (default: docs/*.md). mmdc must match the version in docs/index.html.
set -u
cd "$(dirname "$0")/.."
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
echo '{"executablePath":"/usr/bin/chromium","args":["--no-sandbox"]}' > "$tmp/pp.json"
fail=0
[ $# -eq 0 ] && set -- docs/*.md
for md in "$@"; do
  awk -v d="$tmp" '/^```mermaid/{n++; inb=1; next} /^```/{inb=0} inb{print > (d "/b" n ".mmd")}' "$md"
  for b in "$tmp"/b*.mmd; do
    [ -e "$b" ] || continue
    if ! nice mmdc -q -p "$tmp/pp.json" -i "$b" -o "$tmp/out.svg" >/dev/null 2>"$tmp/err"; then
      echo "FAIL $md bloc $(basename "$b" .mmd | tr -d b)"; head -3 "$tmp/err"; fail=1
    fi
    rm "$b"
  done
done
[ $fail -eq 0 ] && echo "mermaid OK"
exit $fail
