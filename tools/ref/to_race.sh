#!/usr/bin/env bash
# Closed-loop walk from the intro to the race HUD (screenshot classification, see to_race.py). Pass --launch to start the game first; leaves it RUNNING.
exec python3 -I "$(dirname "$0")/to_race.py" "$@"
