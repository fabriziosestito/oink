#!/bin/sh
# Starts the AppImage once in the current real graphical session and checks
# that it uses the bundled libc/loader and the expected display backend.
# Only the process group started here is stopped at the end.
# Usage: test-host-session.sh <wayland|x11> <arch> <out-dir>
set -eu

MODE="${1:?usage: test-host-session.sh <wayland|x11> <arch> <out-dir>}"
ARCH="${2:?usage: test-host-session.sh <wayland|x11> <arch> <out-dir>}"
OUT="${3:?usage: test-host-session.sh <wayland|x11> <arch> <out-dir>}"
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)"
SCRIPTS="$ROOT/players/tauri/scripts"
VERSION="$("$SCRIPTS/version.sh")"
APPIMAGE="$ROOT/target/linux/$ARCH/oink-${VERSION}-$ARCH.AppImage"
test -x "$APPIMAGE" || { echo "missing $APPIMAGE" >&2; exit 1; }
mkdir -p "$OUT"

# Isolate application data while keeping the real session environment.
export HOME="$OUT/home"
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_CACHE_HOME="$HOME/.cache"
export TMPDIR="$OUT/tmp"
mkdir -p "$HOME/Documents" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$TMPDIR"

if [ "$MODE" = wayland ]; then
    unset DISPLAY
    export WAYLAND_DEBUG=1
else
    unset WAYLAND_DISPLAY
fi

setsid "$APPIMAGE" --appimage-extract-and-run > "$OUT/app.log" 2>&1 &
ROOT_PID=$!

is_descendant() {
    root="$1"
    cur="$2"
    while [ -n "$cur" ] && [ "$cur" -gt 1 ]; do
        if [ "$cur" = "$root" ]; then
            return 0
        fi
        cur=$(sed -n 's/^PPid:[[:space:]]*//p' "/proc/$cur/status" 2>/dev/null | head -n 1)
    done
    return 1
}

find_exe() {
    name="$1"
    for p in /proc/[0-9]*; do
        pid="${p#/proc/}"
        [ "$pid" = "$$" ] && continue
        [ -r "$p/exe" ] || continue
        is_descendant "$ROOT_PID" "$pid" || continue
        exe=$(readlink "$p/exe" 2>/dev/null) || continue
        case "$exe" in
            *"/$name") echo "$pid"; return 0 ;;
        esac
    done
    return 1
}

cleanup_host() {
    kill -TERM -- "-$ROOT_PID" 2>/dev/null || true
    sleep 1
    kill -KILL -- "-$ROOT_PID" 2>/dev/null || true
    wait "$ROOT_PID" 2>/dev/null || true
}
trap cleanup_host EXIT INT TERM

i=0
APP_PID=""
WEBKIT_PID=""
while [ "$i" -lt 30 ]; do
    APP_PID=$(find_exe oink || true)
    WEBKIT_PID=$(find_exe WebKitWebProcess || true)
    if [ -n "$APP_PID" ] && [ -n "$WEBKIT_PID" ]; then
        break
    fi
    i=$((i + 1))
    sleep 1
done
if [ -z "$APP_PID" ] || [ -z "$WEBKIT_PID" ]; then
    echo "FAIL: host $MODE app or WebKitWebProcess did not start" | tee -a "$OUT/check.txt"
    tail -n 60 "$OUT/app.log" 2>/dev/null || true
    exit 1
fi

check_maps() {
    role="$1"
    pid="$2"
    maps="/proc/$pid/maps"
    cp "$maps" "$OUT/maps-$role.txt" 2>/dev/null || true
    if grep -Eq ' (/usr/lib|/lib|/lib64|/usr/lib64)/[^ ]*libc\.so\.6' "$OUT/maps-$role.txt"; then
        echo "FAIL: host $role uses system libc" | tee -a "$OUT/check.txt"
        return 1
    fi
    if grep -Eq ' (/usr/lib|/lib|/lib64|/usr/lib64)/[^ ]*ld-linux[^ ]*\.so' "$OUT/maps-$role.txt"; then
        echo "FAIL: host $role uses system ld-linux" | tee -a "$OUT/check.txt"
        return 1
    fi
    if ! grep -q 'libc\.so\.6' "$OUT/maps-$role.txt"; then
        echo "FAIL: host $role does not map libc.so.6" | tee -a "$OUT/check.txt"
        return 1
    fi
    if ! grep -Eq 'ld-linux[^ ]*\.so' "$OUT/maps-$role.txt"; then
        echo "FAIL: host $role does not map ld-linux" | tee -a "$OUT/check.txt"
        return 1
    fi
    echo "PASS: host $role uses bundled libc and ld-linux" | tee -a "$OUT/check.txt"
    return 0
}

check_maps app "$APP_PID"
check_maps webkit "$WEBKIT_PID"

if [ "$MODE" = wayland ]; then
    if grep -q 'libwayland-client\.so' "$OUT/maps-app.txt"; then
        echo "PASS: host app uses Wayland" | tee -a "$OUT/check.txt"
    else
        echo "FAIL: host app did not use Wayland" | tee -a "$OUT/check.txt"
        exit 1
    fi
else
    if grep -Eq 'libX11\.so\.6|libxcb\.so\.1' "$OUT/maps-app.txt"; then
        echo "PASS: host app uses X11" | tee -a "$OUT/check.txt"
    else
        echo "FAIL: host app did not use X11" | tee -a "$OUT/check.txt"
        exit 1
    fi
fi

# Record the graphics stack in use (NVIDIA, llvmpipe, or other).
grep -E 'nvidia|libGLX|libEGL|swrast|libgallium|libLLVM' "$OUT/maps-app.txt" \
    > "$OUT/graphics.txt" 2>/dev/null || true

# Give the webview time to paint before taking the screenshot.
sleep 3

# Try a screenshot with host tools if they happen to be installed.
if [ "$MODE" = wayland ] && command -v grim >/dev/null 2>&1; then
    grim "$OUT/screenshot.png" >/dev/null 2>&1 || true
elif [ "$MODE" = x11 ] && command -v import >/dev/null 2>&1; then
    import -window root "$OUT/screenshot.png" >/dev/null 2>&1 || true
fi
if [ -f "$OUT/screenshot.png" ] && command -v identify >/dev/null 2>&1; then
    colors=$(identify -format '%k' "$OUT/screenshot.png" 2>/dev/null || echo 0)
    if [ "$colors" -lt 20 ]; then
        # A locked screen or an inactive virtual terminal can hide the window.
        echo "NOTE: host screenshot is blank ($colors colors); screen may be locked" | tee -a "$OUT/check.txt"
    else
        echo "PASS: host screenshot is non-blank ($colors colors)" | tee -a "$OUT/check.txt"
    fi
fi

if ! kill -0 "$ROOT_PID" 2>/dev/null; then
    echo "FAIL: host app exited early" | tee -a "$OUT/check.txt"
    tail -n 60 "$OUT/app.log" 2>/dev/null || true
    exit 1
fi
echo "PASS: host $MODE session stayed alive" | tee -a "$OUT/check.txt"
