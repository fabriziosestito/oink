#!/bin/sh
# Inspects the live AppImage process inside the clean app container.
# Usage: test-inspect.sh <wayland|x11> <out-dir>
set -u

MODE="${1:?usage: test-inspect.sh <wayland|x11> <out-dir>}"
OUT="${2:-/out}"
mkdir -p "$OUT"
CHECK="$OUT/check.txt"
: > "$CHECK"
FAILS=0

say() {
    echo "$*" | tee -a "$CHECK"
}
pass() {
    say "PASS: $*"
}
fail() {
    say "FAIL: $*"
    FAILS=$((FAILS + 1))
}

find_pid_by_exe() {
    target="$1"
    for p in /proc/[0-9]*; do
        [ -r "$p/exe" ] || continue
        exe=$(readlink "$p/exe" 2>/dev/null) || continue
        case "$exe" in
            *"/$target")
                echo "${p#/proc/}"
                return 0
                ;;
        esac
    done
    return 1
}

find_pid_by_cmd() {
    needle="$1"
    for p in /proc/[0-9]*; do
        [ -r "$p/cmdline" ] || continue
        cmd=$(tr '\0' ' ' < "$p/cmdline" 2>/dev/null) || continue
        case "$cmd" in
            *"$needle"*)
                echo "${p#/proc/}"
                return 0
                ;;
        esac
    done
    return 1
}

# Wait for the application, WebKitWebProcess, and WebKitNetworkProcess.
APP_PID=""
WEBKIT_PID=""
NETWORK_PID=""
i=0
while [ "$i" -lt 40 ]; do
    APP_PID=$(find_pid_by_exe oink || true)
    if [ -z "$APP_PID" ]; then
        APP_PID=$(find_pid_by_cmd "/bin/oink" || true)
    fi
    WEBKIT_PID=$(find_pid_by_exe WebKitWebProcess || true)
    NETWORK_PID=$(find_pid_by_exe WebKitNetworkProcess || true)
    if [ -n "$APP_PID" ] && [ -n "$WEBKIT_PID" ]; then
        break
    fi
    i=$((i + 1))
    sleep 1
done

if [ -z "$APP_PID" ]; then
    fail "the oink process is not running"
    tail -n 80 "$OUT/app.log" 2>/dev/null | tee -a "$CHECK" || true
    exit 1
fi
if [ -z "$WEBKIT_PID" ]; then
    fail "WebKitWebProcess is not running"
    tail -n 80 "$OUT/app.log" 2>/dev/null | tee -a "$CHECK" || true
    exit 1
fi
pass "oink runs as pid $APP_PID and WebKitWebProcess as pid $WEBKIT_PID"
if [ -n "$NETWORK_PID" ]; then
    pass "WebKitNetworkProcess runs as pid $NETWORK_PID"
else
    say "NOTE: WebKitNetworkProcess is not running in this run"
fi

APP_LIB_DIR=""

