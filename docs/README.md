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

The default Workbench URL is `https://q-rault.github.io/gdsuite-workbench/`.
A GitHub Pages project site at that URL can publish the static export from a
`q-rault/gdsuite-workbench` hosting repository. Its workflow can check out
GDSuite at the desired ref, build the Workbench docs, and deploy `docs/out/`.
The source and any dedicated Workbench releases can live in GDSuite. Publish
the Workbench site before shipping the switch in the GDSuite docs: the suite's
link checker validates links to other GitHub Pages sites.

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

The switcher appears once two versions are published. `scripts/docs-versions.mjs` decides what to build; tags made before the docs became a static site can't be built, so until the first release that has them, the stable docs are built from `main`.
