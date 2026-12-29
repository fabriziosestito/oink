#!/bin/sh
# Tests the static musl terminal binary on Debian 11 and Alpine.
# Usage: test-cli-static.sh <x86_64|aarch64> [docker]
set -eu

ARCH_IN="${1:?usage: test-cli-static.sh <x86_64|aarch64> [docker]}"
DOCKER_BIN="${2:-docker}"
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)"

case "$ARCH_IN" in
    x86_64|amd64) ARCH=x86_64; PLATFORM=linux/amd64 ;;
    aarch64|arm64) ARCH=aarch64; PLATFORM=linux/arm64 ;;
    *) echo "unsupported architecture '$ARCH_IN'; use x86_64 or aarch64" >&2; exit 2 ;;
esac

BIN="$ROOT/target/linux/$ARCH/oink-${ARCH}-musl"
test -x "$BIN" || { echo "error: missing $BIN; run make cli-static ARCH=$ARCH" >&2; exit 1; }
GAME="$ROOT/examples/high-pass"
RESULT_DIR="$ROOT/target/linux/$ARCH/test-results/static"
mkdir -p "$RESULT_DIR"

"$DOCKER_BIN" info >/dev/null 2>&1 || { echo "error: cannot talk to Docker ($DOCKER_BIN)" >&2; exit 1; }

echo "==> checking the binary is static"
{
    if command -v file >/dev/null 2>&1; then file "$BIN"; fi
    if command -v readelf >/dev/null 2>&1; then readelf -l "$BIN" | grep -E 'INTERP|Type:' || true; fi
    if command -v ldd >/dev/null 2>&1; then ldd "$BIN" 2>&1 || true; fi
} | tee "$RESULT_DIR/static-check.txt"
if command -v file >/dev/null 2>&1; then
    if file "$BIN" | grep -q 'dynamically linked'; then
        echo "error: file reports a dynamically linked binary" >&2
        exit 1
    fi
    if ! file "$BIN" | grep -Eq 'statically linked|static-pie linked'; then
        echo "error: file does not report a static binary" >&2
        exit 1
    fi
fi
if command -v readelf >/dev/null 2>&1 && readelf -l "$BIN" | grep -q 'INTERP'; then
    echo "error: the binary has an INTERP segment" >&2
    exit 1
fi
if command -v ldd >/dev/null 2>&1; then
    if ldd "$BIN" 2>&1 | grep -q '=>'; then
        echo "error: ldd reports dynamic dependencies" >&2
        exit 1
    fi
fi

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

status=0
for image in \
    "docker.io/library/debian:11@sha256:6f519a81440354a85eb592c5f32109ab80605f6b892455983a6f618bf87fabe9" \
    "docker.io/library/alpine:3.22@sha256:49340b346798875b5592e5d420241f2f9cfba5f47e62ebb1446a1b34734e898f"; do
    case "$image" in
        *debian*) name=debian11 ;;
        *alpine*) name=alpine ;;
    esac
    OUT="$RESULT_DIR/$name"
    mkdir -p "$OUT"
    echo "==> running the static binary on $image"
    # shellcheck disable=SC2086
    if ! "$DOCKER_BIN" run --rm --platform "$PLATFORM" $USER_ARGS \
        -v "$BIN:/oink:ro" \
        -v "$GAME:/game:ro" \
        -v "$OUT:/out" \
        "$image" \
        sh -c '/oink run /game --seed 7 --choices 1,1,1,1,1,1,1 > /out/run.txt 2> /out/run.err; rc=$?; echo "exit=$rc" > /out/exit.txt; ls -l /oink > /out/binary.txt 2>&1 || true; exit $rc'; then
        echo "error: the static binary failed on $image (see $OUT)" >&2
        status=1
    else
        test -s "$OUT/run.txt" || { echo "error: no output on $image" >&2; status=1; }
        echo "  exit=0, output in $OUT/run.txt"
    fi
done
exit $status
