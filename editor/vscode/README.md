# GDSuite for VS Code

Shows [GDSuite](https://q-rault.github.io/gdsuite/)'s problems in VS Code,
with your Godot project's `gdsuite.toml`:

- **Lint problems as you type**, a moment after you stop.
- **Compile errors after a save**, for the saved script and the scripts and
  scenes that use it, from Godot itself.
- **Format Document** (and format on save) formats a script as
  `gdsuite fmt` does.

It runs `gdsuite lsp`, so it needs a gdsuite newer than 0.9.1: the one the GDSuite
Godot addon installed in the project, or one on the PATH
([Install](https://q-rault.github.io/gdsuite/install)).

## With the godot-tools extension

GDSuite completes and navigates nothing: keep
[godot-tools](https://marketplace.visualstudio.com/items?itemName=geequlim.godot-tools)
for that. Both run side by side; GDSuite's problems say `gdsuite`. While the
Godot editor is open, godot-tools also shows Godot's compile errors: turn
`gdsuite.compileOnSave` off to see them once.

To format with GDSuite when both are installed:

```json
"[gdscript]": {
  "editor.defaultFormatter": "q-rault.gdsuite",
  "editor.formatOnSave": true
}
```

## Settings

| Setting | Default | What it does |
| --- | --- | --- |
| `gdsuite.path` | empty | The `gdsuite` program; empty: the project's `.gdsuite/bin/gdsuite`, then `gdsuite` on the PATH |
| `gdsuite.lintOnType` | `true` | Lint the script being edited before you save |
| `gdsuite.compileOnSave` | `true` | Compile what a save affects with Godot |

`[editor] check_lint` and `check_compile` in the project's `gdsuite.toml`
turn a check off for the whole team, as in the Godot addon.

## Build

```bash
npm install
npx vsce package   # gdsuite-<version>.vsix
code --install-extension gdsuite-*.vsix
```
