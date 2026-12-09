#!/bin/sh
# Converts the pictures of the demo bundle to tex3ds textures for the
# romfs, at each picture's bundle-relative path plus .t3x, so the player
# finds romfs:/art/<name>.t3x and imports it whole instead of decoding a
# PNG on the console. Runs on the host with tex3ds from devkitPro on the
# PATH. Invoked by `make 3ds-art` from the repository root.
set -e
SRC=examples/high-pass
DST=players/3ds/romfs/art
rm -rf "$DST"
find "$SRC" -name '*.png' | while read -r png; do
    rel=${png#"$SRC"/}
    out="$DST/$rel.t3x"
    mkdir -p "$(dirname "$out")"
    tex3ds -f rgba5551 -o "$out" "$png"
done
find "$DST" -name '*.t3x' | wc -l
