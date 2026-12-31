#!/bin/sh
# Builds target/appimage/oink-<arch>.AppImage. Run it with `make tauri-appimage`:
# it installs packages, so it needs a throwaway Arch Linux container.
set -eu

QUICK_SHARUN_REV=c9a0fbdfb101c89e5625fb3bb312d245fe75fbcd
TOOLS="https://raw.githubusercontent.com/pkgforge-dev/Anylinux-AppImages/$QUICK_SHARUN_REV/useful-tools"

cd "$(dirname "$0")/../../.."
OUT="$PWD/target/appimage"

# The container runs as root. Give the files back to the owner of the checkout.
OWNER="$(stat -c %u:%g Makefile)"
trap 'chown -f "$OWNER" target || :
    chown -Rf "$OWNER" "$OUT" players/tauri/gen players/tauri/ui/dice || :' EXIT

pacman -Syu --noconfirm --needed base-devel rust webkit2gtk-4.1 bubblewrap \
    xdg-dbus-proxy glib-networking hyphen-en patchelf strace wget xorg-server-xvfb
wget -q "$TOOLS/get-debloated-pkgs.sh" -O /tmp/get-debloated-pkgs
wget -q "$TOOLS/quick-sharun.sh" -O /tmp/quick-sharun
sh /tmp/get-debloated-pkgs --add-mesa --prefer-nano gtk3-mini webkit2gtk-4.1-mini

# custom-protocol makes Tauri serve the page from the binary, as `cargo tauri build` does.
export CARGO_TARGET_DIR=/tmp/oink-target
cargo build --release --locked --features tauri/custom-protocol \
    --manifest-path players/tauri/Cargo.toml

# The program name becomes the Wayland app ID, which must match oink.desktop.
install -Dm755 "$CARGO_TARGET_DIR/release/oink-tauri" /usr/bin/oink
install -Dm644 players/tauri/linux/oink.desktop -t /usr/share/applications
install -Dm644 "players/tauri/icons/128x128@2x.png" /usr/share/icons/hicolor/256x256/apps/oink.png

export APPDIR=/tmp/oink.AppDir
export DESKTOP=/usr/share/applications/oink.desktop
export ICON=/usr/share/icons/hicolor/256x256/apps/oink.png
export OUTPATH="$OUT"
export OUTNAME="oink-$(uname -m).AppImage"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' players/tauri/Cargo.toml | head -n 1)"
export VERSION
mkdir -p "$OUT"
# The packages are not pinned, so record which versions went into this build.
pacman -Q >"$OUT/packages.txt"
sh /tmp/quick-sharun /usr/bin/oink
# Without a GPU, WebKit's DMA-BUF renderer often leaves the window blank.
echo '[ -r /dev/dri/renderD128 ] || export WEBKIT_DISABLE_DMABUF_RENDERER=1' \
    >"$APPDIR/bin/webkit-dmabuf.hook"
sh /tmp/quick-sharun --make-appimage
