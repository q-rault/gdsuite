#!/bin/bash
# Usage: check.sh <command> [arguments]
#
#   build [test]       compile the editor once (release), like open.sh does.
#                      `test`: the build that runs without a window
#   unit               unit tests of the host and of the kept imports
#   lint               Clippy on the host, for the build that users run and for the
#                      test build, counting warnings in our code
#   e2e [-j N] [mode…] end-to-end tests, N at a time (all modes). Without -j,
#                      three for four cores. `features`: the modes that share the
#                      tests of tests/features/
#   e2e --failed       only the modes that did not pass on their last run
#   e2e --changed      only the modes named after a file this branch changed
#   e2e --part N/OF    one part of all modes, for several computers
#   e2e --isolated …   the slow way: each check imports its project from scratch, and
#                      the modes wait fixed times. The reference before a release
#   e2e --shuffle N …  in another order, the same for the same number. Without it,
#                      the longest modes of the last run start first
#   e2e --window …     the same in real windows, with the build that users run:
#                      the reference before a release
#   session open [project [scene]]   an editor without a window, on a copy of
#                      the project (default: the platformer). Prints its name
#   session do NAME command…         drive it: see AGENTS.md
#   session close NAME | session list
#   layout             visit the interface at three window sizes, without a
#                      window: what is cut, covered or out of reach. The
#                      known problems are in tests/layout-known.json
#   report KNOWN LOGS [N/OF]   the modes that failed, in Markdown, against those
#                      that KNOWN lists as not passing: tests/linux-known.txt
#   demo mode…         record the GIFs of docs/demos for these modes
#   godot              what we have of Godot's editor: godot-tools.toml against
#                      its list, and docs/couverture.md
#   leftovers          list the editor and Godot processes the tests left
#   all                build, unit, lint, godot, layout, then every end-to-end test
#
# Each command prints a short summary and keeps the full logs in
# .build/check/, so a failure can be read without running it again.
# Environment: WORKBENCH_PLATFORMER (the godot-demo-projects 3d/platformer
# directory, for e2e, demo and session), GODOT_APP, WORKBENCH_CACHE,
# WORKBENCH_SESSION_IDLE (seconds after which an unused session ends: 900),
# WORKBENCH_PATIENCE (multiplies the time limits of the end-to-end tests, for a
# computer without a graphics card: a whole number, 1 by default), WORKBENCH_PICTURES=1
# (a mode that fails leaves <mode>-pictures/, with the last look of its editor),
# WORKBENCH_STEP=prebuilt (the build is there: do not compile).
set -eu
editor=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$editor/tools/system.sh"
cache=${WORKBENCH_CACHE:-"$editor/.build"}
logs="$cache/check"
platformer=${WORKBENCH_PLATFORMER:-"$HOME/Projects/gdanalyzer-corpus/godot-demo-projects/3d/platformer"}
# The end-to-end tests have a HOME of their own.
export WORKBENCH_PLATFORMER=$platformer
export GODOT_APP=${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}
export GDSUITE_BIN=${GDSUITE_BIN:-$(command -v gdsuite || printf '%s/.cargo/bin/gdsuite' "$HOME")}
# Its output goes to the logs, where colours, as on CI, would hide the warnings and the errors.
export CARGO_TERM_COLOR=never
# On Linux they would lead the tests out of the HOME they are given.
unset XDG_DATA_HOME XDG_STATE_HOME XDG_CONFIG_HOME XDG_CACHE_HOME
# 0 would remove the limits. Four digits at most: a longer number wraps around.
WORKBENCH_PATIENCE=${WORKBENCH_PATIENCE:-1}
case "$WORKBENCH_PATIENCE" in
  0*|*[!0-9]*|?????*) echo "check.sh: WORKBENCH_PATIENCE is a whole number from 1 to 9999, not '$WORKBENCH_PATIENCE'" >&2; exit 2 ;;
esac
export WORKBENCH_PATIENCE
mkdir -p "$logs"

