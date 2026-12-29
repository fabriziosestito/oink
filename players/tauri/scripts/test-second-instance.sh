#!/bin/sh
# Runs another AppImage instance in the running app container and checks that
# it forwards its .oink argument to the first instance and exits.
# Usage: test-second-instance.sh <wayland|x11> <game.oink> <expected-count>
set -eu

MODE="${1:?usage: test-second-instance.sh <wayland|x11> <game.oink> <expected-count>}"
SECOND="${2:?usage: test-second-instance.sh <wayland|x11> <game.oink> <expected-count>}"
EXPECTED="${3:?usage: test-second-instance.sh <wayland|x11> <game.oink> <expected-count>}"
APPIMAGE="${APPIMAGE:-/app/oink.AppImage}"
OUT="${OUT:-/out}"

export HOME=/tmp/oink-home
export USER=oink
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_CACHE_HOME="$HOME/.cache"
export XDG_RUNTIME_DIR=/run/oink-test
export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/oink-test/bus"
export TMPDIR=/tmp/oink-tmp
export PATH="/tmp/oink-bin:$PATH"

if [ "$MODE" = wayland ]; then
    unset DISPLAY
    export WAYLAND_DISPLAY=wayland-test
else
    unset WAYLAND_DISPLAY
    export DISPLAY=:99
fi

"$APPIMAGE" --appimage-extract-and-run "$SECOND" > "$OUT/second-instance.log" 2>&1 &
pid=$!
i=0
while kill -0 "$pid" 2>/dev/null && [ "$i" -lt 20 ]; do
    i=$((i + 1))
    sleep 1
done
if kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    sleep 1
    kill -9 "$pid" 2>/dev/null || true
    echo "FAIL: the second instance did not exit within 20 seconds" | tee -a "$OUT/check.txt"
    exit 1
fi
rc=0
wait "$pid" || rc=$?
if [ "$rc" -ne 0 ]; then
    echo "FAIL: the second instance exited with status $rc" | tee -a "$OUT/check.txt"
    exit 1
fi

i=0
count=0
while [ "$i" -lt 20 ]; do
    count=0
    for f in "$HOME/Documents/Oink"/*.oink; do
        [ -f "$f" ] && count=$((count + 1))
    done
    [ "$count" -ge "$EXPECTED" ] && break
    i=$((i + 1))
    sleep 1
done
if [ "$count" -lt "$EXPECTED" ]; then
    echo "FAIL: the second instance did not forward its argument (expected $EXPECTED game file(s), found $count)" | tee -a "$OUT/check.txt"
    exit 1
fi
echo "PASS: second instance exited and forwarded its argument (found $count game file(s))" | tee -a "$OUT/check.txt"

# Only the original oink process must remain.
oink_count=0
for p in /proc/[0-9]*; do
    [ -r "$p/exe" ] || continue
    exe=$(readlink "$p/exe" 2>/dev/null) || continue
    case "$exe" in
        *"/oink") oink_count=$((oink_count + 1)) ;;
    esac
done
if [ "$oink_count" -ne 1 ]; then
    echo "FAIL: expected one oink process after the second instance, found $oink_count" | tee -a "$OUT/check.txt"
    exit 1
fi
echo "PASS: single instance kept one oink process" | tee -a "$OUT/check.txt"
