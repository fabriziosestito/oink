#!/bin/sh
# Push one .oink bundle into the oink application shelf on a reader.
#
#   players/kobo/scripts/push.sh FILE.oink ADDRESS
#
# The reader must have Cobalt installed from the terminal installer, which
# turns on SSH with this computer's key. The file is copied through
# `kobo shell`, checked by size and SHA-256, and renamed into place only
# when it is complete, the same way the Parser app receives a story.
#
# Cobalt apps read their own shelf, not a folder on the card, so there is no
# way to copy a bundle over USB into /oink and have the application see it.
set -eu

file=${1:?usage: push.sh FILE.oink ADDRESS}
address=${2:?usage: push.sh FILE.oink ADDRESS}

test -s "$file" || { echo "not a readable, non-empty file: $file" >&2; exit 1; }

name=$(basename "$file")

# The name is written into remote shell source, so a quote or an expansion
# character would change that source. A bundle name keeps printable characters
# other than those.
case $name in
    "" | *[![:print:]]* | *"'"* | *'"'* | *'$'* | *'`'* | *'\'*)
        echo "bundle name has a character the reader shell cannot take: $name" >&2
        exit 1
        ;;
esac

bytes=$(wc -c < "$file" | tr -d ' ')
digest=$(sha256sum "$file" | cut -d' ' -f1)

root=/mnt/onboard/.adds/cobalt/data/oink
partial="$root/.${name}.$$.writing"

# One command line has a size limit (128 KiB for a single argument on Linux),
# and a bundle can be much larger than that. The base64 text is therefore
# sent in bounded chunks, decoded on the reader and appended to one temporary
# file. The first chunk creates the shelf directory and the file.
#
# The remote script for one chunk ends with the append, so a failure stops the
# push and leaves only the hidden temporary file behind.
first=1
base64 < "$file" \
    | tr -d '\n' \
    | { fold -w 60000; echo; } \
    | while IFS= read -r chunk; do
        # `fold` writes no final newline, so the echo above ends the last
        # line and can also leave an empty one.
        [ -n "$chunk" ] || continue
        if [ "$first" = 1 ]; then
            first=0
            kobo shell --device "$address" "set -eu
root='$root'
partial='$partial'
mkdir -p \"\$root\"
printf '%s' '$chunk' | base64 -d > \"\$partial\""
        else
            kobo shell --device "$address" "set -eu
root='$root'
partial='$partial'
printf '%s' '$chunk' | base64 -d >> \"\$partial\""
        fi
    done

# Check what arrived, then rename it into place. A name that already exists is
# replaced: a bundle is pushed by an owner who means it, and the version is in
# the file they just packed.
kobo shell --device "$address" "set -eu
root='$root'
partial='$partial'
final=\"\$root/${name}\"
test \"\$(wc -c < \"\$partial\")\" = '$bytes'
set -- \$(sha256sum \"\$partial\"); test \"\$1\" = '$digest'
chmod 600 \"\$partial\"
mv -f \"\$partial\" \"\$final\"
sync
ls -1 \"\$root\""