# Every mode platformer.sh knows, read from its usage line, plus the default, and those of the scripts.
all_modes() {
  printf 'inspector session agent '
  python3 -B "$editor/tools/features.py" | tr -d '\r\n'
  printf ' '
  sed -n 2p "$editor/tests/platformer.sh" | sed 's/.*\[\(.*\)\]/\1/' | tr '|' ' '
}

# These measure their own speed: they run alone, after the others.
alone="script"

# The build that users run, or `build test`: the one that runs without a window.
build() {
  local name=build test=
  [ "${WORKBENCH_STEP:-}" != prebuilt ] || return 0
  if [ "${1:-}" = test ]; then name=build-test test=--test; fi
  if WORKBENCH_STEP=build "$editor/open.sh" $test --start > "$logs/$name.log" 2>&1; then
    echo "$name ok"
  else
    # Compiler errors first; otherwise the end of the log (Godot, rsync…).
    grep -A 12 '^error' "$logs/$name.log" | head -n 40 || true
    grep -q '^error' "$logs/$name.log" || tail -n 30 "$logs/$name.log"
    echo "$name FAILED (log: $logs/$name.log)"
    return 1
  fi
}

# What unit and lint compile, without the editor itself.
sources() {
  WORKBENCH_STEP=sources "$editor/open.sh" --start > "$logs/sources.log" 2>&1 || {
    tail -n 30 "$logs/sources.log"; echo "sources FAILED (log: $logs/sources.log)"; return 1;
  }
}

cargo_host() {
  CARGO_TARGET_DIR="$cache/target" cargo "$@" --locked --release \
    --manifest-path "$cache/build/host/Cargo.toml"
}

unit() {
  local test
  sources || return 1
  if ! CARGO_TARGET_DIR="$cache/target" cargo test --locked --release -p shared -p kept-import \
    --manifest-path "$cache/build/Cargo.toml" > "$logs/unit-shared.log" 2>&1 ||
    ! CARGO_TARGET_DIR="$cache/target" cargo build --locked --release -p kept-import \
    --manifest-path "$cache/build/Cargo.toml" >> "$logs/unit-shared.log" 2>&1; then
    tail -n 30 "$logs/unit-shared.log"
    echo "unit FAILED (log: $logs/unit-shared.log)"
    return 1
  fi
  # The tests of tools/check_import.py run it.
  export WORKBENCH_KEPT_IMPORT="$cache/target/release/kept-import$exe"
  for test in e2e_modes e2e_tools check seed_build open unnamed_controls e2e_report; do
    if ! python3 -B "$editor/tests/${test}_test.py" > "$logs/unit-$test.log" 2>&1; then
      tail -n 30 "$logs/unit-$test.log"
      echo "unit FAILED (log: $logs/unit-$test.log)"
      return 1
    fi
  done
  if cargo_host test > "$logs/unit.log" 2>&1; then
    echo "unit ok: $(grep '^test result' "$logs/unit.log" | head -n 1)"
  else
    grep -E '^(---- |failures:|thread .* panicked|error)' "$logs/unit.log" | head -n 30
    echo "unit FAILED (log: $logs/unit.log)"
    return 1
  fi
}

# Both builds: each has code that the other one leaves out.
lint() {
  python3 -B "$editor/tools/unnamed_controls.py" check || return 1
  sources || return 1
  lint_build lint && lint_build lint-test --features testing
}

lint_build() {
  local name=$1 log="$logs/$1.log" count ours
  shift
  if ! cargo_host clippy "$@" --no-deps --all-targets > "$log" 2>&1; then
    grep -A 8 '^error' "$log" | head -n 40
    echo "$name FAILED (log: $log)"
    return 1
  fi
  # The warnings of GDSuite's crates belong to its own checks.
  count=$(grep -c '^warning: ' "$log" | tr -d ' ' || true)
  ours=$(grep -A 3 '^warning: ' "$log" | grep -c -- '--> \(src\|host\|engine\|shared\)[/\]' || true)
  if [ "$ours" -gt 0 ]; then
    grep -B 1 -A 6 -- '--> \(src\|host\|engine\|shared\)[/\]' "$log" | head -n 60
    echo "$name: $ours warnings in the editor (log: $log)"
    return 1
  fi
  echo "$name ok (0 warnings in the editor, $count in total)"
}

