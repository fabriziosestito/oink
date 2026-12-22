#!/bin/sh
# Converts the dice face photos to tex3ds textures for the romfs. Runs on
# the host with tex3ds from devkitPro on the PATH. Invoked by
# `make 3ds-dice` from the repository root.
set -e
. "$(dirname "$0")/tex3ds.sh"
mkdir -p players/3ds/romfs/dice
for png in players/assets/dice/*.png; do
    stem=$(basename "$png" .png)
    tex3ds_convert "$png" "players/3ds/romfs/dice/$stem.t3x"
done
ls players/3ds/romfs/dice | wc -l
