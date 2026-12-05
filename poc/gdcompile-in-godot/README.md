# POC: gdcompile inside Godot, instead of Godot's GDScript compiler?

Not for merging. Question asked: could gdcompile be used in Godot in place of
Godot's own GDScript parser and compiler? Godot 4.6 minimum.

## Short answer

**No, and it would not make sense as a replacement**: gdcompile *is* Godot's
GDScript compiler. It starts a headless Godot, loads the scripts and collects
what Godot's compiler says (`src/checker.gd` in gdcompile). Replacing the
compiler with gdcompile would be replacing it with itself, one process away.

What gdcompile adds on top of the compiler is small and can live **inside**
the editor process, next to Godot's compiler, which this POC shows:

- errors in **other** scripts (the editor only validates the open script),
- the `missing-resource` rule (`load("res://…")` of a missing file),
- `--strict`, shaders, `.tscn`/`.tres` references, CLI/JSON/SARIF output.

## The experiments (Godot 4.6-stable)

| # | Question | Result |
| --- | --- | --- |
| 1a | Can an addon register its own ScriptLanguage for `.gd`? | **No**: `ERR_ALREADY_EXISTS`, `ScriptServer::register_language` refuses a second language with the same extension. |
| 1b | For another extension (`.gdc`)? | Yes. A custom language then owns validation, error panel, completion… but for `.gdc` files, and it must also *run* them (a VM). |
| 2 | Can a `ResourceFormatLoader` put first intercept `.gd` loads? | **Yes**, but whatever it returns must still be run: the only GDScript runtime is Godot's, so it ends up calling `GDScript.reload()`, i.e. Godot's compiler. |
| 3 | Can gdcompile's check run inside the running Godot (no headless process)? | **Yes**, `addons/gdcompile_live/in_process_check.gd`: same findings as gdcompile, without touching the cached scripts (`set_path_cache`). |
| 4 | Can its findings show in Godot's own script editor (error line, error count, error list, line tint)? | **Yes, but only by reaching into editor nodes that are not an API** (`addons/gdcompile_live/plugin.gd`). Screenshots in `media/`. |

`probe_language.gd` runs 1 and 2, `probe_in_process.gd` runs 3:

```sh
godot --headless --path <project> --script poc/gdcompile-in-godot/probe_language.gd
godot --headless --path <project> --script poc/gdcompile-in-godot/probe_in_process.gd
```

### Timings (this container, Godot 4.6, no warnings pass)

| Project | gdcompile (headless process) | In the running Godot |
| --- | --- | --- |
| Demo game, 6 scripts | 190 ms | 4–6 ms |
| 406 scripts | 420 ms | 130–350 ms |

The process start is ~0.2 s; past that, it's the same compiler doing the same
work. So "in process" mostly saves the start-up, which the addon already hides
behind its 1.5 s debounce after a save.

## What would need patching Godot

- Owning `.gd` validation (the editor calls `script->get_language()->validate()`
  and the language of `.gd` is GDScript, which can't be replaced or wrapped).
- A supported way to add diagnostics to the script editor: there's no
  `EditorPlugin`/`ScriptEditorBase` API to add errors or warnings. The POC
  writes into the `RichTextLabel`s and `Button`s of `CodeTextEditor`, found by
  their place in the tree, and re-adds them after each validation
  (`edited_script_changed`). Any Godot release can break this.
- Silent compilation: compiling in the editor process prints each error to the
  Output panel (`SCRIPT ERROR: …`), as Godot does for its own loads.

## Limits of the in-process check

- Like gdcompile, static variable initializers run when a script compiles,
  but here in the editor process.
- Warnings need the project's warning settings turned into errors during the
  check (gdcompile's second pass); not done in the POC, and doing it in the
  editor would change settings the editor is using.
- `--strict`, shaders and scene/resource references are not ported.