# One end-to-end mode, in its own process group and home directory.
# Writes <mode>.log and <mode>.result.
run_mode() {
  local mode=$1 home="$logs/home-$1" limit=120 began dock times pictures script
  dock="$(cd "$logs" && pwd)/$mode.dock"
  # Each part of the mode leaves a file here when it ends: see tools/e2e_times.py.
  times="$(cd "$logs" && pwd)/$mode.times"
  case "$mode" in session|agent) script=$mode ;; features-*) script=features ;; *) script= ;; esac
  if [ -n "$script" ]; then
    set -- python3 -B "$editor/tests/$script.py" "$mode"
  else
    set -- "$editor/tests/platformer.sh" "$platformer" "$mode"
  fi
  # This one opens the project several times before its test.
  [ "$mode" = reopen ] && limit=240
  limit=$((limit * WORKBENCH_PATIENCE))
  rm -rf "$home" && mkdir -p "$home"
  [ -n "${WORKBENCH_ISOLATED:-}" ] || python3 -B "$editor/tools/kept_shaders.py" give "$cache/shaders-tests" "$home" || true
  rm -f "$logs/$mode.editor.log" "$dock"
  rm -rf "$times" && mkdir "$times" && : > "$times/start"
  pictures="$(cd "$logs" && pwd)/$mode-pictures"
  rm -rf "$pictures"
  if [ -n "${WORKBENCH_PICTURES:-}" ]; then mkdir "$pictures"; else pictures=; fi
  began=$(date +%s)
  set +e
  HOME="$home" APPDATA="$home/AppData/Roaming" LOCALAPPDATA="$home/AppData/Local" WORKBENCH_STEP=prebuilt WORKBENCH_DOCK_REPORT="$dock" WORKBENCH_TIMES="$times" WORKBENCH_PICTURES="$pictures" WORKBENCH_LOG="$logs/$mode.editor.log" perl -e '
    my $limit = shift;
    my $pid = fork;
    if (!$pid) { setpgrp(0, 0); exec @ARGV; exit 127 }
    $SIG{ALRM} = sub { kill "TERM", -$pid; sleep 3; kill "KILL", -$pid; exit 124 };
    alarm $limit;
    waitpid($pid, 0);
    my $code = $? >> 8;
    alarm 0;
    # Whatever the test left open belongs to its group.
    kill "TERM", -$pid;
    exit $code;
  ' "$limit" "$@" > "$logs/$mode.log" 2>&1
  code=$?
  set -e
  : > "$times/end"
  # A script may stop early and still end with 0: see `passed` in platformer.sh.
  if [ "$code" = 0 ] && ! grep -qx 'MODE PASSED' "$logs/$mode.log"; then
    echo "FAIL the test stopped before its end" >> "$logs/$mode.log"
    code=1
  fi
  # See shared::DOCK_REPORT: the user may be typing, so no mode passes with it.
  if [ -s "$dock" ]; then
    sed 's/^/FAIL /' "$dock" >> "$logs/$mode.log"
    [ "$code" != 0 ] || code=1
  fi
  rm -f "$dock"
  if [ "$code" = 0 ] && [ -n "$pictures" ]; then rm -rf "$pictures"; fi
  # Only now: a mode that did not pass may have stopped Godot in the middle of a shader.
  if [ "$code" = 0 ] && [ -z "${WORKBENCH_ISOLATED:-}" ]; then
    python3 -B "$editor/tools/kept_shaders.py" take "$cache/shaders-tests" "$home" || true
  fi
  rm -rf "$home"
  warnings=$(grep -c 'WARNING\|ERROR' "$logs/$mode.log" || true)
  printf '%s exit=%s warn=%s %ss\n' "$mode" "$code" "$warnings" "$(( $(date +%s) - began ))" > "$logs/$mode.result"
}

