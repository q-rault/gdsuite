# GDSuite Engine

GDSuite Engine is a standalone Rust runtime for a small subset of Godot
standard projects. The [roadmap](ROADMAP.md) describes the compatibility goal
and the milestones beyond this first headless project.

This directory is its own Cargo workspace, with its own lockfile, build output
and CI. It has no release integration with the CLI or Workbench. The binary
uses the repository's gdsyntax parser for project settings, scenes and resources.
An [interpreter](src/gdscript) runs the typed tree of gdanalyzer, with its types
and engine API database, without Godot. Projects, PCK files, `--play`,
`--replay` and `--gdscript-test` all use it. [Contract v27](#conformance-contract-v27)
describes what projects can do today.

## Run the project

Run from the repository root with Rust 1.96 or later.

```sh
cargo build --locked --manifest-path engine/Cargo.toml
engine/target/debug/gdsuite-engine --path engine/conformance/node2d -- 3
```

On Windows use the executable with the `.exe` suffix. The signed integer after
`--` is the project's first user argument. Each node moves by that many units
along X and one along Y on entry. The script prints the inherited translation,
then prints local and global coordinates on readiness and resets its position.

Without other options the project runs for one frame, as with Godot's `--quit`.
`--quit-after FRAMES` runs more of them, and `--quit-after 0` goes on until the
project calls `quit()`, whose exit code the engine returns. `--fixed-fps FPS`
gives every frame the same length, which makes a run repeatable.

## Conformance contract v1

The oracle is the official standard [Godot 4.8-stable release](https://github.com/godotengine/godot/releases/tag/4.8-stable),
build `4.8.stable.official.6b1d9928d`. The CI target is Linux x86-64 headless.
Windows x86-64 supports local comparison with the console executable.
The 4.6.3 research benchmarks retain their original reference version.
The [native 4.8 Node2D baseline](bench) uses a separate instrumented source
build. It does not contribute to the differential case count.

| Area | Covered by [the project](conformance/node2d) | Outside v1 |
| --- | --- | --- |
| Loading | Config v5, application name and main scene, format 3 text scene, project-local res:// script paths and external IDs | UID lookup, scene instancing, imports, autoloads |
| Tree | Named Node2D nodes, parents declared first, nested descendants and siblings, shared script | Tree changes, signals, processing, shutdown |
| Startup | All `_enter_tree` calls in preorder, then `_ready` in postorder, preserving sibling order | Other callbacks, deferred work |
| Transforms | Local position, translated global position, self writes with `=` and `+=`, integer Vector2 components and sums from −99999 to 99999 | Fractional coordinates, rotation, scale, writes to other nodes |
| GDScript | `extends Node2D`, zero-argument callbacks, `print` of strings, name and positions, `Vector2` with decimal integers or `OS.get_cmdline_user_args()[0].to_int()` | General expressions, control flow, arbitrary calls, device input |

Unsupported node types, properties and script instructions produce errors.
The loader assumes valid projects within the contract. It does not implement
Godot's full validation or diagnostics.

## Conformance contract v2

The same build and targets apply. The runner also compares the unchanged
[mutation project](conformance/mutations) with inputs 3 and −5.

| Area | Additional coverage | Still unverified or unsupported |
| --- | --- | --- |
| Tree | Relative get_node paths, move_child and indexed name lookup, deferred self reparent with both preserve modes, reverse exit and reentry without a second ready | Dynamic creation, name collisions, arbitrary mutation during notifications |
| Translation | Ancestor changes, subtree reads during entry and exit, global restoration after entry | Rotation, scale, fractional coordinates |
| Dispatch | Zero-argument local signals with ordered synchronous handlers, FIFO call_deferred, queue_free and deletion status | Signal arguments, external targets, work scheduled during shutdown, frame processing |

These cases measure specific observations. They provide no estimate of the
fraction of all Godot projects that can run.

## Conformance contract v3

Six named headless cases use the v1 oracle and targets. The sixth runs
[core](conformance/core) and checks seven output lines.

| Area | Observations | Gaps |
| --- | --- | --- |
| Values | Integer expressions, 32/64-bit integer Variant bytes and round trips, string and boolean output | Collections, most operators and wire types, exact general float formatting |
| Objects | Local aliases, identity, free, class queries for Object, RefCounted and Resource | Global object registry, leak reporting and cross-frame lifetime |
| Resources | Shared preloads of a format 3 text Resource with resource_name | Other properties, binary resources, import remaps |
| Language | Initialized locals, selected calls, unary minus and binary expressions | General typing, closures and exceptions |

Two [upstream cases](conformance/upstream) run separately.
They don't contribute to the six project comparisons.

## Conformance contract v4

The seventh case runs [Lantern Relay](conformance/relay). On Windows x86-64
play with the arrow keys and close the window to exit. Walk around the middle
barrier to reach the amber lantern. Each delivery fills a segment of the bar
and moves the target to the other side. Use a dedicated output directory.

```sh
engine/target/debug/gdsuite-engine --play engine/conformance/relay engine/target/play
engine/target/debug/gdsuite-engine --replay engine/conformance/relay engine/target/replay ui_right ui_up
```

| Area | Evidence | Gaps |
| --- | --- | --- |
| Input and state | 16 user arguments, scripted grid collision and score, exact action trace and user save bytes against Godot | OS events tested at the action boundary only, no physics server |
| Rendering and UI | 320×180 software rectangles, score bar and pixel assertions, repeatable final PPM across two Rust runs | No Godot framebuffer comparison, Control layout or GPU rendering |
| Audio | 8 kHz mono PCM from a text AudioStreamWAV, tested sound trigger | Synchronous Windows playback, no mixer or acoustic comparison |

The canvas path accepts a single AudioStreamPlayer2D root. The script drives
input, state and drawing. The host writes user text files in the supplied
directory. Replay writes frame.ppm there too. Window and speaker behavior
still need manual verification. Godot runs for 30 frames capped at 60 FPS
in the replay check so that playback finishes before shutdown.

## Conformance contract v5

The eighth case replays a temporary copy with a source WAV in place of
the text stream. Godot imports it headlessly and the Rust loader reads the
RIFF source directly. Both runs use the same scene and script. The checks
compare actions and save bytes. They do not compare the decoded sound
with Godot's imported sample data. The supported source format is unsigned
8-bit mono PCM at 8 kHz, up to one second. Both game cases now use integer
Rect2.has_point collision queries, with right and bottom edges excluded.

## Conformance contract v6

The ninth case exports the startup project as a standalone v4 PCK and
checks the packed trace in both runtimes against the unpacked oracle.
The [separate interchange test](pack) checks byte equality with PCKPacker.

```sh
engine/target/debug/gdsuite-engine --export-pack engine/conformance/node2d engine/target/world.pck
engine/target/debug/gdsuite-engine --path engine/target/world.pck -- 3
```

Use a new archive path and a dedicated source directory. Export packs
every regular file except hidden entries and symlinks. Review the input
before distributing a pack. The startup, play and replay paths accept
directories or unencrypted source packs. Binary scene conversion, template
bundling and encrypted or embedded packs are outside v6. [v14](#conformance-contract-v14)
follows remaps.

## Conformance contract v7

Eleven headless comparisons now include two more projects.

| Project | Observed behavior | Remaining limits |
| --- | --- | --- |
| [Spatial routes](conformance/spatial) | Local and inherited Node3D translations, Shader class and mode from a spatial declaration, shortest paths in a directed AStar3D graph | Integer identity-basis transforms only, no shader compilation or 3D rendering, default graph weights, tie behavior unverified |
| [Loopback](conformance/loopback) | Bind an ephemeral IPv4 port, send an integer Variant to the same socket, wait, receive, close and inspect binding | One-second receive timeout, no external peers, multiplayer or replication |

## Linux desktop host

On Linux x86-64 the same play command uses the system SDL2 runtime
(libSDL2-2.0.so.0, 2.0.12 or newer). SDL2 is loaded only for interactive
play. The host scales the software framebuffer 3× and queues unsigned
mono PCM. The headless contract does not verify physical devices, display
output or event delivery by the desktop.

## Conformance contract v8

The [case inventory](conformance/compare.py) had twelve named headless
comparisons on Windows and Linux x86-64. The additional edited tree case
reverses signal connection order and queues the same node twice.
Report a passing count only with the contract, oracle build, target and
revision from a completed run. The seven upstream tests, PCK interchange,
native probe and starter discrepancy are separate observations.

The [gate](conformance/gate.py) writes gate.json and results.json under
engine/target/conformance. A failed or interrupted run has no complete
passing report. The repository's [starter](../examples/starter) deliberately
uses a missing static method. Godot reports that error during import, while
the engine first stops at a `SpriteFrames`, a class it doesn't have. The ordinary gate checks
that these diagnostics remain reproducible. The stricter
`--require-corpus` option blocks on this known difference. A passing
ordinary gate does not imply the starter runs or that the full Godot
test suite passes.

The upstream inventory includes signed literals, a shift into the sign
bit, array indexing, object construction and null equality and inequality
in both operand orders. The gate records the upstream names
in upstream.json separately from the project cases.

## Conformance contract v9

The [GDScript runner](conformance/gdscript.py) runs every `features` case, and
since [v11](#conformance-contract-v11) every `runtime/errors` case, of
Godot's own GDScript tests, from the commit of the pinned build. As Godot's
runner does, it checks the analyzer's report, then calls `test()`. A case passes
when the whole output is the one Godot keeps for it.

```sh
engine/target/debug/gdsuite-engine --gdscript-test engine/target/gdscript-tests res://runtime/features/lambda_callable.gd
python -B engine/conformance/gdscript.py
```

[gdscript-passing.txt](conformance/gdscript-passing.txt) lists the cases that
pass, and the gate fails when one of them no longer does. Pass `--update` to
write the list again. The report with the reason of each failure is in
`engine/target/conformance/gdscript.json`.

| Area | Evidence | Gaps |
| --- | --- | --- |
| Language | Inner and outer classes, inheritance, static data, accessors, lambdas, `match`, iterators, typed containers, enums, `super` | See v11 for runtime errors |
| Coroutines | `await` of signals and calls, each on a stack of its own, freed with the object that waits | Awaiting frames and timers in this mode: it has no main loop |
| Built-in types | The constructors, operators, methods and text the cases use, seeded random numbers compared with Godot | Methods that no case uses |
| Objects | Script instances, signals, metadata, weak references, a minimal Node tree | Most engine classes, engine defaults not listed in the source. See v12 for the lists of members, v13 for ClassDB |

What is missing stops the script with an error instead of giving a guessed
value.

## Conformance contract v10

Projects run on the interpreter of v9, in a scene tree with a main loop. It
replaces the one of v1 to v8, which only knew the statements of their cases.
Their tables say what each case first observed. Where a limit of theirs differs
from the table below, this one is right.

Version 10 has eighteen cases: the twelve of v8, which pass unchanged, and six new
ones, as the first project below also runs from a PCK. They run for several frames with `--fixed-fps`, so that Godot takes the
same number of physics steps each time.

| Project | Observations |
| --- | --- |
| [Scenes](conformance/scenes) | Autoloads, instanced scenes with overrides and editable children, exported resources, nodes and typed collections, groups, unique names, metadata, connections with `binds` and `unbinds`, the same project from a PCK |
| [Frames](conformance/frames) | `_process` and `_physics_process` order and delta, awaiting frames, timers and calls, deferred calls, pause, process modes and priorities, `quit()` and its exit code |
| [Changes](conformance/changes) | The notifications, callbacks and signals of nodes that are added, moved, renamed, reparented, hidden, removed and freed, generated names, owners, shutdown |
| [Transforms](conformance/transforms) | Rotated, scaled and skewed Node2D and Node3D, local and global, in single precision |
| [Changing](conformance/changing) | `change_scene_to_file`, `change_scene_to_packed` and `reload_current_scene`, when the old scene goes and the new one enters |

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Settings | Application name and main scene, autoloads, viewport and window size, editor and warning settings | Input actions, physics, rendering and every other setting |
| Nodes | Node, Node2D, Node3D, AudioStreamPlayer2D, with the members the interpreter lists in [tree.rs](src/gdscript/tree.rs) | Other classes and members |
| Files | Text scenes and resources, scripts, `.gdshader`, short WAV files | Other imported files. See [v14](#conformance-contract-v14) for binary ones |
| Language | As in v9 | See v11 for runtime errors |

Two differences are known. Godot keeps the temporary values of an expression
until its statement ends, and here they are freed as soon as nothing uses them.
Godot warns about unused scene UIDs on stderr, and the engine ignores them.
A number halfway between two others is rounded as Godot does on the same
platform: away from zero on Windows, to the even one on Linux.

## Conformance contract v11

A script error no longer stops the project. As in Godot, the engine reports it on
stderr, leaves the function with the default value of its return type, and the
caller goes on. This holds for the callbacks of nodes, signal handlers, deferred
calls, lambdas and coroutines, whose `await` then gives the default value. An error
of the engine's own functions, such as `change_scene_to_file()` while the tree
adds the scene, is reported and doesn't leave the function.

What the engine doesn't support is not a script error: it still stops the project
with a message, and never gives a guessed value. Godot's API tables decide between
the two. A method that no class of Godot has is an error of the script. A method
that Godot has and the engine lacks stops the project.

| Evidence | What is compared |
| --- | --- |
| Godot's `runtime/errors` suite | The exact output of 22 of its 24 cases. Godot itself disabled the other two |
| [Our error scripts](conformance/gdscript/errors) | Every line and every error, with its text, function and line: calls, callables, operators, conversions, members, indexes, containers, recursion |
| [Errors](conformance/errors) | The nineteenth project case: stdout, then each error on stderr, over the startup, frames, signals, deferred calls, coroutines and scene changes |

Known differences:

- Errors have no backtrace, and those of the engine's own functions don't say
  where its source made them.
- After a stack overflow, Godot prints a "Stack underflow" error for each call it
  leaves. The engine reports the overflow only.
- A coroutine has room for about 1,200 nested calls in a release build, where Godot
  allows 2,048 everywhere. One that needs more stops the project.
- Calling or iterating a freed object through an untyped variable reads freed
  memory in Godot when no debugger is attached, and can crash it. The engine
  reports what Godot does with a debugger.
- An operator that Godot compiled for other types, in the same place, refuses
  negative shifts. The engine never does.
- A script that doesn't compile stops the project when it is loaded.

## Conformance contract v12

Objects and scripts list their members, with the content and the order of Godot.

| Method | What it gives |
| --- | --- |
| `get_property_list` | The properties of each engine class, those of each script with their categories, groups and hints, what `_get_property_list` adds, then the metadata. `_validate_property` can change each one |
| `get_method_list`, `get_signal_list` | The members of the engine classes and of the scripts, with their arguments, default values, flags, identifiers and hashes |
| `get_script_property_list`, `get_script_method_list`, `get_script_signal_list` | The members of a script and of those it extends |
| `get_script_constant_map` | The constants, enums and inner classes of the script alone |

A parameter's default value is only listed when Godot folds it into a constant, which
gdanalyzer tells. The listing stops with an error when gdanalyzer can't.

Called on a script itself, the first two give what the GDScript object has, with
the static variables. `hash()` takes every value but callables and signals.

[members.gd](conformance/gdscript/members.gd) prints each list in both engines, over
3,000 lines. [Its errors](conformance/gdscript/errors/members.gd) are those of
`_get_property_list` and `_validate_property`.

The engine classes come from the data [v13](#conformance-contract-v13) describes.

Known limits:

- `get_property_list` stops the project with an error for an object of a class that
  `LISTED` in [members.rs](src/gdscript/members.rs) doesn't name: it may change what
  ClassDB has. The lists of a script made with `GDScript.new()` do too.
- The hash of an object comes from its identifier, as Godot's comes from its
  address. Neither is the same in another run.

## Conformance contract v13

`ClassDB` answers what scripts ask about each of Godot's 1,086 classes, including the
editor's and those Godot doesn't expose, with the content, the order and the errors of Godot.

| Methods | What they give |
| --- | --- |
| `get_class_list`, `get_parent_class`, `get_inheriters_from_class`, `is_parent_class`, `class_exists`, `class_get_api_type`, `is_class_enabled`, `is_class_exposed` | The classes and their inheritance |
| `can_instantiate`, `instantiate` | A new object, also by the name a class had in Godot 3. As in a running project, those of the editor can't be made |
| `class_get_method_list`, `class_get_property_list`, `class_get_signal_list`, `class_get_enum_list`, `class_get_integer_constant_list` and the queries about one member | The members of a class, with or without those it inherits |
| `class_get_property_default_value` | The value Godot gives a property of a new object |
| `class_get_property`, `class_set_property` | A property of an object, as far as the engine has it |
| `class_call_static` | The static methods the engine has |

[classdb.gd](conformance/gdscript/classdb.gd) asks for all of this, class by class, in both
engines. It prints over 7,000 lines.

The answers come from [members.tres](src/gdscript/members.tres), which Godot writes. It
has every class: a script can ask about one the engine doesn't implement. The file takes
3 MB in the executable. Nothing reads it at startup. The first question finds where each
class is, in 2 to 3 ms, and a class is only read when a question needs its members.
To write the file again, set `GODOT_EXE` and run

```sh
python -B engine/conformance/members.py
```

`Array.assign`, `Dictionary.assign` and the typed constructors convert, accept or refuse
the elements of another type as Godot does, and like it change a read-only container.
[assign.gd](conformance/gdscript/errors/assign.gd) compares each pair of types.

Known limits. The first three stop the project with an error:

- `instantiate` and the default values of singletons, and of the few classes that report an
  error when Godot makes one, such as `Tween`.
- `class_get_property` and `class_set_property` on a script.
- `Node.print_orphan_nodes()` when there are some. It prints nothing otherwise.
- Godot registers a few internal classes only once an object needs them, such as
  `AnimationNodeStartState`. They aren't in the lists.

## Conformance contract v14

The engine loads the binary scenes and resources that Godot 4 writes, such as `.scn` and
`.res` files, wherever it loads text ones: `load`, `preload`, `ResourceLoader`, the main
scene, autoloads, scene changes and the resources another file refers to. The project can be
a folder or a PCK.

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Format | Versions 4 to 6, uncompressed or compressed by `ResourceSaver`, both byte orders | Files of Godot 3, another compression |
| Values | Every type Godot writes, `Projection` included | More than 100 nested arrays and dictionaries |
| Resources | Those inside the file, one object as long as something uses it, and those of other files | The same classes as in text: others than `Resource`, `PackedScene` and short `AudioStreamWAV`. Scripts inside a file, resources local to a scene |
| Scenes | Instances, overrides, inherited scenes, groups, connections, exported nodes, a scene inside a resource, dictionaries of nodes | Placeholders |
| UIDs | `uid://` paths, and references to a file that moved, from `.godot/uid_cache.bin` | A `uid://` in `preload` or the settings that this file doesn't have |
| Exports | The `.remap` files an export leaves in place of its scenes and resources | `project.binary` and compiled scripts, which a PCK exported by Godot has |
| Imports | The `.import` files that lead to one binary scene or resource of these classes | Textures, fonts, sounds other than short WAV files, paths that depend on the platform |

A truncated or corrupt file stops the project with an error that names it. Godot reports one
and gives null, or loads what it could read. The engine allocates nothing for a size that the
file can't hold, and refuses files that need themselves.

`ResourceLoader.exists` says what Godot does, also for files it has no loader for, and for
the resources inside a file. `load` reports those without a loader and gives null. Scenes that
inherit another one, in text too, now notify and connect their nodes in the order of Godot.

`PackedDataContainer` packs arrays and dictionaries, and gives them back. With it, 310 of the
312 cases of Godot's GDScript tests pass. Godot disables the two others.

| Evidence | What is compared |
| --- | --- |
| [Binary](conformance/binary) | Files that Godot writes with [make.gd](conformance/binary/make.gd) before each run: every type of value, over 440 lines and 7 errors |
| The scenes of v10, [exported](conformance/binary/export.gd) | Godot makes their text files binary. Both engines must then print what the source project prints, also from a PCK |
| [container.gd](conformance/gdscript/container.gd) and [its errors](conformance/gdscript/errors/container.gd) | `PackedDataContainer` |
| Rust tests | Two files of Godot, cut at each length and changed at each byte |

Known limits:

- Saving is in [v15](#conformance-contract-v15), with the type hint and the cache modes of
  `ResourceLoader.load`.
- `--export-pack` leaves `.godot` out of the PCK, and with it the UIDs and what Godot imported.
- Godot warns about a UID it doesn't know and takes the path written next to it. The engine
  doesn't warn.
- A `PackedDataContainer` can't be loaded from a file. It refuses to pack the types Godot
  loses, such as `Color` and `Vector2i`.

## Conformance contract v15

`ResourceSaver.save` writes the files Godot writes, byte for byte, and `PackedScene.pack`
makes scenes of nodes.

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Files | `.tres`, `.tscn`, `.res` and `.scn`, compressed or not, in `user://` and in a project folder | `res://` in a PCK, paths with `..`, `uid://` and paths of the system, saving scripts and shaders |
| Values | Every type the engine loads, exported properties of scripts with their default values, metadata, resources inside the file or in others | Scripts of inner classes or without a file, sounds read from a WAV file, objects with `_get`, `_set`, `_property_can_revert` or `_property_get_revert` |
| Flags | All of them | `FLAG_BUNDLE_RESOURCES` when the resource uses another file |
| Paths | `resource_path`, `take_over_path`, `resource_scene_unique_id`, and what `load` gives after a save | |
| Scenes | Instances and their overrides, inherited scenes, editable children, owners, groups, connections, unique names | Connections to lambdas |
| `ResourceLoader.load` | The type hint, and the cache modes up to `CACHE_MODE_REPLACE` | The two modes that also load again what the resource refers to |

The whole file is made before anything is written. A resource that can't be saved leaves the
file that was there as it was, and so does a path that can't be opened, for which
`save` returns the error code of Godot.

`user://` is the folder Godot has for the project, also without a display. `--play` and
`--replay` still use the folder they are given.

The [saving](conformance/saving) project runs in both engines, each on its own copy. The test
compares the output, the errors and all 118 files. Then each engine reads the files of the other, and
both must print the same. Godot gives new nodes random numbers, and those are left out. The two
compress with other libraries, so compressed files are compared by what they hold.

Known limits:

- As in the editor build of Godot, a property with the default value of its script isn't
  written. An exported game doesn't know these values, and writes more.
- Godot can't read back some paths that it writes with `FLAG_RELATIVE_PATHS`. The
  engine writes the same ones, and stops with an error when it reads those with `..` in a binary file.
- The engine only loads, so can only save, the classes of [v14](#conformance-contract-v14).

## Conformance contract v16

A project runs with its native extensions: the engine finds its `.gdextension` files, opens the
library for the platform, and gives scripts and scenes the classes it registers.

An extension is native code. As in Godot, it runs inside the engine with all its rights, so only
run projects you trust.

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Descriptors | `.godot/extension_list.cfg`, or a search when there is none. Platform tags, `include_tags`, `exclude_tags`, the minimum and maximum version, dependencies, libraries next to the executable | `autodetect_library_prefix`, a library inside a PCK, loading or reloading an extension while the project runs |
| Interface | 160 of its 179 functions, for extensions built for Godot 4.1 to 4.8 | Instances of script languages, iterating a Variant, worker threads, buffers of files, images and XML, sizes of native structures |
| Classes | Inheritance from engine and extension classes, methods, properties, signals, constants, virtual methods, notifications, scripts that extend them, scenes and resources that use them, `ClassDB` | Property lists of a class that changes them with `get_property_list` or `validate_property` |
| Values | Every Variant type, arrays and dictionaries shared with scripts, callables in both directions | RIDs other than the empty one, containers typed by a script |
| Methods of the engine | Those the engine has, also with the signatures of older versions | The few whose older signature did something else |

An extension that Godot refuses is refused with the same words, and the project runs without it.
When an extension calls something the engine doesn't have, the engine stops with its name.

The [extension projects](extension) run in both engines, which must print the same:

| Project | What it runs |
| --- | --- |
| [Probe](extension/project) | The entry point and the four initialization levels, without bindings |
| [Bindings](extension/bindings) | Three classes written with godot-rust 0.5.6, built for Godot 4.6: 151 lines |
| [Refusals](extension/refusals) | Eleven descriptors and entry points that Godot refuses or skips, beside one that works |

The comparison also checks that the engine knows every function of Godot's interface.

Scripts also gain `instance_from_id`, `is_instance_id_valid`, `OS.has_feature`,
`Callable.is_custom`, `Callable.is_standard`, the methods of `NodePath` except `hash`, and the
conversions between `Transform2D`, `Transform3D` and `Projection`.

Known limits:

- Only godot-rust has been tried. An extension made with godot-cpp, or one published for
  Godot, hasn't run yet.
- A class isn't told when its references are counted (`reference_func` and `unreference_func`).
  godot-rust sets these functions, and they do nothing there.
- Calls from a thread that the extension started stop the engine, also where Godot allows them.

## Conformance contract v17

A project runs with all its settings, and scripts use `ProjectSettings` and the other singletons
as the objects they are.

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Files | `project.godot`, `override.cfg`, the file named by `project_settings_override` | `project.binary`, which Godot puts in the games it exports. Settings that hold an object, until [v18](#conformance-contract-v18) for input actions |
| Settings | The 980 settings of Godot 4.8 with their defaults, those of the project, overrides for a feature such as `max_fps.windows` | Another value than the default for the [few](src/gdscript/settings.rs) that the engine would have to obey: `main_loop_type`, `print_fps`, `verbose_stdout` and others |
| `ProjectSettings` | Reading, writing, order, property information, `settings_changed`, paths | `save`, `save_custom`, `load_resource_pack`, `get_global_class_list` |
| `Engine` | Ticks per second, steps per frame, jitter fix, `max_fps`, `time_scale`, printing, singletons that scripts register, `get_version_info` | `get_singleton_list`, script languages, credits and licences |
| Folders | `user://` also with `use_custom_user_dir` | |

Settings about what the engine doesn't have yet, such as rendering or physics, can be read and
have no effect. The defaults come from Godot: `python -B engine/conformance/settings.py` writes
[settings.tsv](src/gdscript/settings.tsv) again.

Without a display, frames last as in Godot: at least `low_processor_mode_sleep_usec`, and as long as
`max_fps` asks. `--fixed-fps` doesn't wait.

The [settings](conformance/settings) project runs in both engines from its folder and from a
pack. The output and the errors must be the same.

A dictionary that gets a new key with `dictionary.key = value` now has a `StringName`
there, as in Godot.

Known limits:

- The name of the default audio driver is taken from Godot's source for Linux and macOS.
- With a window, the project still needs a 320x180 viewport with the stretch mode `viewport`.

## Conformance contract v18

Projects run with their input actions, and nodes get the events that scripts give to `Input`.

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Events | The twelve classes of `InputEvent`, with their text, matching, accumulation and transforms, and `Shortcut` | |
| `InputMap` | The actions of the project and those of Godot, and every method that changes them | |
| `Input` | The state of keys, buttons, axes and actions, per frame and per physics frame, `parse_input_event`, accumulated events, mouse and touch emulating each other | Joypads, sensors and cursors of the system |
| Nodes | `_input`, `_shortcut_input`, `_unhandled_key_input` and `_unhandled_input` in the order of Godot, `set_input_as_handled`, pause, `get_viewport`, `get_window`, the position of the mouse | `Control` nodes, `SubViewport`, physics picking |
| Window | The size and the transforms that the stretch settings give | Changing them while the project runs |
| Files | Events and shortcuts in project files, scenes and resources, also saved | |
| `Resource` | `duplicate` and `duplicate_deep`, in their three modes | |

No joypad is ever connected, and the sensors and the vibration answer as Godot does without any.

The [input](conformance/input) project gives events to `Input` for 14 frames. The output and the
32 errors must be the same. The [saving](conformance/saving) project also copies resources, and
writes and reads events.

Known limits:

- The desktop hosts only know the arrow keys. [v19](#conformance-contract-v19) replaces them.

## Conformance contract v19

`--play` gives the project what the keyboard and the mouse do.

| Area | Supported | Unsupported, and an error |
| --- | --- | --- |
| Keys | Code, place, label, character and location of every key Godot knows, modifiers, echoes and releases | |
| Mouse | Five buttons with double clicks, both wheels, motion, `warp_mouse`, the shapes of the cursor and the five mouse modes | Images as cursors |
| Window | Focus, and the mouse entering and leaving, with their notifications and signals. Closing asks the project first, which can refuse | Full screen, also from its shortcut |
| Losing the focus | Releases the keys and the actions, and the joypads if the project ignores them then | |

The [input](conformance/input) project compares what losing the focus releases, and the
notifications of `SceneTree` that go to nodes. Headless Godot has no window, so unit tests check how
the messages of Windows and SDL become events. Their tables come from Godot's source.

Known limits:

- On Windows, frames stop while the title bar is dragged.
- A captured mouse moves in whole pixels, without the raw input Godot asks Windows for.
- Input methods, touch screens and pens give nothing.

## Conformance contract v20

The math types have every method, constructor, member, operator and constant that scripts see.

| Area | Supported |
| --- | --- |
| Types | `Vector2`, `Vector3`, `Vector4` and their integer forms, `Rect2`, `Rect2i`, `Transform2D`, `Plane`, `Quaternion`, `AABB`, `Basis`, `Transform3D`, `Projection` and `Color` |
| Functions | Every global function for numbers, including angles, curves, easing and decibels |
| Precision | The same rounding as Godot, to the last digit, and the same text for a number |
| Errors | The same messages and results for what Godot refuses, such as a rotation that isn't normalized |

The [maths](conformance/maths) project calls them all with ordinary values, zeros, infinities and NaN.
Its 22,203 results and 1,424 errors and warnings must be the same.

The last digit of a sine or a logarithm depends on the C library. Godot's Windows build takes a part
of it from MinGW-w64 and the rest from `msvcrt.dll`, and so does [the engine](src/gdscript/libm.rs)
there. On other systems both use the system's library.

Known limits:

- Godot repeats the error of a function when its arguments are constants, as it also computes the
  call while it compiles the script.

## Conformance contract v21

Strings, string names and node paths have every method that scripts see.

| Area | Supported |
| --- | --- |
| Methods | The 116 of `String`, the 110 of `StringName` and the 11 of `NodePath`, static ones included |
| Formats | The `%` operator with every flag, such as `%2$s`, `%-08.3f` and `%ux`, and `String.format` with arrays, dictionaries and objects |
| Conversions | The same number for any text, with the 18 digits that Godot reads, and the same path for a text with slashes or colons too many |
| Characters | The [tables](src/gdscript/chars.txt) of Godot for cases and identifiers, which [chars.py](conformance/chars.py) reads in its source |
| Errors | The same messages and results for what Godot refuses, such as a number that is too large |

The [strings](conformance/strings) project calls them all on 59 texts.
Its 61,138 results and 2,189 errors and warnings must be the same.

Known limits:

- A string can't hold half of a UTF-16 pair or a code past the last character, which a few of Godot's methods can make. The engine then stops.
- `to_multibyte_char_buffer()` needs the name of an encoding on Linux, and the names depend on the system, as in Godot.

## Conformance contract v22

Arrays, dictionaries, callables and signals have every method that scripts see, except for remote
calls. Packed arrays have those that they share.

| Area | Supported |
| --- | --- |
| Containers | The methods of `Array`, `Dictionary` and the ten packed arrays, with typed and read-only ones |
| Order | The same sort as Godot, step by step, and so the same result for a comparison that contradicts itself |
| Equality | The same rules for the kinds of text, for NaN, for whole and real numbers and for containers inside of each other |
| Callables | What they tell of their object, method and arguments, whether bound or not, and on a built-in value |
| Signals | Connections in order, counted, deferred, for one emission or with their source, and the result of `emit_signal` |
| Errors | The same messages and results for what Godot refuses, such as an element of another type |

The [containers](conformance/containers) project calls them all.
Its 9,774 results and 3,708 errors and warnings must be the same.

Known limits:

- Godot sorts string names by their address, which changes from a run to the next. The engine sorts them as texts.
- `Callable.rpc()` and `rpc_id()` stop the engine on a node.
- Godot crashes when the function given to `map()` makes its array longer. The engine stops with an error.
- A signal can't be made on a null object.

## Conformance contract v23

Values become bytes and text, and come back from them. With the functions below and `v20` to `v22`,
scripts have every global function and every method of the built-in types but remote calls.

| Area | Supported |
| --- | --- |
| Bytes | The methods that only `PackedByteArray` has, and `to_byte_array()` of the others |
| Values as bytes | `var_to_bytes()`, `bytes_to_var()` and the forms with objects, for every type, with typed containers, cut or wrong bytes and those of a Godot with double precision |
| Values as text | `str_to_var()`, with the names of Godot 3, typed containers, objects and resources, and what it makes of wrong text |
| Conversions | `type_convert()` from every type to every type, `error_string()` |
| Compression | Reading FastLZ, DEFLATE, gzip, Zstandard and Brotli, in a known or unknown size. Writing the first four |
| Output | `print_rich()` with its tags as colors of the terminal, `print_verbose()` and the other functions that print |
| Others | `RID` and its functions, `weakref()`, `instance_from_id()`, `rand_from_seed()` and the random functions |

The [bytes](conformance/bytes) project calls them all.
Its 4,899 results and 2,371 errors and warnings must be the same.

Known limits:

- FastLZ gives the same bytes as in Godot. DEFLATE, gzip and Zstandard come from other libraries (flate2 on zlib-rs, and ruzstd), in Rust so that the engine builds without a C compiler: each runtime reads what the other wrote, but the compressed bytes differ.
- Where Godot would never stop, on a Brotli stream that is cut short or a stream with bytes after its end, `decompress_dynamic()` stops the engine with an error. It also stops on sizes above 1 GiB, and on broken FastLZ where Godot gives memory that was never written.
- A signal of an object that no longer exists can't be read from bytes, and scripts or classes can't be written as such.
- Godot keeps one constant for `0.0` and `-0.0` in a function, and so can lose the sign of the second. The engine keeps both.
- `print_verbose()` follows the project setting. There is no `--verbose` option.

## Conformance contract v24

Scripts read and write files and folders, and exported games find their settings.

| Area | Supported |
| --- | --- |
| `FileAccess` | Every method: opening in each mode, numbers in both byte orders, text, lines, CSV, values, positions, sizes, errors, hashes, times, and the attributes that the system has |
| Compressed files | `open_compressed()`, reading every format and writing all but Brotli |
| Encrypted files | `open_encrypted()` and `open_encrypted_with_pass()`, with the same bytes as in Godot for the same key and initialization vector |
| `DirAccess` | Every method: listing, making, copying, moving and removing, links, drives, and the static forms |
| Temporary files | `create_temp()` of both classes. What they made goes when nothing uses it any more |
| Paths | `res://`, `user://`, `uid://`, those of the system and those relative to the project, with the warning for a name in the wrong case |
| Packs | Both classes on what a PCK holds |
| Settings | `project.binary`, which an export writes in place of `project.godot` |

The [files](conformance/files) project calls them all, and also runs from a PCK.
Its 478 results and 89 errors and warnings (76 on Linux) must be the same, as the 45 results of the PCK.
It only writes in `user://t`, except for the files and folders that it makes with `create_temp()`.
The `settings` project runs again with binary settings.

Known limits:

- The drives of Linux and macOS are unsupported, as are the attributes and the space left on macOS. Linux names the common file systems only.
- Pipes (`pipe://`) are unsupported.
- Reading bytes from a closed file with `get_buffer()`, a compressed file with a broken FastLZ or Zstandard block, and `eof_reached()` on a closed file stop the engine with an error: Godot gives memory that was never written, or crashes.
- An initialization vector must have 16 bytes or none.
- An export also compiles scripts to `.gdc` files, which the engine reads since v27.

## Conformance contract v25

Scripts read, write, hash and encrypt data.

| Area | Supported |
| --- | --- |
| `ConfigFile` | Every method, encrypted files included. Wrong text gives the same error, with its line |
| `JSON` | Every method: indentation, order and full precision, the errors with their line, and the values that JSON doesn't have with `from_native()` and `to_native()` |
| JSON files | Loading a `.json` file as a resource, and saving one |
| `Marshalls` | Every method, with the base64 that Godot accepts and refuses |
| `HashingContext`, `HMACContext`, `AESContext` | Every method |
| `Crypto` | `generate_random_bytes()`, `hmac_digest()` and `constant_time_compare()` |
| Values as text | Objects, in `var_to_str()` and `ConfigFile`, and resources by their path and UID |

The [data](conformance/data) project calls them all.
Its 1,725 results and 1,555 errors and warnings must be the same. It only writes in `user://t`.

Known limits:

- RSA keys and certificates are unsupported: `generate_rsa()`, `generate_self_signed_certificate()`, `sign()`, `verify()`, `encrypt()`, `decrypt()`, `CryptoKey`, `X509Certificate` and `TLSOptions`.
- `var_to_str()` stops on a resource of the project whose UID is in a binary or an imported file, and on a script without a file.

## Conformance contract v26

Scripts search texts with regular expressions and draw random numbers of their own.

| Area | Supported |
| --- | --- |
| `RegEx` | Every method. The [engine](src/regex) follows PCRE2 10.49, the version of Godot: groups and their names, lookarounds with lookbehinds of several lengths, atomic groups, conditions, recursion, options, newlines, `(*UTF)`, `(*UCP)` and the properties of Unicode 17. A wrong pattern gives the same message and place |
| `RegExMatch` | Every method and property |
| `RandomNumberGenerator` | Every method and property, with the same numbers for the same seed |
| Texts in scripts | `\u0000` gives U+FFFD, since a text can't hold a zero |

The [regex](conformance/regex) project compares 1,400 patterns and 1,500 more made at random.
Its 5,923 lines and 316 errors must be the same.
[unicode.py](conformance/unicode.py) writes the table of characters from the PCRE2 sources that Godot has.

Known limits, which stop with an error:

- Extended classes `(?[...])`, script runs, `(*scan_substring:`, and calls that return groups `(?1(2))`.
- The verbs `(*THEN)` and `(*MARK)`, those with a name, and `(*COMMIT)` when it fails before the first character.
- The options `(?-J)`, `(?r)` with Unicode, `(*CASELESS_RESTRICT)`, `(*TURKISH_CASING)` and `(*LIMIT_MATCH=)` with its likes.
- Patterns of more than two million operations, and a search of more than ten million steps from one place. Godot also gives up after a number of steps, but counts others.

A pattern that calls itself without end and holds `(*ACCEPT)` can report that in `sub()` where Godot finds nothing.

## Conformance contract v27

The engine runs the PCK that Godot's editor exports, as it is.

| Area | Supported |
| --- | --- |
| Compiled scripts | The `.gdc` files of an export, compressed or not. Errors name the lines of the source |
| PCK | The formats 2, 3 and 4, a PCK at the end of a game's program, and files that a PCK removes |
| Running functions | `get_stack()`, `print_stack()` and `print_debug()` |

An export keeps the tokens of a script and the line of each, without its comments. The engine writes
[a source that has the same tokens](src/gdscript/compiled.rs) on the same lines, and runs it as any other.

Godot exports the [exported](conformance/exported), [scenes](conformance/scenes) and
[errors](conformance/errors) projects, and both engines run the result. Their output and errors must be the same.

Known limits, which stop with an error:

- Scripts compiled in the format of another version, which Godot 4.8 refuses too, and scripts whose source had an error.
- Loading a `.gdc` file by its own path rather than the one of the `.gd` file.
- Encrypted PCKs, patches and ZIP files.

## Reproduce the comparison

Set `GODOT_EXE` to the absolute path of the pinned executable. Use Python 3.10+
and the default Cargo target directory. Build as above, then run

```sh
cargo fmt --manifest-path engine/Cargo.toml --all --check
cargo clippy --manifest-path engine/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path engine/Cargo.toml --locked
cargo build --manifest-path engine/extension/Cargo.toml --locked
python -B engine/conformance/gate.py
```

The [runner](conformance/compare.py) checks the build ID and launches both
binaries on the same files. The first two cases use the inputs `3` and `-5`, and
the third changes a node name, initial translation, print label and reset vector
in a temporary copy. Godot runs with `--headless --no-header`, and with `--quit`
or the same frame options as the engine. The runner compares all
stdout in order, normalizing line endings only. It fails on an empty trace,
a difference, unchanged input behavior, an unexpected exit code, an error diagnostic
(the `errors`, `input`, `maths`, `strings`, `containers`, `bytes`, `files`, `data`, `regex`, `binary`, `saving` and `game` cases must have a set number of them, the same in both) or a
three-minute process timeout. It ignores the Windows sandbox's certificate
store error and keeps the original stderr.

Find stdout and stderr for each run in `engine/target/conformance/`.
The [engine workflow](../.github/workflows/engine.yml) uploads them even on
failure and retains them for 14 days.

## Measure the coverage of Godot

[coverage.py](conformance/coverage.py) writes [coverage.json](conformance/coverage.json),
which the [docs](https://q-rault.github.io/gdsuite/engine/coverage) show. It runs
Godot's GDScript tests, a script per language feature, and a scene per node type,
and takes its totals from Godot. Build the engine and set `GODOT_EXE` as above, then run

```sh
python -B engine/conformance/coverage.py
```

Run it again when the engine supports more: CI fails when the file is out of
date. To count a method, property or signal, compare its effect in a case, then
add it to `VERIFIED` with the script that uses it.

## Track CLI startup performance

After the gate, run these commands from the repository root.

```sh
cargo build --release --locked --manifest-path engine/Cargo.toml
python -B engine/conformance/test_performance.py
python -B engine/conformance/performance.py
```

The [sampler](conformance/performance.py) checks five source projects against
the pinned Godot build. Each initial comparison warms up the release CLI.
Nine more process launches per project must reproduce the complete trace.
The timer includes spawning, loading, execution, output to files and process
exit. It excludes the oracle. The replay cases have different output and
frame scheduling, so these numbers say nothing about gameplay or frame time.

CI retains raw samples and medians in conformance/performance/startup.json.
Save a previous report outside the output directory and pass
`--baseline PATH --limit-percent N` to fail on a median increase above N.
Use comparable hardware and load. A changed target, protocol, input, source
fingerprint or trace invalidates the comparison. CI records samples without
imposing a threshold across unrelated hosted runners. The separate native
Godot access benchmark measures different work.
