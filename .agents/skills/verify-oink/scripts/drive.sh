#!/usr/bin/env bash
# Drive the oink terminal player in a private tmux server, and keep evidence.
# Run it with no arguments for the command list. See ../SKILL.md.
set -euo pipefail
export LC_ALL=en_US.UTF-8

ROOT=$(cd "$(dirname "$0")/../../../.." && pwd -P)
BASE="$ROOT/target/verify-oink"
BIN="$ROOT/target/debug/oink"
BUNDLE_SRC=$(cd "$ROOT" && cd "${OINK_BUNDLE:-examples/high-pass}" && pwd -P)

usage() {
  cat <<'EOF'
drive.sh build                          build target/debug/oink
drive.sh start  <run> [oink run flags]  copy the bundle, open the full-screen player
drive.sh doctor <run>                   read-only: is this session worth driving?
drive.sh wait   <run> <text> [seconds]  wait until the screen shows the text (default 10)
drive.sh keys   <run> <key>...          send tmux key names: 1 Enter Down BSpace PPage Escape s
drive.sh click  <run> <text>            left-click the first place that shows the text
drive.sh screen <run>                   print the screen, save nothing
drive.sh snap   <run> <name>            save the screen as evidence (.txt and .ansi)
drive.sh exit   <run> [seconds]         wait for the player to exit, record its exit code
drive.sh slot   <run> <1|2|3>           copy the save file of that slot to the evidence
drive.sh plain  <run> <name> [flags]    run the transcript player, save stdout, stderr, exit code
drive.sh stop   <run>                   kill this session, delete its scratch, keep evidence
OINK_BUNDLE=<dir> drives another bundle (path from the repository root).
EOF
}

die() { echo "FAIL: $*" >&2; exit 1; }

cmd=${1:-}
[ -n "$cmd" ] || { usage; exit 2; }
shift

if [ "$cmd" = build ]; then
  cd "$ROOT" && exec cargo build -p oink-cli --target-dir "$ROOT/target"
fi

run=${1:-}
[[ "$run" =~ ^[A-Za-z0-9_-]+$ ]] || { usage >&2; die "give a run name of letters, digits, - or _"; }
shift

DIR="$BASE/$run"
SCRATCH="$DIR/scratch"
EVIDENCE="$DIR/evidence"
BUNDLE="$SCRATCH/$(basename "$BUNDLE_SRC")"

# A socket of its own: no user tmux server or configuration is touched.
tm() { tmux -L "oink-verify-$run" -f /dev/null "$@"; }
note() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*" >>"$EVIDENCE/actions.log"; }
alive() { tm has-session -t player 2>/dev/null; }
need() { alive || die "no session for run '$run': use start first"; }
dead() { [ "$(tm display-message -p -t player '#{pane_dead}')" = 1 ]; }
screen() { tm capture-pane -p -t player; }

# A fresh copy of the bundle without saves: the player writes saves/ beside it.
seed() {
  mkdir -p "$SCRATCH" "$EVIDENCE"
  if [ ! -d "$BUNDLE" ]; then
    cp -R "$BUNDLE_SRC" "$BUNDLE"
    rm -rf "$BUNDLE/saves"
  fi
}

