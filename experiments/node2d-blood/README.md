# Node2D motion in Blood

This standalone experiment asks whether a small, compiled scene model can
reproduce a moving hierarchy observed through headless GDScript. It has no
production dependencies and does not execute GDScript.

## Reproduce on Windows x64

Use Python 3.11+, an x86-64-v3 capable host, the MSVC C++ build tools and
Windows SDK, Clang and lld-link (tested with LLVM 19.1.7). Follow the
[experimental Windows guide](https://github.com/anomalyco/blood/blob/v0.0.30/docs/windows-bootstrap.md).
The [Blood 0.0.30 release](https://github.com/anomalyco/blood/releases/tag/v0.0.30)
Windows x86_64 zip has SHA-256
`cd2afe5aeeb4a63d72cf7800b27bb349a99b069ddbae7592852778dbf9fddbec`.
Extract it intact and put its bin directory on PATH alongside LLVM.
Extract both executables from the official
[Godot 4.6.3 win64 archive](https://github.com/godotengine/godot/releases/tag/4.6.3-stable)
together. The runner checks both SHA-256 digests and the engine version and commit.

From this directory in PowerShell, with the console executable on PATH, run

```powershell
$env:GODOT_EXE = (Get-Command Godot_v4.6.3-stable_win64_console.exe).Source
blood check
blood lint
blood test --release
python run.py
```

For the direct comparison also install rustc 1.101.0 and pass the sibling
[standalone Rust source](https://github.com/q-rault/gdsuite/blob/771c89e0437a40468187dcbcd8a12601a06f24be/experiments/node2d-rust/motion.rs)
to the same runner. With that commit available locally, use

```powershell
New-Item -ItemType Directory -Force out
git show 771c89e0437a40468187dcbcd8a12601a06f24be:experiments/node2d-rust/motion.rs | Set-Content -Encoding ascii out/motion.rs
python run.py --rust out/motion.rs
```

The runner writes logs, scratch profile data and a fresh report under
`out/`. Each simulation process has a 90-second limit. Compare the Rust
source digest (LF normalized) and versions with [results.json](results.json).
The standalone builds use `blood build --release` with `BLOOD_CPU=x86-64-v3`
and `rustc --edition 2024 -O -C target-cpu=x86-64-v3`.

## Observable contract

[oracle.gd](oracle.gd) builds real Node2Ds under the root viewport. A deferred
call runs a deterministic loop without yielding to the frame scheduler.
Each group of up to 16 actors moves by (0.5, −0.25) before its actors move.
The group scales are (2, 0.5) and (−1, 0.5) in alternation. Actors have scale
(1, 2) and reverse each velocity component if the next step would leave
[−32, 32]. Each carries a marker at (1, −2). Every eleventh marker, starting
at index zero, is top-level and ignores both ancestors.

[Node2D](https://github.com/godotengine/godot/blob/7d41c59c457bd5a245092b4e7eb2d833e3b3f8c3/scene/2d/node_2d.cpp)
reads the global transform origin.
[CanvasItem](https://github.com/godotengine/godot/blob/7d41c59c457bd5a245092b4e7eb2d833e3b3f8c3/scene/main/canvas_item.cpp)
stops at top-level items and caches parent × local transforms.
[Blood](main.blood) follows optional parent indices and recomputes the
diagonal subset of [Transform2D multiplication](https://github.com/godotengine/godot/blob/7d41c59c457bd5a245092b4e7eb2d833e3b3f8c3/core/math/transform_2d.cpp)
on each read. Both standalone models retain a node for each marker.

The six decimal arguments are actor count, seed, ticks, warmups, repeats and
trace flag. For seeds 0, 42 and 64 the runner checks empty scenes, zero ticks,
one actor, group boundaries, partial groups and sustained bounces through
130 ticks. Each trace line must match exactly in order, including its text.

```text
T tick actor local_x8 local_y8 vx8 vy8 marker_global_x8 marker_global_y8
R run elapsed_us checksum
```

All inputs and intermediate coordinates in these fixtures are exactly
representable in binary32. Comparing integer eighths requires zero tolerance
on this grid. It cannot detect arbitrary sub-grid differences. Every run
folds each world position in order into a printed 31-bit checksum, starting
from zero with `(31 * sum + 17 * x8 + y8) & 2147483647`. The runner checks
run indices and checksums, including warmups. Checksums alone can collide.

## Measurement

Both standalone implementations matched all 24 cases (28,737 trace rows
each) and all nine checksums per benchmark size. Median microseconds per
120 ticks at seed 42, after two warmups and over seven measured runs,
with all samples retained in [results.json](results.json).

| Actors | GDScript + Godot | Blood | Rust | Checksum |
| ---: | ---: | ---: | ---: | ---: |
| 64 | 7,781 | 95 | 112 | 2052732928 |
| 1,024 | 116,322 | 955 | 1,735 | 1013187584 |
| 8,192 | 888,901 | 8,430 | 13,942 | 1025134444 |

At 8,192 actors, Rust took 1.65 times Blood's median time in this run.
Blood ranged from 5,711 to 9,500 µs. Fixed process order, host load and
short samples limit precision. The ratios describe these implementations
and compiler settings only. Branch lowering, inlining and data layout may
differ even with the same CPU target. No profile isolated their effects.

In a [separate run on the same host](https://github.com/q-rault/gdsuite/blob/2d74aa4bf541c463a2a1f683fd86f7fe0b40911e/experiments/node2d-rust/results.json),
a compiled Rust GDExtension driving the same live nodes took 553,678 µs
at 8,192 actors versus 862,704 µs for GDScript in that run. It still pays
for binding calls and engine behavior. This suggests that compiling the
outer loop alone leaves substantial cost.

One host ran Godot, Blood and Rust sequentially per size. Each process built
a fresh scene per repetition. Only simulation and checksum accumulation were
timed, with tracing off. Startup, construction, teardown and printing are
outside the timers. The post-timer actor count assertion keeps Blood's scene
alive through the clock read. Inspect `blood build --release --emit ir -o out/ir`
to check that the scene drop follows Timer.elapsed_ns on the success path.
Both compilers emit saturating float-to-integer conversions for the checksum.

## Limits

The Godot column includes GDScript iteration, property dispatch, live node
updates, invalidation and engine bookkeeping. Neither standalone loop pays
for those APIs or FFI. This comparison cannot isolate C++ engine cost or
predict an engine rewrite's speed. It covers neither frame dispatch nor
rendering, physics, notifications, reparenting, arbitrary affine transforms,
deep hierarchies, dynamic Variant semantics or general floating-point behavior.
A high-value follow-up would replay sparse updates and repeated clean reads
through a native engine harness to measure caching and invalidation.

gdsyntax can parse the fixture and gdanalyzer can check its types. Neither
provides scene state, scheduling or execution, so neither is linked. They
could help select or validate a larger script corpus later.
