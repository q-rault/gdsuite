# Godot GDScript cases

The .gd and .out pairs are unchanged from Godot 4.8-stable,
[parser/features/number_separators](https://github.com/godotengine/godot/tree/4.8-stable/modules/gdscript/tests/scripts/parser/features)
and [runtime/features/object_constructor](https://github.com/godotengine/godot/tree/4.8-stable/modules/gdscript/tests/scripts/runtime/features).
See [LICENSE.txt](LICENSE.txt).

The engine unit test invokes each test function as the sole startup callback
and compares its stdout with the corresponding expected output after the
GDTEST_OK status line. It does not run the upstream test driver.
