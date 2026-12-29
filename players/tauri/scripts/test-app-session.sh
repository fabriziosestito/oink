#!/bin/sh
# Runs inside the clean app container. Launches the AppImage in the chosen
# display session. It must not need GTK or WebKitGTK installed in the image.
set -eu

MODE="${1:?usage: test-app-session.sh <wayland|x11>}"
APPIMAGE="${APPIMAGE:-/app/oink.AppImage}"
GAME="${GAME:-/fixtures/test-game.oink}"
OUT="${OUT:-/out}"

export HOME=/tmp/oink-home
export USER=oink
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_CACHE_HOME="$HOME/.cache"
export XDG_RUNTIME_DIR=/run/oink-test
export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/oink-test/bus"
export TMPDIR=/tmp/oink-tmp
mkdir -p "$HOME/Documents" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" \
    "$XDG_CACHE_HOME" "$TMPDIR"

# A fake xdg-open checks the environment handed to host programs.
mkdir -p /tmp/oink-bin
cat > /tmp/oink-bin/xdg-open <<'EOF'
#!/bin/sh
{
    echo "args=$*"
    env | sort
} > /run/oink-test/xdg-open.env
/bin/true
EOF
chmod 0755 /tmp/oink-bin/xdg-open
export PATH="/tmp/oink-bin:$PATH"

if [ "$MODE" = wayland ]; then
    unset DISPLAY
    export WAYLAND_DISPLAY=wayland-test
    export WAYLAND_DEBUG=1
else
    unset WAYLAND_DISPLAY
    export DISPLAY=:99
fi

# Deliberately do not set GDK_BACKEND or WEBKIT_DISABLE_DMABUF_RENDERER.
# On Wayland start with the .oink argument directly, testing the first-start
# argument path. On X11 start on the shelf (no argument) so the file dialog
# and opener can be exercised, then pass .oink arguments through a second
# instance.
if [ "$MODE" = wayland ]; then
    exec "$APPIMAGE" --appimage-extract-and-run "$GAME" > "$OUT/app.log" 2>&1
else
    exec "$APPIMAGE" --appimage-extract-and-run > "$OUT/app.log" 2>&1
fi
