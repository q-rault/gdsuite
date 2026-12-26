#!/bin/bash
# The steps of workbench-trial.yml, from the root of the repository. It goes away with it.
set -eu
exe=
library=libengine.so
[ "$RUNNER_OS" != Windows ] || { exe=.exe library=engine.dll; }
build=apps/workbench/.build
root=$(pwd)
temporary=${RUNNER_TEMP:?}
[ "$RUNNER_OS" != Windows ] || { root=$(pwd -W); temporary=$(cygpath -m "$RUNNER_TEMP"); }
step=$1
shift
case "$step" in
  # Godot, the project and gdsuite where open.sh and check.sh look for them.
  godot)
    app="$temporary/Godot.app"
    mkdir -p "$app/Contents/MacOS"
    from=$GODOT_EXE
    [ -z "$exe" ] || from=${GODOT_EXE%_console.exe}.exe
    cp "$from" "$app/Contents/MacOS/Godot$exe"
    {
      echo "GODOT_APP=$app"
      echo "WORKBENCH_PLATFORMER=$root/demos/3d/platformer"
      echo "GDSUITE_BIN=$root/target/debug/gdsuite$exe"
    } >> "$GITHUB_ENV"
    ;;
  pack)
    tar cf built.tar "$build/demo" "$build/target-demo/release/$library" "$build/target-demo/release/gdsuite-workbench$exe" \
      $(cd "$root" && for path in "$build/Godot.app" "$build/art"; do [ ! -e "$path" ] || echo "$path"; done) "target/debug/gdsuite$exe"
    ;;
  unpack) tar xf built.tar && rm built.tar ;;
  session|modes)
    if [ "$RUNNER_OS" = Linux ]; then
      Xvfb :99 -screen 0 1280x800x24 > /dev/null 2>&1 &
      export DISPLAY=:99
    fi
    export WORKBENCH_STEP=prebuilt WORKBENCH_PATIENCE=3
    cd apps/workbench
    if [ "$step" = session ]; then
      mkdir -p "$temporary/shots"
      time ./check.sh session open | tee opened.txt
      name=$(sed -n 's/^session \([^ ]*\) open.*/\1/p' opened.txt)
      ./check.sh session do "$name" select ExtraFloor1
      ./check.sh session do "$name" run Duplicate
      ./check.sh session do "$name" shot "$temporary/shots/session.png"
      ./check.sh session do "$name" run Undo
      ./check.sh session close "$name"
    else
      # One mode in four, so that each part has some of every kind. `script` measures
      # its own speed.
      modes=$({ printf 'inspector|session|'; sed -n 2p tests/platformer.sh | sed 's/.*\[\(.*\)\]/\1/'; } | tr '|' '\n' | awk -v part="$1" 'NR % 4 == part')
      ./check.sh e2e -j 3 $modes
    fi
    ;;
esac
