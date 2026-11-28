# gdsuite

GDSuite keeps a Godot project tidy, correct and easy to change: it formats and
lints GDScript, type checks the project with Godot, runs your tests, and
measures code health, with one command:

```bash
gdsuite check
```

**[Read the docs](https://q-rault.github.io/gdsuite/)**, starting with
[Install](https://q-rault.github.io/gdsuite/install): download `gdsuite` from
the [releases](https://github.com/q-rault/gdsuite/releases) (no Rust needed),
or `cargo install gdsuite`, then run `gdsuite init` in your project.

You only install gdsuite: these tools are built into it, at versions tested
together. Each also works on its own:

| Tool | Role | Repository | Docs |
| --- | --- | --- | --- |
| `gdtidy` | Format and lint | [github.com/q-rault/gdtidy](https://github.com/q-rault/gdtidy) | [docs](https://q-rault.github.io/gdtidy/) |
| `gdtypecheck` | GDScript and shader compile errors, broken references | [github.com/q-rault/gdtypecheck](https://github.com/q-rault/gdtypecheck) | [docs](https://q-rault.github.io/gdtypecheck/) |
| `gdtest` | Tests | [github.com/q-rault/gdtest](https://github.com/q-rault/gdtest) | [docs](https://q-rault.github.io/gdtest/) |
| `gdhealth` | Code health and architecture | [github.com/q-rault/gdhealth](https://github.com/q-rault/gdhealth) | [docs](https://q-rault.github.io/gdhealth/) |

gdtidy, gdtest and gdhealth parse GDScript with [gdsyntax](https://github.com/q-rault/gdsyntax). Every tool is a single binary, so setup needs no Python.

## Quick start

```bash
cd path/to/my-game     # the folder with project.godot
gdsuite check          # format check, lint, type check, code health
gdsuite check --fix    # fix what can be fixed safely, then check
gdsuite test           # run the tests in test/
```

Settings go in one file, `gdsuite.toml`, next to `project.godot`; nothing is
needed to start. The [docs](https://q-rault.github.io/gdsuite/) cover the
editor addon, CI, every setting and every command.

## Development

```bash
cargo fmt
cargo clippy --all-targets
cargo test
```

The docs site is in [`docs/`](docs/) (see its README); releases are described
in [RELEASING.md](RELEASING.md).

## License

MIT or Apache-2.0, at your option.
