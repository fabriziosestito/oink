#!/bin/sh
# Runs the AppImage display tests in clean containers and, when a real
# graphical session exists, once in that session on the host.
# Usage: test-appimage.sh <x86_64|aarch64> <auto|wayland|x11|both> [docker]
set -eu

ARCH_IN="${1:?usage: test-appimage.sh <arch> <display-server> [docker]}"
DISPLAY_SERVER="${2:-auto}"
DOCKER_BIN="${3:-docker}"
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)"
SCRIPTS="$ROOT/players/tauri/scripts"
VERSION="$("$SCRIPTS/version.sh")"

case "$ARCH_IN" in
    x86_64|amd64) ARCH=x86_64; PLATFORM=linux/amd64 ;;
    aarch64|arm64) ARCH=aarch64; PLATFORM=linux/arm64 ;;
    *) echo "unsupported architecture '$ARCH_IN'; use x86_64 or aarch64" >&2; exit 2 ;;
esac

case "$DISPLAY_SERVER" in
    auto|wayland|x11|both) ;;
    *) echo "invalid DISPLAY_SERVER '$DISPLAY_SERVER'; use auto, wayland, x11, or both" >&2; exit 2 ;;
esac

HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
    x86_64|amd64) HOST_ARCH=x86_64 ;;
    aarch64|arm64) HOST_ARCH=aarch64 ;;
esac
if [ "$ARCH" != "$HOST_ARCH" ]; then
    echo "warning: testing $ARCH on $HOST_ARCH uses emulation and is slow" >&2
fi

APPIMAGE="$ROOT/target/linux/$ARCH/oink-${VERSION}-$ARCH.AppImage"
test -x "$APPIMAGE" || {
    echo "error: missing $APPIMAGE; run make tauri-appimage ARCH=$ARCH" >&2
    exit 1
}

"$DOCKER_BIN" info >/dev/null 2>&1 || {
    echo "error: cannot talk to Docker ($DOCKER_BIN)" >&2
    exit 1
}

# Choose display tests exactly from the current session when asked to auto.
REAL_WAYLAND=0
REAL_X11=0
case "$(uname -s)" in
    Linux)
        if [ -n "${WAYLAND_DISPLAY:-}" ] || [ "${XDG_SESSION_TYPE:-}" = "wayland" ]; then
            REAL_WAYLAND=1
        fi
        # On a Wayland desktop, DISPLAY often points at XWayland. That is not
        # a real X11 session, so reserve the host X11 test for X11 sessions.
        if [ -n "${DISPLAY:-}" ] && [ "$REAL_WAYLAND" -ne 1 ]; then
            REAL_X11=1
        fi
        ;;
esac

if [ "$DISPLAY_SERVER" = auto ]; then
    if [ "$REAL_WAYLAND" = 1 ]; then
        MODES="wayland"
        REASON="Wayland session detected (WAYLAND_DISPLAY or XDG_SESSION_TYPE=wayland)"
    elif [ "$REAL_X11" = 1 ]; then
        MODES="x11"
        REASON="X11 display detected (DISPLAY is set)"
    else
        MODES="wayland x11"
        REASON="no Linux graphical session detected; running both tests headless"
    fi
else
    case "$DISPLAY_SERVER" in
        wayland) MODES="wayland"; REASON="DISPLAY_SERVER=wayland" ;;
        x11) MODES="x11"; REASON="DISPLAY_SERVER=x11" ;;
        both) MODES="wayland x11"; REASON="DISPLAY_SERVER=both" ;;
    esac
fi
echo "Display tests: $MODES ($REASON)"

# Rootless podman needs keep-id; Docker and rootful podman can take the uid.
USER_ARGS=""
case "$DOCKER_BIN" in
    *podman*)
        if [ "$("$DOCKER_BIN" info --format '{{.Host.Security.Rootless}}' 2>/dev/null || true)" = "true" ]; then
            USER_ARGS="--userns=keep-id"
        else
            USER_ARGS="--user $(id -u):$(id -g)"
        fi
        ;;
    *)
        USER_ARGS="--user $(id -u):$(id -g)"
        ;;
esac

RESULTS="$ROOT/target/linux/$ARCH/test-results"
mkdir -p "$RESULTS"