e2e() {
  shuffle=
  # A mode is an editor, a Godot and their checks, which often wait for each other.
  jobs=$(python3 -c 'import os; print(max(2, (os.cpu_count() or 4) * 3 // 4))')
  # The modes read this one.
  export WORKBENCH_HEADLESS=1
  while :; do
    case "${1:-}" in
      -j) jobs=$2; shift 2 ;;
      --window) WORKBENCH_HEADLESS=; shift ;;
      --isolated) export WORKBENCH_ISOLATED=1; shift ;;
      --shuffle) shuffle=$2; shift 2 ;;
      *) break ;;
    esac
  done
  case "${1:-}" in
    --failed|--changed)
      if [ "$1" = --failed ]; then set -- failed "$logs"; else set -- changed; fi
      picked=$(python3 -B "$editor/tools/e2e_modes.py" "$@" $(all_modes)) || return 1
      [ -n "$picked" ] || { echo "e2e: no mode to run ($1)"; return 0; }
      set -- $picked
      echo "e2e: $# modes:" "$@"
      ;;
    --part)
      picked=$(python3 -B "$editor/tools/e2e_modes.py" part "${2:-}" $(all_modes)) || return 2
      set -- $picked
      ;;
    -*) echo "e2e: unknown option $1" >&2; return 2 ;;
  esac
  [ "$#" -gt 0 ] || set -- $(all_modes)
  # One word for the modes that share the readable tests.
  case " $* " in *" features "*) set -- $(printf '%s\n' "$@" | grep -vx features) $(python3 -B "$editor/tools/features.py" | tr -d '\r') ;; esac
  if [ -n "$WORKBENCH_HEADLESS" ]; then
    build test || return 1
  else
    # A session never has a window.
    set -- $(printf '%s\n' "$@" | grep -vx 'session\|features-.*\|agent')
    [ "$#" -gt 0 ] || { echo "e2e: no mode to run in a window"; return 0; }
    build || return 1
    case " $* " in *" profiles "*) build test || return 1 ;; esac
  fi
  parallel=() last=()
  if [ -n "$shuffle" ]; then set -- shuffled "$shuffle" "$@"; else set -- longest "$logs" "$@"; fi
  set -- $(python3 -B "$editor/tools/e2e_modes.py" "$@") || return 1
  for mode in "$@"; do
    rm -f "$logs/$mode.result"
    # Without a result, --failed runs it again if this run is stopped.
    : > "$logs/$mode.log"
    case " $alone " in *" $mode "*) last+=("$mode") ;; *) parallel+=("$mode") ;; esac
  done
  start=$(date +%s)
  if [ "${#parallel[@]}" -gt 0 ]; then
    printf '%s\n' "${parallel[@]}" | xargs -P "$jobs" -n 1 "$0" _mode
  fi
  for mode in ${last[@]+"${last[@]}"}; do run_mode "$mode"; done
  failed=()
  : > "$logs/summary.txt"
  for mode in "$@"; do
    result=$(cat "$logs/$mode.result" 2>/dev/null || echo "$mode exit=missing")
    echo "$result" >> "$logs/summary.txt"
    case "$result" in *" exit=0 "*) ;; *) failed+=("$mode") ;; esac
  done
  for mode in ${failed[@]+"${failed[@]}"}; do
    echo "== $mode: $(cat "$logs/$mode.result" 2>/dev/null)"
    grep -E 'FAIL|panicked|Error|error:' "$logs/$mode.log" | head -n 8 || true
    tail -n 6 "$logs/$mode.log"
  done
  echo "e2e: $(( $# - ${#failed[@]} ))/$# passed in $(( $(date +%s) - start ))s, $jobs at a time (summary: $logs/summary.txt)"
  [ "${#failed[@]}" -eq 0 ]
}

report() {
  [ "$#" -ge 2 ] || { echo "Usage: report KNOWN LOGS [N/OF]" >&2; return 2; }
  local part
  part=$(python3 -B "$editor/tools/e2e_modes.py" part "${3:-1/1}" $(all_modes)) || return 2
  python3 -B "$editor/tools/e2e_report.py" "$1" "$2" $part --all $(all_modes)
}

