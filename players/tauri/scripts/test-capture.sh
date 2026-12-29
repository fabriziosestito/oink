#!/bin/sh
# Captures a screenshot from the display server/compositor tools container.
# Retries while the webview paints its first frame.
# Usage: test-capture.sh <wayland|x11> <out-dir>
set -eu

MODE="${1:?usage: test-capture.sh <wayland|x11> <out-dir>}"
OUT="${2:-/out}"
PNG="$OUT/screenshot.png"
rm -f "$PNG" "$OUT"/wayland-screenshot-*.png

attempt=0
while [ "$attempt" -lt 12 ]; do
    attempt=$((attempt + 1))
    rm -f "$PNG"

    case "$MODE" in
        wayland)
            if ! XDG_RUNTIME_DIR=/run/oink-test WAYLAND_DISPLAY=wayland-test \
                grim "$PNG" > "$OUT/grim.log" 2>&1; then
                # Some wlroots versions need the output named explicitly.
                XDG_RUNTIME_DIR=/run/oink-test WAYLAND_DISPLAY=wayland-test \
                    grim -o HEADLESS-1 "$PNG" >> "$OUT/grim.log" 2>&1 || true
            fi
            ;;
        x11)
            DISPLAY=:99 xwininfo -root -tree > "$OUT/xwininfo.txt" 2>&1 || true
            if grep -q '"oink"' "$OUT/xwininfo.txt"; then
                DISPLAY=:99 import -window root "$PNG" 2>/dev/null || true
            fi
            ;;
        *)
            echo "unknown display mode: $MODE" >&2
            exit 2
            ;;
    esac

    if [ -f "$PNG" ]; then
        info=$(identify -format 'width=%w height=%h colors=%k stddev=%[fx:standard_deviation]' "$PNG" 2>/dev/null || true)
        colors=$(identify -format '%k' "$PNG" 2>/dev/null || echo 0)
        width=$(identify -format '%w' "$PNG" 2>/dev/null || echo 0)
        height=$(identify -format '%h' "$PNG" 2>/dev/null || echo 0)
        echo "$info" > "$OUT/screenshot-info.txt"
        if [ "$width" -ge 320 ] && [ "$height" -ge 240 ] && [ "$colors" -ge 20 ]; then
            echo "PASS: non-blank $MODE screenshot ($info)" | tee -a "$OUT/check.txt"
            exit 0
        fi
    fi
    sleep 2
done

if [ ! -f "$PNG" ]; then
    echo "FAIL: could not capture a $MODE screenshot" | tee -a "$OUT/check.txt"
    if [ "$MODE" = wayland ]; then cat "$OUT/grim.log" >&2 || true; fi
else
    echo "FAIL: screenshot looks blank after $attempt attempts ($info)" | tee -a "$OUT/check.txt"
fi
if [ "$MODE" = x11 ] && ! grep -q '"oink"' "$OUT/xwininfo.txt" 2>/dev/null; then
    echo "FAIL: the oink window is not visible on Xvfb" | tee -a "$OUT/check.txt"
    cat "$OUT/xwininfo.txt" >&2 || true
fi
exit 1