# Build the two fixture games used for argument and single-instance tests.
FIXTURE_DIR="$RESULTS/fixtures"
mkdir -p "$FIXTURE_DIR"
echo "==> packing test games"
(
    cd "$ROOT"
    cargo run --quiet --locked -p oink-cli -- pack examples/high-pass --no-images \
        -o "$FIXTURE_DIR/test-game.oink"
)
rm -rf "$FIXTURE_DIR/two"
mkdir -p "$FIXTURE_DIR/two"
cp -R "$ROOT/examples/high-pass/." "$FIXTURE_DIR/two/"
rm -rf "$FIXTURE_DIR/two/saves"
sed 's/^title:.*/title: "The High Pass Two"/' "$ROOT/examples/high-pass/config.yaml" \
    > "$FIXTURE_DIR/two/config.yaml"
(
    cd "$ROOT"
    cargo run --quiet --locked -p oink-cli -- pack "$FIXTURE_DIR/two" --no-images \
        -o "$FIXTURE_DIR/test-game-two.oink"
)
FIXTURE1="$FIXTURE_DIR/test-game.oink"
FIXTURE2="$FIXTURE_DIR/test-game-two.oink"

# Build the tools image every time. Docker reuses unchanged layers and this
# guarantees that Containerfile.tests changes are applied.
TOOLS_IMAGE="oink-appimage-tools:${ARCH}-v1"
BASE_TOOLS="docker.io/library/debian:12-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c"
echo "==> building $TOOLS_IMAGE ($PLATFORM)"
"$DOCKER_BIN" build --platform "$PLATFORM" -t "$TOOLS_IMAGE" \
    --build-arg "BASE_IMAGE=$BASE_TOOLS" \
    -f "$SCRIPTS/Containerfile.tests" "$SCRIPTS"

# Pinned distro images. Arch Linux has no official arm64 Docker image, so it
# is skipped on aarch64 as allowed by the test rules.
DISTROS="debian11 alpine debian12 rocky9 fedora44"
if [ "$ARCH" = x86_64 ]; then
    DISTROS="$DISTROS arch"
fi
# Optional subset for local debugging, e.g. OINK_TEST_DISTROS="debian11".
[ -n "${OINK_TEST_DISTROS:-}" ] && DISTROS="$OINK_TEST_DISTROS"

distro_image() {
    case "$1" in
        debian11) echo "docker.io/library/debian:11@sha256:6f519a81440354a85eb592c5f32109ab80605f6b892455983a6f618bf87fabe9" ;;
        debian12) echo "docker.io/library/debian:12@sha256:b67460dbc208490b4a9bc304fbf64bdbba683ac535343686e2fe5639eeffd9e6" ;;
        rocky9) echo "docker.io/rockylinux/rockylinux:9@sha256:bb5755f96bec05ff26165e779ec843d7167544be9e50770508f307019a6d05c4" ;;
        fedora44) echo "docker.io/library/fedora:44@sha256:15da97ed9aa94dd3d92c3925eb89520f6c80e07ea7ee24cba848d1f8b6912b3e" ;;
        alpine) echo "docker.io/library/alpine:3.22@sha256:49340b346798875b5592e5d420241f2f9cfba5f47e62ebb1446a1b34734e898f" ;;
        arch) echo "docker.io/library/archlinux:base@sha256:2ae190ae22928877ca9c8c3b6f4843db3462597fea2c376958402e05715f731c" ;;
    esac
}

CURRENT_APP=""
CURRENT_TOOLS=""
cleanup_containers() {
    if [ -n "$CURRENT_APP" ]; then
        "$DOCKER_BIN" rm -f "$CURRENT_APP" >/dev/null 2>&1 || true
    fi
    if [ -n "$CURRENT_TOOLS" ]; then
        "$DOCKER_BIN" rm -f "$CURRENT_TOOLS" >/dev/null 2>&1 || true
    fi
    CURRENT_APP=""
    CURRENT_TOOLS=""
}
trap 'cleanup_containers' EXIT INT TERM

FAILED=0
SUMMARY="$RESULTS/summary.txt"
: > "$SUMMARY"

