#!/bin/sh
# Usage: open.sh [project directory [scene/path.tscn [verification node path]]]
#        open.sh scene.tscn | project.godot
#        open.sh [--start [new]]
# A project alone opens on its last scene, or on its main scene. Without
# arguments, a window lists the recent projects and creates new ones.
# --test comes first and is for the tests and `check.sh session` only: it picks
# the test build, which reads WORKBENCH_HEADLESS and WORKBENCH_DEMO_DIR.
set -eu
testing=
if [ "${1:-}" = --test ]; then
  testing=1
  shift
else
  # Left in the environment, they must not change a normal launch.
  unset WORKBENCH_HEADLESS WORKBENCH_DEMO_DIR
fi
editor=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$editor/tools/system.sh"
start= start_target=
if [ "$#" -eq 0 ] || [ "$1" = --start ]; then
  start=1
  start_target=${2:-}
  project= scene=
elif [ "$#" -eq 1 ] && [ ! -d "$1" ] && [ "$(basename -- "$1")" != project.godot ]; then
  parent=$(CDPATH= cd -- "$(dirname -- "$1")" && pwd -P)
  file="$parent/$(basename -- "$1")"
  project=$parent
  while [ ! -f "$project/project.godot" ] && [ "$project" != / ]; do
    project=$(dirname -- "$project")
  done
  if [ ! -f "$project/project.godot" ]; then
    printf 'Aucun project.godot trouvé au-dessus de %s.\n' "$file" >&2
    exit 2
  fi
  set -- "$project" "${file#"$project"/}"
elif [ "$#" -eq 1 ] && [ ! -d "$1" ]; then
  set -- "$(dirname -- "$1")"
fi
if [ -z "$start" ]; then
  test "$#" -le 3 || { printf 'Usage: %s PROJECT SCENE.tscn\n' "$0" >&2; exit 2; }
  project=$(CDPATH= cd -- "$1" && pwd -P)
  # Empty until the editor is built: it finds the scene of a project.
  scene=${2:-}
  if [ ! -f "$project/project.godot" ]; then
    printf 'Aucun project.godot dans %s.\n' "$project" >&2
    exit 2
  fi
