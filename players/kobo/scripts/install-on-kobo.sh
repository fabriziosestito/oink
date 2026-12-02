#!/bin/sh
# Put the oink player into a Cobalt checkout, so a reader can run it.
#
#   players/kobo/scripts/install-on-kobo.sh [COBALT_DIR]
#
# Cobalt apps are not side-loaded from a file. The runtime admits an
# application from `apps/<id>` only when its manifest and binary carry the
# Cobalt release signature, and a copy built on this machine has none. The two
# ways in are the Store (a pull request to BandarLabs/Cobalt) and the runtime's
# own build, where an application is compiled into the package as a built-in.
# This script does the second, against a Cobalt checkout:
#
#   1. copies this crate to `<COBALT>/apps/oink`, the path a Store app uses,
#      with the dependency paths rewritten and its own `[workspace]` removed,
#   2. copies the shared dice photos to `<COBALT>/apps/assets/dice`, because
#      the copied app embeds them at build time,
#   3. adds it to the Cobalt workspace,
#   4. adds `kobo-oink` to the binaries `kobo package` and `kobo deploy` ship,
#   5. adds oink to the launcher's table of built-in applications.
#
# It is idempotent: the copy is refreshed and an edit already present is left
# alone. The checkout changes are ordinary working-tree changes, so
# `git -C <COBALT> checkout -- .` undoes them.
#
# After it runs, build the package for the reader:
#
#   rustup target add armv7-unknown-linux-musleabihf
#   RUSTUP_TOOLCHAIN=stable cargo run -p kobo-cli -- package --out KoboRoot.tgz
#
# A C cross-compiler is needed because `ring` and the bundled SQLite library
# contain C. Either an ARM gcc (`sudo apt-get install gcc-arm-linux-gnueabihf`)
# or zig, which the CLI finds by itself (`winget install zig.zig`, or a tarball
# from https://ziglang.org/download/ put on PATH).
#
# `RUSTUP_TOOLCHAIN=stable` is required: the Cobalt checkout pins 1.85.1, and
# bladeink, which the oink engine uses, needs a compiler newer than that.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
oink_root=$(cd "$here/../.." && pwd)
cobalt=${1:-$(cd "$oink_root/.." && pwd)/Cobalt}

# A path that starts with a dash would reach `cd` as an option, so the check
# below would look at a different directory than the one the script uses.
case $cobalt in
    -*) echo "no Cobalt checkout at $cobalt" >&2
        echo "usage: install-on-kobo.sh [COBALT_DIR]" >&2
        exit 1 ;;
esac

# A Cobalt checkout holds these files, and the script edits all three.
# Requiring them keeps a wrong directory away from the copies and edits below.
test -f "$cobalt/Cargo.toml" \
    && test -f "$cobalt/crates/kobo-cli/src/main.rs" \
    && test -f "$cobalt/crates/kobod/src/app_store.rs" || {
    echo "no Cobalt checkout at $cobalt" >&2
    echo "usage: install-on-kobo.sh [COBALT_DIR]" >&2
    exit 1
}
cobalt=$(cd "$cobalt" && pwd)

# 1. Copy the crate where a Cobalt app lives.
app=$cobalt/apps/oink
rm -rf "$app"
mkdir -p "$app"
cp "$here/Cargo.toml" "$here/cobalt-app.json" "$app/"
cp -r "$here/src" "$app/src"
cp -r "$here/assets" "$app/assets"
cp "$here/README.md" "$app/README.md"

# 2. Copy the shared dice photos beside the app.
#
# The copied source embeds `players/assets/dice` with `include_bytes!`, one
# level up from the crate. This copy gives that path a folder during the
# build. The compiled `kobo-oink` carries the photos, so the reader needs no
# loose picture files. The terminal player embeds the same source folder.
assets=$cobalt/apps/assets
mkdir -p "$assets"
rm -rf "$assets/dice"
cp -r "$oink_root/players/assets/dice" "$assets/dice"
echo "copied the dice photos to $assets/dice"

