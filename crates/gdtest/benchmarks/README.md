# Benchmarks

The tools here:

- `bench.sh` + `report.py`: time gdtest, GUT and gdUnit4 on the same tests.
- `api_coverage.py`: measure how much of GUT's and gdUnit4's public API the migration (`gdtest migrate`) handles.
- `docs_api_sync.py`: check the API tables of the migration guides against that measure.
- `migration_e2e.py`: migrate GUT's and gdUnit4's own test suites and check the migrated tests give the same results.
- `migration_corpus.py`: migrate game tests written GUT- and gdUnit4-style (`migration_corpus/`) and check each behaves as expected.
- `eval_gut_game.sh` / `eval_gdunit4_game.sh` + `templates/`: collect evidence before migrating a real project.

## What the numbers do and don't show

So far the timings come from **small prototype projects** (a few dozen tests) on one machine. gdtest has not been benchmarked on a large production suite yet. Read results with these limits in mind:

- **gdtest is not faster in every case.** On per-test-isolated files (`--isolation test`), gdtest starts a fresh Godot process for each test. GUT and gdUnit4 run every test in one process, so they do less work there and can be faster. In the sample run below, GUT was 1.3x faster on that kind of file.
- **The tests are written for gdtest.** GUT and gdUnit4 run copies converted by `transpile.py`, so the benchmark measures runner overhead on gdtest-style tests. It does not show how GUT or gdUnit4 perform on suites written for them.
- **Parallelism changes the picture.** `-j 4` runs several Godot processes, while GUT and gdUnit4 use one. To compare per-test overhead, use `-j 1` or `--j-sweep`. On small suites, more workers can be slower because start-up costs more than it saves.
- **Small suites are dominated by Godot start-up.** The ratio changes with suite size, test kind (pure logic, scenes, physics) and hardware.

Sample run on the lol-clone prototype (Apple Silicon, Godot 4.7.2, 2 runs, 3 files):

| Files | gdtest j=1 | gdtest j=4 | GUT | gdUnit4 | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| 2 pure-logic files, 22 tests | 0.56s | 0.76s | 1.08s | 1.25s | gdtest j=1 ~1.9x faster than GUT and ~2.2x faster than gdUnit4 |
| 1 `--isolation test` file, 15 tests | 14.5s | — | 11.2s | not measured | GUT 1.3x faster |

Measure your own project before you quote any of these numbers.

## Timing: `bench.sh`

Prerequisites:

- `GODOT_EXE` set in `.env` at the repo root or in your environment
- `cargo build -p gdtest --release`
- `GODOT_PROJECT_PATH` pointing to a Godot project with gdtest tests, and GUT and/or gdUnit4 installed under `addons/` if you want them compared. A missing addon is skipped.

```sh
# Every `extends GdTest` file under test/, gdtest vs GUT vs gdUnit4
GODOT_PROJECT_PATH=~/my-game just bench

# Compare at j=1, 4 and 8 (GUT and gdUnit4 are timed once)
GODOT_PROJECT_PATH=~/my-game just bench --j-sweep

# Choose files and group them into categories with a manifest
GODOT_PROJECT_PATH=~/my-game MANIFEST=~/my-game/bench.manifest just bench --tool all
```

Manifest format: one line per file, paths relative to the project. The isolation defaults to `file` and the category to `all`:

```text
# path                              isolation  category
test/unit/test_damage.gd            file       logic
test/scenes/test_minion_spawn.gd    file       scene
test/cases/test_respawn_timer.gd    test       isolation
```

| Flag | Default | Effect |
| --- | --- | --- |
| `--tests DIR` | `test` | Discover `extends GdTest` files under DIR (ignored with `--manifest`) |
| `--manifest FILE` | none | Explicit file list with isolation and category |
| `--category A,B` | all in the selection | Only these manifest categories |
| `--tool gdtest,gut,gdunit4,gut-rt,gdunit4-rt\|all` | `gdtest,gut,gdunit4` | Runners to include |
| `--runs N` | `3` (or `$BENCH_RUNS`) | Timed runs per cell, after one untimed warm-up run |
| `-j N` | `4` | gdtest workers |
| `--j-sweep` | off | gdtest at j=1, 4, 8 |
| `--no-warmup` | off | Skip the initial `godot --import` |

`gut-rt` and `gdunit4-rt` convert each file to GUT/gdUnit4 and back, then run it with gdtest. They check `transpile.py`, not speed.

### Output

