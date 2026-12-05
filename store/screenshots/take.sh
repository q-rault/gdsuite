#!/usr/bin/env bash
# Takes the Asset Store screenshots and thumbnail (store/media/*.png): copies
# the demo game to a temporary folder, opens it in the Godot editor with
# GDSuite's addon and capture.gd, which saves what the editor shows at each
# stage, then compose.py crops them and adds their captions.
#
#   GODOT_EXE=/path/to/godot store/screenshots/take.sh
#
# Uses the gdsuite on the PATH: build this checkout first (cargo build) and put
# target/debug first on the PATH. On Linux without a display, run it under
# xvfb-run -s "-screen 0 3200x1800x24". A Godot window opens for a few minutes.
set -euo pipefail

: "${GODOT_EXE:?set GODOT_EXE to a Godot 4.6+ editor}"
here=$(cd "$(dirname "$0")" && pwd)
media="$here/../media"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A self-contained Godot: its settings live next to it, not in the user's.
mkdir -p "$work/godot/editor_data"
cp "$GODOT_EXE" "$work/godot/"
godot="$work/godot/$(basename "$GODOT_EXE")"
touch "$work/godot/_sc_"
version=$("$godot" --version | sed -E 's/^([0-9]+\.[0-9]+).*/\1/')
cat > "$work/godot/editor_data/editor_settings-$version.tres" <<'SETTINGS'
[gd_resource type="EditorSettings" format=3]

[resource]
interface/editor/localization/editor_language = "en"
interface/editor/display_scale = 6
text_editor/appearance/minimap/show_minimap = false
interface/editor/single_window_mode = true
gdsuite/check/autofix = false
SETTINGS

demo="$work/demo"
cp -r "$here/demo" "$demo"
mkdir -p "$demo/addons/capture"
cp "$here/capture.gd" "$demo/addons/capture/plugin.gd"
cat > "$demo/addons/capture/plugin.cfg" <<'FILE'
[plugin]

name="Capture"
description="Takes the Asset Store screenshots"
author="gdsuite"
version="1.0"
script="plugin.gd"
FILE

cd "$demo"
GODOT_EXE="$godot" gdsuite init >/dev/null
# The addon as the Asset Store ships it: with the download of its release.
addon_version=$(sed -nE 's/^version="(.*)"/\1/p' addons/gdsuite/plugin.cfg)
curl -fsSL -o addons/gdsuite/download.cfg \
  "https://github.com/q-rault/gdsuite/releases/download/v$addon_version/download.cfg"
cat >> project.godot <<'PLUGINS'

[editor_plugins]

enabled=PackedStringArray("res://addons/gdsuite/plugin.cfg", "res://addons/capture/plugin.cfg")
PLUGINS
"$godot" --headless --import >/dev/null 2>&1 || true
mkdir -p "$work/shots"
SHOTS_DIR="$work/shots" STAGES_DIR="$here/stages" GODOT_EXE="$godot" \
  "$godot" -e --path "$demo" --rendering-driver opengl3 --resolution 3200x1800 --position 0,0
[ -n "${RAW_DIR:-}" ] && mkdir -p "$RAW_DIR" && cp -r "$work/shots/." "$RAW_DIR"
mkdir -p "$media"
python3 "$here/compose.py" "$work/shots" "$media"
