#!/bin/sh
# Converts the marks in front of the check, fight, and notice lines to
# tex3ds textures for the romfs. The marks are the DejaVu Sans Mono glyphs
# the Kobo player draws, because the console font has none of them. Runs
# with tex3ds from devkitPro on the PATH. Invoked by `make 3ds-marks` from
# the repository root. The marks skip tex3ds.sh, because its rgba5551 keeps
# one bit of alpha and would lose the smooth edges of a 13 px glyph.
set -e
mkdir -p players/3ds/romfs/marks
for png in players/assets/marks/*.png; do
    stem=$(basename "$png" .png)
    tex3ds -f rgba8888 -o "players/3ds/romfs/marks/$stem.t3x" "$png"
done
ls players/3ds/romfs/marks | wc -l
