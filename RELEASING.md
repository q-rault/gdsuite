# Releasing gdsuite

Stable releases are manual. Run **Cut release** from the Actions tab.
Merges to `main` become eligible for the scheduled nightly build.

Cut release commits the new version and pushes a `v<version>` tag, then starts
**Publish release** (`.github/workflows/release.yml`) on it. Publish release
checks that the tag matches the version in `Cargo.toml`, builds the five
archives and the editor addon zip, publishes missing workspace versions to crates.io
using trusted publishing, then creates the GitHub release with the archives and
the zip. Tags with a prerelease suffix
(`v0.6.0-rc.1`) become GitHub prereleases, never marked "Latest".

## Nightly channel

**Nightly** checks main every hour at minute 17 UTC. The first build has
no waiting period. A scheduled build then requires both a new commit on
main since the highest published nightly version and at least 12 hours
since the last nightly publication, including manual ones. Every commit
counts, even a docs change, a version bump or a revert, except those that
only change `apps/`: GDSuite Workbench is not part of these releases. A missing or
unsuccessful CI result defers the scheduled build until the next check.

Set `PAUSE_NIGHTLY=true` to suspend the schedule, and Workbench's nightlies too. Manual runs on main
default to a dry run. Clear **dry_run** to publish without waiting for the
interval or another commit. Before building and again before publishing,
the workflow rejects stale versions and retries from older runs.
It also stops if main moved during the build, unless only `apps/` changed.

A green CI run for the source commit and the full Godot E2E matrix are
required. Each build stamps the next patch candidate in its own checkout,
for example `0.19.1-nightly.20261213.9.1` (UTC date, workflow run number,
attempt). Main keeps its original version. Both channels use
`build-artifacts.yml` for the five CLI archives, addon and example project.

The nightly job verifies the manifest against all archives and the addon.
It creates a versioned GitHub prerelease at the source commit, then updates
only `download.cfg` on the separate `nightly` prerelease. The channel tag
itself is not the source revision. Keep versioned releases available for
projects pinned to their addon version. If updating the channel fails,
rerun the complete workflow to generate a new version. Nightlies never
publish to crates.io, the extension marketplaces or the docs preview,
and leave Latest and the Action's major tag unchanged.

To promote the latest nightly, select **promote_nightly** in **Cut release**
and choose a stable bump. The workflow pins the source commit of the
highest published nightly version before the E2E matrix starts. It must
belong to main's history and use the same base version as main. If an
intervening release changed that version, publish a fresh nightly first.

Promotion runs the scripts of the nightly source and compares its crates with
crates.io. It stops before pushing if main's version numbers conflict with the
ones it picked: publish a fresh nightly, then promote that one.

The stable tag points to a version-only commit directly on the selected
nightly source. The release PR applies that version change to main by
squash, preserving subsequent work without shipping it in this stable.
The tag and the squash commit therefore have different SHAs. The archives
are rebuilt with the stable version. Leave promotion unchecked for an
independent release, including alpha, beta and RC builds.

## Release notes

`scripts/release_notes.py` writes the notes of both products. It takes GitHub's list
of pull requests and keeps those whose files concern the product:

- **GDSuite:** all except those that only change Workbench, CI, tests, the release
  scripts or the agents' instructions. A folder the script doesn't know is listed.
- **Workbench:** those that change `apps/workbench/`, its docs, or the code of a crate
  it uses. A pull request can be in both.

A stable release lists everything since the previous stable one, whatever the nightlies
in between. A Workbench release starts from the previous Workbench release. A nightly
starts from the last nightly or release of its product, and links to the changes since
the last release. Only the list is filtered: GitHub's comparison links show every commit.

To see the notes without releasing, run `python scripts/release_notes.py gdsuite v<version>`
with a `GH_TOKEN` that can write contents. Update the patterns at its top when a folder moves.

## Releasing

**Actions → Cut release → Run workflow**, on `main`:

| Input | Values |
| --- | --- |
| bump | `patch`, `minor` or `major` |
| pre | `none` for a stable release, or `alpha`, `beta`, `rc` |
| version | an exact version instead, such as `0.6.0-rc.1` (overrides the two above) |
| minor_crates | workspace crates to bump as `minor` (see [Workspace crates](#workspace-crates)) |
| promote_nightly | use the latest published nightly as the stable source |
| dry run | pick the version and run the tests, push nothing |

It updates the version in `Cargo.toml`, `.gdsuite-release.toml` (`[suite]`,
which `doctor` shows) and `Cargo.lock`, bumps the
[workspace crates](#workspace-crates) that changed, runs the tests (only `cargo check` when main's CI already passed on that commit), merges
`release: v<version>` into `main` through a pull request it opens and merges
itself (`main` takes no direct push), pushes the tag and starts Publish release.
The run summary shows the version it picked. After creating the GitHub
release, Publish release dispatches the docs workflow on `main` in a separate
job. Follow the docs run for the deployment result.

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

- **The GitHub release exists and the docs are stale**: if the **Start the
  docs deployment** job failed, use **Re-run failed jobs** in Publish release
  to retry the dispatch. To start a fresh deployment by hand, open
  **Actions → docs → Run workflow** and select `main`, or run
  `gh workflow run docs.yml --repo q-rault/gdsuite --ref main`.
- **Publish release failed on a transient error** (runner or network): open
  the run and use **Re-run failed jobs**.
- **It needs a fix, and crates.io does not have the version yet**: delete the
  tag (Code → Tags, or `git push origin --delete v<version>`) and the GitHub
  release if one was created, merge the fix to `main`, then run Cut release
  with **version** set to the same version. It tags `main` as it is, since the
  version is already there.
- **crates.io already has the version**: it cannot be published again. Release
  the fix as the next patch.

## Workspace crates

Development uses local paths. A pull request does not have to bump a crate:
Cut release does it, with `python3 scripts/release.py bump-crates`, after
bumping GDSuite.

The command packages the workspace and compares what each crate ships with the
latest version on crates.io. A crate that changed gets a new version, and so
does every crate that depends on it, since its requirement changes. It writes:

- the crate's `Cargo.toml` and its requirement in `[workspace.dependencies]`;
- `tested` and `required_harness` in `.gdsuite-release.toml`;
- for gdtest, `HARNESS_VERSION` and the `gdtest_editor` `plugin.cfg`;
- every tracked `Cargo.lock` that lists the crate, including
  `apps/workbench/host/Cargo.lock`.

The bump is `patch`, or `minor` when
[cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) finds
a breaking change of the public API (`major` from 1.0 on). It does not see a
change of behavior, nor a dependency's type that changed in a public API, and a
published version cannot be replaced: name such crates in **minor_crates**. A
version already raised by hand in a pull request is kept when it is high enough.

The run summary has a table of every crate, the version it releases as and why.
Review it with a **dry run** first. To run the command yourself, install
cargo-semver-checks; it edits the files of your checkout.

Cut release then runs `python3 scripts/publish_workspace.py`, including on dry
runs. It packages the workspace without uploading, then compares shipped
sources, embedded data and dependency declarations against the existing
versions on crates.io. A mismatch or yanked version stops the release before
tagging. Changes to tests, README files and repository metadata alone do not
require new versions.

Publish release repeats the check on the clean tag. Cargo publishes the
missing versions together in dependency order. A retry skips matching
versions already uploaded, including after a partial failure. For alpha,
beta and RC releases with new internal versions, only the GitHub prerelease
is distributed. When all dependencies are already published, GDSuite
prereleases also go to crates.io as before.

### One-time migration setup

- Configure a crates.io trusted publisher for **each** of gdsyntax,
  gdanalyzer, gdcompile, gdhealth, gdtest-analysis, gdtest, gdtidy and
  gdsuite. Use owner `q-rault`, repository `gdsuite`, workflow
  `release.yml` and no environment. The job requests its own short-lived
  token. Never store a crates.io API token in the repository.
- Retire the old repositories' release and dependency-update workflows
  before switching over. Remove their old publisher entries and cross-repo
  trigger secrets once the new setup is verified.
- `SPARE_MAC_TOKEN` lets releases use the spare Mac when GitHub has none: a fine-grained
  token on the private `gdsuite-workbench` repository alone, with **Actions: read and write**.
  Without it, releases wait for GitHub's Macs. The runner must be on.
- Keep `PIN_TOOLS_TOKEN` for the screenshot, fidelity and Godot-release PRs. This
  fine-grained token needs **Contents** and **Pull requests** read/write
  on `q-rault/gdsuite` so those PRs trigger CI.

The docs site is published from published stable releases and prereleases. See
[docs/README.md](docs/README.md#published-versions).

## Releasing Workbench

Run **Publish Workbench release** on `main` with a version such as
`0.1.0-alpha.1`. Leave **dry run** on to build the docs and check Workbench
before publishing. The workflow runs the isolated suite in real macOS windows
and checks the headless session separately. The source release uses a
`workbench-v<version>` tag and keeps GDSuite's repository-wide Latest release
and installation links pointed at GDSuite.

The release attaches `workbench-docs.tar.gz`, the static export built from the
same commit. The `q-rault/q-rault.github.io` Workbench Pages workflow deploys
that asset under `/gdsuite-workbench/`. Set `WORKBENCH_PAGES_TOKEN` to a
fine-grained token with Actions write access to the public site repository for
immediate dispatch. Without it, start the Pages workflow manually or let
the public site's scheduled sync pick up the published release. A failed
deployment can retry from the same release asset.

After the first successful Pages deployment, set `WORKBENCH_DOCS_LIVE=true`
as a GDSuite repository variable. The next GDSuite release built from source
with the switch will link to the live Workbench site.

### Workbench nightlies

**Workbench nightly** runs after each `workbench macos` run on main, so once a day. It
takes the commit macOS passed on, and publishes it when Workbench changed since its last
nightly or release and `workbench` passed on Linux with the same files. Otherwise the
next day tries again. The tag is `workbench-v<version>-nightly.<date>.<run>.<attempt>`,
with the version of `apps/workbench/host/Cargo.toml.in`, or the patch after it once that
version is released.

It is a source prerelease, like the others. It has no `workbench-docs.tar.gz`: the public
site would publish its docs instead of the release's. It did not run in real macOS
windows, which only **Publish Workbench release** does. To run it by hand, start it on
`main`: **dry run** is on by default.
## Releasing Engine

Run **Publish Engine release** from GitHub Actions on `main`, with the
Engine package version from `engine/Cargo.toml` or a preview of that version
such as `0.1.0-alpha.1`. The default dry run checks conformance and builds
the archives without publishing. Disabling dry run publishes the three
archives to the GDSuite repository under `engine-v<version>`. A Mac tries the macOS
archive first: nothing is published if it fails. When no Mac comes at all, the release is
published with a warning in its run.
The workflow refreshes the [Engine docs](https://q-rault.github.io/gdsuite/engine/)
and keeps its notes in the Engine release series.
