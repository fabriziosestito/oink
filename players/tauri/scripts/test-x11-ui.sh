#!/bin/sh
# Drives the shelf UI on Xvfb with xdotool to exercise the native file dialog
# and the opener plugin. Runs in the tools container.
# Usage: test-x11-ui.sh <out-dir>
set -eu

OUT="${1:-/out}"
export DISPLAY=:99
rm -f /run/oink-test/xdg-open.env

# Wait for the main window.
win=""
i=0
while [ "$i" -lt 30 ]; do
    win=$(xdotool search --onlyvisible --name '^oink$' 2>/dev/null | head -n 1 || true)
    [ -n "$win" ] && break
    i=$((i + 1))
    sleep 1
done
if [ -z "$win" ]; then
    echo "FAIL: the oink window did not appear on Xvfb" | tee -a "$OUT/check.txt"
    exit 1
fi
xdotool windowfocus "$win" 2>/dev/null || true
sleep 1

# Go to the shelf's first choice, "Add a game". The first Tab focuses it and
# Return opens the GTK file dialog.
xdotool key Tab
sleep 0.3
xdotool key Return
sleep 2

xwininfo -root -tree > "$OUT/xwininfo-dialog.txt" 2>&1 || true
# The GTK file chooser appears as a separate top-level window titled
# "Open File" with the same application class.
dialog=$(xdotool search --onlyvisible --name '^Open File$' 2>/dev/null | head -n 1 || true)
if [ -n "$dialog" ]; then
    echo "PASS: file dialog opened" | tee -a "$OUT/check.txt"
    xdotool windowfocus "$dialog" 2>/dev/null || true
    sleep 0.5
    xdotool key Escape
    sleep 1
    if xdotool search --onlyvisible --name '^Open File$' >/dev/null 2>&1; then
        echo "FAIL: file dialog did not close" | tee -a "$OUT/check.txt"
        exit 1
    fi
    echo "PASS: file dialog closed" | tee -a "$OUT/check.txt"
else
    echo "FAIL: file dialog window was not found" | tee -a "$OUT/check.txt"
    cat "$OUT/xwininfo-dialog.txt" >&2
    exit 1
fi

# Focus returns to the opened dialog's parent; Tab moves from "Add a game"
# to "Show the folder" and Return runs the opener plugin.
xdotool windowfocus "$win" 2>/dev/null || true
xdotool key Tab
sleep 0.3
xdotool key Return
i=0
while [ "$i" -lt 15 ] && [ ! -f /run/oink-test/xdg-open.env ]; do
    i=$((i + 1))
    sleep 1
done
if [ ! -f /run/oink-test/xdg-open.env ]; then
    echo "FAIL: the opener plugin did not start xdg-open" | tee -a "$OUT/check.txt"
    exit 1
fi
cp /run/oink-test/xdg-open.env "$OUT/xdg-open.env"
failed_leak=""
if grep -Eq '^(LD_LIBRARY_PATH|LD_PRELOAD|LD_DEBUG|APPDIR|HOSTPATH|HOST_XDG|HOST_HOME|REAL_|SHARUN_|APPIMAGE|APPOFFSET|ARG0|OWD|URUNTIME|CROSS_LIBC_DLOPEN_|GDK_PIXBUF_MODULE|GIO_LAUNCH_DESKTOP)=' "$OUT/xdg-open.env"; then
    failed_leak="bundle variable"
fi
if grep -Eq '=/tmp/(oink-tmp/appimage_extracted_|\.mount_)' "$OUT/xdg-open.env"; then
    failed_leak="bundle path"
fi
if grep -q '^PATH=.*\(/tmp/oink-tmp/appimage_extracted_\|/tmp/\.mount_\)' "$OUT/xdg-open.env"; then
    failed_leak="bundle path in PATH"
fi
if [ -n "$failed_leak" ]; then
    echo "FAIL: $failed_leak leaked into xdg-open" | tee -a "$OUT/check.txt"
    grep -E 'appimage_extracted|\.mount_|LD_|SHARUN|APPDIR|GDK_PIXBUF_MODULE' "$OUT/xdg-open.env" >&2 || true
    exit 1
fi
echo "PASS: opener plugin ran xdg-open without bundle environment variables" | tee -a "$OUT/check.txt"
