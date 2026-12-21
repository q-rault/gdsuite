# Completion and go to definition

Editors can call the `gdanalyzer::navigation` functions with a project and
the current text of a script.

```rust
pub fn complete(
    project: &Project, path: &str, source: &str, offset: usize,
) -> Option<Completion>;

pub fn definition(
    project: &Project, path: &str, source: &str, offset: usize,
) -> Option<Definition>;
```

Open the project with `Project::open`. For another unsaved script that the
query may refer to, register its buffer with `Project::add_script`. Pass
the active buffer directly as `source` and use its `res://` path. Positions
are UTF-8 byte offsets from the start of the corresponding buffer, and
ranges have an exclusive end.

- `complete` returns the typed `prefix`, a `replace` range covering the
  whole word, and the matching `items` in scope order. Display each
  item's name and kind. Replace `replace` with that name on acceptance.
  Method arguments are names for GDScript methods and types for the
  engine API. Check `variadic` when deciding where to place the cursor
  if the editor inserts parentheses. After `super.`, completion offers
  the methods of the base class.
- `definition` returns the declaration's `path` and `range`. Use the
  current buffer for that path if it is open, otherwise use
  `Project::source`. A global autoload opens its script or scene at byte
  zero. A `super()` or `super.method()` call can link to the parent
  method when it is declared in a project script.
- The LSP exposes the same queries as `textDocument/completion` and
  `textDocument/definition`, with UTF-16 positions. A period triggers
  member completion.

Member completion needs a type the analyzer can resolve. A buffer with
syntax errors can still yield results from its recovered tree. Recovery can
lose parts of the surrounding code. Built-in and engine names have no
definition in the project.
