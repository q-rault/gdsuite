# Workflows

What each workflow is for, and when it runs. Each file's comments say more.

## On pull requests and main

| Workflow | Checks | Runs when |
| --- | --- | --- |
| `ci` | Format, Clippy, packaging, all tests on every supported Godot, the install scripts | Always. A change to `apps/` alone only runs `plan` and `check` |
| `workbench` | GDSuite Workbench: end-to-end tests without a window, unit tests and Clippy on Linux; build, unit tests and Clippy on macOS | `apps/workbench/` or a crate it uses changes. On main, only what no pull request tested |
| `workbench godot tools` | `godot-tools.toml` against the code; on Mondays, against the latest Godot | Workbench's code or tool lists change |
| `docs` | Builds the GDSuite docs and Playground | On relevant pull requests; deploys after a successful GDSuite release |
| `Publish Workbench release` | Builds the standalone docs | On Workbench docs pull requests |
| `vscode`, `zed` | The editor extensions | The extension changes; for `vscode`, also the LSP, gdanalyzer or gdsyntax |
| `action e2e` | The GitHub Action, as a project uses it | `action.yml` or `action/` changes |
| `setup-godot` | The action that installs Godot in the other workflows | That action or `godot-versions.json` changes |
| `audit` | Dependencies against RustSec; also on Mondays | A `Cargo.toml` or `Cargo.lock` changes |
| `godot-sync` | gdsyntax's copies of Godot's tests and tables; also on Mondays | Those copies change |
| `upstream-api-coverage` | How much of GUT and gdUnit4 migrates; also on Mondays | The migration changes (pull requests only) |
| `upstream-migration-e2e` | Real GUT and gdUnit4 suites, migrated and run; also monthly | The migration or gdtest's runner changes (pull requests only) |

Pull requests don't wait for macOS, except for Workbench, whose users have it.
GitHub cancels a job that finds no runner within 15 minutes, and this mostly
happens on macOS. Workbench's macOS job starts once its Linux build passed.

## Workbench's end-to-end tests

`build` compiles Workbench once, nine jobs named `modes N of 9` share its modes,
and `modes` sums them up: its summary names each mode that failed, and why. The
logs, and the last picture of each failed mode, are in the `modes-N` artifacts.
No mode is run again by itself. A `modes N of 9` job stays green when a mode fails:
only `modes` turns red, once.

A new push doesn't cancel the Linux jobs of the one before, only its macOS job.
Push a fix as soon as it is ready.

The runners have no graphics card, so Mesa draws with the processor and the
tests get longer time limits. A mode that cannot pass there is listed with its
reason in `apps/workbench/tests/linux-known.txt`. `modes` fails when a mode that
is not listed fails, and when a listed one passes.

These tests run the code of pull requests, also from forks: only on GitHub's own
runners, with a read-only token, and with actions pinned to a commit. Only main
saves the build caches.

## On a schedule

| Workflow | Does | When |
| --- | --- | --- |
| `Nightly` | Publishes a nightly when main has something new to ship, at most every 12 hours | Checks hourly |
| `differential` | Measures gdanalyzer against Godot on real projects, and opens a pull request with the totals | Mondays |
| `godot-releases` | Opens a pull request for a new Godot patch, an issue for a new series | Mondays |
| `Cache cleanup` | Deletes caches unused for 3 days | Mondays |

## By hand

| Workflow | Does |
| --- | --- |
| `Cut release` | Tests, bumps the versions of GDSuite and of the changed crates, tags, then starts `Publish release` |
| `Publish release` | Publishes the tag to crates.io, GitHub and the extension marketplaces |
| `Publish Workbench release` | Tests in real macOS windows, builds the docs, and publishes a Workbench source release |
| `Screenshots` | Takes the docs' editor screenshots again |
| `engine-data` | Extracts the engine API of a Godot version for gdanalyzer |

## Called by others

- `e2e`: gdsuite against real Godots. `Nightly` and `Cut release` start with it.
- `build-artifacts`: the archives and the addon, for `Nightly` and `Publish release`.
- `Alert on failure` (`alert`, `alert-on-failure`): opens an issue when a
  workflow fails on main or on an `auto/*` branch, and closes it when it passes
  again. When a run only failed for want of a runner, it reruns it instead,
  unless a newer push already runs the same workflow.

## After another workflow

- `rerun no runner`: on pull requests, reruns a `ci` or `workbench` run that only
  failed for want of a runner, up to its third attempt.

## Skipping safely

`scripts/ci_plan.py` decides what `ci` and `workbench` skip, and
`scripts/test_ci_plan.py` tests it. On main, `ci` compares with the last commit
it passed on, not with the previous one: `Nightly` and `Cut release` trust a
green `ci`, so a skipped run must never hide an untested commit.
