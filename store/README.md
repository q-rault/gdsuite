# GDSuite on the Godot Asset Store

What to enter on [store.godotengine.org](https://store.godotengine.org) for
the GDSuite addon, field by field, and what to do at each release. The rules
come from the store's [guidelines](https://store.godotengine.org/guidelines/)
and its [submission docs](https://docs.godotengine.org/en/latest/community/asset_store/submitting_to_asset_store.html).

## Why the addon downloads gdsuite

The store rejects "standalone, compiled executables", so the zip holds only
GDScript. On first enable, an addon that finds no `gdsuite` offers, in a
window, to download the release it was made for from this repository's
GitHub releases. It uses the download only when its SHA-256 matches the one
in `addons/gdsuite/download.cfg`, which ships in the zip, so one addon
version always installs the same, verified program. "Choose the gdsuite
program…" covers people who installed `gdsuite` with cargo or from an
archive, with no network at all. Nothing is downloaded without a click.

The guidelines say nothing about downloads. Accepted assets that do the same:
GDScript Formatter installs gdtoolkit from the editor, and Godot CEF's store
variant downloads CEF from the editor. Ask anyway before the first
submission (below).

## Before the first submission: ask the moderators

Post on the store's feedback channel (the "Feedback" link in the store's
footer, or the Godot Contributors Chat), something like:

> Hello! I'd like to publish GDSuite, an editor addon that checks and tests
> Godot projects: formatting, lint, compile errors, tests and code health
> (source: https://github.com/q-rault/gdsuite, MIT). The addon itself is
> GDScript only, but it runs a command-line program written in Rust, which
> the guidelines don't allow in the zip.
>
> So on first enable, when the program isn't installed, the addon shows a
> window: "GDSuite needs to download its program to check, format and test
> your scripts." with "Download", "Choose the gdsuite program…" and "Not
> now". On Download, it fetches the archive of the matching GitHub release,
> checks its SHA-256 against a manifest shipped inside the addon (so a given
> addon version always installs the same binary), and keeps it in the
> editor's data folder. Nothing is downloaded without that click, and the
> addon works offline with a program the user installed themselves.
>
> Is that acceptable for the store? If not, what would you prefer?

## Creating the listing (Upload Asset)

| Field | Value |
| --- | --- |
| Publisher | New publisher (the first time), then pick it |
| Publisher Name | `q-rault` (or the name to show on every asset) |
| Publisher URL Slug | `q-rault` |
| Asset Name | `GDSuite` |
| Asset URL | `gdsuite` |
| Terms of service | Read, then tick |

## Settings tab

**Asset Summary**

> Check and test your Godot game: Godot's errors and warnings, lint,
> formatting, tests and code health, in the editor or in CI.

**Detailed description**

> GDSuite checks and tests your Godot project, from the editor, a terminal
> or CI.
>
> Check: one click checks the whole project, every script and scene, also
> the ones you haven't opened. The Problems dock lists everything with its
> line and what to do:
>
> - Godot's own errors and warnings, as the editor reports them;
> - lint: code that works but is likely a mistake or hard to read, with a
>   fix for many of them;
> - formatting: scripts laid out the same way every time, on save or with
>   Shift+Alt+F, without changing what the code does;
> - code health: scripts that have grown too big or too tangled, and a map
>   of the project: each script, scene and resource near those it is
>   linked to, its signals, its cycles, and groups you can choose.
>
> In the script editor: problems underlined where they are, Rename Symbol
> across the project, and the types written for you with a right-click.
>
> Test: write small scripts that play a piece of your game and check the
> result, then run them from the Tests dock: all of them, one script or one
> test. A ✓ or ✗ appears next to each test in the script editor, and a
> failing test says what it expected and what it got.
>
> The same check runs in a terminal and in CI with the `gdsuite` program,
> from the same `gdsuite.toml`, so green in the editor means green in CI.
> A GitHub Action shows the problems on pull requests.
>
> On first enable, GDSuite asks to download its program from its GitHub
> releases, and checks the download against the SHA-256 that ships with the
> addon. If you installed `gdsuite` already (with cargo or from GitHub),
> choose "Choose the gdsuite program…" instead.
>
> Documentation: https://q-rault.github.io/gdsuite

**Tags**: `testing`, `linter`, `formatter`, `code-quality`, `ci`, `editor`,
`tools`. Not the asset's name, and not a singular and plural of one tag.

**Asset type**: Addon.

**License**: MIT. The addon ships `addons/gdsuite/LICENSE` (MIT, with the
year and holder), and the repository is MIT or Apache-2.0 at your choice
(`LICENSE-MIT`), so MIT matches it. The two Lucide icons come with their own
license, `addons/gdsuite/LICENSE-lucide` (ISC).

**Link to source code**: https://github.com/q-rault/gdsuite

**AI usage disclosure** (mandatory when AI helped build the asset), for
example:

> GDSuite was developed with the help of Claude (Anthropic), an AI coding
> assistant, under the author's direction and review.
>
> - Code: much of the code was written with Claude: the editor addon
>   (GDScript), the `gdsuite` command-line program and the tools built into
>   it (Rust), and their tests. The author chose the design and features,
>   reviewed the changes, and tested them in the Godot editor and in CI on
>   Windows, macOS and Linux.
> - Documentation: the docs site, READMEs and this description were drafted
>   with Claude and edited by the author.
> - Media: the screenshots are real captures of the Godot editor running the
>   addon on the example project. Claude wrote the scripts that take them and
>   add the captions. The icons are drawn by people, not by AI: Godot's own
>   editor icons, and two icons from Lucide (file-check and flask-conical,
>   ISC license, https://lucide.dev) for Check and Tests, which the thumbnail
>   also shows. No image, icon, sound or other asset was generated or drawn
>   by AI.
> - At runtime: the addon uses no AI. It sends nothing to an AI service, and
>   checks, formats and tests your project on your computer.

Adjust "much of the code" to what is true.

## Media tab

All come from `store/media/`, made by the Screenshots workflow from real
captures of the editor on the example project, `examples/starter`
(`docs/scripts/editor-screenshots.sh`, then `store/compose.py`). Run the
workflow again after a change to the docks.

- **Thumbnail**: `thumbnail.png` (1920×1080, 16:9): the addon's Check icon
  (Lucide's file-check) on a blue tile, the name and one line, over the
  editor as it shows a check. The store rejects
  thumbnails "dominated by text", hence the editor.
- **Featured Image**: `featured.png` (1920×1080), for the home page
  carousel: the code with its error and the Problems dock large, with the
  icon, the name and "Check code & test your Godot game" beside them. Text and
  icon stay away from the edges, which the carousel may crop or cover.
- **Screenshots**, in this order (1920×1080, a caption above the part of the
  editor that shows it):
  1. `screenshot-1-check.png`: the editor after a check, every kind of
     problem in the Problems dock.
  2. `screenshot-2-problems.png`: an error selected, with its line and what
     to do.
  3. `screenshot-3-tests.png`: the Tests dock with a failing test and why.
  4. `screenshot-4-format.png`: a script before and after formatting.
  5. `screenshot-5-health.png`: the map of the project, a script selected
     with its links and its cycle.
  6. `screenshot-6-code.png`: the script editor's right-click menu (Add the
     Type, Add Every Type, Rename Symbol, under GDSuite's title)
     and the Symbols dock renaming a signal, one place unticked.
  7. `screenshot-7-terminal.png`: `gdsuite check --fix` in a terminal.
  8. `screenshot-8-setup.png`: the first-launch window and its Download.
- **Featured image**: optional; the thumbnail works.
- **Video** (optional, YouTube): a minute of Check, fixing a problem, and
  running the tests.

## Pricing tab

Free. A donation link if you want one; reviews on.

## Each release

The release workflow attaches `gdsuite-addon-v<version>.zip` to the GitHub
release (built by `scripts/addon_zip.py`: only `addons/gdsuite/`, no
`.gitignore` or `.github`). The store has no upload API, so:

1. Download the zip from the
   [GitHub release](https://github.com/q-rault/gdsuite/releases/latest).
2. On the store: the asset → **Versions** → new version.
   - **Name**: the version, such as `0.15.0`.
   - **File**: the zip.
   - **Changelog**: the editor part of the GitHub release notes.
   - **Minimum Godot version**: 4.6. **Maximum**: empty.
   - **Additional information**: "On first enable, the addon offers to
     download the gdsuite program of this version from GitHub, checked
     against the SHA-256 in addons/gdsuite/download.cfg."
3. Submit it for review.

Before the first submission, check the zip once by hand: unzip it into an
empty Godot 4.6 project and into a 4.7 one, enable the plugin, click
Download, and see the Problems dock fill in.
