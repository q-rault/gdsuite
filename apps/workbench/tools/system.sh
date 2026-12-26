# What differs from one system to another in the scripts. Sourced by open.sh,
# check.sh and tests/platformer.sh, with $editor set to this checkout's apps/workbench.
#
#   $temporary  where the copies of the projects go: a short path, since the path
#               of a socket is limited to about 104 bytes
#   $library    the file name of the engine library
#   $exe        what ends the name of a program
#   $support    where applications keep their files, in a HOME
#
# tools/shims has the commands of macOS that the other systems lack.
exe=
# Removes a folder, also when a program that just ended still holds it.
remove() { rm -rf "$@"; }
# Every process, with its id and its command.
processes() { ps -axo pid=,command=; }
case "$(uname -s)" in
  Darwin) temporary=/private/tmp library=libengine.dylib support="Library/Application Support" workbench_logs="Library/Logs/GDSuite Workbench" ;;
  Linux)
    temporary=/tmp library=libengine.so support=.local/share workbench_logs=".local/state/GDSuite Workbench"
    PATH="$editor/tools/shims/linux:$PATH"
    ;;
  MINGW*|MSYS*)
    # Git Bash. Every path is C:/…, for the programs of Windows too, so nothing
    # needs to be converted between the two.
    remove() {
      for _ in 1 2 3 4 5 6 7 8 9 10; do
        rm -rf "$@" 2> /dev/null && return
        sleep 0.2
      done
      rm -rf "$@"
    }
    processes() {
      powershell.exe -NoProfile -Command 'Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId) $($_.CommandLine)".Replace("\", "/") }'
    }
    export MSYS2_ARG_CONV_EXCL='*' PYTHONUTF8=1
    pwd() { command pwd -W; }
    editor=$(cygpath -m "$editor")
    temporary=$(cygpath -m -l "${TEMP:-/tmp}") library=engine.dll exe=.exe support=AppData/Roaming workbench_logs="AppData/Local/GDSuite Workbench/logs"
    PATH="$(cygpath -u "$editor")/tools/shims/windows:$PATH"
    PYTHONPATH="$editor/tools/shims/windows"
    export PYTHONPATH
    ;;
  *) echo "GDSuite Workbench does not know this system: $(uname -s)" >&2; exit 2 ;;
esac
# Godot's own folder, in a HOME: in lowercase on Linux only.
godot_data=$support/Godot
[ "$support" != .local/share ] || godot_data=$support/godot
export PATH WORKBENCH_TEMPORARY="$temporary"
