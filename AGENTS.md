# Working on GDSuite

Use the current worktree for the entire change, including the tools, CLI,
editor and docs. In T3 Code, give unrelated tasks separate worktrees.
Keep changes that depend on each other in one pull request.

## Find the code

For history before the monorepo migration, look up commits, issues and
releases at `https://github.com/q-rault/<tool>` for gdsyntax, gdanalyzer,
gdcompile, gdhealth, gdtest and gdtidy. Both gdtest packages came from
gdtest. See MONOREPO.md for the exact imported commits. Make all new
changes in GDSuite.

- `src/` and `tests/` contain the GDSuite CLI, LSP and integration tests.
- `crates/gdsyntax` parses GDScript. `crates/gdanalyzer` provides types and
  diagnostics for GDSuite, gdcompile and gdhealth.
- Each tool package lives in `crates/<package>/`, including `gdtest-analysis`.
  Keep gdtest's Godot project and harness together under `crates/gdtest/`.
  The CLI embeds the files in `addons/` directly.
- `apps/workbench/` contains GDSuite Workbench, a macOS editor for Godot
  projects. It has its own Cargo workspace, checks and instructions: read
  `apps/workbench/AGENTS.md` before changing it. It uses gdsyntax,
  gdanalyzer and gdtidy by path, so a change to their API must keep it building.
- `editor/` contains the Godot addon. `editors/` contains editor extensions.
- Edit documentation in `docs/content/` or `crates/<tool>/docs/`.
  Run `npm run sync-content` from `docs/` to check imports after `npm ci`.

## Verify the change

`.github/workflows/README.md` says what each CI workflow checks and when it runs.
Run Cargo from the repository root. Start with the affected packages,
for example `cargo test --locked -p gdcompile -p gdsuite`. Use
`cargo tree --workspace --locked --invert gdsyntax` to trace consumers.
Add a regression test for bug fixes. Before handing off a shared change,
run the workspace checks in the README and report any skipped checks.

The playground has its own WebAssembly build settings. For parser, analyzer,
linter or formatter changes, also run `cargo test --manifest-path docs/playground/Cargo.toml`.
It checks the docs' examples in `docs/playground/examples/`: a new lint rule
needs one there.

Local path dependencies let all packages use the current checkout. Keep
the root lockfile in sync with dependency changes. Follow RELEASING.md for
version changes and publishing.

## Commit, push and open the pull request

When a change is finished and its checks pass, commit it, push its branch and
open the pull request without asking first. The same goes for later commits on
that branch. Ask before you merge, push to main, force-push, release, publish,
or upload to a release page. Start unrelated work on a new branch, and suggest
a new thread for each feature: long threads get slower and use more quota.

GitHub often has no macOS runner. The job is then cancelled after 15 minutes
with no step run: that is not a failure of the code. `rerun-no-runner` reruns
it on pull requests, up to the third attempt. Go on with other work meanwhile.

## Avoid lost time

- Give a time limit to every command that opens Godot or runs `gdtest`, and send
  its output to a file. `gdtest --timeout` limits one test, not the whole run.
- When a command moves to the background, check that its output still grows. Before
  you finish, stop the background runs you started and no longer need.
- Change files with the edit tool. Scripts passed inline to the shell often fail on
  quotes, `\n` or text that doesn't match. Put a longer script in a scratch file.
- Push a finished fix at once, unless a job still running can change it. Don't hold it
  back to let CI finish. If a job is stuck, waiting for it tells you nothing.
- On Windows, `gh` finds its login through `APPDATA`. When a test needs another
  `APPDATA`, set it for that command only, or `gh` looks logged out.
- Don't hold a turn open for CI. In T3 Code, call `watch_pull_request` and end the
  turn. Elsewhere, wait in the background and go on with other work.
- Try a local `gdsuite` build on a copy of a project: it can update the addon
  in the project it runs in.

## Keep the repository impersonal

It is public. What describes one person or one computer never goes in it: paths,
hardware, installed tools, accounts, preferred models. Put it in the instructions
your agent reads on that computer, `~/.claude/CLAUDE.md` or `~/.codex/AGENTS.md`.
