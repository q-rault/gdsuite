#!/bin/bash
# Usage: check.sh <command> [arguments]
#
#   build              compile the editor once (release), like open.sh does
#   unit               unit tests of the host and of the kept imports
#   lint               Clippy on the host, counting warnings in our code
#   e2e [-j N] [mode…] end-to-end tests, N at a time (default 4, all modes)
#   e2e --failed       only the modes that did not pass on their last run
#   e2e --changed      only the modes named after a file this branch changed
#   demo mode…         record the GIFs of docs/demos for these modes
#   godot              what we have of Godot's editor: godot-tools.toml against
#                      its list, and docs/couverture.md
#   leftovers          list the editor and Godot processes the tests left
#   all                build, unit, lint, godot, then every end-to-end test
#
# Each command prints a short summary and keeps the full logs in
# .build/check/, so a failure can be read without running it again.
# Environment: WORKBENCH_PLATFORMER (the godot-demo-projects 3d/platformer
# directory, for e2e and demo), GODOT_APP, WORKBENCH_CACHE.
set -eu
editor=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cache=${WORKBENCH_CACHE:-"$editor/.build"}
logs="$cache/check"
platformer=${WORKBENCH_PLATFORMER:-"$HOME/Projects/gdanalyzer-corpus/godot-demo-projects/3d/platformer"}
export GODOT_APP=${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}
export GDSUITE_BIN=${GDSUITE_BIN:-$(command -v gdsuite || printf '%s/.cargo/bin/gdsuite' "$HOME")}
mkdir -p "$logs"

# Every mode platformer.sh knows, read from its usage line, plus the default.
all_modes() {
  printf 'inspector '
  sed -n 2p "$editor/tests/platformer.sh" | sed 's/.*\[\(.*\)\]/\1/' | tr '|' ' '
}

# These measure their own speed: they run alone, after the others.
alone="script"

build() {
  if [ "${1:-}" = demo ]; then
    WORKBENCH_DEMO_DIR="$logs/demo" WORKBENCH_STEP=build "$editor/open.sh" --start > "$logs/build-demo.log" 2>&1 || {
      tail -n 30 "$logs/build-demo.log"; echo "demo build FAILED (log: $logs/build-demo.log)"; return 1;
    }
    echo "demo build ok"
    return
  fi
  if WORKBENCH_STEP=build "$editor/open.sh" --start > "$logs/build.log" 2>&1; then
    echo "build ok"
  else
    # Compiler errors first; otherwise the end of the log (Godot, rsync…).
    grep -A 12 '^error' "$logs/build.log" | head -n 40 || true
    grep -q '^error' "$logs/build.log" || tail -n 30 "$logs/build.log"
    echo "build FAILED (log: $logs/build.log)"
    return 1
  fi
}

cargo_host() {
  CARGO_TARGET_DIR="$cache/target" cargo "$@" --offline --locked --release \
    --manifest-path "$cache/build/host/Cargo.toml"
}

unit() {
  if ! python3 "$editor/tests/preview_cache_test.py" > "$logs/unit-imports.log" 2>&1; then
    tail -n 30 "$logs/unit-imports.log"
    echo "unit FAILED (log: $logs/unit-imports.log)"
    return 1
  fi
  if ! python3 "$editor/tests/e2e_modes_test.py" > "$logs/unit-modes.log" 2>&1; then
    tail -n 30 "$logs/unit-modes.log"
    echo "unit FAILED (log: $logs/unit-modes.log)"
    return 1
  fi
  if ! python3 "$editor/tests/seed_build_test.py" > "$logs/unit-seed.log" 2>&1; then
    tail -n 30 "$logs/unit-seed.log"
    echo "unit FAILED (log: $logs/unit-seed.log)"
    return 1
  fi
  build > /dev/null || { echo "build FAILED (log: $logs/build.log)"; return 1; }
  if ! CARGO_TARGET_DIR="$cache/target" cargo test --offline --locked --release -p shared \
    --manifest-path "$cache/build/Cargo.toml" > "$logs/unit-shared.log" 2>&1; then
    tail -n 30 "$logs/unit-shared.log"
    echo "unit FAILED (log: $logs/unit-shared.log)"
    return 1
  fi
  if cargo_host test > "$logs/unit.log" 2>&1; then
    echo "unit ok: $(grep '^test result' "$logs/unit.log" | head -n 1)"
  else
    grep -E '^(---- |failures:|thread .* panicked|error)' "$logs/unit.log" | head -n 30
    echo "unit FAILED (log: $logs/unit.log)"
    return 1
  fi
}