check_role() {
    role="$1"
    pid="$2"
    maps="/proc/$pid/maps"
    dump="$OUT/maps-$role.txt"
    if [ ! -r "$maps" ]; then
        fail "$role: cannot read $maps"
        return
    fi
    cp "$maps" "$dump" 2>/dev/null || cat "$maps" > "$dump"

    # Every libc or loader mapping must come from the AppImage, never from
    # the container's system paths.
    if grep -Eq ' (/usr/lib|/lib|/lib64|/usr/lib64)/[^ ]*libc\.so\.6' "$dump"; then
        fail "$role: maps a system libc.so.6"
    fi
    if grep -Eq ' (/usr/lib|/lib|/lib64|/usr/lib64)/[^ ]*ld-linux[^ ]*\.so' "$dump"; then
        fail "$role: maps a system ld-linux"
    fi

    libc_line=$(grep -m 1 'libc\.so\.6' "$dump" || true)
    ld_line=$(grep -m 1 'ld-linux[^ ]*\.so' "$dump" || true)
    if [ -z "$libc_line" ] || [ -z "$ld_line" ]; then
        fail "$role: libc.so.6 or ld-linux is not mapped"
        return
    fi
    set -f
    set -- $libc_line
    libc_path="${6:-}"
    set -- $ld_line
    ld_path="${6:-}"
    set +f
    case "$libc_path" in
        /usr/lib/*|/lib/*|/lib64/*|/usr/lib64/*|"")
            fail "$role: libc path is '$libc_path'"
            return
            ;;
    esac
    libc_dir=$(dirname "$libc_path")
    ld_dir=$(dirname "$ld_path")
    if [ "$libc_dir" != "$ld_dir" ]; then
        fail "$role: libc ($libc_path) and loader ($ld_path) are in different dirs"
        return
    fi
    if [ -z "$APP_LIB_DIR" ]; then
        APP_LIB_DIR="$libc_dir"
    elif [ "$APP_LIB_DIR" != "$libc_dir" ]; then
        fail "$role: uses $libc_dir while oink uses $APP_LIB_DIR"
    fi
    pass "$role: libc=$libc_path loader=$ld_path"
}

check_role app "$APP_PID"
check_role webkit "$WEBKIT_PID"
if [ -n "$NETWORK_PID" ]; then
    check_role network "$NETWORK_PID"
fi

# No forced backend and no default DMA-BUF workaround.
tr '\0' '\n' < "/proc/$APP_PID/environ" > "$OUT/env-app.txt" 2>/dev/null || true
if grep -q '^GDK_BACKEND=' "$OUT/env-app.txt"; then
    fail "GDK_BACKEND is set in the app environment"
else
    pass "GDK_BACKEND is not set"
fi
if grep -q '^WEBKIT_DISABLE_DMABUF_RENDERER=' "$OUT/env-app.txt"; then
    fail "WEBKIT_DISABLE_DMABUF_RENDERER is set in the app environment"
else
    pass "WEBKIT_DISABLE_DMABUF_RENDERER is not set"
fi
if grep -q '^LD_LIBRARY_PATH=' "$OUT/env-app.txt"; then
    say "NOTE: LD_LIBRARY_PATH is set in the app environment"
fi

# Backend and desktop-file name checks.
if [ "$MODE" = wayland ]; then
    if grep -q 'libwayland-client\.so' "$OUT/maps-app.txt"; then
        pass "oink uses the Wayland backend (libwayland-client mapped)"
    else
        fail "libwayland-client is not mapped in the Wayland test"
    fi
    if grep -q '^DISPLAY=' "$OUT/env-app.txt"; then
        fail "DISPLAY is set in the Wayland test"
    else
        pass "DISPLAY is unset in the Wayland test"
    fi
    app_id=$(sed -n 's/.*set_app_id("\([^"]*\)").*/\1/p' "$OUT/app.log" 2>/dev/null | head -n 1)
    if [ -z "$app_id" ]; then
        fail "Wayland set_app_id was not found in app.log"
    else
        pass "Wayland app_id is $app_id"
        if [ -n "$APP_LIB_DIR" ]; then
            root=$(dirname "$APP_LIB_DIR")
            if [ -f "$root/$app_id.desktop" ]; then
                pass "desktop file $app_id.desktop matches the Wayland app_id"
            else
                fail "desktop file $app_id.desktop matching the Wayland app_id is missing"
            fi
        fi
    fi
else
    if grep -Eq 'libX11\.so\.6|libxcb\.so\.1' "$OUT/maps-app.txt"; then
        pass "oink uses the X11 backend (libX11/libxcb mapped)"
    else
        fail "libX11/libxcb is not mapped in the X11 test"
    fi
    if grep -q '^WAYLAND_DISPLAY=' "$OUT/env-app.txt"; then
        fail "WAYLAND_DISPLAY is set in the X11 test"
    else
        pass "WAYLAND_DISPLAY is unset in the X11 test"
    fi
fi

# On Wayland the app starts with a .oink argument, so the game must be
# imported by take_opened. On X11 the shelf test starts without an argument;
# the second-instance test checks argument forwarding there.
if [ "$MODE" = wayland ]; then
    i=0
    imported=""
    while [ "$i" -lt 20 ]; do
        for f in "$HOME/Documents/Oink"/*.oink; do
            if [ -f "$f" ]; then imported="$f"; break; fi
        done
        [ -n "$imported" ] && break
        i=$((i + 1))
        sleep 1
    done
    if [ -n "$imported" ]; then
        pass "game argument imported as $imported"
    else
        fail "the game passed as an argument was not imported"
    fi
fi

# The bundled dependencies required by the AppImage contract must be present.
if [ -n "$APP_LIB_DIR" ]; then
    root=$(dirname "$APP_LIB_DIR")
    find "$root" -name WebKitWebProcess -type f > "$OUT/helpers.txt" 2>/dev/null || true
    find "$root" -name WebKitNetworkProcess -type f >> "$OUT/helpers.txt" 2>/dev/null || true
    find "$root" -name 'libwebkit2gtkinjectedbundle.so' -type f >> "$OUT/helpers.txt" 2>/dev/null || true
    if grep -q 'WebKitWebProcess' "$OUT/helpers.txt" && \
       grep -q 'WebKitNetworkProcess' "$OUT/helpers.txt" && \
       grep -q 'libwebkit2gtkinjectedbundle' "$OUT/helpers.txt"; then
        pass "WebKit helper processes and injected bundle are bundled"
    else
        fail "WebKit helper processes or injected bundle are missing from the AppDir"
    fi

    find "$root/lib" \( -name 'libgtk-3.so*' -o -name 'libwebkit2gtk-4.1.so*' \
        -o -name 'libwayland-client.so*' -o -name 'libX11.so*' \
        -o -name 'libgallium-*.so*' \) > "$OUT/bundled-libs.txt" 2>/dev/null || true
    for lib in libgtk-3.so libwebkit2gtk-4.1.so libwayland-client.so libX11.so libgallium-; do
        if grep -q "$lib" "$OUT/bundled-libs.txt"; then
            pass "bundled library $lib"
        else
            fail "bundled library $lib is missing"
        fi
    done

    if find "$root/lib/gio/modules" -name '*.so' -type f 2>/dev/null | grep -q .; then
        pass "GIO modules are bundled"
    else
        fail "GIO modules are missing"
    fi
    if find "$root/lib/gdk-pixbuf-2.0" -name 'libpixbufloader-*.so' -type f 2>/dev/null | grep -q .; then
        pass "gdk-pixbuf loaders are bundled"
    else
        fail "gdk-pixbuf loaders are missing"
    fi
    if [ -f "$root/share/glib-2.0/schemas/gschemas.compiled" ]; then
        pass "GSettings schemas are bundled"
    else
        fail "GSettings compiled schemas are missing"
    fi
    if grep -q '^GDK_PIXBUF_MODULE_FILE=' "$OUT/env-app.txt" && \
       cache_file=$(sed -n 's/^GDK_PIXBUF_MODULE_FILE=//p' "$OUT/env-app.txt" | head -n 1) && \
       [ -f "$cache_file" ]; then
        pass "gdk-pixbuf loaders cache is generated at runtime"
    else
        fail "gdk-pixbuf loaders cache is missing"
    fi
fi

# Record the process tree for the evidence folder.
for p in /proc/[0-9]*; do
    pid="${p#/proc/}"
    [ -r "$p/exe" ] || continue
    exe=$(readlink "$p/exe" 2>/dev/null) || continue
    case "$exe" in
        *"/oink"|*WebKit*)
            echo "$pid $exe" >> "$OUT/processes.txt"
            ;;
    esac
done

if [ "$FAILS" -ne 0 ]; then
    exit 1
fi