case "$cmd" in
  start)
    [ -x "$BIN" ] || die "no binary: run drive.sh build"
    # A second start after the player exits keeps the bundle copy and its saves.
    if alive && ! dead; then die "run '$run' already has a live player: quit it, or use another name"; fi
    seed
    alive || tm new-session -d -s player -x 100 -y 40 -c "$SCRATCH" "sleep 600"
    tm set-option -g remain-on-exit on
    tm set-option -g status off
    tm set-option -s escape-time 0
    # Text pictures give the same screen everywhere. A caller's --images flag wins.
    images=(--images text)
    for arg in "$@"; do case "$arg" in --images*) images=() ;; esac; done
    tm respawn-pane -k -t player -- "$BIN" run "$BUNDLE" ${images[@]+"${images[@]}"} "$@"
    note "start: oink run $(basename "$BUNDLE") $*"
    note "revision: $(git -C "$ROOT" rev-parse --short HEAD) dirty files: $(git -C "$ROOT" status --porcelain | wc -l | tr -d ' ')"
    echo "started $run: $BUNDLE"
    ;;
  doctor)
    bad=0
    say() { echo "$1: $2"; [ "$1" = ok ] || bad=1; }
    if [ -x "$BIN" ]; then say ok "$("$BIN" --version)"; else say BAD "no binary at $BIN"; fi
    stale=$(find "$ROOT"/oink-* "$ROOT/players/assets" "$ROOT/Cargo.toml" "$ROOT/Cargo.lock" -type f -newer "$BIN" \
      \( -path '*/src/*' -o -path '*/assets/*' -o -name 'Cargo.*' \) 2>/dev/null | head -3)
    if [ -z "$stale" ]; then say ok "binary is newer than the sources"; else say BAD "binary is older than: $stale"; fi
    if ! alive; then
      say BAD "no tmux session for run '$run'"
    elif dead; then
      say BAD "the player exited with code $(tm display-message -p -t player '#{pane_dead_status}')"
    else
      pid=$(tm display-message -p -t player '#{pane_pid}')
      if ps -o command= -p "$pid" | grep -qF "$BIN run $BUNDLE"; then
        say ok "pid $pid runs our binary on our bundle copy"
      else
        say BAD "pid $pid is not our player"
      fi
      if screen | grep -q '[^[:space:]]'; then say ok "the player drew a screen"; else say BAD "the screen is blank"; fi
    fi
    exit $bad
    ;;
  wait)
    need
    text=${1:?text}; limit=$((${2:-10} * 10))
    for ((i = 0; i < limit; i++)); do
      screen | grep -qF -- "$text" && { note "saw: $text"; echo "saw: $text"; exit 0; }
      sleep 0.1
    done
    note "MISSING: $text"
    screen >&2
    die "the screen never showed: $text"
    ;;
  keys)
    need
    dead && die "the player already exited"
    tm send-keys -t player -- "$@"
    note "keys: $*"
    ;;
  click)
    need
    text=${1:?text}; row=0
    while IFS= read -r line; do
      row=$((row + 1))
      case "$line" in *"$text"*)
        before=${line%%"$text"*}; col=$((${#before} + 1))
        tm send-keys -t player -l "$(printf '\033[<0;%d;%dM\033[<0;%d;%dm' "$col" "$row" "$col" "$row")"
        note "click: $text (column $col, row $row)"
        exit 0 ;;
      esac
    done < <(screen)
    die "the screen does not show: $text"
    ;;
  screen) need; screen ;;
  snap)
    need
    name=${1:?name}
    n=$(printf '%02d' $(($(find "$EVIDENCE" -name '*.ansi' | wc -l) + 1)))
    screen >"$EVIDENCE/$n-$name.txt"
    tm capture-pane -p -e -t player >"$EVIDENCE/$n-$name.ansi"
    note "snap: $n-$name"
    echo "$EVIDENCE/$n-$name.txt"
    ;;
  exit)
    need
    limit=$((${1:-10} * 10))
    for ((i = 0; i < limit; i++)); do
      if dead; then
        code=$(tm display-message -p -t player '#{pane_dead_status}')
        note "exit code: $code"; echo "exit code: $code"; exit 0
      fi
      sleep 0.1
    done
    die "the player is still running"
    ;;
  slot)
    file="$BUNDLE/saves/slot-${1:?slot}.json"
    [ -s "$file" ] || die "no save file: $file"
    cp "$file" "$EVIDENCE/"
    note "slot $1: $(wc -c <"$file" | tr -d ' ') bytes"
    echo "$EVIDENCE/slot-$1.json"
    ;;
  plain)
    name=${1:?name}; shift
    [ -x "$BIN" ] || die "no binary: run drive.sh build"
    seed
    code=0
    "$BIN" run "$BUNDLE" --plain "$@" >"$EVIDENCE/$name.stdout" 2>"$EVIDENCE/$name.stderr" || code=$?
    echo "$code" >"$EVIDENCE/$name.exit"
    note "plain $name: oink run $(basename "$BUNDLE") --plain $* (exit code $code)"
    echo "exit code: $code, output: $EVIDENCE/$name.stdout"
    ;;
  stop)
    if alive; then
      socket=$(tm display-message -p -t player '#{socket_path}')
      tm kill-server
      rm -f "$socket"
    fi
    rm -rf "$SCRATCH"
    echo "stopped $run, evidence kept in $EVIDENCE"
    ;;
  *) usage >&2; exit 2 ;;
esac
