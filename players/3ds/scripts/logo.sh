#!/bin/sh
# Converts the mascot logo to a tex3ds texture for the romfs, which the
# startup splash imports before the story loads. Runs on the host with
# tex3ds from devkitPro on the PATH. Invoked by `make 3ds-logo` from the
# repository root.
set -e
. "$(dirname "$0")/tex3ds.sh"
tex3ds_convert assets/logo.png players/3ds/romfs/logo.t3x
ls -l players/3ds/romfs/logo.t3x
