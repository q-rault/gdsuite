#!/bin/bash
editor=$(cygpath -m "$(cd "$(dirname "$0")/../.." && pwd)")
# godot.sh PROJECT SCRIPT.gd [ARGUMENTS]   runs a SceneTree script, without a window (60 s at most)
# godot.sh PROJECT image SCENE OUT.png NODE [DX,DY,DZ [DISTANCE]]   a picture of a node
project=$1; script=$2; shift 2
godot=$GODOT_APP/Contents/MacOS/Godot.exe
if [ "$script" = image ]; then
  out=$(cygpath -m -a "$2"); scene=$1; shift 2
  timeout 60 python "$editor/tools/hidden_desktop.py" stop "$godot" --audio-driver Dummy --path "$project" --script "$editor/spike/lots/image.gd" -- "$scene" "$out" "$@" 2>&1 | grep -v "^$\|^Godot Engine\|^Vulkan\|^D3D12"
else
  timeout 60 "$godot" --headless --path "$project" --script "$(cygpath -m -a "$script")" -- "$@" 2>&1 | grep -v "^$\|^Godot Engine"
fi