run_case() {
    distro="$1"
    mode="$2"
    image="$(distro_image "$distro")"
    CASE="$RESULTS/$distro/$mode"
    OUT="$CASE/out"
    rm -rf "$CASE"
    mkdir -p "$OUT" "$CASE/runtime" "$CASE/x11"
    chmod 0700 "$CASE/runtime"
    chmod 1777 "$CASE/x11"
    : > "$OUT/check.txt"
    echo "=== $distro / $mode ($image)"
    CURRENT_APP="oink-app-$distro-$mode-$$"
    CURRENT_TOOLS="oink-tools-$distro-$mode-$$"

    # Tools container: compositor/display server + session bus.
    set -- run -d --name "$CURRENT_TOOLS" --platform "$PLATFORM"
    [ -n "$USER_ARGS" ] && set -- "$@" $USER_ARGS
    set -- "$@" \
        -v "$SCRIPTS:/tests:ro" \
        -v "$OUT:/out" \
        -v "$CASE/runtime:/run/oink-test" \
        -e HOME=/tmp/tools-home \
        -e XDG_RUNTIME_DIR=/run/oink-test
    if [ "$mode" = x11 ]; then
        set -- "$@" -v "$CASE/x11:/tmp/.X11-unix"
    fi
    set -- "$@" "$TOOLS_IMAGE" sh /tests/test-tools-session.sh "$mode"
    "$DOCKER_BIN" "$@" >/dev/null || {
        echo "FAIL: could not start tools container for $distro/$mode" | tee -a "$OUT/check.txt"
        echo "FAIL $distro $mode" >> "$SUMMARY"
        FAILED=1
        cleanup_containers
        return
    }

    i=0
    while [ "$i" -lt 40 ] && [ ! -f "$OUT/tools.ready" ]; do
        i=$((i + 1))
        sleep 1
    done
    if [ ! -f "$OUT/tools.ready" ]; then
        "$DOCKER_BIN" logs "$CURRENT_TOOLS" > "$OUT/tools.log" 2>&1 || true
        echo "FAIL: tools did not become ready for $distro/$mode" | tee -a "$OUT/check.txt"
        echo "FAIL $distro $mode" >> "$SUMMARY"
        FAILED=1
        cleanup_containers
        return
    fi

    # App container: clean distro image, with only the AppImage and test tools.
    # Relax the container seccomp filter so WebKit's own bwrap sandbox can
    # create its nested namespaces; the browser sandbox is not disabled.
    set -- run -d --name "$CURRENT_APP" --platform "$PLATFORM"
    [ -n "$USER_ARGS" ] && set -- "$@" $USER_ARGS
    set -- "$@" --security-opt seccomp=unconfined \
        -v "$SCRIPTS:/tests:ro" \
        -v "$APPIMAGE:/app/oink.AppImage:ro" \
        -v "$FIXTURE1:/fixtures/test-game.oink:ro" \
        -v "$FIXTURE2:/fixtures/test-game-two.oink:ro" \
        -v "$OUT:/out" \
        -v "$CASE/runtime:/run/oink-test" \
        -e HOME=/tmp/oink-home \
        -e OUT=/out \
        -e "APPIMAGE=/app/oink.AppImage" \
        -e "GAME=/fixtures/test-game.oink"
    if [ "$mode" = x11 ]; then
        set -- "$@" -v "$CASE/x11:/tmp/.X11-unix"
    fi
    set -- "$@" "$image" sh /tests/test-app-session.sh "$mode"
    "$DOCKER_BIN" "$@" >/dev/null || {
        echo "FAIL: could not start app container for $distro/$mode" | tee -a "$OUT/check.txt"
        echo "FAIL $distro $mode" >> "$SUMMARY"
        FAILED=1
        cleanup_containers
        return
    }

    case_failed=0

    # Wait for the app and WebKit processes, inspect /proc maps and backend.
    if ! "$DOCKER_BIN" exec "$CURRENT_APP" sh /tests/test-inspect.sh "$mode" /out > "$OUT/inspect.log" 2>&1; then
        case_failed=1
        echo "FAIL: inspection failed for $distro/$mode" | tee -a "$OUT/check.txt"
        cat "$OUT/inspect.log" >&2 || true
    fi

    # Let the UI settle and take a non-blank screenshot.
    sleep 2
    if ! "$DOCKER_BIN" exec "$CURRENT_TOOLS" sh /tests/test-capture.sh "$mode" /out > "$OUT/capture.log" 2>&1; then
        case_failed=1
        echo "FAIL: screenshot failed for $distro/$mode" | tee -a "$OUT/check.txt"
        cat "$OUT/capture.log" >&2 || true
    fi

    if [ "$mode" = x11 ]; then
        # On the shelf: test the file dialog and the opener plugin.
        if ! "$DOCKER_BIN" exec "$CURRENT_TOOLS" sh /tests/test-x11-ui.sh /out > "$OUT/x11-ui.log" 2>&1; then
            case_failed=1
            echo "FAIL: X11 UI checks failed for $distro" | tee -a "$OUT/check.txt"
            cat "$OUT/x11-ui.log" >&2 || true
        fi
        # Arguments passed to second instances must be forwarded, and each
        # second instance must exit without starting another app process.
        if ! "$DOCKER_BIN" exec -e OUT=/out "$CURRENT_APP" \
                sh /tests/test-second-instance.sh x11 /fixtures/test-game.oink 1 \
                > "$OUT/second-1.log" 2>&1; then
            case_failed=1
            echo "FAIL: second instance with first game failed for $distro" | tee -a "$OUT/check.txt"
            cat "$OUT/second-1.log" >&2 || true
        fi
        if ! "$DOCKER_BIN" exec -e OUT=/out "$CURRENT_APP" \
                sh /tests/test-second-instance.sh x11 /fixtures/test-game-two.oink 2 \
                > "$OUT/second-2.log" 2>&1; then
            case_failed=1
            echo "FAIL: second instance with second game failed for $distro" | tee -a "$OUT/check.txt"
            cat "$OUT/second-2.log" >&2 || true
        fi
    else
        # Wayland started with the first game; a second instance tests the
        # single-instance path with the other game.
        if ! "$DOCKER_BIN" exec -e OUT=/out "$CURRENT_APP" \
                sh /tests/test-second-instance.sh wayland /fixtures/test-game-two.oink 2 \
                > "$OUT/second.log" 2>&1; then
            case_failed=1
            echo "FAIL: second instance failed for $distro" | tee -a "$OUT/check.txt"
            cat "$OUT/second.log" >&2 || true
        fi
    fi

    # Save container logs and a process listing before removing the container.
    "$DOCKER_BIN" logs "$CURRENT_APP" > "$OUT/container-app.log" 2>&1 || true
    "$DOCKER_BIN" logs "$CURRENT_TOOLS" > "$OUT/container-tools.log" 2>&1 || true
    "$DOCKER_BIN" exec "$CURRENT_APP" sh -c 'for p in /proc/[0-9]*; do [ -r "$p/exe" ] && echo "${p#/proc/} $(readlink "$p/exe" 2>/dev/null)"; done' \
        > "$OUT/processes.txt" 2>&1 || true
    touch "$OUT/tools.stop"
    sleep 1
    cleanup_containers

    if [ "$case_failed" -ne 0 ]; then
        echo "FAIL $distro $mode" >> "$SUMMARY"
        FAILED=1
        echo "  FAILED"
    else
        echo "PASS $distro $mode" >> "$SUMMARY"
        echo "  PASS"
    fi
}

