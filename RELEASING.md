# Releasing gdsuite

A release is one run of **Cut release**, from the Actions tab, as in the tools.
There is no local release command, and nothing releases on its own: merging to
`main`, the pin PR included, releases nothing.

Cut release commits the new version and pushes a `v<version>` tag, then starts
**Publish release** (`.github/workflows/release.yml`) on it. Publish release
checks that the tag matches the version in `Cargo.toml`, builds the four
archives and the editor addon zip, publishes gdsuite to crates.io (trusted
publishing, no token), then creates the GitHub release with the archives and
the zip. Tags with a prerelease suffix
(`v0.6.0-rc.1`) become GitHub prereleases, never marked "Latest".

## Releasing

**Actions → Cut release → Run workflow**, on `main`:

| Input | Values |
| --- | --- |
| bump | `patch`, `minor` or `major` |
| pre | `none` for a stable release, or `alpha`, `beta`, `rc` |
| version | an exact version instead, such as `0.6.0-rc.1` (overrides the two above) |
| dry run | pick the version and run the tests, push nothing |

It updates the version in `Cargo.toml`, `.gdsuite-release.toml` (`[suite]`,
which `doctor` shows) and `Cargo.lock`, runs the tests (only `cargo check` when main's CI already passed on that commit), merges
`release: v<version>` into `main` through a pull request it opens and merges
itself (`main` takes no direct push), pushes the tag and starts Publish release and
the docs deploy (`docs.yml`). The run summary shows the version it picked.

A stable release also moves the major tag (`v0`, later `v1`) to itself:
projects run the GitHub Action (`action.yml`) with
`uses: q-rault/gdsuite@v0`, so they get the action of the latest release.
Going to 1.0 starts `v1`; update the docs (`ci.mdx`) to it.

Moving it takes the `RELEASE_TAG_TOKEN` secret: a fine-grained token on this
repository only, with **Contents** and **Workflows** read and write. GitHub
refuses `github.token` a tag moved onto commits that change
`.github/workflows`. Without the secret, or once it expires, the release
warns and that step fails; move the tag by hand over SSH (an HTTPS token
needs the `workflow` scope too):

```bash
git fetch --tags && git push -f origin "$(git rev-parse v0.14.0^{commit})":refs/tags/v0
```

Which bump: below 1.0, a change that breaks something (a removed option, a
setting read differently) is `minor`; anything else is `patch`. Going to 1.0
is `major`, on purpose.

How the version is picked, from the current one:

| Current | bump | pre | Next |
| --- | --- | --- | --- |
| 0.5.0 | patch | none | 0.5.1 |
| 0.5.0 | minor | none | 0.6.0 |
| 0.5.0 | minor | rc | 0.6.0-rc.1 |
| 0.6.0-rc.1 | minor | rc | 0.6.0-rc.2 |
| 0.6.0-rc.2 | minor | none | 0.6.0 |
| 0.6.0 | major | none | 1.0.0 |

From a prerelease, a bump that already leads to its version stays on it, so
keep the same `bump` through the betas, the release candidates and the
release. Going back (from `rc` to `beta`) is refused. To see a pick without
releasing, run Cut release with **dry run**, or
`python scripts/release.py next-version minor rc`.

## The editor addon zip and the Asset Store

`gdsuite-addon-v<version>.zip` holds `addons/gdsuite/` and
`addons/gdsuite/download.cfg`, the SHA-256 of each archive of the release
(`scripts/addon_zip.py`). `download.cfg` is also a release file of its own:
the addon `gdsuite init` installs has none, and gets it from there. An addon with no `gdsuite` on the computer offers
to download its platform's archive, and uses it only when the SHA-256
matches. The zip is built before crates.io publishing, so a failure there
releases nothing.

`gdsuite-example.zip`, built by the same script, is the example project of
`examples/starter/` with that addon in it. It has no version in its name, so
the docs' `releases/latest/download/gdsuite-example.zip` link always gets the
latest one. e2e checks that the example still has the problems the docs
describe.

Uploading it to the Godot Asset Store is a manual step: see
[store/README.md](store/README.md#each-release).

## When a release fails

- **Publish release failed on a transient error** (runner or network): open
  the run and use **Re-run failed jobs**.
- **It needs a fix, and crates.io does not have the version yet**: delete the
  tag (Code → Tags, or `git push origin --delete v<version>`) and the GitHub
  release if one was created, merge the fix to `main`, then run Cut release
  with **version** set to the same version. It tags `main` as it is, since the
  version is already there.
- **crates.io already has the version**: it cannot be published again. Release
  the fix as the next patch.

## Pinning the tools

The tools are built into gdsuite from crates.io, at exact versions:
`gdtest = "=0.2.7"` in `Cargo.toml`, and the same version as `tested` in
`.gdsuite-release.toml`, which `doctor` and the CLI tests read.

`pin-tools.yml` runs when a tool is released: the last job of each tool's
`release.yml` starts it once the release is on crates.io and GitHub. It can
also be run by hand from the Actions tab. It runs `scripts/pin_tools.py`,
which:

moves each tool to its latest crates.io release, in `Cargo.toml`,
`Cargo.lock` (`cargo update --precise`, which fails when the new versions
can't build together) and `.gdsuite-release.toml`, with gdtest's harness
contract.

It opens a PR from the `auto/pin-tools` branch, or updates the one already
open, so tools released one after another end up in the same PR. Once CI
passes on its latest commit, `merge-auto-prs.yml` merges it (with
`PIN_TOOLS_TOKEN`); when CI fails, it stays open for a fix pushed to its
branch. Then run Cut release: the PR says which bump it suggests (minor when
a tool's major or minor version changed, patch otherwise). Cut release runs
`e2e.yml` first, gdsuite against a real Godot on every OS, and releases
nothing when it fails.

To pin by hand: `python scripts/pin_tools.py`, or `--dry-run` to see what it
would change.

gdanalyzer, which `gdsuite lsp` and the docs' playground build in directly,
follows the same way: gdanalyzer's Publish release starts
`update-gdanalyzer.yml`, which keeps a PR open on `auto/update-gdanalyzer`
(the requirement in `Cargo.toml`, `Cargo.lock`, and the playground's), merged
by `merge-auto-prs.yml` once CI passes.

### The workflows the GD* repositories share

`update-crate.yml` and `merge-auto-pr.yml` are reusable (`workflow_call`):
each GD* repository keeps a caller of a few lines (`update-gdsyntax.yml`,
`update-gdanalyzer.yml`, `merge-auto-prs.yml`) that names the crate, the
token, and whether a merged update is released as a patch at once (gdcompile
and gdhealth: the update then reaches gdsuite's pin PR without a click).

## One-time setup: the `PIN_TOOLS_TOKEN` secret

A PR pushed with a workflow's default token gets no CI, so pin-tools pushes
the pin PR with a token of yours instead:

1. On GitHub, open your **account** settings (not the repository's):
   Settings → Developer settings → Personal access tokens →
   **Fine-grained tokens** → Generate new token.
2. Name it `gdsuite pin-tools`, owner `q-rault`, and an expiration (note the
   date: pin-tools fails once it expires).
3. Repository access: **Only select repositories** → `q-rault/gdsuite`.
   The tools' releases are public, so no access to their repositories is
   needed.
4. Repository permissions: **Contents: Read and write**, **Pull requests:
   Read and write** (Metadata: read-only is added automatically).
5. Generate it and copy it.
6. In the **gdsuite repository**: Settings → Secrets and variables → Actions
   → New repository secret, named `PIN_TOOLS_TOKEN`, with the token as value.
7. Check it: Actions → pin-tools → Run workflow. With every tool up to date,
   the run ends with "every tool is pinned to its latest release".

## One-time setup: the `GDSUITE_TRIGGER_TOKEN` secret

The tool repositories (gdtest, gdtidy, gdhealth, gdcompile) start
`pin-tools.yml` at the end of their release. That takes a second token, which
can only start workflows in gdsuite and cannot push code:

1. Account settings → Developer settings → Personal access tokens →
   Fine-grained tokens → Generate new token.
2. Name it `gdsuite trigger`, owner `q-rault`, with an expiration.
3. Repository access: **Only select repositories** → `q-rault/gdsuite`.
4. Repository permissions: **Actions: Read and write** (nothing else).
5. Store it as the `GDSUITE_TRIGGER_TOKEN` secret in each tool repository:

   ```sh
   for repo in gdtest gdtidy gdhealth gdcompile; do
     gh secret set GDSUITE_TRIGGER_TOKEN -R q-rault/$repo
   done
   ```

   `gh secret set` asks for the value each time; paste the token.

Without the secret, a tool release still succeeds and warns that gdsuite was
not told; run pin-tools by hand then.

The docs site is published from release and prerelease tags; see [docs/README.md](docs/README.md#published-versions).
