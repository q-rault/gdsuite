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
