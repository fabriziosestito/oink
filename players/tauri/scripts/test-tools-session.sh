#!/bin/sh
# Starts the display server/compositor and session bus in the tools container.
# Usage: test-tools-session.sh <wayland|x11>
set -eu

MODE="${1:?usage: test-tools-session.sh <wayland|x11>}"
OUT=/out
RUNTIME=/run/oink-test
mkdir -p "$HOME" "$OUT" "$RUNTIME"

# One session bus shared with the app container, for single-instance tests.
dbus-daemon --session --address="unix:path=$RUNTIME/bus" --nofork --nopidfile \
    > "$OUT/dbus.log" 2>&1 &
DBUS_PID=$!

case "$MODE" in
    wayland)
        mkdir -p "$HOME/.config/sway"
        cat > "$HOME/.config/sway/config" <<'EOF'
output * bg #202020 solid_color
EOF
        XDG_RUNTIME_DIR="$RUNTIME" \
        XDG_SESSION_TYPE=wayland \
        WLR_BACKENDS=headless \
        WLR_LIBINPUT_NO_DEVICES=1 \
        WLR_RENDERER=pixman \
        WLR_HEADLESS_OUTPUTS=1 \
        sway -c "$HOME/.config/sway/config" > "$OUT/sway.log" 2>&1 &
        SWAY_PID=$!
        i=0
        while [ "$i" -lt 100 ]; do
            sock=""
            for f in "$RUNTIME"/wayland-*; do
                if [ -S "$f" ]; then sock="$f"; break; fi
            done
            if [ -n "$sock" ]; then
                name="${sock##*/}"
                ln -sf "$name" "$RUNTIME/wayland-test"
                break
            fi
            i=$((i + 1))
            sleep 0.1
        done
        if [ ! -S "$RUNTIME/wayland-test" ]; then
            cat "$OUT/sway.log" >&2 || true
            echo "error: sway headless did not create a Wayland socket" >&2
            exit 1
        fi
        ;;
    x11)
        Xvfb :99 -screen 0 1280x860x24 -ac -nolisten tcp > "$OUT/xvfb.log" 2>&1 &
        XVFB_PID=$!
        i=0
        while [ "$i" -lt 100 ] && [ ! -S /tmp/.X11-unix/X99 ]; do
            i=$((i + 1))
            sleep 0.1
        done
        if [ ! -S /tmp/.X11-unix/X99 ]; then
            cat "$OUT/xvfb.log" >&2 || true
            echo "error: Xvfb did not create display :99" >&2
            exit 1
        fi
        ;;
    *)
        echo "unknown display mode: $MODE" >&2
        exit 2
        ;;
esac

touch "$OUT/tools.ready"

# Stay alive until the host driver finishes this case.
while [ ! -f "$OUT/tools.stop" ]; do
    sleep 1
done

kill "$DBUS_PID" ${SWAY_PID:-} ${XVFB_PID:-} 2>/dev/null || true
