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
  Method arguments are parameter names from GDScript or the engine API.
  Check `variadic` when deciding where to place the cursor if the editor
  inserts parentheses. After `super.`, completion offers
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

## Renaming a node

An editor that renames a node in a scene can ask what to change in the
scripts:

```rust
pub fn rename_node(
    project: &Project, scene: &str, node: &str, new_name: &str,
) -> Result<NodeRenamed, RenameError>;
```

The function is in `gdanalyzer::rename::node`. The project must have the
scene as it was before the rename. For an unsaved scene, give its text with
`Project::add_text`, and that of unsaved scripts with
`Project::add_script`.

- `edits` are bytes of the scripts to replace. `apply_paths` applies those
  of one script. An unquoted path gets quotes when the new name needs them.
- `doubts` are places that may name the node, left as they are: a path from
  a node the files don't tell, the name in a string, a path that leads to
  another node in another scene, and the paths in other scenes that use the
  renamed one.
- Scene files get no edits. The editor changes the renamed scene itself.

## Moving a node

An editor that puts a node under another parent asks the same way, with the
whole new path of the node:

```rust
pub fn move_node(
    project: &Project, scene: &str, node: &str, new_path: &str,
) -> Result<NodeRenamed, RenameError>;
```

Moving `Jump` to `Target/Jump` turns `$Jump` into `$Target/Jump`. The paths
in the scripts of the moved node, and of the nodes under it, change too:
`$"../Hit"` becomes `$"../../Hit"`. A unique name, `%Jump`, stays.

- The project must have the scene as it was before the move, as for a rename.
- `doubts` are those of a rename, and two more: a path that would have to
  differ between the nodes that share the script, and the parent of the moved
  node (`get_parent()`, `$".."`), which is another one now.
- A child found by its place, `get_child(0)`, is not looked for.
- Under the same parent, it is a rename.

## Measuring completion latency

Run the benchmark from the repository root with an optimized build.

```sh
cargo run --release --locked -p gdanalyzer --example completion_latency
```

By default it generates scripts of 1,000, 5,000 and 10,000 lines with
typed helper functions. It measures completion at `light.` and at the
unqualified prefix `global_pos` near the end. To measure a project
script, pass its project root, its `res://` path and the text immediately
before the cursor. The benchmark uses the last occurrence of that text.

```sh
cargo run --release --locked -p gdanalyzer --example completion_latency -- \
  "$PROJECT_ROOT" res://addons/gut/test.gd "callable = callable."
```

Each case reports the median, 95th percentile and maximum of 50
requests after five warm-up requests. The timer covers the full call to
`navigation::complete`, including parsing and analyzing the current
buffer. Project loading, editor rendering and LSP transport are outside
the timed region.

A paired run on an Apple M1 with 16 GB of RAM, macOS 26.5 and Rust
1.100.0 compared commit `ce34f1e` with the analyzer that indexes class
nodes once per analysis. The project script was the GUT test base class
from the local Godot corpus, with the cursor after `callable = callable.`.
Times are in milliseconds.

| Script | Lines | Query | Median before | Median after | p95 before | p95 after |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| Generated | 1,000 | `light.` | 2.79 | 2.13 | 2.87 | 2.14 |
| Generated | 1,000 | `global_pos` | 2.91 | 2.23 | 3.48 | 2.24 |
| Generated | 5,000 | `light.` | 24.99 | 10.41 | 25.59 | 10.51 |
| Generated | 5,000 | `global_pos` | 24.88 | 10.38 | 25.08 | 10.44 |
| Generated | 10,000 | `light.` | 80.70 | 21.62 | 83.98 | 21.73 |
| Generated | 10,000 | `global_pos` | 80.60 | 21.62 | 81.34 | 22.02 |
| GUT `test.gd` | 2,922 | `callable.` | 9.05 | 6.05 | 9.11 | 6.14 |

Usage counting used to scan the entire lowered tree for every attribute
or signal access. The analyzer now collects the class nodes in one pass
and uses their existing member indexes at each access. Each completion
request still analyzes its current buffer.
