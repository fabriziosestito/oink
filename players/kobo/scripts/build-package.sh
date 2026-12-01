#!/bin/sh
# Build a KoboRoot.tgz that contains Cobalt together with the oink player.
#
#   players/kobo/scripts/build-package.sh [COBALT_DIR]
#
# A Cobalt app cannot be side-loaded on its own: the runtime only admits
# packages signed by the Cobalt release key, or applications compiled into the
# runtime. This script takes the second route. It copies the player into the
# Cobalt checkout as `apps/oink`, adds it to the package and to the launcher,
# and builds the archive the reader installs.
#
# The result is `target/kobo/KoboRoot.tgz` in this repository. Install it with
# `scripts/install-package.sh`, or with `make kobo-install VOLUME=<mount>`.
#
# Needs a C cross-compiler for ARM, because the TLS stack and the bundled
# SQLite library contain C. An ARM gcc or zig both work:
#
#   sudo apt-get install gcc-arm-linux-gnueabihf
#   or zig from https://ziglang.org/download/ on the PATH
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
oink_root=$(cd "$here/../.." && pwd)
cobalt=${1:-${COBALT_DIR:-$(cd "$oink_root/.." && pwd)/Cobalt}}
cobalt=$(cd "$cobalt" && pwd) || {
    echo "no Cobalt checkout at $cobalt" >&2
    exit 1
}

# The checkout pins Rust 1.85.1, and the oink engine's Ink runtime needs a
# newer compiler, so the build names one explicitly.
toolchain=${RUSTUP_TOOLCHAIN:-stable}

# The Cobalt command looks for these itself, and for zig by name. Finding one
# here turns a failure 40 seconds into the build into a sentence.
if ! command -v zig >/dev/null 2>&1; then
    found=""
    for candidate in \
        armv7-unknown-linux-musleabihf-gcc \
        armv7-linux-musleabihf-gcc \
        arm-linux-musleabihf-gcc \
        arm-linux-gnueabihf-gcc
    do
        if command -v "$candidate" >/dev/null 2>&1; then
            found=$candidate
            break
        fi
    done
    if [ -z "$found" ]; then
        echo "no ARM C cross-compiler found, and one is needed because the" >&2
        echo "network and database libraries contain C. Either:" >&2
        echo "  sudo apt-get install gcc-arm-linux-gnueabihf" >&2
        echo "  or put zig on the PATH: https://ziglang.org/download/" >&2
        exit 1
    fi
fi

echo "adding the player to $cobalt"
"$here/scripts/install-on-kobo.sh" "$cobalt" >/dev/null

out=$oink_root/target/kobo
mkdir -p "$out"

echo "building the package with Rust $toolchain (about a minute)"
( cd "$cobalt" && RUSTUP_TOOLCHAIN="$toolchain" \
    cargo run --quiet -p kobo-cli -- package --out "$out/KoboRoot.tgz" >/dev/null )

test -f "$out/KoboRoot.tgz" || {
    echo "the package was not written" >&2
    exit 1
}
echo "package: $out/KoboRoot.tgz ($(wc -c < "$out/KoboRoot.tgz" | tr -d ' ') bytes)"
echo
echo "install it with:"
echo "  $here/scripts/install-package.sh $out/KoboRoot.tgz [VOLUME]"
echo "or:"
echo "  make kobo-install VOLUME=/run/media/\$USER/KOBOeReader"
