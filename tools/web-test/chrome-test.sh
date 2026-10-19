#!/usr/bin/env bash
# Starts (or stops) the test Chrome: Windows Chrome, headless (no window), profile inside the scratchpad, DevTools bound to 127.0.0.1, audio muted.
# Usage: chrome-test.sh start <profile-dir> <pid-file> [port]   |   chrome-test.sh stop <pid-file>
# The Windows pid of the browser is stored and the whole tree is killed by that pid; no other Chrome is touched.
set -euo pipefail
ps=/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe
case "$1" in
start)
  prof=$(wslpath -w "$(realpath -m "$2")"); mkdir -p "$2"
  $ps -NoProfile -Command "\$p = Start-Process -PassThru 'C:\Program Files\Google\Chrome\Application\chrome.exe' -ArgumentList '--remote-debugging-port=${4:-9333}','--remote-debugging-address=127.0.0.1','--remote-allow-origins=*','--user-data-dir=$prof','--headless=new','--enable-unsafe-webgpu','--enable-features=Vulkan','--mute-audio','--no-first-run','--no-default-browser-check','about:blank'; \$p.Id" | tr -d '\r' > "$3"
  for _ in $(seq 20); do curl -s -m 2 "http://127.0.0.1:${4:-9333}/json/version" >/dev/null && break; sleep 0.5; done
  cat "$3" ;;
stop)
  /mnt/c/Windows/System32/taskkill.exe /PID "$(cat "$2")" /T /F | tr -d '\r' ;;
esac
