#!/bin/sh
# Writes preview/export_options.json again, from Godot itself, then checks that
# the panel hides the same options as Godot. For a new version of Godot.
set -eu
tests=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
tmp=$(mktemp -d /private/tmp/swb-export.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/project/addons" "$tmp/home"
cp -R "$tests/export_probe" "$tmp/project/addons/"
printf 'config_version=5\n\n[application]\n\nconfig/name="Export"\n\n[editor_plugins]\n\nenabled=PackedStringArray("res://addons/export_probe/plugin.cfg")\n' > "$tmp/project/project.godot"
index=0
for platform in "Windows Desktop" macOS Linux Web Android iOS visionOS; do
  printf '[preset.%d]\n\nname="%s"\nplatform="%s"\nexport_filter="all_resources"\ninclude_filter=""\nexclude_filter=""\n\n[preset.%d.options]\n\ndebug=0\n\n' $index "$platform" "$platform" $index
  index=$((index + 1))
done > "$tmp/project/export_presets.cfg"
for platform in "Windows Desktop" macOS Linux Web Android iOS visionOS; do
  HOME="$tmp/home" EXPORT_PROBE=options EXPORT_PLATFORM=$platform perl -e 'alarm 60; exec @ARGV' \
    "$godot" --headless --path "$tmp/project" --export-pack "$platform" "$tmp/game.pck" > "$tmp/godot.log" 2>&1 || { cat "$tmp/godot.log"; exit 1; }
done
python3 -I - "$tmp/project" "$tests/../preview/export_options.json" <<'PY'
import json, pathlib, sys
source, target = map(pathlib.Path, sys.argv[1:])
tables = []
for platform in ["Windows Desktop", "macOS", "Linux", "Web", "Android", "iOS", "visionOS"]:
    rows = [[int(cell) if isinstance(cell, float) else cell for cell in row] for row in json.loads((source / f"{platform}.json").read_text())["options"]]
    rows = ",\n".join(json.dumps(row, ensure_ascii=False, separators=(",", ":")) for row in rows)
    tables.append(f'"{platform}": [\n{rows}\n]')
target.write_text("{\n" + ",\n".join(tables) + "\n}\n")
PY
HOME="$tmp/home" "$godot" --headless --path "$tmp/project" --script "$tests/export_rules.gd" -- "$tests/../preview" "$tmp/project" 2>&1 | grep -v '^Godot Engine\|^$'