fi
check_scene() {
  case "$scene" in
    /*|../*|*/../*|*/..|./*|*/./*|*//*|*\\*|*'
'*) printf 'Use a scene path relative to the project.\n' >&2; exit 2 ;;
    *.tscn) ;;
    *) printf 'Choose a .tscn scene.\n' >&2; exit 2 ;;
  esac
  test -f "$project/$scene"
  python3 - "$project" "$scene" <<'PY'
from pathlib import Path
import sys
root, scene = Path(sys.argv[1]), sys.argv[2]
path = root / scene
if path.resolve() != path or (root / "__workbench").exists():
    raise SystemExit("Scene symlinks and the reserved __workbench directory are unsupported.")
PY
}
if [ -n "$scene" ]; then check_scene; fi
# In the app that package.sh makes, the editor is compiled already: see below.
packaged=
[ ! -d "$editor/prebuilt" ] || packaged=1
if [ -n "$packaged" ]; then
  [ "${WORKBENCH_STEP:-}" = import ] || WORKBENCH_STEP=prebuilt
  # Without Apple's command-line tools, macOS has a python3 that only offers them.
  python3 -c '' 2> /dev/null || {
    printf 'Python 3 est nécessaire. Installez-le avec : xcode-select --install\n' >&2; exit 2;
  }
  godot_app=${GODOT_APP:-}
  if [ -z "$godot_app" ]; then
    for found in /Applications/Godot*.app "$HOME/Applications"/Godot*.app; do
      case "$("$found/Contents/MacOS/Godot" --version 2> /dev/null || true)" in
        4.8.*) godot_app=$found; break ;;
      esac
    done
  fi
  [ -n "$godot_app" ] || {
    printf 'Godot 4.8 est introuvable. Placez-le dans le dossier Applications.\n' >&2; exit 2;
  }
  cache=${WORKBENCH_CACHE:-"$HOME/Library/Caches/GDSuite Workbench"}
else
  godot_app=${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}
  cache=${WORKBENCH_CACHE:-"$editor/.build"}
fi
gdsuite=$(CDPATH= cd -- "$editor/../.." && pwd)
mkdir -p "$cache"
cache=$(CDPATH= cd -- "$cache" && pwd -P)
target=${CARGO_TARGET_DIR:-"$cache/target"}
features=
if [ -n "$testing" ]; then
  # The test build records GIFs and runs without a window. It contains GPUI's
  # code for tests: keep it apart from the build that users run.
  target="$target-demo"
  features="--features testing"
fi
if [ "${WORKBENCH_STEP:-}" != sources ]; then
  WORKBENCH_GODOT="$godot_app/Contents/MacOS/Godot"
  export WORKBENCH_GODOT
  original_version=$("$WORKBENCH_GODOT" --version) || original_version=
  case "$original_version" in
    4.8.*) ;;
    *) printf 'Godot 4.8 is required. Set GODOT_APP to its .app bundle.\n' >&2; exit 2 ;;
  esac
  # Whoever uses the app updates Godot without knowing of this copy.
  if [ -n "$packaged" ] && [ "$("$cache/Godot.app/Contents/MacOS/Godot" --version 2> /dev/null || true)" != "$original_version" ]; then
    rm -rf "$cache/Godot.app"
  fi
  if [ ! -x "$cache/Godot.app/Contents/MacOS/Godot" ]; then
    ditto "$godot_app" "$cache/Godot.app"
  fi
  touch "$cache/Godot.app/Contents/MacOS/_sc_"
  godot="$cache/Godot.app/Contents/MacOS/Godot"
  # The original Godot has the user's export templates, keys and SDKs.
  test "$("$godot" --version)" = "$original_version" || {
    printf 'The cached Godot build differs. Use a fresh WORKBENCH_CACHE.\n' >&2; exit 2;
  }
fi
workbench="$cache/GDSuite Workbench.app"
# The test build has its own app, so both builds can run side by side.
[ -n "$features" ] && workbench="$cache/demo/GDSuite Workbench.app"
engine_library="$target/release/$library"
if [ -n "$packaged" ]; then
  workbench="$editor/prebuilt/GDSuite Workbench.app"
  engine_library="$editor/prebuilt/$library"
fi
executable="$workbench/Contents/MacOS/gdsuite-workbench"
# WORKBENCH_STEP=sources stops before compiling, for the checks that compile
# something else. WORKBENCH_STEP=build compiles and stops. WORKBENCH_STEP=prebuilt reuses that
# build, so several tests can run at once without compiling over each other.
# WORKBENCH_STEP=import reuses it too, and stops before the window.
case "${WORKBENCH_STEP:-}" in
prebuilt|import) ;;
*)
  mkdir -p "$cache/build/host"
  # --delete: a file that left the repository must not compile here any more.
  rsync -a --delete "$editor/engine" "$editor/shared" "$cache/build/"
  rsync -a --delete "$editor/host/src" "$cache/build/host/"
  rsync -a --delete "$editor/host/icons/" "$cache/build/host/icons/"
  cp "$editor/Cargo.toml" "$editor/Cargo.lock" "$cache/build/"
  cp "$editor/host/Cargo.lock" "$cache/build/host/"
  python3 - "$editor/host/Cargo.toml.in" "$cache/build/host/Cargo.toml" "$gdsuite/crates" <<'PY'
import json
from pathlib import Path
import sys
template, manifest, crates = map(Path, sys.argv[1:])
text = template.read_text()
for crate in ("gdsyntax", "gdanalyzer", "gdtidy"):
    text = text.replace(f"@{crate.upper()}@", json.dumps(str((crates / crate).resolve())))
manifest.write_text(text)
PY
  # A new worktree starts from the build of another one instead of compiling everything.
  for seeded in "$cache/target" "$target"; do
    if [ -z "${CARGO_TARGET_DIR:-}" ] && [ ! -e "$seeded/own-code" ]; then
      python3 -B "$editor/tools/seed_build.py" "$editor" "$seeded" "$cache/build/Cargo.toml" "$cache/build/host/Cargo.toml"
    fi
  done
  [ "${WORKBENCH_STEP:-}" != sources ] || exit 0
  CARGO_TARGET_DIR="$target" cargo build --locked --release --manifest-path "$cache/build/Cargo.toml" -p engine
  CARGO_TARGET_DIR="$target" cargo build --locked --release --manifest-path "$cache/build/host/Cargo.toml" $features
  mkdir -p "$workbench/Contents/MacOS" "$workbench/Contents/Resources"
  cp "$editor/host/Info.plist" "$workbench/Contents/"
  cp "$editor/host/Workbench.icns" "$workbench/Contents/Resources/"
  rsync -a --delete --exclude=update-godot.sh "$editor/host/icons/" "$workbench/Contents/Resources/icons/"
  if ! cmp -s "$target/release/gdsuite-workbench$exe" "$executable$exe"; then
    staged=$(mktemp "$workbench/Contents/MacOS/workbench.XXXXXX")
    cp -p "$target/release/gdsuite-workbench$exe" "$staged"
    mv -f "$staged" "$executable$exe"
  fi
  ;;
esac
if [ "${WORKBENCH_STEP:-}" = build ]; then
  exit 0
fi
export WORKBENCH_OPEN_SCRIPT="$editor/open.sh"
if [ -z "$start" ] && [ -z "$scene" ]; then
  if scene=$("$executable" --scene "$project"); then
    check_scene
  else
    # No scene at all: the window proposes to create the first one.
    start=1 start_target=$project
  fi
fi
if [ -n "$start" ]; then
  if [ -n "$start_target" ]; then set -- "$start_target"; else set --; fi
  exec "$executable" --start "$@"
fi
mark() { [ -z "${WORKBENCH_TIMES:-}" ] || : > "$WORKBENCH_TIMES/$1"; }
scratch=$(mktemp -d "$temporary/swb.XXXXXX")
if [ "${WORKBENCH_KEEP_PREVIEW:-}" = 1 ]; then
  printf 'Copie temporaire : %s\n' "$scratch"
else
  trap 'remove "$scratch"' EXIT
fi
# What the kept import depends on, besides the project itself.
key=$({ "$godot" --version; cat "$editor/open.sh" "$editor/preview_cache.py" "$editor/preview/"* "$engine_library"; } | shasum | cut -d ' ' -f 1)
imports="$cache/imports"
# The tests keep theirs apart, found by content: see preview_cache.py.
[ -z "${WORKBENCH_IMPORT_BY_CONTENT:-}" ] || imports="$cache/imports-tests"
mark found
import=$(python3 "$editor/preview_cache.py" copy "$project" "$scratch" "$imports" "$key")
mkdir -p "$scratch/project/__workbench/bin"
cp "$editor/preview/"* "$scratch/project/__workbench/"
cp "$engine_library" "$scratch/project/__workbench/bin/"
mark copied
if [ "$import" = ready ]; then
  printf 'Importation inchangée depuis la dernière ouverture.\n'
else
  mkdir -p "$scratch/preparation"
  printf '[application]\nconfig/name="Workbench Preparation"\n' > "$scratch/preparation/project.godot"
  "$godot" --headless --path "$scratch/preparation" --log-file "$scratch/prepare.log" \
    --script "$editor/preview/prepare.gd" -- "$scratch/project/project.godot"
  # Godot 4.8 can crash when its first import finds an extension it has not
  # loaded: name them all first, ours included, as its own list would.
  list_extensions() {
    python3 - "$scratch/project" <<'PY'
import os, sys
root, found = sys.argv[1], []
for folder, folders, files in os.walk(root):
    if ".gdignore" in files:
        folders.clear()
        continue
    folders[:] = [name for name in folders if not name.startswith(".")]
    found += [os.path.relpath(os.path.join(folder, name), root).replace(os.sep, "/") for name in files if name.endswith(".gdextension")]
os.makedirs(os.path.join(root, ".godot"), exist_ok=True)
with open(os.path.join(root, ".godot", "extension_list.cfg"), "w") as extensions:
    extensions.writelines(f"res://{path}\n" for path in sorted(found))
PY
  }
  import_copy() {
    list_extensions
    "$godot" --headless --path "$scratch/project" --log-file "$scratch/import.log" --import > "$scratch/import-output.log" 2>&1
  }
  if [ "$import" = update ]; then
    printf 'Importation des changements…\n'
  else
    printf 'Importation de la copie de prévisualisation…\n'
  fi
  if ! import_copy; then
    # The kept import may be the cause: once more without it.
    [ "$import" != update ] || rm -rf "$scratch/project/.godot"
    if [ "$import" != update ] || ! import_copy; then
      tail -30 "$scratch/import-output.log" >&2
      exit 1
    fi
  fi
  "$godot" --headless --path "$scratch/project" --log-file "$scratch/check.log" --script res://__workbench/engine.gd --check-only
  # Only speed depends on it: a full disk must not prevent opening the project.
  python3 "$editor/preview_cache.py" save "$project" "$scratch" "$imports" "$key" ||
    printf 'L’importation n’a pas pu être gardée pour la prochaine ouverture.\n' >&2
fi
if [ "${WORKBENCH_STEP:-}" = import ]; then
  exit 0
fi
mark imported
printf 'Ouverture de %s\n' "$project/$scene"
if [ "$#" -eq 3 ]; then
  # The test window must open even after an earlier test process aborted.
  set -- "$3" -ApplePersistenceIgnoreState YES
else
  set --
fi
"$executable" "$godot" "$scratch/project" "$scene" "$project/$scene" "$@" || {
  status=$?
  # In case the kept import is what went wrong.
  python3 "$editor/preview_cache.py" forget "$project" "$imports" "$scratch"
  exit "$status"
}
