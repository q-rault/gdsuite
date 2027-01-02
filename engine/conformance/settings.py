"""Write engine/src/gdscript/settings.tsv: the settings Godot registers, with their default values.

GODOT_EXE is the pinned build. The settings come in the order of ProjectSettings.get_property_list().
The columns are their name, order, usage, type, hint, hint string, and value as var_to_str writes it
(numbers have all their digits). conformance/settings compares what the engine makes from this file.
"""

import os
from pathlib import Path
import subprocess
import tempfile

from compare import HERE

SETTINGS = HERE.parent / "src/gdscript/settings.tsv"
SCRIPT = """extends SceneTree

func written(value: Variant) -> String:
	if typeof(value) == TYPE_FLOAT and str_to_var(var_to_str(value)) != value:
		return JSON.stringify(value, "", true, true)
	return var_to_str(value).replace("\\n", " ")

func _initialize() -> void:
	var out := PackedStringArray()
	for p in ProjectSettings.get_property_list():
		if not ProjectSettings.has_setting(p.name):
			continue
		var value: Variant = ProjectSettings.get_setting(p.name)
		assert(value == ProjectSettings.property_get_revert(p.name))
		var columns := [p.name, ProjectSettings.get_order(p.name), p.usage, p.type, p.hint, p.hint_string, written(value)]
		assert(not "\\t".join(columns.slice(5)).trim_prefix(p.hint_string + "\\t").contains("\\t"))
		out.append("\\t".join(columns))
	FileAccess.open(OS.get_cmdline_user_args()[0], FileAccess.WRITE).store_string("\\n".join(out) + "\\n")
	quit()
"""


def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        project = Path(folder)
        (project / "project.godot").write_text("config_version=5\n", encoding="utf-8")
        (project / "settings.gd").write_text(SCRIPT, encoding="utf-8")
        written = project / "settings.tsv"
        env = dict(os.environ, APPDATA=folder, LOCALAPPDATA=folder, XDG_DATA_HOME=folder,
                   XDG_CONFIG_HOME=folder, XDG_CACHE_HOME=folder)
        result = subprocess.run([env["GODOT_EXE"], "--headless", "--no-header", "--path", project,
                                 "-s", "res://settings.gd", "--", written.as_posix()],
                                env=env, capture_output=True, timeout=120)
        if result.returncode or result.stderr or not written.is_file():
            raise SystemExit(result.stderr.decode("utf-8", "replace"))
        text = written.read_text(encoding="utf-8")
    SETTINGS.write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
