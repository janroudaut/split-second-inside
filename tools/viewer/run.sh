#!/bin/sh
# Starts the viewer on http://127.0.0.1:8137/ (read-only on the game install). Extra arguments: --port N
exec python3 "$(dirname "$0")/serve.py" "$@"
