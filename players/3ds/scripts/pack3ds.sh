#!/bin/sh
# Re-packs the freshly built .3dsx with the oink icon and metadata: cargo
# 3ds build writes a default .smdh, and 3dsxtool embeds ours instead, with
# the romfs again. Runs on the host with smdhtool and 3dsxtool from
# devkitPro on the PATH. Invoked by `make 3ds` and `make 3ds-release` from
# the repository root; takes the profile name as the argument.
set -e
profile=${1:-debug}
cd players/3ds
dir=target/armv6k-nintendo-3ds/$profile
smdhtool --create Oink "a gamebook engine" "Z4RD0Z/Fabrizio Sestito" \
    ../assets/icon48.png "$dir/oink-3ds.smdh"
3dsxtool "$dir/oink-3ds.elf" "$dir/oink-3ds.3dsx" \
    --smdh="$dir/oink-3ds.smdh" --romfs=romfs
ls -l "$dir/oink-3ds.3dsx"