python3 - "$app" "$oink_root" <<'PY'
import pathlib
import sys

app = pathlib.Path(sys.argv[1])
oink = pathlib.Path(sys.argv[2])
manifest = app / "Cargo.toml"
text = manifest.read_text()

# A workspace member cannot also be a workspace root.
text = text.replace("\n[workspace]\n", "\n")
# From `<COBALT>/apps/oink`: the SDK crates are two levels up, the oink crates
# are beside the Cobalt checkout.
def relative(target):
    return pathlib.Path(
        *[".."] * 0
    ).joinpath(target).as_posix()

paths = {
    "../../../Cobalt/crates/kobo-sdk": "../../crates/kobo-sdk",
    "../../../Cobalt/crates/kobo-ui": "../../crates/kobo-ui",
    "../../../Cobalt/crates/kobo-image": "../../crates/kobo-image",
    "../../oink-core": pathlib.Path(oink, "oink-core").relative_to(app, walk_up=True).as_posix(),
    "../../oink-bundle": pathlib.Path(oink, "oink-bundle").relative_to(app, walk_up=True).as_posix(),
    "../../oink-ui": pathlib.Path(oink, "oink-ui").relative_to(app, walk_up=True).as_posix(),
}
for old, new in paths.items():
    text = text.replace(f'path = "{old}"', f'path = "{new}"')
manifest.write_text(text)
print(f"copied the player to {app}")
PY

# 3. The workspace and the package.
python3 - "$cobalt" <<'PY'
import pathlib
import sys

cobalt = pathlib.Path(sys.argv[1])

def edit(path, change, done):
    text = path.read_text()
    updated = change(text)
    if updated == text:
        print(f"already done {path}")
    else:
        path.write_text(updated)
        print(f"changed {path}")
    if done not in updated:
        raise SystemExit(f"the edit to {path} did not take")

def add_member(text):
    if '"apps/oink"' in text:
        return text
    marker = "members = [\n"
    return text.replace(marker, marker + '    "apps/oink",\n', 1)
edit(cobalt / "Cargo.toml", add_member, '"apps/oink"')

def add_package(text):
    if '"kobo-oink"' in text:
        return text
    anchor = '    ("kobo-store", None),\n'
    return text.replace(anchor, anchor + '    ("kobo-oink", None),\n', 1)
edit(cobalt / "crates/kobo-cli/src/main.rs", add_package, '"kobo-oink", None')

def add_builtin(text):
    if 'id: "oink"' in text:
        return text
    anchor = "const MANAGED_BUILTINS: &[BuiltinApp] = &[\n"
    entry = (
        "    BuiltinApp {\n"
        '        id: "oink",\n'
        '        title: "oink",\n'
        '        label: "oink",\n'
        '        summary: "Play gamebook bundles: the demo, checks, panels, saves.",\n'
        '        version: "0.1.0",\n'
        "        glyph: Glyph::Book,\n"
        "        capabilities: &[],\n"
        "    },\n"
    )
    return text.replace(anchor, anchor + entry, 1)
edit(cobalt / "crates/kobod/src/app_store.rs", add_builtin, 'id: "oink"')
PY

echo
echo "Next, build the package for the reader:"
echo
echo "  rustup target add armv7-unknown-linux-musleabihf"
echo "  cd $cobalt"
echo "  RUSTUP_TOOLCHAIN=stable cargo run -p kobo-cli -- package --out KoboRoot.tgz"
echo
echo "Then copy KoboRoot.tgz to .kobo on the reader over USB, eject, and"
echo "restart. Open oink from the launcher, and push bundles with:"
echo
echo "  $here/scripts/push.sh game.oink <address>"
echo
echo "A reader already set up over Wi-Fi can be updated without USB instead:"
echo
echo "  RUSTUP_TOOLCHAIN=stable kobo build --device"
echo "  RUSTUP_TOOLCHAIN=stable kobo deploy --device <address>"
echo
echo "Undo the checkout changes with: git -C $cobalt checkout -- ."
