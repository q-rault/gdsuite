# Language Server

## Status

Phase 1 implemented: `gdsuite lsp`, and a VS Code extension in
`editor/vscode`. Later phases proposed.

## Summary

Show GDSuite's problems where people who don't write GDScript in Godot's
script editor write it: VS Code, Rider, Neovim, Zed, Helix. One language
server, `gdsuite lsp`, serves them all; each editor needs at most a thin
client.

## Living next to Godot's language server

Godot's editor runs a GDScript language server (TCP, port 6005) while it is
open. godot-tools (VS Code), Rider's Godot support and the Neovim configs use
it for completion, go to definition, hover and Godot's own parse errors.

`gdsuite lsp` does not replace it and does none of that. It adds what Godot's
server doesn't have:

| | Godot's server | `gdsuite lsp` |
| --- | --- | --- |
| Completion, navigation, hover | Yes | No |
| Lint problems (naming, unused, complexity…) | No | As you type |
| Formatting | No | Yes, with `gdsuite.toml` |
| Compile errors | Open scripts, while the Godot editor runs | After a save, the saved script and what uses it (scenes too), Godot editor open or not |

Both run side by side: the editor starts each, and lists both servers'
problems, ours with the source `gdsuite`. Compile errors can show twice while
the Godot editor runs; `compileOnSave: false` turns ours off.

Proxying Godot's server through ours (one server for the editor) was
rejected for now: it couples us to Godot's protocol quirks and the editor's
lifetime for little gain, since every editor already handles two servers.

## Phase 1 (this change)

- `gdsuite lsp`: stdio, full text sync.
  - Lints the open script 300 ms after typing stops (`lint --input - --as`),
    and reports a syntax error the lint stops at.
  - On save, compiles the script and its dependents (`dependents`, then
    `compile --report json`), the whole project past 400 files or half of it,
    as the Godot addon does. One compile per project at a time; saves during
    one are compiled after it.
  - `textDocument/formatting` with `fmt --input -`.
  - Options: `lintOnType`, `compileOnSave` (initialization options and
    `workspace/didChangeConfiguration`). `[editor] check_lint` /
    `check_compile` and `[check] steps` in `gdsuite.toml` win, as in the addon.
  - Each check is a gdsuite command run as its own process, the contract the
    Godot addon already uses, so the server and the addon can't disagree.
- `fmt --input -` and `lint --input -` read standard input.
- `editor/vscode`: a client extension (JavaScript, no build step), settings
  `gdsuite.path`, `gdsuite.lintOnType`, `gdsuite.compileOnSave`.
- Docs: "VS Code, Rider and other editors", with Rider (built-in Language
  Servers settings, or LSP4IJ) and Neovim set-ups.

## Next phases

1. **Publish the VS Code extension** to the Marketplace and Open VSX, from
   the release workflow, versioned with gdsuite. Until then it is built from
   the repository.
2. **Quick fixes**: a code action per fixable lint problem, and
   `source.fixAll.gdsuite` for fix on save (needs `lint --fix --input -`).
   "Ignore on this line" as the Godot addon's menu does.
3. **Code health** findings on save (`health --quick`), off by default.
4. **Run the affected tests on save**, results as diagnostics, matching the
   addon's Tests → On save.
5. **Range formatting**, if gdtidy can format part of a file.
6. **A JetBrains plugin** only if the built-in Language Servers settings
   (IntelliJ 2026.3+) and LSP4IJ prove not enough for Rider users.
7. **In-process checks** instead of a process per lint, if latency shows up
   on large scripts (a lint is a few ms of work, the process start dominates).
