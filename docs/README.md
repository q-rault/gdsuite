# gdsuite docs

The site at https://q-rault.github.io/gdsuite/, built with [Fumadocs](https://fumadocs.dev). Pages are in `content/docs/`, the sidebar order in `content/docs/meta.json`.

The portal also imports the gdtest, gdhealth, gdtidy and gdcompile docs. Run `npm run dev` to watch `../crates/<tool>/docs` and `content/docs`. The playground also builds gdanalyzer and gdtidy from this checkout.

```sh
npm ci
npm run dev      # http://localhost:3000/gdsuite
npm run build    # static site in out/
```

## Workbench docs

The Workbench site has its own pages in `content/workbench/` and shares the
site code. From `docs/`, use `npm run dev:workbench` for a preview at
`http://localhost:3000/gdsuite-workbench/`, or `npm run build:workbench` to
build and validate the static site in `out/`. The suite and Workbench builds
share generated directories. Run them sequentially and copy each export
before building the other.

The Workbench release workflow attaches the static export to each release.
The public user site in `q-rault/q-rault.github.io` publishes that export at
`https://q-rault.github.io/gdsuite-workbench/`. The source and releases live
in GDSuite. See [Releasing Workbench](../RELEASING.md#releasing-workbench).

## Engine docs

The Engine site uses `content/engine/`. Run `npm run dev:engine` to edit it
or `npm run build:engine` to build and check its static export. The docs
workflow includes the export at `/gdsuite/engine/`, with its own search and
downloads for the `engine-v*` release series.

## Download pages

Both sites have a `/download` page outside the docs' menu, drawn by
`components/download.tsx`. The browser
asks GitHub for the releases, so a nightly shows up without a new build of the docs.
`lib/docs/releases.ts` picks the latest stable release, or the latest preview while
there is none, and the latest nightly when it is newer.

## Published versions

Every published version is built from a tag by `.github/workflows/docs.yml`:

| Path | Built from | Published |
| --- | --- | --- |
| `/` | the latest release tag, `vX.Y.Z` | always |
| `/next` | the latest prerelease tag, such as `v2.0.0-beta.1` or `v2.0.0-rc.1` | while it is newer than the latest release |
| `/v<major>` | the last release tag of that major | for each major listed in `versions.config.json` |

- **Stable docs** change when you release. Docs merged to `main` go live with the next release tag.
- **A preview** starts when you push a prerelease tag; each new prerelease tag updates it, and the release removes it.
- **Keeping an older major**: after releasing `v1.0.0`, add `0` to `archived_majors` in `versions.config.json` to keep the 0.x docs at `/v0`. To fix them, release a `v0.*` patch from a branch. Remove a major from the list to unpublish it; the version switcher, which reads `versions.json` at the site root, drops it everywhere at the next deploy.

The switcher appears once two versions are published. `scripts/docs-versions.mjs`
selects tags with published GitHub releases. The deploy runs after **Publish
release** succeeds. To rebuild published versions by hand, run **docs** on
`main`.
