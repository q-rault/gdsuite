# Workflows

What each workflow is for, and when it runs. Each file's comments say more.

## On pull requests and main

| Workflow | Checks | Runs when |
| --- | --- | --- |
| `ci` | Format, Clippy, packaging, all tests on every supported Godot, the install scripts | Always, but only [the jobs the change can affect](#skipping-safely) |
| `engine` | Engine and extension checks, Godot 4.8 headless traces, PCK interchange and known corpus differences on Linux and Windows | Engine, starter project, gdsyntax, root manifest, Godot setup action or workflow changes |
| `workbench` | GDSuite Workbench on Linux: end-to-end tests without a window, unit tests and Clippy | `apps/workbench/` or the code of a crate it uses changes. A pull request on the crates alone skips the end-to-end tests. On main, only what no pull request tested |
| `workbench macos` | Workbench's build, unit tests and Clippy on macOS | Code that only macOS compiles changes; also [once a day](#macos) |
| `workbench package` | The macOS app of Workbench opens a project without Rust; keeps the app for 7 days | What makes the app changes, or by hand on any branch |
| `workbench godot tools` | `godot-tools.toml` against the code; on Mondays, against the latest Godot | Workbench's code or tool lists change |
| `docs` | Builds the GDSuite docs and Playground, and the Engine docs | On pull requests, only the site that the change can affect. Deploys on dispatch to `main` from `Publish release` or by hand |
| `Publish Workbench release` | Builds the standalone docs | On Workbench docs pull requests |
| `vscode`, `zed` | The editor extensions | The extension changes; for `vscode`, also the LSP and, on main, gdanalyzer or gdsyntax |
| `action e2e` | The GitHub Action, as a project uses it | `action.yml` or `action/` changes |
| `setup-godot` | The action that installs Godot in the other workflows | That action or `godot-versions.json` changes |
| `audit` | Dependencies against RustSec; also on Mondays | `Cargo.lock` changes |
| `godot-sync` | gdsyntax's copies of Godot's tests and tables; also on Mondays | Those copies change |
| `upstream-api-coverage` | How much of GUT and gdUnit4 migrates; also on Mondays | The migration changes (pull requests only) |
| `upstream-migration-e2e` | Real GUT and gdUnit4 suites, migrated and run; also monthly | The migration or gdtest's runner changes (pull requests only) |

## macOS

GitHub has few macOS runners, and cancels a job that finds none within 15 minutes.
So macOS is tested where a problem would otherwise reach a user, not on each change:

- GDSuite: Clippy checks its macOS code from Linux on each change. `e2e` runs all its
  tests on macOS before each nightly and each release, and `build-artifacts` builds it.
- Workbench: `workbench macos` runs each night if Workbench changed since it last
  passed, and on pull requests that change `engine/`, `shared/`, `launcher/`,
  `host/src/system/`, `host/src/keys.rs` or the dependencies. Start it by hand on
  a branch for anything else. Its release tests it in real windows.
- The GitHub Action and `setup-godot`: one job on main when they change.
- Engine: built for macOS on Linux, without Apple's SDK, whose licence forbids it there.
  A Mac then tries the package: a failure stops the release. If no Mac comes at all, the
  release goes on with a warning.

### When GitHub has no Mac

Releases, nightlies and Workbench's daily run ask for a Mac through `on-a-mac.yml`. It
starts `mac` on GitHub's Macs, and after 5 minutes also asks a spare Mac. The first that
starts does the work, and the other is cancelled. `mac-jobs.yml` has the steps for both.

The spare Mac is a runner of a private repository, never of this one: a pull request could
otherwise run its code there. It refuses a commit that is neither on main nor tagged as a
release, so pull requests and branches only use GitHub's Macs. Without the
`SPARE_MAC_TOKEN` secret (see RELEASING.md), only GitHub's are asked.

## Workbench's end-to-end tests

`build` compiles Workbench once, nine jobs named `modes N of 9` share its modes,
and `modes` sums them up: its summary names each mode that failed, and why. The
logs, and the last picture of each failed mode, are in the `modes-N` artifacts.
No mode is run again by itself. A `modes N of 9` job stays green when a mode fails:
only `modes` turns red, once.

A new push doesn't cancel the jobs of the one before: push a fix as soon as it is ready.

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
| `Workbench nightly` | Publishes the Workbench that passed on Linux and macOS, if it changed: a source prerelease | After each `workbench macos` on main, so once a day |
| `differential` | Measures gdanalyzer against Godot on real projects, and opens a pull request with the totals | Mondays |
| `godot-releases` | Opens a pull request for a new Godot patch, an issue for a new series | Mondays |
| `Cache cleanup` | Deletes caches unused for 3 days | Mondays |

## By hand

| Workflow | Does |
| --- | --- |
| `Cut release` | Tests, bumps the versions of GDSuite and of the changed crates, tags, then starts `Publish release` |
| `Publish release` | Publishes the tag to crates.io, GitHub and the extension marketplaces |
| `docs` | Rebuilds and deploys the published GDSuite versions from `main` |
| `Publish Workbench release` | Tests in real macOS windows, builds the docs, and publishes a Workbench source release |
| `Publish Engine release` | Verifies Godot 4.8 conformance and packages Engine for Linux, Windows and macOS. Leave dry run enabled to build without publishing |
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

- `rerun no runner`: on pull requests, reruns a `ci`, `workbench`, `workbench macos`,
  `workbench package` or `Publish Engine release` run that only failed for want of a runner, up to its third attempt.

## Skipping safely

`scripts/ci_plan.py` decides what `ci`, `workbench`, `docs` and `workbench macos` skip, and
`scripts/test_ci_plan.py` tests it. For `ci`, its `AREAS` table gives the jobs that a
change to each folder can affect: a page of the docs only runs the tests on Linux,
gdtidy starts no Godot, Engine and Workbench start nothing as they have their own
workflows, and a file that the table doesn't know runs everything.
Update it when a test starts to read files of another folder. On main, `ci` compares with the last commit
it passed on, not with the previous one: `Nightly` and `Cut release` trust a
green `ci`, so a skipped run must never hide an untested commit.