lint() {
  build > /dev/null || { echo "build FAILED (log: $logs/build.log)"; return 1; }
  if ! cargo_host clippy --no-deps --all-targets > "$logs/lint.log" 2>&1; then
    grep -A 8 '^error' "$logs/lint.log" | head -n 40
    echo "lint FAILED (log: $logs/lint.log)"
    return 1
  fi
  # The warnings of GDSuite's crates belong to its own checks.
  count=$(grep -c '^warning: ' "$logs/lint.log" | tr -d ' ' || true)
  ours=$(grep -A 3 '^warning: ' "$logs/lint.log" | grep -c -- '--> \(src\|host\|engine\|shared\)/' || true)
  if [ "$ours" -gt 0 ]; then
    grep -B 1 -A 6 -- '--> \(src\|host\|engine\|shared\)/' "$logs/lint.log" | head -n 60
    echo "lint: $ours warnings in the editor (log: $logs/lint.log)"
    return 1
  fi
  echo "lint ok (0 warnings in the editor, $count in total)"
}

# One end-to-end mode, in its own process group and home directory.
# Writes <mode>.log and <mode>.result.
run_mode() {
  local mode=$1 home="$logs/home-$1" limit=120 began
  # This one opens the project several times before its test.
  [ "$mode" = reopen ] && limit=240
  rm -rf "$home" && mkdir -p "$home"
  began=$(date +%s)
  set +e
  HOME="$home" WORKBENCH_STEP=prebuilt WORKBENCH_LOG="$logs/$mode.editor.log" perl -e '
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
  ' "$limit" "$editor/tests/platformer.sh" "$platformer" "$mode" > "$logs/$mode.log" 2>&1
  code=$?
  set -e
  rm -rf "$home"
  warnings=$(grep -c 'WARNING\|ERROR' "$logs/$mode.log" || true)
  printf '%s exit=%s warn=%s %ss\n' "$mode" "$code" "$warnings" "$(( $(date +%s) - began ))" > "$logs/$mode.result"
}

e2e() {
  jobs=4
  if [ "${1:-}" = -j ]; then jobs=$2; shift 2; fi
  case "${1:-}" in
    --failed|--changed)
      if [ "$1" = --failed ]; then set -- failed "$logs"; else set -- changed; fi
      picked=$(python3 -B "$editor/tools/e2e_modes.py" "$@" $(all_modes)) || return 1
      [ -n "$picked" ] || { echo "e2e: no mode to run ($1)"; return 0; }
      set -- $picked
      echo "e2e: $# modes:" "$@"
      ;;
    -*) echo "e2e: unknown option $1" >&2; return 2 ;;
  esac
  [ "$#" -gt 0 ] || set -- $(all_modes)
  build || return 1
  case " $* " in *" profiles "*) build demo || return 1 ;; esac
  parallel=() last=()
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

demo() {
  [ "$#" -gt 0 ] || { echo "demo needs at least one mode" >&2; return 2; }
  "$editor/tests/demos.sh" "$platformer" "$@" > "$logs/demo.log" 2>&1 || {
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

# Only processes run from this checkout's build: never the user's own Godot.
leftovers() {
  found=$(ps -axo pid=,command= | grep -F -e "$cache/GDSuite Workbench.app" -e "$cache/Godot.app" -e swb-test. | grep -v grep || true)
  if [ -n "$found" ]; then echo "$found"; return 1; fi
  echo "leftovers: none"
}

command=${1:-}
[ "$#" -gt 0 ] && shift
case "$command" in
  build) build ;;
  unit) unit ;;
  lint) lint ;;
  e2e) e2e "$@" ;;
  demo) demo "$@" ;;
  godot) godot ;;
  leftovers) leftovers ;;
  all) build && unit && lint && godot && e2e "$@" && leftovers ;;
  _mode) run_mode "$1" ;;
  *) sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