for distro in $DISTROS; do
    for mode in $MODES; do
        run_case "$distro" "$mode"
    done
done
if [ "$ARCH" = aarch64 ]; then
    echo "SKIP arch: Arch Linux has no official arm64 Docker image"
fi

# Run once in the real graphical session when one exists on this Linux host.
if [ "$(uname -s)" = Linux ]; then
    case " $MODES " in
        *" wayland "*)
            if [ "$REAL_WAYLAND" = 1 ]; then
                echo "==> host real Wayland session test"
                if ! "$SCRIPTS/test-host-session.sh" wayland "$ARCH" "$RESULTS/host-wayland" >> "$SUMMARY" 2>&1; then
                    echo "FAIL host-wayland" >> "$SUMMARY"
                    FAILED=1
                else
                    echo "PASS host-wayland" >> "$SUMMARY"
                fi
            else
                echo "SKIP host-wayland: no real Wayland session in this environment" >> "$SUMMARY"
            fi
            ;;
    esac
    case " $MODES " in
        *" x11 "*)
            if [ "$REAL_X11" = 1 ]; then
                echo "==> host real X11 session test"
                if ! "$SCRIPTS/test-host-session.sh" x11 "$ARCH" "$RESULTS/host-x11" >> "$SUMMARY" 2>&1; then
                    echo "FAIL host-x11" >> "$SUMMARY"
                    FAILED=1
                else
                    echo "PASS host-x11" >> "$SUMMARY"
                fi
            elif [ "$REAL_WAYLAND" = 1 ]; then
                echo "SKIP host-x11: Wayland session detected; an X11 host test would use XWayland" >> "$SUMMARY"
            else
                echo "SKIP host-x11: no real X11 display in this environment" >> "$SUMMARY"
            fi
            ;;
    esac
else
    echo "SKIP host session test: not Linux (headless containers cover both display servers)" >> "$SUMMARY"
fi

echo
echo "=== Results ($RESULTS/summary.txt)"
cat "$SUMMARY"
exit "$FAILED"
