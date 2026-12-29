#!/bin/sh
# Runs inside the Arch Linux build container. Builds the Tauri release binary
# and packs it with quick-sharun into a self-contained AppImage.
set -eu

ARCH="${1:?usage: build-appimage-container.sh <x86_64|aarch64>}"
case "$ARCH" in
    x86_64) APPIMAGE_ARCH=x86_64 ;;
    aarch64) APPIMAGE_ARCH=aarch64 ;;
    *) echo "unsupported architecture: $ARCH" >&2; exit 2 ;;
esac

REPO="${REPO:-/work}"
OUT="${OUT:?OUT must name the output directory inside the container}"
BUILD="${BUILD:-/tmp/oink-appimage-build}"
VERSION="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$REPO/players/tauri/tauri.conf.json" | head -n 1)"
test -n "$VERSION" || { echo "cannot read version from tauri.conf.json" >&2; exit 1; }

APPDIR="$BUILD/oink.AppDir"
rm -rf "$BUILD"
mkdir -p "$APPDIR" "$OUT" "$HOME"
# appimagetool writes the environment/update sections into the runtime file,
# so give it a writable copy of the checksum-verified pinned runtime.
cp /opt/oink/uruntime "$BUILD/uruntime"
chmod 0755 "$BUILD/uruntime"
RUNTIME="$BUILD/uruntime"

# Build the release binary with the pinned Tauri CLI. --no-bundle skips
# Tauri's linuxdeploy AppImage, which uses the system glibc.
cd "$REPO/players/tauri"
cargo tauri build --no-bundle -- --locked

BIN="${CARGO_TARGET_DIR:-$REPO/target}/release/oink-tauri"
test -x "$BIN" || { echo "missing release binary: $BIN" >&2; exit 1; }
# Tauri names the Cargo binary after the package (oink-tauri). Use the
# product name "oink" in the AppDir so the executable name, the Wayland
# app_id, and oink.desktop all agree.
cp "$BIN" "$BUILD/oink"
chmod 0755 "$BUILD/oink"
BIN="$BUILD/oink"

# The Wayland app_id of Tauri on Linux is the program name, "oink". Keep the
# desktop file name and StartupWMClass equal to it so the compositor matches
# the window to the icon.
cat > "$APPDIR/oink.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=oink
Comment=Play gamebooks as a book
Exec=oink %F
Icon=oink
Terminal=false
Categories=Game;
MimeType=application/x-oink;
StartupWMClass=oink
EOF

cp "$REPO/players/tauri/icons/128x128@2x.png" "$APPDIR/oink.png"
cp "$APPDIR/oink.png" "$APPDIR/.DirIcon"

# quick-sharun reads its deployment settings from the environment.
# RUNTIME points appimagetool at the pinned static uruntime instead of
# downloading one. GDK_BACKEND is deliberately not set, and the
# wayland-is-broken hook is deliberately not enabled.
export APPDIR
export ARCH="$APPIMAGE_ARCH"
export APPIMAGE_ARCH="$APPIMAGE_ARCH"
export OUTPATH="$OUT"
export OUTNAME="oink-${VERSION}-${ARCH}.AppImage"
export MAIN_BIN=oink
export RUNTIME="$BUILD/uruntime"
export TMPDIR=/tmp/oink-appimage-tmp
export XDG_RUNTIME_DIR=/tmp/oink-appimage-run
export USER=oink
export I_WANT_FAT_APPIMAGE=1
export DEPLOY_GTK=1
export DEPLOY_WEBKIT2GTK=1
export DEPLOY_OPENGL=1
export DEPLOY_VULKAN=1
export DEPLOY_GSTREAMER=1
# A faster DwarFS setting than the default level 22; the image is a little
# larger and builds in a fraction of the time.
export DWARFS_COMP="zstd:level=9 -S25 -B2"
mkdir -p "$TMPDIR" "$XDG_RUNTIME_DIR"
chmod 0700 "$XDG_RUNTIME_DIR"

# quick-sharun runs the application under xvfb-run for a few seconds to
# discover dlopen()ed libraries. It does not keep the window.
# Deploy first, replace anylinux.so with our version that also removes
# bundle-only variables from host programs, then pack.
sh /opt/oink/quick-sharun.sh "$BIN"

# gdk-pixbuf on Arch has its common formats built in and ships only optional
# external loaders. Bundle the WebP loader, generate a relocatable cache, and
# point gdk-pixbuf at the cache through an AppRun hook.
gdk_dir="$APPDIR/lib/gdk-pixbuf-2.0/2.10.0"
gdk_loader=/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders/libpixbufloader-webp.so
mkdir -p "$gdk_dir/loaders"
cp "$gdk_loader" "$gdk_dir/loaders/"
gdk-pixbuf-query-loaders "$gdk_loader" \
    | sed "s|/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders|@APPDIR@/lib/gdk-pixbuf-2.0/2.10.0/loaders|g" \
    > "$gdk_dir/loaders.cache.in"
cat > "$APPDIR/bin/10-gdk-pixbuf.hook" <<'EOF'
_gdk_cache="${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/oink-gdk-pixbuf-loaders.cache"
mkdir -p "${_gdk_cache%/*}" 2>/dev/null || true
sed "s|@APPDIR@|$APPDIR|g" "$APPDIR/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache.in" > "$_gdk_cache" 2>/dev/null || true
export GDK_PIXBUF_MODULE_FILE="$_gdk_cache"
export GDK_PIXBUF_MODULEDIR="$APPDIR/lib/gdk-pixbuf-2.0/2.10.0/loaders"
EOF
chmod 0755 "$APPDIR/bin/10-gdk-pixbuf.hook"

test -f "$APPDIR/lib/sharun-preload/anylinux.so" || {
    echo "error: quick-sharun did not deploy anylinux.so" >&2
    exit 1
}
rm -f "$APPDIR/lib/sharun-preload/anylinux.so"
install -m 0755 /opt/oink/anylinux.so "$APPDIR/lib/sharun-preload/anylinux.so"

sh /opt/oink/quick-sharun.sh --make-appimage

test -x "$OUT/$OUTNAME"
echo "$OUT/$OUTNAME"
