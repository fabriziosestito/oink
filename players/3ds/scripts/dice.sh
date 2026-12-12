#!/bin/sh
# Converts the dice face photos to tex3ds textures for the romfs. Runs on
# the host with tex3ds from devkitPro on the PATH. Invoked by
# `make 3ds-dice` from the repository root.
set -e
mkdir -p players/3ds/romfs/dice
for png in players/assets/dice/*.png; do
    stem=$(basename "$png" .png)
    tex3ds -f rgba5551 -o "players/3ds/romfs/dice/$stem.t3x" "$png"
done
ls players/3ds/romfs/dice | wc -l
