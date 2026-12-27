# What differs from one system to another in the scripts. Sourced by open.sh,
# check.sh and tests/platformer.sh, with $editor set to this checkout's apps/workbench.
#
#   $temporary       where the copies of the projects go: a short path, since the
#                    path of a socket is limited to about 104 bytes
#   $library         the file name of the engine library
#   $workbench_logs  the logs of the editor, in a HOME
#   $godot_data      Godot's own folder, in a HOME
#   remove_session   removes the folder of a session that ended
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
  *) echo "GDSuite Workbench does not know this system: $(uname -s)" >&2; exit 2 ;;
esac
export WORKBENCH_TEMPORARY="$temporary"
