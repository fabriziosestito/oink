#!/bin/sh
# Builds the terminal player as a static Linux musl binary.
# Usage: build-cli-static.sh <x86_64|aarch64>
set -eu

ARCH_IN="${1:?usage: build-cli-static.sh <x86_64|aarch64>}"
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)"

case "$ARCH_IN" in
    x86_64|amd64)
        ARCH=x86_64
        TARGET=x86_64-unknown-linux-musl
        ;;
    aarch64|arm64)
        ARCH=aarch64
        TARGET=aarch64-unknown-linux-musl
        ;;
    *)
        echo "unsupported architecture '$ARCH_IN'; use x86_64 or aarch64" >&2
        exit 2
        ;;
esac

HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
    x86_64|amd64) HOST_ARCH=x86_64 ;;
    aarch64|arm64) HOST_ARCH=aarch64 ;;
esac
if [ "$ARCH" != "$HOST_ARCH" ]; then
    echo "warning: building $ARCH on $HOST_ARCH is a cross build" >&2
fi

if command -v rustup >/dev/null 2>&1; then
    rustup target add "$TARGET" >/dev/null 2>&1 || true
fi

OUT_DIR="$ROOT/target/linux/$ARCH"
mkdir -p "$OUT_DIR"

# rust-lld links the self-contained musl target on both x86_64 and aarch64,
# including when the host is macOS.
echo "==> building oink-cli for $TARGET"
(
    cd "$ROOT"
    RUSTFLAGS="-C linker=rust-lld" cargo build --release --locked -p oink-cli --target "$TARGET"
)

OUT="$OUT_DIR/oink-${ARCH}-musl"
cp "$ROOT/target/$TARGET/release/oink" "$OUT"
chmod 0755 "$OUT"
echo "Static binary: $OUT"
