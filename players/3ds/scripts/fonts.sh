#!/bin/sh
# Converts the desktop player's Oink serif, Literata, to the 3DS bitmap
# fonts in the romfs: 15 pt body regular and italic, and a 12 pt regular
# for the header values, foot values, and view tabs. The whitelist keeps
# Latin, Greek, Cyrillic, punctuation, and arrows, which fit one texture
# sheet per face; the full font would take two sheets at 15 pt. Keep the
# ranges in sync with `font_covers` in src/main.rs, which sends any string
# with a character outside them to the console system font. Runs on the host
# with mkbcfnt from devkitPro on the PATH. Invoked by `make 3ds-fonts` from
# the repository root.
set -e
if ! command -v mkbcfnt >/dev/null 2>&1; then
    echo "mkbcfnt is needed to build the 3DS fonts" >&2
    exit 1
fi
dst=players/3ds/romfs/fonts
src=players/tauri/ui/fonts
wl=$(mktemp "${TMPDIR:-/tmp}/oink-fonts.XXXXXX")
trap 'rm -f "$wl"' EXIT
awk 'BEGIN {
    n = split("32-126 160-1327 7680-7935 8208-8250 8364 8482 8592-8595 8722 8800 8804-8805", parts)
    for (i = 1; i <= n; i++) {
        split(parts[i], bounds, "-")
        lo = bounds[1]
        hi = bounds[2] == "" ? lo : bounds[2]
        for (c = lo; c <= hi; c++) printf "%d ", c
    }
    print ""
}' > "$wl"
rm -rf "$dst"
mkdir -p "$dst"
mkbcfnt -s 15 -w "$wl" -o "$dst/literata-15.bcfnt" "$src/Literata.ttf"
mkbcfnt -s 15 -w "$wl" -o "$dst/literata-15-italic.bcfnt" "$src/Literata-Italic.ttf"
mkbcfnt -s 12 -w "$wl" -o "$dst/literata-12.bcfnt" "$src/Literata.ttf"
ls -l "$dst"