```text
category      tool          j     passed    median       min       max   spread
-------------------------------------------------------------------------------
logic         gdtest        1    22/22       0.56s     0.56s     0.57s       1%
logic         gdunit4       1    22/22       1.25s     1.25s     1.26s       0%
logic         gdtest        4    22/22       0.76s     0.76s     0.76s       1%
logic         gdtest        8    22/22       1.26s     1.26s     1.31s       5%

SUMMARY [logic]: gdtest j=1 was 2.23x faster than gdunit4 (0.6s vs 1.3s)
SUMMARY [logic]: gdtest j=4 was 1.66x faster than gdunit4 (0.8s vs 1.3s)
SUMMARY [logic]: no clear difference between gdtest j=8 and gdunit4 (1.3s vs 1.3s, ranges overlap)
NOTE: ...
```

How to read it:

- Test counts come from each runner's JUnit output, so `passed` is what actually passed, not what was expected.
- A runner that passed a different number of tests than gdtest is listed but not compared.
- When the min-max ranges of two runners overlap, the verdict is "no clear difference" instead of a ratio.
- Verdicts go either way: if GUT or gdUnit4 wins, the summary says so.
- `SUMMARY:` and `ROUNDTRIP:` lines are grep-friendly for CI logs.

`report.py --save` writes a JSON record (versions, machine, runs, verdicts, caveats) to `benchmarks/results/` (git-ignored).

## Migration coverage: `api_coverage.py`

This answers: *of everything GUT and gdUnit4 offer, how much does `gdtest migrate` turn into something gdtest can run?*

Nothing in it is a hand-kept list of supported functions:

1. It reads the public functions from the upstream sources: `GutTest`, `GdUnitTestSuite`, every `GdUnit*Assert` and `GdUnitSceneRunner`.
2. It writes one probe call per function and runs the real `gdtest migrate` on it.
3. It checks whether the function the migrated line calls exists in `addons/gdtest`.

| Bucket | Meaning |
| --- | --- |
| native | Left as is, and gdtest has a function with that name |
| rewritten | Renamed by the migrator to a function gdtest has |
| hook | Lifecycle hook the gdtest worker calls |
| flagged | The migration report marks it blocked or needing manual work |
| **gap** | Left as is and missing in gdtest. The migrated file looks clean but fails when Godot loads it. |

The check is by name. "native" means the call resolves, not that it behaves exactly like upstream.

```sh
# Latest release tags, compared with the committed baseline
just api-coverage

# Weight by what your own tests call: "x% of your calls migrate cleanly"
just api-coverage --usage-from ~/my-game

# The addon versions your game ships instead of the latest tags
python3 benchmarks/api_coverage.py --gut-src ~/my-game --usage-from ~/my-game
```

Baseline (`benchmarks/coverage/baseline.md`), GUT v9.7.1 and gdUnit4 v6.2.3:

| | Functions | Works | Works or flagged | Silent gaps |
| --- | ---: | ---: | ---: | ---: |
| GUT | 121 | 48.8% | 99.2% | 1 |
| gdUnit4 | 315 | 61.0% | 83.8% | 51 |

Weighted by real usage, it looks different. Across GUT's own test suite (112 files, 3,580 calls), **72%** of calls migrate to something gdtest can run. The most-called functions that still need work are flagged ones: `double`, `watch_signals` and `use_parameters`. The most-called silent gaps are `assert_almost_ne`, `get_logger` and `is_failing`.

### Weekly check

`.github/workflows/upstream-api-coverage.yml` runs every Monday, on manual dispatch, and on PRs that touch the migrators or the addon. It needs no Godot. It fetches the latest GUT and gdUnit4 releases, compares them with the baseline, and posts the report to the job summary. The job fails when a new silent gap appears, either from an upstream release or from a migrator regression.

A weekly run is cheap (about a minute) and catches upstream releases within days. GUT and gdUnit4 release roughly monthly, so a monthly run could miss a release for weeks. Most weeks nothing changes and the job passes quietly.

Refresh the baseline after you've reviewed a change: `just api-coverage-baseline`. The baseline's git history then records how coverage has changed over time.

## Migration guides' API tables: `docs_api_sync.py`

`docs/migrate-from-gut.mdx` and `docs/migrate-from-gdunit4.mdx` map upstream calls to gdtest by hand. `docs_api_sync.py` runs `api_coverage.py`'s measure and reads each table row (the upstream call in the first column, status words such as Direct, Partial, Workaround, Gap or none, and the gdtest calls in the gdtest columns). It reports:

- **missing**: an upstream function that does not migrate unchanged (rewritten, flagged or a silent gap) with no row. Functions that work under the same name need none.
- **stale**: a row for a function the upstream sources no longer have.
- **says-works** / **says-gap**: a row whose status contradicts the measure.
- **no-gdtest**: a gdtest function named in a row that `addons/gdtest` does not have.

```sh
just docs-api-sync                                                    # latest releases
python3 benchmarks/docs_api_sync.py --fetch --gut-ref v9.7.1 --gdunit4-ref v6.2.3
```

