# gdsuite

> **Beta.** GDSuite works on real projects and is tested on Godot 4.6 to 4.8,
> on Windows, macOS and Linux. Until 1.0, settings and behaviour may still
> change between minor versions: see the
> [releases](https://github.com/q-rault/gdsuite/releases) before updating, and
> [open an issue](https://github.com/q-rault/gdsuite/issues) when something
> breaks. GDSuite rewrites scripts when it formats, fixes or renames: keep your
> project in version control, such as Git, so you can see and undo each change.

GDSuite keeps a Godot project tidy, correct and easy to change: it formats and
lints GDScript, compile-checks the project with Godot, runs your tests, and
measures code health, with one command:

```bash
gdsuite check
```

**[Read the docs](https://q-rault.github.io/gdsuite/)**, starting with
[Install](https://q-rault.github.io/gdsuite/install): get the addon from the
Godot Asset Store and let it download `gdsuite` (no terminal needed), or
download `gdsuite` from the [releases](https://github.com/q-rault/gdsuite/releases)
(no Rust needed) or `cargo install gdsuite`, then run `gdsuite init` in your
project.

You only install gdsuite: these tools are built into it, at versions tested
together. Each also works on its own:

| Tool | Role | Source |
| --- | --- | --- |
| `gdtidy` | Format and lint | [crates/gdtidy](https://github.com/q-rault/gdsuite/tree/main/crates/gdtidy) |
| `gdcompile` | GDScript and shader compile errors, broken references | [crates/gdcompile](https://github.com/q-rault/gdsuite/tree/main/crates/gdcompile) |
| `gdtest` | Tests | [crates/gdtest](https://github.com/q-rault/gdsuite/tree/main/crates/gdtest) |
| `gdhealth` | Code health and architecture | [crates/gdhealth](https://github.com/q-rault/gdsuite/tree/main/crates/gdhealth) |

gdtidy, gdtest and gdhealth parse GDScript with [gdsyntax](https://github.com/q-rault/gdsuite/tree/main/crates/gdsyntax). Every tool is a single binary, so setup needs no Python.

## Quick start

```bash
cd path/to/my-game     # the folder with project.godot
gdsuite check          # format check, lint, compile check, code health
gdsuite check --fix    # fix what can be fixed safely, then check
gdsuite test           # run the tests in test/
gdsuite hook install   # check what changed before each commit
```


Settings go in one file, `gdsuite.toml`, next to `project.godot`; nothing is
needed to start. The [docs](https://q-rault.github.io/gdsuite/) cover the
editor addon, CI, every setting and every command.

## GDSuite Workbench

[GDSuite Workbench](apps/workbench/) is an experimental editor for Godot 4.8
projects, written in Rust, for Macs with Apple Silicon. It is not part of
GDSuite's releases: build it from source. Its documentation is in French.

## GitHub Action

The GDSuite action installs the Godot your project is for and GDSuite, runs
`gdsuite test` and `gdsuite check`, and shows lint and compile problems on
the lines of the pull request. It runs on Linux, Windows and macOS runners,
and keeps Godot in the Actions cache.

```yaml
name: check
on:
  push:
    branches: [main]
  pull_request:

jobs:
  check:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      security-events: write   # to show problems on pull requests
    steps:
      - uses: actions/checkout@v5
      - uses: q-rault/gdsuite@v0
```

Every input is optional:

| Input | Default | Description |
| --- | --- | --- |
| `project-root` | `.` | The folder with `project.godot`, from the repository's root |
| `godot-version` | The one in `project.godot`, at its newest patch | GDSuite supports Godot 4.6, 4.7 and 4.8: `4.8`, `4.7.2`, `4.6.3`, or `none` for checks that don't need Godot |
| `gdsuite-version` | The project's editor addon version, else the latest | A GDSuite version, such as `0.15.0`, or `latest` |
| `check` | `true` | Run `gdsuite check` |
| `test` | `auto` | Run `gdsuite test`: `true`, `false`, or `auto` (when there is a `test/` folder) |
| `sarif` | `auto` | Problems on pull requests: `auto` (public repositories), `true`, `false`, or `file` |
| `token` | `github.token` | The token that uploads the problems to code scanning |

Afterwards `gdsuite` is on the `PATH` and `GODOT_EXE` points at Godot, so
later steps can run any `gdsuite` command. More in [Run it in
CI](https://q-rault.github.io/gdsuite/ci).

## Feedback

Something wrong or confusing? [Report a problem](https://github.com/q-rault/gdsuite/issues/new?template=bug.yml),
or from the editor with **⚙ → Report a Problem…**. Ideas are welcome too:
[share one](https://github.com/q-rault/gdsuite/issues/new?template=idea.yml).

## Development

The CLI and tools share a Cargo workspace. Clone this repository, install
Rust 1.96 or later, and work from the root. Cargo uses the sources in
`crates/` directly, so a change to a tool and its CLI integration can be
tested and reviewed in one pull request.

```bash
cargo run --locked -p gdsuite -- --help
cargo test --locked -p gdcompile -p gdsuite
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Use `cargo tree --workspace --invert gdsyntax` to see which packages depend
on the parser. Run a tool directly with `cargo run -p gdtidy -- --help` or
substitute another tool's package name.

The docs site is in [`docs/`](docs/) (see its README); releases are described
in [RELEASING.md](RELEASING.md).

## License

MIT or Apache-2.0, at your option.
