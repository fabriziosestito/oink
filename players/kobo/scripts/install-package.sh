#!/bin/sh
# Copy a built KoboRoot.tgz onto a connected reader.
#
#   players/kobo/scripts/install-package.sh KoboRoot.tgz [VOLUME]
#
# The reader must have answered Connect on its own screen first. Until it
# does, the drive is either absent or an empty mount that used to hold it, and
# writing to that empty mount would put the file nowhere.
#
# The volume is found by its label under the places Linux and macOS mount
# removable drives. Pass it as the second argument when it lives somewhere
# else, for example /Volumes/KOBOeReader.
set -eu

package=${1:?usage: install-package.sh KoboRoot.tgz [VOLUME]}
test -f "$package" || { echo "no such file: $package" >&2; exit 1; }

find_volume() {
    if [ "${2:-}" != "" ]; then
        echo "$2"
        return
    fi
    # The suffix matters: a second mount of the same label becomes
    # KOBOeReader1, which is what happens when an old mount was left behind.
    for candidate in \
        "/run/media/$USER/KOBOeReader"* \
        "/media/$USER/KOBOeReader"* \
        "/media/KOBOeReader"* \
        "/Volumes/KOBOeReader"*
    do
        if [ -d "$candidate/.kobo" ]; then
            echo "$candidate"
            return
        fi
    done
    return 1
}

volume=$(find_volume "$1" "${2:-}") || {
    echo "no Kobo drive found." >&2
    echo "Plug the reader in, tap Connect on its screen, and run this again." >&2
    echo "Checked /run/media/$USER/KOBOeReader, /media/$USER/KOBOeReader," >&2
    echo "/media/KOBOeReader, and /Volumes/KOBOeReader." >&2
    exit 1
}

# A mount that is left over from an unplugged reader looks like a drive with
# no .kobo on it. That is the difference between "not connected yet" and
# "connected and ready", and it is worth refusing on.
test -d "$volume/.kobo" || {
    echo "$volume has no .kobo folder: the reader is not ready." >&2
    echo "Tap Connect on the reader, then run this again." >&2
    exit 1
}

size=$(wc -c < "$package" | tr -d ' ')
free=$(df -k "$volume" | awk 'NR==2 {print $4}')
test "$free" -ge $((size / 1024 + 65536)) || {
    echo "$volume has ${free} KiB free, which is too little for $package." >&2
    exit 1
}

echo "copying $package ($size bytes) to $volume/.kobo/KoboRoot.tgz"
# Written beside the real name and renamed, so an interrupted copy is not left
# looking like a package the reader would try to install.
cp "$package" "$volume/.kobo/KoboRoot.tgz.new"
test "$(wc -c < "$volume/.kobo/KoboRoot.tgz.new" | tr -d ' ')" = "$size"
mv -f "$volume/.kobo/KoboRoot.tgz.new" "$volume/.kobo/KoboRoot.tgz"
sync
echo "written and flushed."
echo
echo "Now eject the drive, unplug the reader, and hold the power button until"
echo "it restarts. It installs while it boots, then returns to the home screen."
echo "After that, open oink from the launcher."