The `upstream-api-coverage` workflow runs it weekly against the latest releases, so a release that adds API shows up as missing rows, and on PRs that touch the guides, the migrators or the addon against the versions in `coverage/baseline.json`. The check is by name: a row about one form of a call (`double(X).new()`) is marked Partial, and probe limits that make a supported form look flagged are listed in `KNOWN_PROBE_LIMITS`.

## Migration behaviour: `migration_e2e.py`

`api_coverage.py` checks names. This checks behaviour: *does a migrated suite give the same results as the original?* It uses GUT's and gdUnit4's own test suites at their latest release tag, and the suites of projects that use them, pinned to a commit in the workflow's matrix: Dimensionfall (a game) and Friendslop-Template for GUT, beehave and godot-health-hitbox-hurtbox for gdUnit4. Each has its own entry in the baseline and its own results file, named after it.

For each:

1. Run the suite with its own framework and Godot, writing JUnit (the reference). Its results only change with the upstream version, so they are kept in `benchmarks/coverage/upstream/<name>-<version>.json`; when that file exists, the eval scripts skip this step (`SKIP_ORIGINAL=1`) and `compare` reads it.
2. `gdtest migrate gut|gdunit4` it.
3. Run the migrated copy with gdtest.
4. Compare outcomes test by test.

Steps 1-3 are `eval_gut_game.sh` / `eval_gdunit4_game.sh` with `MIGRATE=1`; step 4 is `migration_e2e.py compare`.

| Bucket | Meaning |
| --- | --- |
| pass | Migrated with no warning, passes in gdtest |
| **regression** | Migrated with no warning, passes upstream, but fails or does not run in gdtest. A silent behaviour change: the ones to fix. |
| flagged | The migrator asked for a manual follow-up in the test, or outside any test in its file |
| not_convertible | The migrator reports a blocked pattern, or did not migrate the file |
| baseline_not_passing | Failed, skipped or pending upstream: nothing to compare with |

