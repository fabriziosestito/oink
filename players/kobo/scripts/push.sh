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

test -f "$file" || { echo "no such file: $file" >&2; exit 1; }

name=$(basename "$file")
bytes=$(wc -c < "$file" | tr -d ' ')
digest=$(sha256sum "$file" | cut -d' ' -f1)
payload=$(base64 < "$file")

# The remote script writes one temporary file, checks what it wrote, and
# renames it. A name that already exists is replaced: a bundle is pushed by
# an owner who means it, and the version is in the file they just packed.
remote="set -eu
root=/mnt/onboard/.adds/cobalt/data/oink
mkdir -p \"\$root\"
partial=\"\$root/.${name}.\$\$.writing\"
final=\"\$root/${name}\"
trap 'rm -f \"\$partial\"' EXIT HUP INT TERM
base64 -d > \"\$partial\" <<'KOBO_OINK_BUNDLE'
${payload}
KOBO_OINK_BUNDLE
test \"\$(wc -c < \"\$partial\")\" = '${bytes}'
set -- \$(sha256sum \"\$partial\"); test \"\$1\" = '${digest}'
chmod 600 \"\$partial\"
mv -f \"\$partial\" \"\$final\"
sync
ls -1 \"\$root\""

kobo shell --device "$address" "$remote"
