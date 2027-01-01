# Godot GDScript cases

The .gd and .out pairs are unchanged from Godot 4.8-stable,
[parser/features](https://github.com/godotengine/godot/tree/4.8-stable/modules/gdscript/tests/scripts/parser/features)
for number_separators and number_literals_with_sign and
[runtime/features](https://github.com/godotengine/godot/tree/4.8-stable/modules/gdscript/tests/scripts/runtime/features)
for object_constructor and the four compare_* cases.
See [LICENSE.txt](LICENSE.txt).

The engine unit test invokes each test function as the sole startup callback
and compares its stdout with the corresponding expected output after the
GDTEST_OK status line. It does not run the upstream test driver.
