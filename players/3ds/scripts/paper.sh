#!/bin/sh
# Builds the page background texture for the romfs, the paper grain of the
# reading and touch pages. The source is the shared paper photo of the
# desktop player's Oink theme, cropped to the 240x400 reading page and
# multiplied by the warm paper colour. Runs on the host with tex3ds from
# devkitPro on the PATH. Invoked by `make 3ds-paper` from the repository
# root.
set -e
. "$(dirname "$0")/tex3ds.sh"
if command -v magick >/dev/null 2>&1; then
    im=magick
elif command -v convert >/dev/null 2>&1; then
    im=convert
else
    echo "imagemagick is needed to build the paper texture" >&2
    exit 1
fi
tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/oink-paper.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT
"$im" players/assets/paper/page.webp -colorspace sRGB \
    -resize x400 -gravity center -crop 240x400+0+0 +repage \
    \( -size 240x400 xc:'#FDF9F0' \) -compose multiply -composite \
    "$tmpdir/page.png"
tex3ds_convert "$tmpdir/page.png" players/3ds/romfs/page.t3x
ls -l players/3ds/romfs/page.t3x
