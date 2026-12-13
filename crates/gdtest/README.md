# gdtest

Fast Godot 4 test runner with a Rust CLI and a small GDScript harness. It is tested on Godot 4.6, 4.7 and 4.8; older 4.x versions still run, with a deprecation warning.

- Parallel workers with persistent Godot processes
- Discovery without starting Godot
- File or per-test isolation
- Watch mode, retries, sharding, coverage, HTML reports, mutation testing
- Migration helpers for GUT and gdUnit4

gdtest is part of [GDSuite](https://q-rault.github.io/gdsuite/), which runs it as `gdsuite test` and from the Godot editor's Tests dock. Its documentation is on GDSuite's site.

## Install

```sh
cargo install gdtest
```

Or install [gdsuite](https://q-rault.github.io/gdsuite/install), which includes gdtest.

Then, in your Godot project, install the runtime addon (`addons/gdtest/`) and the editor plugin:

```sh
gdtest init                # --no-editor leaves the editor plugin out
```

Enable **gdtest Editor** once in **Project → Project Settings → Plugins**. gdtest finds Godot through `--godot-exe`, `GODOT_EXE`, `gdtest.toml`, or the usual install locations.

## Example

Put test files under `test/` and extend `GdTest`:

```gdscript
extends GdTest

func test_arithmetic() -> void:
    assert_eq(1 + 1, 2)

func test_async() -> void:
    await wait_physics_frames(3)
    assert_true(Engine.get_physics_frames() > 0)
```

```sh
gdtest test/                                   # the whole suite
gdtest test/test_example.gd::test_arithmetic   # one test
gdtest test/ --watch                           # again on each change
```

## Documentation

- [Your first test](https://q-rault.github.io/gdsuite/testing/first-test), [testing scenes and input](https://q-rault.github.io/gdsuite/testing/scenes), [mocks](https://q-rault.github.io/gdsuite/testing/mocks), [snapshots](https://q-rault.github.io/gdsuite/testing/snapshots)
- [Running tests](https://q-rault.github.io/gdsuite/testing/running) and [beyond](https://q-rault.github.io/gdsuite/testing/advanced): isolation, watch, sharding, coverage, benchmarks, mutation testing
- Reference: [options](https://q-rault.github.io/gdsuite/reference/test-options), [settings](https://q-rault.github.io/gdsuite/reference/test-settings), [assertions](https://q-rault.github.io/gdsuite/reference/assertions), [mock API](https://q-rault.github.io/gdsuite/reference/mock-api), [scene runner API](https://q-rault.github.io/gdsuite/reference/scene-runner-api)
- Coming from [GUT](https://q-rault.github.io/gdsuite/existing-project/from-gut) or [gdUnit4](https://q-rault.github.io/gdsuite/existing-project/from-gdunit4)

The pages' sources are in [`docs/`](docs/): edit them there.

## Workspace

- [`src/`](src/): CLI runner
- [`gdtest-analysis`](../gdtest-analysis/): GDScript discovery and migration library
- `addons/gdtest/`: runtime harness shipped into Godot projects
- `addons/gdtest_editor/`: optional editor UI
- `benchmarks/`: benchmark and evaluation scripts, comparing gdtest with GUT and gdUnit4 ([README](benchmarks/README.md))

## License

Dual licensed under MIT or Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
