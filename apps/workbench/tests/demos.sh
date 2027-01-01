#!/bin/sh
# Usage: demos.sh /path/to/godot-demo-projects/3d/platformer [mode...]
# Runs end-to-end tests with the test build and writes one GIF per mode to
# docs/demos. Every recording comes from a test that passed.
set -eu
tests=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
platformer=$1
shift
if [ "$#" -eq 0 ]; then
  set -- inspector gizmos snapping global planes selection group box duplicate rename reparent delete create optics animation keys values tracks clips player bezier curves properties resources instances tabs level collections assets editable views modal profiles interface script shader previews materials new-resource sliders cells tileset compare batch calls project start files import model debugger export scripts daily classes grid magnet perspective layers shader-editor script-editor canvas-edit follow file-places presets docking new-scene placing audio external crash
fi
output=${WORKBENCH_DEMO_DIR:-"$tests/../docs/demos"}
mkdir -p "$output"
output=$(CDPATH= cd -- "$output" && pwd -P)
failed=
for mode in "$@"; do
  printf '== %s\n' "$mode"
  # These modes share the shader target name and must leave shader.gif alone.
  recording=$output
  case "$mode" in
    shader-mobile|shader-compatibility) recording=$(mktemp -d "$output/.shader-demo.XXXXXX") ;;
  esac
  if WORKBENCH_DEMO_DIR="$recording" "$tests/platformer.sh" "$platformer" "$mode" > "$output/.last.log" 2>&1; then
    recorded=$(sed -n 's/^DEMO [0-9]* frames //p' "$output/.last.log" | tail -n 1)
    # The host names a recording after its test target, such as gizmo for gizmos.
    if [ -n "$recorded" ] && [ "$recorded" != "$output/$mode.gif" ]; then
      mv "$recorded" "$output/$mode.gif"
      [ -f "${recorded%.gif}-sheet.png" ] && mv "${recorded%.gif}-sheet.png" "$output/$mode-sheet.png"
    fi
    if [ "$recording" != "$output" ]; then
      for clip in "$recording"/*; do [ ! -f "$clip" ] || mv "$clip" "$output/"; done
    fi
    grep '^DEMO ' "$output/.last.log"
  else
    tail -n 30 "$output/.last.log"
    rm -f "$output/$mode.gif"
    failed="$failed $mode"
  fi
  if [ "$recording" != "$output" ]; then rm -rf "$recording"; fi
done
rm -f "$output/.last.log"
if [ -n "$failed" ]; then
  printf 'FAILED:%s\n' "$failed"
  exit 1
fi
