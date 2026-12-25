#!/bin/sh
# Usage: godot_shot.sh /path/to/godot-demo-projects/3d/platformer output.png
# Takes a screenshot of the Godot 4.8 editor on the platformer's stage, with
# ExtraFloor1 selected, for the comparison with GDSuite Workbench's Godot
# profile. Godot runs with a temporary HOME, so its settings and recent
# projects stay untouched, and checks that its window uses the colors of
# GDSuite Workbench's Godot theme.
set -eu
tests=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
source_project=$(CDPATH= cd -- "$1" && pwd -P)
output=$2
godot="$tests/../.build/Godot.app/Contents/MacOS/Godot"
tmp=$(mktemp -d /private/tmp/swb-shot.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
rsync -a --exclude .godot "$source_project/" "$tmp/project/"
mkdir -p "$tmp/project/addons" "$tmp/home"
cp -R "$tests/godot_shot" "$tmp/project/addons/workbench_shot"
printf '\n[editor_plugins]\n\nenabled=PackedStringArray("res://addons/workbench_shot/plugin.cfg")\n' >> "$tmp/project/project.godot"
HOME="$tmp/home" WORKBENCH_SHOT="$tmp/shot.png" perl -e 'alarm 240; exec @ARGV' \
  "$godot" -e --path "$tmp/project" --resolution 1280x800 > "$tmp/godot.log" 2>&1 || true
line=$(grep '^GODOT EDITOR COLORS ' "$tmp/godot.log" || true)
if [ -z "$line" ] || [ ! -s "$tmp/shot.png" ]; then
  tail -n 30 "$tmp/godot.log"
  exit 1
fi
echo "$line"
# The background and the panels of Godot's editor are the theme's window and panel colors.
python3 - "$line" <<'PY'
import json, sys
shares = json.loads(sys.argv[1].split(" ", 3)[3].rsplit(" ", 1)[0])
assert shares["window"] > 0.01 and shares["panel"] > 0.05, shares
print("GODOT EDITOR COLORS PASS", shares)
PY
cp "$tmp/shot.png" "$output"
