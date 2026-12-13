# gdtest Runtime Addon

`gdtest init` installs this folder into your Godot project as `addons/gdtest/`, at the version that **matches your `gdtest` CLI** (requires the gdtest executable; Godot 4.6 or 4.7; older 4.x versions still run but are deprecated).

This addon is the runtime side of gdtest. The Rust CLI discovers tests and manages workers; the scripts in this folder execute those tests inside Godot.

Files included:

- `gdtest_worker.gd`: worker entrypoint used by the `gdtest` CLI
- `gdt.gd`: assertion, mocking, async, snapshot, and property-test helpers (`class_name Gdt`)
- `gd_test.gd`: optional base class for instance-style tests (`class_name GdTest`)
- `scene_runner.gd`: helper for scene-driven tests
- `gdunit4_compat.gd` and `gdunit4_chain.gd`: compatibility helpers used by gdUnit4 migrations

Typical CLI usage:

```sh
gdtest test/ --harness addons/gdtest/gdtest_worker.gd
```

Typical test file:

```gdscript
extends GdTest

func test_player_takes_damage() -> void:
    assert_eq(health.current, 10)
```

You can also call `Gdt.*` statically from scripts that already extend another engine type.
