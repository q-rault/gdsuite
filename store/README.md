# GDSuite on the Godot Asset Store

What to enter on [store.godotengine.org](https://store.godotengine.org) for
the GDSuite addon, and what to do at each release. The rules come from the
store's [guidelines](https://store.godotengine.org/guidelines/) and its
[submission docs](https://docs.godotengine.org/en/latest/community/asset_store/submitting_to_asset_store.html).

## Why the addon downloads gdsuite

The store rejects "standalone, compiled executables", so the zip holds only
GDScript. On first enable, an addon that finds no `gdsuite` offers, in a
window, to download the release it was made for from this repository's
GitHub releases. It uses the download only when its SHA-256 matches the one
in `addons/gdsuite/download.cfg`, which ships in the zip, so one addon
version always installs the same, verified program. "Use an existing
install" covers people who installed `gdsuite` with cargo or from an
archive, with no network at all. Nothing is downloaded without a click.

The guidelines say nothing about downloads. Accepted assets that do the same:
GDScript Formatter installs gdtoolkit from the editor, and Godot CEF's store
variant downloads CEF from the editor. Ask anyway before the first
submission (below).

## Before the first submission: ask the moderators

Post on the store's feedback channel (the "Feedback" link in the store's
footer, or the Godot Contributors Chat), something like:

> Hello! I'd like to publish GDSuite, an editor addon that formats, lints,
> compile-checks and tests GDScript projects (source:
> https://github.com/q-rault/gdsuite, MIT). The addon itself is GDScript
> only, but it runs a command-line program written in Rust, which the
> guidelines don't allow in the zip.
>
> So on first enable, when the program isn't installed, the addon shows a
> window: "GDSuite needs to download its program (5 MB) to check, format
> and test your scripts." with "Download", "Choose the gdsuite program…"
> and "Not now". When the project's addon later moves to another version, a
> bar in the addon's dock says so, with a "Download" button; the user can
> turn on "Always download the project's version" to skip that click from
> then on. On Download, it
> fetches the archive of the matching GitHub release, checks its SHA-256
> against a manifest shipped inside the addon (so a given addon version
> always installs the same binary), and keeps it in the editor's data
> folder. Nothing is downloaded without that click, and the addon works
> offline with a program the user installed themselves.
>
> Is that acceptable for the store? If not, what would you prefer?

## The listing

Create it with **Upload Asset**: publisher `q-rault`, asset name
**GDSuite**, type **Addon**.

### Settings tab

**Summary**

> Format, lint, compile-check and test your GDScript, and see your code's
> health, right in the Godot editor.

**Description**

> GDSuite keeps a Godot project's scripts tidy and working, from the editor.
>
> - **Formatting** lays out your scripts the same way every time, on save or
>   with Shift+Alt+F. It never changes what the code does.
> - **Linting** points at code that works but is likely a mistake or hard to
>   read, such as a variable you never use, with a fix for many of them.
> - **Compile check** finds errors in every script, scene and shader, also
>   in the ones you have not opened.
> - **Tests** run in the Tests dock: write small scripts that play a piece of
>   your game and check the result, then run them all, one script or one
>   test. A ✓ or ✗ appears next to each test in the script editor.
> - **Code health** shows which scripts have grown too big or too tangled,
>   and which script uses which.
>
> Everything appears in a Problems dock and in the script editor's gutter,
> and the Check icon of the top bar says at a glance whether the project is
> clean. The same checks run in a terminal and in CI with the `gdsuite`
> program, from the same `gdsuite.toml`, so green in the editor means green
> in CI.
>
> On first enable, GDSuite asks to download its program (about 5 MB) from
> its GitHub releases, and checks the download against the SHA-256 that
> ships with the addon. If you installed `gdsuite` already (with cargo or
> from GitHub), choose "Choose the gdsuite program…" instead.
>
> Documentation: https://q-rault.github.io/gdsuite

**Tags**: `testing`, `linter`, `formatter`, `tools`, `code-quality`, `editor`

**License**: MIT. The addon ships `addons/gdsuite/LICENSE` (MIT); the
repository is MIT or Apache-2.0 at your choice, so MIT matches it.

**Source code**: https://github.com/q-rault/gdsuite

**AI usage disclosure**: mandatory when AI helped build the asset. Say which
parts, for example: "Parts of the code and documentation were written with
the help of Claude (Anthropic), and reviewed by the author."

### Media tab

- **Thumbnail**: `store/media/thumbnail.png` (1920×1080, 16:9): the
  GDSuite mark, the name and "Format · Lint · Test".
- **Screenshots**, in this order, from `store/media/` (1920×1080, a short
  caption above the part of the editor that shows it):
  1. `screenshot-1-overview.png`: the editor with the tests and Check green.
  2. `screenshot-2-problems.png`: the Problems dock and the marked line.
  3. `screenshot-3-format.png`: a script before and after formatting.
  4. `screenshot-4-tests.png`: the Tests dock with a failing test and why.
  5. `screenshot-5-health.png`: the code health graph, with a cycle.
  6. `screenshot-6-setup.png`: the first-launch window and its Download.

  All are real captures of the editor, taken by
  `store/screenshots/take.sh` from the demo game in `store/screenshots/demo`
  (run it again after a change to the docks; see the script's header).
- **Video** (optional): a minute of Check, fixing a problem, and running the
  tests.

## Each release

Publish release attaches `gdsuite-addon-v<version>.zip` to the GitHub
release (built by `scripts/addon_zip.py`). The store has no upload API, so:

1. Download the zip from the
   [GitHub release](https://github.com/q-rault/gdsuite/releases/latest).
2. On the store: the asset → **Versions** → new version.
   - **Name**: the version, such as `0.9.0`.
   - **File**: the zip.
   - **Changelog**: the editor part of the GitHub release notes.
   - **Minimum Godot version**: 4.6.
3. Submit it for review.

Before the first submission, check the zip once by hand: unzip it into an
empty Godot 4.6 project and into a 4.7 one, enable the plugin, click
Download, and see the Problems dock fill in.
