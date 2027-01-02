#!/bin/sh
# Converts the pictures of a game bundle to tex3ds textures, at each
# picture's bundle-relative path plus .t3x, and writes an index.txt beside
# them, so the player knows what the folder carries without walking the
# file system. Runs on the host with tex3ds from devkitPro on the PATH.
#
# Invoked by `make 3ds-art` with no arguments (the demo, into the romfs),
# or with two arguments for another game. The destination folder must be
# named art, because the player reads the index at <root>/art/index.txt:
#
#   sh players/3ds/scripts/art.sh examples/high-pass players/3ds/romfs/art
#   sh players/3ds/scripts/art.sh path/to/game <card>/3ds/oink/<game>/art
set -e
. "$(dirname "$0")/tex3ds.sh"
SRC=${1:-examples/high-pass}
DST=${2:-players/3ds/romfs/art}
# A path with a slash at the end would put wrong names into the index.
SRC=${SRC%/}
DST=${DST%/}
rm -rf "$DST"
mkdir -p "$DST"
find "$SRC" -name '*.png' | while IFS= read -r png; do
    rel=${png#"$SRC"/}
    out="$DST/$rel.t3x"
    mkdir -p "$(dirname "$out")"
    tex3ds_convert "$png" "$out"
done
find "$DST" -name '*.t3x' | sed "s|^$DST/||; s|\.t3x$||" | sort > "$DST/index.txt"
find "$DST" -name '*.t3x' | wc -l
