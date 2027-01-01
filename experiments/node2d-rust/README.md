# Repeated Node2D motion in a headless scene

This experiment asks how much time a fixed movement loop takes with three
different representations and call paths. It lives outside the GDSuite
workspace. Nothing in GDSuite loads the extension.

## Recorded results

Both Rust paths matched all 26,787 trace rows across 24 cases and all
three benchmark checksums, including warmups. Median microseconds per
120 ticks with seed 42, after two warmups and seven measured repetitions
on the same Windows x86-64 host follow.

| Actors | GDScript + Godot | Rust extension + Godot | Standalone Rust | Checksum |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 4,586 | 2,864 | 101 | 2052732928 |
| 1,024 | 73,325 | 57,495 | 1,658 | 1013187584 |
| 8,192 | 862,704 | 553,678 | 13,159 | 1025134444 |

Replacing just the driver reduced median time by 22–38%. The larger
gap to standalone Rust includes removing per-node API calls and engine
bookkeeping. It cannot predict an engine rewrite's speed. Host load was
uncontrolled. In an earlier development run the largest case took
642,238 / 382,037 / 13,202 µs respectively. Even within the recorded
run the largest GDScript samples span 726–928 ms. Treat the size of
the gap as provisional.

## Reproduce

Use the official Godot 4.6.3 stable Windows x86-64 standard archive with
both executables together. The runner checks both SHA-256 digests and
the runtime revision. Use Python 3.11+ and a recent MSVC Rust toolchain
with Cargo. The recorded run used Python 3.14.4 and Rust 1.101.0.
From the repository root in PowerShell, set `GODOT_EXE` to the full path
of `Godot_v4.6.3-stable_win64_console.exe` and run

```powershell
python experiments/node2d-rust/run.py
```

The runner builds the standalone program with `rustc -O` and the driver
with `cargo build --release --locked`. The first build may fetch crates.
Each process gets a log under `out/`, scratch app-data directories and a
90-second limit. Compare the generated `out/results.json` with
[the recorded samples](results.json). Timing will vary. No editor import
or graphics device is required.

## Workload and observable contract

The oracle creates real Node2Ds under the root viewport. Each group holds
up to 16 actors, each with a child marker. Every tick moves all groups,
then each actor in index order. Actors reverse individual velocity
components before stepping outside the closed local square ±32. Each
step reads the marker's global position. This exercises moving ancestors,
nonuniform and mirrored scales, and every eleventh marker (including
index zero) ignoring its parent's transform via `top_level`.

* `oracle.gd` runs typed GDScript on the official headless executable.
* The optional trailing `driver` argument runs the same scene through
  `driver/src/lib.rs`. It copies node handles and velocities before the
  timer starts. A single GDScript call enters Rust for the batch. Each
  position getter, setter and global read still crosses the Godot
  extension API with godot-rust's handle checks and method dispatch.
* `motion.rs` stores indexed nodes with diagonal transforms and follows
  parent links recursively on reads. A top-level marker has no transform
  parent. Godot [caches global transforms and recomputes invalid ones](https://github.com/godotengine/godot/blob/7d41c59c457bd5a245092b4e7eb2d833e3b3f8c3/scene/main/canvas_item.cpp#L165-L182).
  The standalone program recomputes the short chain each time.

The six positional arguments in the report are actor count, seed, tick
count, warmups, measured repetitions and trace flag. The deterministic
formulas in `oracle.gd` define the fixtures. Seeds 0, 42 and 64 cover
empty scenes, zero ticks, singletons, partial and full groups, boundary
reflections, stationary components and multiple groups over 120 ticks.

Trace runs compare every `T` line as an exact string in order. Fields are
tick, actor index, local x/y, velocity x/y and marker world x/y. The last
six are signed integers in eighths. Inputs and operations here preserve
that grid exactly in binary32. There is zero tolerance on the encoded
values. Conversion truncates toward zero and cannot detect all sub-grid
errors. No general floating-point equivalence follows. Every `R` line
contains the run index, elapsed microseconds and rolling 31-bit checksum
of world positions. Every repetition must match the oracle checksum.
Collisions are possible, so timing runs provide weaker evidence than traces.

## Timing boundaries

Each implementation runs separately on the same host in fixed order
(GDScript, extension, standalone). Each repetition gets a fresh scene.
Only the 120-tick loop, including checksum accumulation and the batch
call, is timed. Godot uses `Time.get_ticks_usec()` and Rust uses
`Instant` with `black_box` and printed results. Startup, construction,
driver preparation, printing and destruction are outside the samples.
Trace runs are excluded. All ticks execute synchronously in one deferred
call. There are no intervening frames, physics steps or notification
flushes. These are batch latencies, not frame rates.

## Limits

The driver measures a compiled client of real Godot nodes. No direct
in-engine C++ baseline was measured. Neither comparison isolates the
cost of transform arithmetic. The standalone loop also omits engine
object lifetime, dirty propagation, rendering-server updates, signals,
scene mutations, process ordering, rotation, skew and script execution.
A useful next test would vary reads per write and hierarchy depth under
the same notification and cache semantics before choosing a storage model.

`gdsyntax` can parse scripts and `gdanalyzer` can resolve types and
diagnostics. Neither executes the loop or implements Node2D state.
The official binary runs the fixture directly, so the spike needs
neither crate.
