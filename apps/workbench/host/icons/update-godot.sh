#!/bin/sh
# Usage: update-godot.sh [tag]
# Copies the Godot editor's icons (editor/icons and modules/*/icons) at this
# tag into icons/godot, with Godot's license. Godot is MIT licensed.
set -eu
tag=${1:-4.8-stable}
icons=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
source=$(mktemp -d "${TMPDIR:-/tmp}/godot-icons.XXXXXX")
trap 'rm -rf "$source"' EXIT
git -c advice.detachedHead=false clone -q --depth 1 --branch "$tag" --filter=blob:none --sparse https://github.com/godotengine/godot.git "$source/godot"
cd "$source/godot"
git sparse-checkout set editor/icons
rm -rf "$icons/godot"
mkdir -p "$icons/godot"
cp editor/icons/*.svg "$icons/godot/"
git ls-tree -r --name-only HEAD modules | grep '/icons/.*\.svg$' | while read -r file; do
  git show "HEAD:$file" > "$icons/godot/$(basename "$file")"
done
cp LICENSE.txt "$icons/godot/LICENSE.txt"
printf '%s\n' "$tag" > "$icons/godot/VERSION"
printf 'Copied %s icons from Godot %s.\n' "$(ls "$icons/godot" | grep -c '\.svg$')" "$tag"