The report opens with a verdict: new regressions since the baseline, fixed ones, an upstream version change, and a results file to commit. It then splits regressions into files that do not load after migration (grouped by Godot's parse error, usually a call to something gdtest does not provide that the migrator did not flag) and tests that run and fail, each with a test count and a file count. GUT's and gdUnit4's suites test the frameworks themselves, so the absolute numbers are high; the changes since the baseline are what to read.

`.github/workflows/upstream-migration-e2e.yml` runs it on the 1st of each month (GUT and gdUnit4 release about monthly; the API check above catches a release sooner), on manual dispatch, and on PRs that change the migrators, the GDScript addon, the worker pool or the check itself, so a regression blocks the PR instead of showing up next month. It runs on Ubuntu with Godot 4.7 and posts the reports to the job summary. When it meets a new upstream version, it runs the original suite once and puts that version's results file in the `migration-e2e-*` artifact: commit it under `benchmarks/coverage/upstream/`. It fails only on **new** regressions: tests in the regression bucket that are not already in `benchmarks/coverage/migration_e2e.json`. Before failing, it runs each new regression again with one worker (`-j 1`), so no other file runs beside it. gdtest runs files in parallel where GUT and gdUnit4 run them one after another, so a test that shares a file on disk with another can fail only in parallel. A test that passes alone is reported under *Pass alone, fail in parallel* with a warning, and does not fail the job (`--no-rerun-alone` turns this off). After reviewing a run, refresh the baseline from its `migration-e2e-*` artifacts:

```sh
gh run download <run-id> -D /tmp/e2e
# Every suite's compare output; the new-version results files in the artifacts are skipped.
python3 benchmarks/migration_e2e.py baseline /tmp/e2e/migration-e2e-*/*.json \
  --out benchmarks/coverage/migration_e2e.json
```

To run it locally (about 5 minutes per framework):

```sh
cargo build -p gdtest --release
eval "$(python3 benchmarks/migration_e2e.py fetch --framework gut --cache /tmp/up)"   # sets dir, version
GAME_DIR=$dir TEST_DIR=$dir/test GUT_ARGS=-gconfig=res://.gutconfig.json \
  MIGRATE=1 MIGRATE_INPUTS="$dir/test/unit $dir/test/integration" RESULTS_DIR=/tmp/e2e/gut \
  bash benchmarks/eval_gut_game.sh
python3 benchmarks/migration_e2e.py compare --framework gut --version "$version" --project "$dir" \
  --results /tmp/e2e/gut --godot-exe "$GODOT_EXE" --baseline benchmarks/coverage/migration_e2e.json
```

For gdUnit4, use `eval_gdunit4_game.sh` with `TEST_DIR=$dir/addons/gdUnit4/test`, after exempting `res://addons/gdtest` from gdUnit4's warnings-as-errors as the workflow does.

## Migration of game tests: `migration_corpus.py`

GUT's and gdUnit4's own suites test the frameworks, not a game. `benchmarks/migration_corpus/` is a small Godot project with game code (a player scene, health with signals, an inventory, a timer-driven spawner, a service to mock, static damage rules) and the tests a game would write for it, once GUT-style (`gut/`) and once gdUnit4-style (`gdunit4/`): hooks, assertions, signals, scenes, awaits, doubles and mocks, parameterised tests, inner classes.

`migration_corpus.py` copies it to a temporary folder, runs `gdtest migrate`, runs the result with gdtest, and checks each test: it must pass, unless its name contains `must_fail`, in which case it must fail. Those catch a migration that turns an assertion into a no-op. A test the migrator flags or blocks is a mismatch too, since the corpus only uses everyday idioms.

What does not work yet is listed, with the reason, in `migration_corpus/known_gaps.json`. The check fails on a test that misbehaves and is not listed, and on a listed test that now behaves as expected (remove it from the list). After fixing gaps, or to see the state from scratch, rewrite the list with `--write-known-gaps` and review its diff.

```sh
cargo build -p gdtest --release
python3 benchmarks/migration_corpus.py --godot-exe "$GODOT_EXE"                    # both frameworks, ~10 s
python3 benchmarks/migration_corpus.py --framework gut --work /tmp/corpus           # keep the migrated files
python3 benchmarks/migration_corpus.py --write-known-gaps                           # record the current state
```

`--original gut=<addons/gut>` or `--original gdunit4=<addons/gdUnit4>` runs the corpus with the real framework instead, to check the tests themselves are right. `--installed` (same argument) runs the migrated check with the real framework still in `addons/`, as in a project that migrates step by step: it catches a gdtest class whose name clashes with one of the framework's global classes. CI runs the migrated check on every PR on Linux, Windows and macOS; the e2e job runs `--original` and `--installed` against each framework's latest release.

## Transpiler

`transpile.py` converts test files between GdTest, GUT and gdUnit4. The benchmark uses it, and so can you.

```sh
# Single file
just transpile --target gut     test/cases/test_player.gd > out.gd   # GdTest -> GUT
just transpile --source gut     test_player_gut.gd > out.gd          # GUT -> GdTest
just transpile --source gdunit4 test_player_gdunit4.gd > out.gd      # gdUnit4 -> GdTest

# Directory - rewrites files in place (use git to revert)
just transpile --source gut     test/cases/
just transpile --source gdunit4 --check test/cases/   # dry-run, exit 1 if diff

# Directory - write converted files to an output directory
just transpile --target gut --output-dir /tmp/gut-tests test/cases/
```

For migrating a real project, prefer `gdtest migrate gut|gdunit4`: it covers more patterns and writes a report of what it could not convert.

## Evaluation kit

Use the templates in `benchmarks/templates/` when evaluating a real project for migration fit:

- `game-scorecard.md`: 7-axis scorecard with scoring rubric and verdict bands
- `metric-collection-checklist.md`: commands and evidence to collect per axis
- `api-mapping-template.md`: per-project source API to gdtest mapping table. Start from `just api-coverage --usage-from <project>`, which lists the calls that do not migrate cleanly.
- `gut-migration-notes.md`: per-file migration notes for representative GUT ports
- `gdunit4-migration-notes.md`: per-file migration notes for representative gdUnit4 ports

Recommended flow:

1. Run `api_coverage.py --usage-from` and the checklist, and keep the raw outputs.
2. Fill the API mapping table while porting representative tests.
3. Score the project only after you have evidence for all 7 axes.

### GUT project evaluation

```sh
export GAME_DIR=/path/to/game GODOT_EXE=/path/to/godot GDTEST_BIN=/path/to/gdtest
benchmarks/eval_gut_game.sh
```

Outputs land in `benchmarks/results/<game>-gut-eval/`: `gdtest_list.txt`, `gut_output.txt`, `gdtest_junit.xml`, `gut_assertions.csv`, `gut_porting_candidates.md`, `summary.env` and `README.md`. The timings there come from a single run each, so treat the ratio as a rough indication.

### gdUnit4 project evaluation

```sh
export GAME_DIR=/path/to/game GODOT_EXE=/path/to/godot GDTEST_BIN=/path/to/gdtest
benchmarks/eval_gdunit4_game.sh
```

Outputs land in `benchmarks/results/<game>-gdunit4-eval/`: `gdunit4_suites.txt`, `assertion_stats.txt`, `gdunit4_run.log`, `baseline_gdunit4_junit.xml`, `gdtest_junit.xml`, `gdunit4_porting_candidates.md`, `summary.env` and `README.md`.