demo() {
  [ "$#" -gt 0 ] || { echo "demo needs at least one mode" >&2; return 2; }
  WORKBENCH_HEADLESS= "$editor/tests/demos.sh" "$platformer" "$@" > "$logs/demo.log" 2>&1 || {
    tail -n 30 "$logs/demo.log"; echo "demo FAILED (log: $logs/demo.log)"; return 1;
  }
  grep '^DEMO \|^== ' "$logs/demo.log"
  rm -f "$editor/docs/demos/"*-sheet.png
}

# Without Godot: tools/godot_tools.py lists its tools again, or compares two versions.
godot() {
  if ! python3 -B -m unittest -q "$editor/tests/godot_tools_test.py" > "$logs/godot-tools.log" 2>&1; then
    tail -n 30 "$logs/godot-tools.log"
    echo "godot FAILED (log: $logs/godot-tools.log)"
    return 1
  fi
  python3 "$editor/tools/godot_tools.py" check
}

# An editor without a window, in a folder of its own directly under
# $temporary: the path of a socket is limited to 104 bytes.
sessions=$temporary/swb-session
# Git Bash does not see that the file of a socket is one.
socket=S
[ -z "$exe" ] || socket=e

session() {
  local action=${1:-} name=${2:-}
  [ "$#" -eq 0 ] || shift
  case "$action" in
    open) session_open "$@" ;;
    do)
      [ "$#" -ge 2 ] || { echo "Usage: session do NAME command…" >&2; return 2; }
      shift
      session_known "$name" || return 1
      "$cache/demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench" --do "$sessions.$name/socket" "$@"
      ;;
    close) session_known "$name" && session_close "$name" ;;
    list) session_list ;;
    *) echo "Usage: session open [project [scene]] | do NAME command… | close NAME | list" >&2; return 2 ;;
  esac
}

session_known() {
  [ -z "${1:-}" ] || [ ! -$socket "$sessions.$1/socket" ] || return 0
  echo "no session ${1:-without a name}: it may have ended (its log: $logs/session-${1:-NAME}.log)" >&2
  return 1
}

