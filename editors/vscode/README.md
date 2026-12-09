# gdsuite for VS Code

GDScript errors and warnings as you type, without Godot running, through
[gdsuite](https://github.com/q-rault/gdsuite)'s language server
(`gdsuite lsp`):

- Errors and warnings with Godot's own messages, from gdanalyzer, a port of
  Godot's GDScript analyzer: never an error Godot would not report. Warnings
  follow the project's settings (`debug/gdscript/warnings/*`).
- gdtidy's lint, when a file is opened or saved, and **Format Document**, with
  the project's settings.
- The type of an untyped declaration, on hover and as an inlay hint, and
  **Add the type** as a code action.
- **▶ Run tests** above test scripts (`test_*.gd`, `*_test.gd`).

## Requirements

[Install gdsuite](https://q-rault.github.io/gdsuite/install), so that
`gdsuite` is on the `PATH`, or set `gdsuite.path` to the executable.

It works next to Godot's own language server (the godot-tools extension):
Godot's for completion and go-to-definition, gdsuite's for errors without
Godot, lint, formatting and types. If both report errors, turn one off.

## Settings

- `gdsuite.path`: the `gdsuite` executable (default: `gdsuite` on the `PATH`).

Command: **gdsuite: Restart the language server**.
