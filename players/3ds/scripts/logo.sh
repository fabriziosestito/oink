#!/bin/sh
# Converts the mascot logo to a tex3ds texture for the romfs, which the
# startup splash imports before the story loads. Runs on the host with
# tex3ds from devkitPro on the PATH. Invoked by `make 3ds-logo` from the
# repository root.
set -e
tex3ds -f rgba5551 -o players/3ds/romfs/logo.t3x assets/logo.png
ls -l players/3ds/romfs/logo.t3x
