#!/bin/sh
# Prints the desktop player version from tauri.conf.json.
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)"
CONFIG="$ROOT/players/tauri/tauri.conf.json"

VERSION="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$CONFIG" | head -n 1)"
if [ -z "$VERSION" ]; then
    echo "error: cannot read version from $CONFIG" >&2
    exit 1
fi
printf '%s\n' "$VERSION"