session_open() {
  local project=${1:-$platformer} scene=${2:-} folder name log pid began
  [ "$#" -gt 0 ] || scene=stage/stage.tscn
  [ -f "$project/project.godot" ] || { echo "no project.godot in $project" >&2; return 2; }
  [ "${WORKBENCH_STEP:-}" = prebuilt ] || build test > /dev/null || { build test; return 1; }
  session_list > /dev/null
  find "$logs" -maxdepth 1 -name 'session-*.log' -mtime +2 -delete
  began=$(date +%s)
  folder=$(mktemp -d "$sessions.XXXXXX")
  name=${folder##*.}
  log="$logs/session-$name.log"
  # In a process group of its own: it outlives this command, and `close` can stop all of it.
  perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV' "$0" _session "$folder" "$project" "$scene" > "$log" 2>&1 < /dev/null &
  pid=$!
  echo "$pid" > "$folder/pid"
  echo "$editor" > "$folder/checkout"
  while ! grep -q '^SESSION READY' "$log"; do
    if ! kill -0 "$pid" 2> /dev/null || [ "$(( $(date +%s) - began ))" -gt $((180 * WORKBENCH_PATIENCE)) ]; then
      kill -TERM -- "-$pid" 2> /dev/null || true
      rm -rf "$folder"
      tail -n 20 "$log"
      echo "session FAILED (log: $log)"
      return 1
    fi
    sleep 0.1
  done
  echo "session $name open in $(( $(date +%s) - began ))s (log: $log)"
}

# The session itself: it ends with its editor, and leaves nothing.
run_session() {
  local folder=$1 project=$2 scene=$3
  trap "remove_session '$folder'" EXIT
  mkdir "$folder/home" "$folder/trash"
  # A link that leaves the project becomes a file: saving never reaches the original.
  rsync -a --copy-unsafe-links --exclude=.godot --exclude=.git "$project/" "$folder/project/"
  HOME="$folder/home" APPDATA="$folder/home/AppData/Roaming" LOCALAPPDATA="$folder/home/AppData/Local" WORKBENCH_TRASH="$folder/trash" WORKBENCH_DEMO_DIR= WORKBENCH_HEADLESS=1 WORKBENCH_STEP=prebuilt \
    WORKBENCH_IMPORT_BY_CONTENT=1 \
    WORKBENCH_INTERFACE="${WORKBENCH_INTERFACE:-godot}" "$editor/open.sh" --test "$folder/project" "$scene" "session:$folder/socket"
}

session_close() {
  local folder="$sessions.$1" pid
  pid=$(cat "$folder/pid")
  session do "$1" quit > /dev/null || true
  for _ in $(seq 50); do
    [ -d "$folder" ] || { echo "session $1 closed"; return; }
    sleep 0.1
  done
  kill -TERM -- "-$pid" 2> /dev/null || true
  sleep 1
  kill -KILL -- "-$pid" 2> /dev/null || true
  rm -rf "$folder"
  echo "session $1 stopped: it did not answer"
}

# The sessions of this checkout. Forgets those that were killed.
session_list() {
  local folder pid
  for folder in "$sessions".*; do
    [ "$(cat "$folder/checkout" 2> /dev/null)" = "$editor" ] || continue
    pid=$(cat "$folder/pid")
    if kill -0 "$pid" 2> /dev/null; then echo "${folder##*.}"; else rm -rf "$folder"; fi
  done
}

# First on small layouts with planted faults, then on the editor.
layout() {
  local app="$cache/demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench" opened name began dock code=0
  dock="$(cd "$logs" && pwd)/layout.dock"
  build test || return 1
  if ! WORKBENCH_HEADLESS=1 "$app" --planted > "$logs/layout-planted.log" 2>&1; then
    grep -A 12 'FAIL\|panicked' "$logs/layout-planted.log" | head -n 60
    echo "layout FAILED (log: $logs/layout-planted.log)"
    return 1
  fi
  tail -n 1 "$logs/layout-planted.log"
  began=$(date +%s)
  rm -f "$dock"
  opened=$(WORKBENCH_STEP=prebuilt WORKBENCH_DOCK_REPORT="$dock" session_open "$platformer" stage/stage.tscn) || { echo "$opened"; return 1; }
  name=${opened#session }
  name=${name%% *}
  session do "$name" layout "$editor/tests/layout-known.json" "$editor/tests/layout-screens.json" \
    "$logs/layout-found.json" "$logs/layout-screens.json" > "$logs/layout.log" || code=1
  session_close "$name" > /dev/null
  # As for an end-to-end mode.
  if [ -s "$dock" ]; then
    sed 's/^/FAIL /' "$dock" >> "$logs/layout.log"
    code=1
  fi
  rm -f "$dock"
  cat "$logs/layout.log"
  echo "in $(( $(date +%s) - began ))s (log: $logs/layout.log, all that was found: $logs/layout-found.json and layout-screens.json)"
  return "$code"
}

# Only processes run from this checkout's build: never the user's own Godot.
leftovers() {
  listed=$(processes) || { echo "leftovers: the processes cannot be listed" >&2; return 1; }
  found=$(printf '%s\n' "$listed" | grep -F -e "$cache/GDSuite Workbench.app" -e "$cache/demo/GDSuite Workbench.app" -e "$cache/Godot.app" -e swb-test. | grep -v grep || true)
  if [ -n "$found" ]; then echo "$found"; return 1; fi
  echo "leftovers: none"
}

command=${1:-}
[ "$#" -gt 0 ] && shift
# No window of a test may show, nor take the focus: Windows needs a desktop apart for that.
case "$command $*" in
  *--window*) ;;
  "session open"*) hide_windows stay "$0" "$command" "$@" ;;
  e2e*|layout*|all*) hide_windows stop "$0" "$command" "$@" ;;
esac
case "$command" in
  build) build "$@" ;;
  unit) unit ;;
  lint) lint ;;
  e2e) e2e "$@" ;;
  layout) layout ;;
  report) report "$@" ;;
  demo) demo "$@" ;;
  godot) godot ;;
  session) session "$@" ;;
  _session) run_session "$@" ;;
  leftovers) leftovers ;;
  all) build && unit && lint && godot && layout && e2e "$@" && leftovers ;;
  _mode) run_mode "$1" ;;
  *) sed -n '2,/^# Each command/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
