#!/bin/sh
# Host driver for `make tauri-appimage`. Builds the AppImage in a pinned Arch
# Linux container. Works on Linux and on macOS with Docker Desktop.
set -eu

ARCH_IN="${1:?usage: build-appimage.sh <x86_64|aarch64> [docker]}"
DOCKER_BIN="${2:-docker}"
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)"
SCRIPTS="$ROOT/players/tauri/scripts"
VERSION="$("$SCRIPTS/version.sh")"

case "$ARCH_IN" in
    x86_64|amd64) ARCH=x86_64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) echo "unsupported architecture '$ARCH_IN'; use x86_64 or aarch64" >&2; exit 2 ;;
esac

# Pinned multi-platform Arch Linux base images. The official archlinux image
# has no arm64 variant; these digests come from ghcr.io/pkgforge-dev/archlinux.
BASE_AMD64="ghcr.io/pkgforge-dev/archlinux@sha256:94b79ad4de0729e88d4f0e3aeba2a05ce3993740663b11e03ec9c955c4fcda60"
BASE_ARM64="ghcr.io/pkgforge-dev/archlinux@sha256:31ed955504e2da86b5c97901ef05675390f82f35f7025da994447686e754cdc7"

# Pinned downloads. Keep these in step with Containerfile.appimage.
SHARUN_VERSION=3.12.2
APPIMAGETOOL_VERSION=0.7.2
QUICK_SHARUN_VERSION=78058876de5261c69bbf7f45f8f6d769d3ebd9d1
QUICK_SHARUN_URL="https://raw.githubusercontent.com/pkgforge-dev/Anylinux-AppImages/${QUICK_SHARUN_VERSION}/useful-tools/quick-sharun.sh"
QUICK_SHARUN_SHA256=42a8f55991c144a30b627ffe7036c177f45268c04b2d143923d2751b05bc2ecd
ANYLINUX_C_URL="https://raw.githubusercontent.com/pkgforge-dev/Anylinux-sharun/d9b1a02338b8427ecfbea4d097f3aedf6e137bc3/lib/anylinux.c"
ANYLINUX_C_SHA256=b08f1e8a2acab8769e238d98ec871f6dbe9b72052a8ae18b926590fa2d345062

case "$ARCH" in
    x86_64)
        PLATFORM=linux/amd64
        BASE_IMAGE="$BASE_AMD64"
        BASE_SHORT=94b79ad4
        TAURI_CLI_URL="https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.13.1/cargo-tauri-x86_64-unknown-linux-gnu.tgz"
        TAURI_CLI_SHA256=a7ce5f42f83c7c6d943b64497969a36d496ca7a10f5be1c4e231e4c29684a245
        URUNTIME_URL="https://github.com/VHSgunzo/uruntime/releases/download/v0.8.5/uruntime-appimage-x86_64"
        URUNTIME_SHA256=4811607d25adae95739ba270103a5abbcf4c6f7f5451d883435a3088bf8bd008
        ;;
    aarch64)
        PLATFORM=linux/arm64
        BASE_IMAGE="$BASE_ARM64"
        BASE_SHORT=31ed9555
        TAURI_CLI_URL="https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.13.1/cargo-tauri-aarch64-unknown-linux-gnu.tgz"
        TAURI_CLI_SHA256=2b90893a29fee1ea98a45220aac18fea5cd3ad3e01250269292942cf86a4e115
        URUNTIME_URL="https://github.com/VHSgunzo/uruntime/releases/download/v0.8.5/uruntime-appimage-aarch64"
        URUNTIME_SHA256=1920f751c2dadf869bb7c05d04bf74631948f9de424c2d0a4a54ada6a7237256
        ;;
esac

HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
    x86_64|amd64) HOST_ARCH=x86_64 ;;
    aarch64|arm64) HOST_ARCH=aarch64 ;;
esac
if [ "$ARCH" != "$HOST_ARCH" ]; then
    echo "warning: building $ARCH on $HOST_ARCH uses emulation and is slow" >&2
fi

"$DOCKER_BIN" info >/dev/null 2>&1 || {
    echo "error: cannot talk to Docker ($DOCKER_BIN). Is Docker running?" >&2
    exit 1
}

# Build the image every time. Docker reuses unchanged layers, so this is
# cheap on repeat runs and always applies Containerfile or pin changes.
IMAGE_TAG="oink-tauri-appimage:${ARCH}-${BASE_SHORT}"
echo "==> building $IMAGE_TAG ($PLATFORM)"
"$DOCKER_BIN" build --platform "$PLATFORM" \
    -t "$IMAGE_TAG" \
    --build-arg "BASE_IMAGE=$BASE_IMAGE" \
    --build-arg "TAURI_CLI_URL=$TAURI_CLI_URL" \
    --build-arg "TAURI_CLI_SHA256=$TAURI_CLI_SHA256" \
    --build-arg "QUICK_SHARUN_URL=$QUICK_SHARUN_URL" \
    --build-arg "QUICK_SHARUN_SHA256=$QUICK_SHARUN_SHA256" \
    --build-arg "URUNTIME_URL=$URUNTIME_URL" \
    --build-arg "URUNTIME_SHA256=$URUNTIME_SHA256" \
    --build-arg "ANYLINUX_C_URL=$ANYLINUX_C_URL" \
    --build-arg "ANYLINUX_C_SHA256=$ANYLINUX_C_SHA256" \
    -f "$ROOT/players/tauri/scripts/Containerfile.appimage" \
    "$ROOT/players/tauri/scripts"

OUT_DIR="$ROOT/target/linux/$ARCH"
mkdir -p "$OUT_DIR"

# Run as the host user so generated files in the workspace are not owned by
# root. Cargo's cache and target directory stay inside the ignored target dir.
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

echo "==> building the $ARCH AppImage in $IMAGE_TAG"
# shellcheck disable=SC2086
"$DOCKER_BIN" run --rm \
    --platform "$PLATFORM" \
    $USER_ARGS \
    -v "$ROOT:/work" \
    -e "HOME=/tmp/oink-home" \
    -e "CARGO_HOME=/work/target/linux/$ARCH/.cargo" \
    -e "CARGO_TARGET_DIR=/work/target/linux/$ARCH/.tauri-target" \
    -e "REPO=/work" \
    -e "OUT=/work/target/linux/$ARCH" \
    "$IMAGE_TAG" \
    sh /work/players/tauri/scripts/build-appimage-container.sh "$ARCH"

APPIMAGE="$OUT_DIR/oink-${VERSION}-${ARCH}.AppImage"
test -f "$APPIMAGE" || { echo "error: expected AppImage not found: $APPIMAGE" >&2; exit 1; }
echo "$APPIMAGE"
