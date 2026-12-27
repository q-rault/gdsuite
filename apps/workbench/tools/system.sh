# What differs from one system to another in the scripts. Sourced by open.sh,
# check.sh and tests/platformer.sh, with $editor set to this checkout's apps/workbench.
#
#   $temporary       where the copies of the projects go: a short path, since the
#                    path of a socket is limited to about 104 bytes
#   $library         the file name of the engine library
#   $workbench_logs  the logs of the editor, in a HOME
#   $godot_data      Godot's own folder, in a HOME
#   $exe             what ends the name of a program
#   remove           removes folders
#   remove_session   removes the folder of a session that ended
#   processes        every process, with its id and its command
#   hide_windows     starts this script again where no window can reach the user
exe=
remove() { rm -rf "$@"; }
processes() { ps -axo pid=,command=; }
hide_windows() { :; }
case "$(uname -s)" in
  Darwin)
    temporary=/private/tmp library=libengine.dylib
    workbench_logs="Library/Logs/GDSuite Workbench" godot_data="Library/Application Support/Godot"
    remove_session() { rm -rf "$1"; }
    ;;
  Linux)
    temporary=/tmp library=libengine.so
    workbench_logs=".local/state/GDSuite Workbench" godot_data=.local/share/godot
    # When the editor is killed, its Godot ends a little later, and Mesa may then
    # write the shaders it keeps in a folder that was already removed.
    remove_session() {
      for _ in 1 2 3 4 5 6 7 8 9 10; do
        # Under `set -e`, a folder that fills again meanwhile must not end the loop.
        rm -rf "$1" 2> /dev/null || true
        sleep 0.3
      done
      rm -rf "$1"
    }
    # The commands of macOS that Linux lacks.
    PATH="$editor/tools/shims/linux:$PATH"
    export PATH
    ;;
  MINGW*|MSYS*)
    # Git Bash. Every path is C:/…, for the programs of Windows too, so nothing
    # needs to be converted between the two.
    export MSYS2_ARG_CONV_EXCL='*' PYTHONUTF8=1
    pwd() { command pwd -W; }
    editor=$(cygpath -m "$editor")
    temporary=$(cygpath -m -l "${TEMP:-/tmp}") library=engine.dll exe=.exe
    workbench_logs="AppData/Local/GDSuite Workbench/logs" godot_data=AppData/Roaming/Godot
    # Windows keeps the files of a program that is still ending.
    remove() {
      for _ in 1 2 3 4 5 6 7 8 9 10; do
        rm -rf "$@" 2> /dev/null && return
        sleep 0.2
      done
      rm -rf "$@"
    }
    remove_session() { remove "$1"; }
    processes() {
      powershell.exe -NoProfile -Command '[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.CommandLine)".Replace("\", "/") -replace "\s+", " " }'
    }
    # `stay` or `stop`, then the script and its arguments: see hidden_desktop.py.
    hide_windows() {
      [ -z "${WORKBENCH_DESKTOP:-}" ] || return 0
      local ending=$1 script=$2
      shift 2
      export WORKBENCH_DESKTOP=1
      exec python "$editor/tools/hidden_desktop.py" "$ending" "$(cygpath -m "$BASH")" "$(cygpath -m -a "$script")" "$@"
    }
    # The commands of macOS that Git Bash lacks, and Python's lines ended as elsewhere.
    PATH="$(cygpath -u "$editor")/tools/shims/windows:$PATH"
    PYTHONPATH="$editor/tools/shims/windows"
    export PATH PYTHONPATH
    ;;
  *) echo "GDSuite Workbench does not know this system: $(uname -s)" >&2; exit 2 ;;
esac
export WORKBENCH_TEMPORARY="$temporary"
