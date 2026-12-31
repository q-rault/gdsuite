#!/bin/bash
editor=$(cygpath -m "$(cd "$(dirname "$0")/../.." && pwd)")
# wb.sh open PROJECT SCENE | wb.sh close | wb.sh COMMAND…: the editor open on the project.
[ "$1" = open ] && { project=$(cygpath -m -a "$2"); set -- open "$project" "$3"; }
cd "$editor"; export GODOT_APP WORKBENCH_PLATFORMER WORKBENCH_STEP=prebuilt
state=$SPIKE_WORK/session
case "$1" in
  open)
    began=$(date +%s%N)
    out=$(./check.sh session open "$(cygpath -m "$2")" "$3") || { echo "$out"; exit 1; }
    name=$(echo "$out" | awk '/^session/{print $2}')
    printf '%s\n%s\n%s\n' "$name" "$(cygpath -m "$2")" "$3" > "$state"
    echo "$name $(( ($(date +%s%N) - began) / 1000000 ))" >> "$SPIKE_WORK/opens.txt"
    echo "open" ;;
  close) ./check.sh session close "$(sed -n 1p "$state")" > /dev/null; echo closed ;;
  *)
    name=$(sed -n 1p "$state"); folder=$(cygpath -m "$(cd /tmp && pwd -W)")/swb-session.$name
    "$editor/.build/demo/GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench.exe" --do "$folder/socket" "$@"; code=$?
    # The session works on a copy: what it saved goes back to the project.
    scene=$(sed -n 3p "$state")
    case " $* " in *" save "*) [ $code = 0 ] && cp "$folder/project/$scene" "$(sed -n 2p "$state")/$scene" ;; esac
    exit $code ;;
esac
