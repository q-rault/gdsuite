# Cargo workspace migration

## Source baseline

The import uses the tool releases locked by GDSuite 0.19.0. Each row
identifies the original repository under github.com/q-rault and the exact
commit behind its tag. The original source trees are parents of the import
commit. A squash merge to linear main keeps the files but drops this ancestry.
Retain the original repositories and tags for old documentation builds and
history. A permanent branch pointing at the import can also preserve it.

| Repository | Tag | Commit |
| --- | --- | --- |
| gdsyntax | v0.3.0 | [ecfcea8265891466f3e463051a7a4629bbce4f71](https://github.com/q-rault/gdsyntax/commit/ecfcea8265891466f3e463051a7a4629bbce4f71) |
| gdanalyzer | v0.12.0 | [dca4abbb411a28ee7076f5fdb5a42ed34e2c2581](https://github.com/q-rault/gdanalyzer/commit/dca4abbb411a28ee7076f5fdb5a42ed34e2c2581) |
| gdcompile | v0.8.0 | [e55b9a4ebc9f5ff693236c3b8769dd10b92b576e](https://github.com/q-rault/gdcompile/commit/e55b9a4ebc9f5ff693236c3b8769dd10b92b576e) |
| gdhealth | v0.4.7 | [34212304e8802da1e3d4f64a9e809372acaea33c](https://github.com/q-rault/gdhealth/commit/34212304e8802da1e3d4f64a9e809372acaea33c) |
| gdtidy | v0.5.2 | [557c86e5fbcab9036b8500854157a75168960b5d](https://github.com/q-rault/gdtidy/commit/557c86e5fbcab9036b8500854157a75168960b5d) |
| gdtest | v0.4.1 | [6c6f4795fdd257d2ce0ace410f8200430e3a1e97](https://github.com/q-rault/gdtest/commit/6c6f4795fdd257d2ce0ace410f8200430e3a1e97) |

## Integration plan

1. Keep each package at `crates/<package>/` and its documentation in
   `docs/` inside the package. The gdtest CLI embeds its Godot project's
   `addons/` directly. Its standalone extensions live in
   `editors/vscode-gdtest/` and `editors/zed-gdtest/`.
2. Resolve seven internal dependencies locally. Keep independent package
   versions and registry requirements for Cargo installations. Keep separate
   WebAssembly builds for Zed and the playground. Check the dependency graph
   with `cargo tree --workspace --locked --invert gdsyntax`.
3. Run Rust checks from the root, plus the Godot matrix, gdtest migration
   corpus, extension builds, scheduled engine checks and documentation.
   Confirm that the playground imports the local analyzer and formatter.
4. Retire dependency update PRs. Verify registry packages with
   `cargo package --workspace --locked` from a clean checkout and run
   `python scripts/publish_workspace.py` without upload. Follow
   [RELEASING.md](RELEASING.md) when bumping package versions.

## Remote cutover checklist

- [ ] Before merging, check all six upstream heads for new work since the
      baseline and stop independent releases. Only alert and release workflow
      changes in gdsyntax and gdtidy were outstanding at import time.
- [ ] Disable upstream jobs that call the retired reusable workflows.
      Preserve access to tags and protect any previously ignored local
      `AGENTS.md` before updating existing checkouts.
- [ ] Confirm the PR's `ci` matrix and final `check`, docs, editor and
      relevant Godot jobs. Review the first scheduled runs after merge.
- [ ] Configure trusted publishers and PR credentials per RELEASING.md.
      Run Cut release with dry run enabled before the first stable release.
- [ ] Verify the first stable archives, addon, and `cargo install gdsuite
      --locked` in a fresh directory before archiving old repositories.

Before publishing, revert the migration as a unit if the new pipeline fails
and restore upstream automation. After publishing, preserve existing tags and
registry versions and ship corrections under fresh versions.
