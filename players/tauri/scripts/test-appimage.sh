#!/bin/sh
# Checks that the AppImage draws the shelf. Run it with `make tauri-appimage-test`,
# on Ubuntu 20.04: its glibc is older than the one the player is built with, and it
# has no WebKitGTK 4.1, so the AppImage must bring its own.
set -eu

apt-get update -qq
DEBIAN_FRONTEND=noninteractive apt-get install -qq -y --no-install-recommends \
    dbus-x11 imagemagick xauth xdotool xvfb >/dev/null

cat >/tmp/check.sh <<'EOF'
/oink.AppImage --appimage-extract-and-run &
timeout 60 xdotool search --sync --onlyvisible --name '^oink$'
shelf_is_drawn() {
    import -window root /tmp/screen.png
    colours=$(identify -format '%k' /tmp/screen.png)
    light=$(identify -format '%[fx:mean>0.5]' /tmp/screen.png)
    [ "$colours" -gt 1000 ] && [ "$light" = 1 ]
}
for _ in $(seq 30); do
    sleep 2
    if shelf_is_drawn; then
        echo "The AppImage draws the shelf."
        exit 0
    fi
done
echo "The window stayed blank." >&2
exit 1
EOF
xvfb-run -a -s '-screen 0 1280x860x24' dbus-run-session sh -eu /tmp/check.sh
