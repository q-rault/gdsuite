#!/usr/bin/env bash
# Takes the screenshots of the editor (docs/public/screenshots/editor-*.png),
# and makes the Asset Store's media from them (store/media/*.png, with
# store/compose.py, when Python has Pillow):
# opens a copy of the example project (examples/starter) in the Godot editor
# with GDSuite's addon and a capture plugin (docs/scripts/capture), lets it
# check the project and run the tests, and saves what the editor shows, as
# First steps describes it. Next to the screenshots with numbered marks, a
# JSON says where their controls are, for components/annotated-shot.tsx. A
# Godot window opens for about a minute: on Linux without a display, run it
# under xvfb-run (the Screenshots workflow does).
#
#   GODOT_EXE=/path/to/godot docs/scripts/editor-screenshots.sh
#
# Uses the gdsuite on the PATH: build this checkout first (cargo build) and put
# target/debug first on the PATH to show the addon as it is here. The editor
# runs self-contained from a copy of Godot, in English, at 100%, with its own
# settings.
set -euo pipefail

: "${GODOT_EXE:?set GODOT_EXE to a Godot 4.6+ editor}"
repo=$(cd "$(dirname "$0")/../.." && pwd)
shots="$repo/docs/public/screenshots"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A self-contained Godot: its settings live next to it, not in the user's.
case "$GODOT_EXE" in
  # On macOS the program only runs from inside its app bundle: copy the
  # bundle. Godot looks for _sc_ and editor_data next to the bundle.
  *.app/Contents/MacOS/*)
    app="${GODOT_EXE%/Contents/MacOS/*}"
    mkdir -p "$work/godot"
    cp -R "$app" "$work/godot/Godot.app"
    godot="$work/godot/Godot.app/Contents/MacOS/$(basename "$GODOT_EXE")"
    ;;
  *)
    mkdir -p "$work/godot"
    cp "$GODOT_EXE" "$work/godot/"
    # On Windows, Godot_*_console.exe runs the Godot_*.exe next to it.
    case "$GODOT_EXE" in
      *_console.exe) cp "${GODOT_EXE%_console.exe}.exe" "$work/godot/" ;;
    esac
    godot="$work/godot/$(basename "$GODOT_EXE")"
    ;;
esac
godot_dir="$work/godot"
mkdir -p "$godot_dir/editor_data"
touch "$godot_dir/_sc_"
version=$("$godot" --version | sed -E 's/^([0-9]+\.[0-9]+).*/\1/')
cat > "$godot_dir/editor_data/editor_settings-$version.tres" <<'SETTINGS'
[gd_resource type="EditorSettings" format=3]

[resource]
interface/editor/localization/editor_language = "en"
interface/editor/display_scale = 2
interface/editor/single_window_mode = true
SETTINGS

example="$work/example"
cp -R "$repo/examples/starter" "$example"
mkdir -p "$example/addons/capture"
cp "$repo/docs/scripts/capture/plugin.cfg" "$repo/docs/scripts/capture/plugin.gd" "$example/addons/capture/"
cd "$example"
GODOT_EXE="$godot" gdsuite setup >/dev/null 2>&1 || true
mkdir -p "$work/shots"
# For the Asset Store's terminal: `gdsuite check --fix` on another copy, as
# it prints it.
cp -R "$example" "$work/terminal"
(cd "$work/terminal" && GODOT_EXE="$godot" gdsuite check --fix >"$work/shots/check.txt" 2>&1 || true)
# The example turns the GDSuite plugin on already: add the capture one.
sed -i.bak 's|^enabled=PackedStringArray(.*)$|enabled=PackedStringArray("res://addons/gdsuite/plugin.cfg", "res://addons/capture/plugin.cfg")|' project.godot
"$godot" --headless --import >/dev/null 2>&1 || true
# GODOT_EDITOR_ARGS: more for the editor, such as --rendering-driver opengl3
# under xvfb.
# shellcheck disable=SC2086
SHOTS_DIR="$work/shots" GODOT_EXE="$godot" "$godot" ${GODOT_EDITOR_ARGS:-} -e --path "$example"
for name in welcome.png welcome.json problems.png tests.png overview.png overview.json code.png code.json \
  graph_dock.png graph_legend.png rename_dock.png types.png; do
  cp "$work/shots/$name" "$shots/editor-${name//_/-}"
done
echo "saved $shots/editor-*"
# KEEP_RAW: a folder to keep the editor's screenshots in, before cropping.
if [ -n "${KEEP_RAW:-}" ]; then
  mkdir -p "$KEEP_RAW" && cp "$work/shots/"* "$KEEP_RAW/"
fi
if python3 -c 'import PIL' 2>/dev/null; then
  python3 "$repo/store/compose.py" "$work/shots" "$repo/store/media"
else
  echo "no Pillow (pip install pillow): the Asset Store media are left as they are"
fi
