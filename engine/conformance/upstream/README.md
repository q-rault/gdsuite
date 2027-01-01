# Godot GDScript cases

The .gd and .out pairs are unchanged from Godot 4.8-stable,
[parser/features](https://github.com/godotengine/godot/tree/4.8-stable/modules/gdscript/tests/scripts/parser/features)
for number_separators and number_literals_with_sign and
[runtime/features](https://github.com/godotengine/godot/tree/4.8-stable/modules/gdscript/tests/scripts/runtime/features)
for object_constructor and the four compare_* cases.
See [LICENSE.txt](LICENSE.txt).

The [gate](../gate.py) runs each of them with `--gdscript-test`, which checks
the analyzer's report and calls `test()` as Godot's runner does, and compares
the whole output. The [GDScript runner](../gdscript.py) also runs them with the
rest of Godot's tests.
