#!/usr/bin/env bash
# Launch the game and walk intro -> main menu -> Jeu rapide -> mode -> track -> vehicle -> grid, one screenshot per step (scratchpad/ref/walk_*.png).
# Open loop: intro length varies between runs (3 s of Enter-skips sufficed once, not twice), so inspect the shots and adjust STEPS. Menu language/layout measured on a French install; the pause menu opens if one more Enter is sent on the grid. Leaves the game RUNNING: finish with `ref.sh stop`.
set -euo pipefail
d="$(dirname "$0")"
"$d/ref.sh" launch
sleep 14
"$d/ref.sh" walk -Name walk -Steps "${STEPS:-enter:2500,enter:2500,enter:2500,right:1500,enter:4000,enter:4000,enter:4000,enter:9000}"
